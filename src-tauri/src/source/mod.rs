//! Source Selector: escolhe qual das sessões detectadas alimenta o overlay.
//!
//! Política do modo automático (documentada também em docs/selecao.md):
//! 1. Aplicativos ignorados nunca são considerados.
//! 2. Uma sessão que está **tocando** vence uma que não está.
//! 3. Entre sessões tocando, vence a de **maior prioridade** (ordem da lista;
//!    apps fora da lista ficam depois de todos os listados).
//! 4. Empate de prioridade: **mantém a sessão atual** (sem alternar à toa); se
//!    a atual não está entre as empatadas, usa a primeira na ordem do adaptador.
//! 5. A sessão atual que para de tocar tem **3 s de tolerância** (trocas de
//!    faixa passam por "parado") antes de a seleção migrar para outra que toca.
//! 6. Sem nada tocando, mantém a atual (pausada) em vez de trocar.
//! 7. Se uma sessão de prioridade maior começa a tocar, a seleção volta a ela
//!    imediatamente.
//!
//! No modo manual, só o aplicativo escolhido é usado; se ele não estiver
//! aberto, não há mídia selecionada (o overlay não troca de fonte sozinho).

use std::time::{Duration, Instant};

use crate::media::model::{MediaSnapshot, PlaybackStatus};
use crate::settings::{SelectionMode, SelectionSettings};

pub const GRACE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionReason {
    /// Escolha manual do usuário.
    Manual,
    /// O aplicativo escolhido manualmente não tem sessão aberta.
    ManualUnavailable,
    HighestPriorityPlaying,
    KeepingCurrent,
    /// A sessão atual parou há pouco; aguardando antes de migrar.
    GracePeriod,
    OnlySession,
    NoSessions,
    /// Existem sessões, mas todas são de aplicativos ignorados.
    AllIgnored,
}

/// Todos os motivos possíveis (`reason.*` na interface).
#[cfg_attr(not(test), allow(dead_code))] // lida pelos testes e por scripts/check-i18n.mjs
pub const ALL_REASONS: &[&str] = &[
    "manual", "manual_unavailable", "highest_priority_playing", "keeping_current", "grace_period",
    "only_session", "no_sessions", "all_ignored",
];

impl SelectionReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::ManualUnavailable => "manual_unavailable",
            Self::HighestPriorityPlaying => "highest_priority_playing",
            Self::KeepingCurrent => "keeping_current",
            Self::GracePeriod => "grace_period",
            Self::OnlySession => "only_session",
            Self::NoSessions => "no_sessions",
            Self::AllIgnored => "all_ignored",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub session_id: Option<String>,
    pub reason: SelectionReason,
    /// Quando preciso reavaliar sem novos eventos (fim da tolerância).
    pub recheck_in: Option<Duration>,
}

#[derive(Debug, Default)]
pub struct Selector {
    current: Option<String>,
    not_playing_since: Option<Instant>,
}

impl Selector {
    pub fn select(&mut self, sessions: &[MediaSnapshot], cfg: &SelectionSettings, now: Instant) -> Selection {
        let candidates: Vec<&MediaSnapshot> =
            sessions.iter().filter(|s| !cfg.ignored.iter().any(|a| a.id == s.session.app_id)).collect();

        let result = if candidates.is_empty() {
            let reason = if sessions.is_empty() { SelectionReason::NoSessions } else { SelectionReason::AllIgnored };
            Selection { session_id: None, reason, recheck_in: None }
        } else if let (SelectionMode::Manual, Some(app)) = (cfg.mode, &cfg.manual_app) {
            self.manual(&candidates, app)
        } else {
            self.auto(&candidates, cfg, now)
        };

        if self.current != result.session_id {
            self.current = result.session_id.clone();
            self.not_playing_since = None;
        }
        result
    }

    fn manual(&self, candidates: &[&MediaSnapshot], app: &str) -> Selection {
        let matching: Vec<&&MediaSnapshot> = candidates.iter().filter(|s| s.session.app_id == app).collect();
        let pick = matching
            .iter()
            .find(|s| Some(&s.session.id) == self.current.as_ref())
            .or_else(|| matching.iter().find(|s| s.status == PlaybackStatus::Playing))
            .or_else(|| matching.first());
        match pick {
            Some(s) => Selection { session_id: Some(s.session.id.clone()), reason: SelectionReason::Manual, recheck_in: None },
            None => Selection { session_id: None, reason: SelectionReason::ManualUnavailable, recheck_in: None },
        }
    }

    fn auto(&mut self, candidates: &[&MediaSnapshot], cfg: &SelectionSettings, now: Instant) -> Selection {
        let prio = |s: &MediaSnapshot| {
            cfg.priorities.iter().position(|a| a.id == s.session.app_id).unwrap_or(usize::MAX)
        };
        let playing = |s: &MediaSnapshot| s.status == PlaybackStatus::Playing;
        // Melhor sessão: tocando primeiro, depois prioridade, depois ordem do adaptador.
        let best = candidates
            .iter()
            .enumerate()
            .min_by_key(|(i, s)| (!playing(s), prio(s), *i))
            .map(|(_, s)| *s)
            .expect("candidates não está vazio");
        let pick = |s: &MediaSnapshot, reason| Selection { session_id: Some(s.session.id.clone()), reason, recheck_in: None };

        if candidates.len() == 1 {
            return pick(best, SelectionReason::OnlySession);
        }
        let current = candidates.iter().find(|s| Some(&s.session.id) == self.current.as_ref());
        let Some(current) = current else {
            return pick(best, SelectionReason::HighestPriorityPlaying);
        };

        if playing(current) {
            self.not_playing_since = None;
            if playing(best) && prio(best) < prio(current) {
                return pick(best, SelectionReason::HighestPriorityPlaying);
            }
            return pick(current, SelectionReason::KeepingCurrent);
        }
        // A atual não está tocando.
        if playing(best) {
            let since = *self.not_playing_since.get_or_insert(now);
            let waited = now.saturating_duration_since(since);
            if waited < GRACE {
                let mut sel = pick(current, SelectionReason::GracePeriod);
                sel.recheck_in = Some(GRACE - waited);
                return sel;
            }
            return pick(best, SelectionReason::HighestPriorityPlaying);
        }
        self.not_playing_since = None;
        pick(current, SelectionReason::KeepingCurrent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::model::{SessionInfo, TrackInfo};
    use crate::settings::AppRef;

    fn snap(app: &str, status: PlaybackStatus) -> MediaSnapshot {
        MediaSnapshot {
            session: SessionInfo { id: format!("{app}#0"), app_id: app.into(), player_id: app.into(), player_name: app.into() },
            status,
            track: TrackInfo { id: None, title: Some("t".into()), artist: None, artists: None, album: None, duration_ms: None },
            position_ms: None,
            position_updated_at: None,
            artwork: None,
        }
    }

    fn app(id: &str) -> AppRef {
        AppRef { id: id.into(), name: id.into() }
    }

    fn id(sel: &Selection) -> Option<&str> {
        sel.session_id.as_deref()
    }

    #[test]
    fn reason_list_matches_the_enum() {
        use SelectionReason::*;
        let all = [Manual, ManualUnavailable, HighestPriorityPlaying, KeepingCurrent, GracePeriod, OnlySession, NoSessions, AllIgnored];
        assert_eq!(all.len(), ALL_REASONS.len());
        for r in all {
            assert!(ALL_REASONS.contains(&r.as_str()), "{}", r.as_str());
        }
    }

    #[test]
    fn playing_beats_paused_and_priority_beats_order() {
        let cfg = SelectionSettings { priorities: vec![app("spotify"), app("edge")], ..Default::default() };
        let mut s = Selector::default();
        let now = Instant::now();
        let sessions = [snap("edge", PlaybackStatus::Playing), snap("spotify", PlaybackStatus::Paused)];
        assert_eq!(id(&s.select(&sessions, &cfg, now)), Some("edge#0"));
        let sessions = [snap("edge", PlaybackStatus::Playing), snap("spotify", PlaybackStatus::Playing)];
        let sel = s.select(&sessions, &cfg, now);
        assert_eq!((id(&sel), sel.reason), (Some("spotify#0"), SelectionReason::HighestPriorityPlaying));
    }

    #[test]
    fn ties_keep_current_and_unlisted_rank_last() {
        let cfg = SelectionSettings::default();
        let mut s = Selector::default();
        let now = Instant::now();
        let a = [snap("a", PlaybackStatus::Playing), snap("b", PlaybackStatus::Paused)];
        assert_eq!(id(&s.select(&a, &cfg, now)), Some("a#0"));
        // b passa a tocar também: sem prioridade definida, continua em a.
        let b = [snap("a", PlaybackStatus::Playing), snap("b", PlaybackStatus::Playing)];
        assert_eq!(id(&s.select(&b, &cfg, now)), Some("a#0"));
        // Ordem do adaptador mudou: ainda não alterna.
        let c = [snap("b", PlaybackStatus::Playing), snap("a", PlaybackStatus::Playing)];
        assert_eq!(id(&s.select(&c, &cfg, now)), Some("a#0"));
    }

    #[test]
    fn grace_period_then_switch_and_return_to_higher_priority() {
        let cfg = SelectionSettings { priorities: vec![app("spotify")], ..Default::default() };
        let mut s = Selector::default();
        let t0 = Instant::now();
        s.select(&[snap("spotify", PlaybackStatus::Playing), snap("edge", PlaybackStatus::Paused)], &cfg, t0);
        // Spotify "para" entre faixas enquanto o Edge toca.
        let mid = [snap("spotify", PlaybackStatus::Stopped), snap("edge", PlaybackStatus::Playing)];
        let sel = s.select(&mid, &cfg, t0);
        assert_eq!((id(&sel), sel.reason), (Some("spotify#0"), SelectionReason::GracePeriod));
        assert!(sel.recheck_in.is_some());
        // Voltou a tocar dentro da tolerância: nunca saiu.
        let back = [snap("spotify", PlaybackStatus::Playing), snap("edge", PlaybackStatus::Playing)];
        assert_eq!(id(&s.select(&back, &cfg, t0 + Duration::from_secs(1))), Some("spotify#0"));
        // Parou de verdade: após a tolerância, migra para o Edge.
        s.select(&mid, &cfg, t0 + Duration::from_secs(2));
        let sel = s.select(&mid, &cfg, t0 + Duration::from_secs(6));
        assert_eq!(id(&sel), Some("edge#0"));
        // Spotify volta a tocar: maior prioridade, retorno imediato.
        let sel = s.select(&back, &cfg, t0 + Duration::from_secs(7));
        assert_eq!(id(&sel), Some("spotify#0"));
    }

    #[test]
    fn nothing_playing_keeps_current() {
        let cfg = SelectionSettings::default();
        let mut s = Selector::default();
        let now = Instant::now();
        s.select(&[snap("a", PlaybackStatus::Paused), snap("b", PlaybackStatus::Paused)], &cfg, now);
        let sel = s.select(&[snap("b", PlaybackStatus::Paused), snap("a", PlaybackStatus::Paused)], &cfg, now);
        assert_eq!(id(&sel), Some("a#0"));
    }

    #[test]
    fn ignored_apps_are_never_selected() {
        let cfg = SelectionSettings { ignored: vec![app("edge")], ..Default::default() };
        let mut s = Selector::default();
        let now = Instant::now();
        let only_edge = [snap("edge", PlaybackStatus::Playing)];
        let sel = s.select(&only_edge, &cfg, now);
        assert_eq!((sel.session_id, sel.reason), (None, SelectionReason::AllIgnored));
        let both = [snap("edge", PlaybackStatus::Playing), snap("vlc", PlaybackStatus::Paused)];
        assert_eq!(id(&s.select(&both, &cfg, now)), Some("vlc#0"));
    }

    #[test]
    fn manual_mode_never_falls_back() {
        let cfg = SelectionSettings { mode: SelectionMode::Manual, manual_app: Some("spotify".into()), ..Default::default() };
        let mut s = Selector::default();
        let now = Instant::now();
        let sessions = [snap("edge", PlaybackStatus::Playing), snap("spotify", PlaybackStatus::Paused)];
        let sel = s.select(&sessions, &cfg, now);
        assert_eq!((id(&sel), sel.reason), (Some("spotify#0"), SelectionReason::Manual));
        let sel = s.select(&[snap("edge", PlaybackStatus::Playing)], &cfg, now);
        assert_eq!((sel.session_id, sel.reason), (None, SelectionReason::ManualUnavailable));
    }
}
