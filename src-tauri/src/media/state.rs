//! Media State Manager: mantém as sessões detectadas, aplica o seletor e
//! publica eventos somente quando algo relevante muda.

use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime};

use tokio::sync::broadcast;

use super::model::{AdapterEvent, MediaSnapshot, PlaybackStatus, SourceState};
use crate::settings::SelectionSettings;
use crate::source::{Selection, SelectionReason, Selector};

/// Diferença tolerada entre a posição estimada e a informada antes de
/// considerar que houve um salto (seek).
const SEEK_TOLERANCE_MS: u64 = 1_500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// Faixa/sessão selecionada mudou (inclui a capa chegando).
    TrackChanged,
    PlaybackChanged,
    PositionChanged,
    SourceConnected,
    SourceDisconnected,
    /// A lista de sessões detectadas mudou (não afeta o overlay).
    SessionsChanged,
    /// A fonte escolhida mudou ou o motivo da escolha mudou (não afeta o overlay).
    SelectionChanged,
}

impl EventKind {
    /// Eventos que alteram o que o overlay mostra.
    pub fn affects_overlay(self) -> bool {
        !matches!(self, Self::SessionsChanged | Self::SelectionChanged)
    }
}

#[derive(Debug, Clone)]
pub struct HubState {
    pub source: SourceState,
    pub adapter: Option<&'static str>,
    pub platform: &'static str,
    /// Todas as sessões detectadas (inclui as ignoradas, para a interface).
    pub sessions: Vec<MediaSnapshot>,
    pub selection_reason: SelectionReason,
    pub selected_session_id: Option<String>,
    /// Cópia da sessão selecionada.
    pub media: Option<MediaSnapshot>,
    pub updated_at: SystemTime,
}

#[derive(Debug, Clone)]
pub struct HubEvent {
    pub kinds: Vec<EventKind>,
    pub state: Arc<HubState>,
}

impl HubEvent {
    pub fn affects_overlay(&self) -> bool {
        self.kinds.iter().any(|k| k.affects_overlay())
    }
}

pub struct MediaHub {
    state: RwLock<Arc<HubState>>,
    selector: Mutex<Selector>,
    selection_cfg: RwLock<SelectionSettings>,
    recheck: Mutex<Option<Duration>>,
    tx: broadcast::Sender<HubEvent>,
}

impl MediaHub {
    pub fn new(adapter: Option<&'static str>, source: SourceState, cfg: SelectionSettings) -> Self {
        let (tx, _) = broadcast::channel(64);
        Self {
            state: RwLock::new(Arc::new(HubState {
                source,
                adapter,
                platform: std::env::consts::OS,
                sessions: Vec::new(),
                selection_reason: SelectionReason::NoSessions,
                selected_session_id: None,
                media: None,
                updated_at: SystemTime::now(),
            })),
            selector: Mutex::new(Selector::default()),
            selection_cfg: RwLock::new(cfg),
            recheck: Mutex::new(None),
            tx,
        }
    }

    pub fn snapshot(&self) -> Arc<HubState> {
        self.state.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn selection_settings(&self) -> SelectionSettings {
        self.selection_cfg.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<HubEvent> {
        self.tx.subscribe()
    }

    /// Tempo até a próxima reavaliação necessária (fim da tolerância), se houver.
    pub fn take_recheck(&self) -> Option<Duration> {
        self.recheck.lock().unwrap_or_else(|p| p.into_inner()).take()
    }

    pub fn apply(&self, event: AdapterEvent) {
        let mut guard = self.state.write().unwrap_or_else(|p| p.into_inner());
        let prev = guard.clone();
        let mut next = (*prev).clone();
        let mut kinds = Vec::new();

        match event {
            AdapterEvent::Source(source) => {
                let was = prev.source == SourceState::Connected;
                let is = source == SourceState::Connected;
                if !is {
                    next.sessions.clear();
                }
                next.source = source;
                if was != is {
                    kinds.push(if is { EventKind::SourceConnected } else { EventKind::SourceDisconnected });
                } else if next.source != prev.source {
                    kinds.push(EventKind::SourceDisconnected);
                }
            }
            AdapterEvent::Sessions(sessions) => next.sessions = sessions,
        }

        let selection = self.run_selection(&next.sessions);
        self.finish(&mut guard, prev, next, selection, kinds);
    }

    /// Reavalia a seleção (mudança de configuração ou fim da tolerância).
    pub fn reevaluate(&self) {
        let mut guard = self.state.write().unwrap_or_else(|p| p.into_inner());
        let prev = guard.clone();
        let next = (*prev).clone();
        let selection = self.run_selection(&next.sessions);
        self.finish(&mut guard, prev, next, selection, Vec::new());
    }

    pub fn set_selection_settings(&self, cfg: SelectionSettings) {
        *self.selection_cfg.write().unwrap_or_else(|p| p.into_inner()) = cfg;
        self.reevaluate();
    }

    fn run_selection(&self, sessions: &[MediaSnapshot]) -> Selection {
        let cfg = self.selection_settings();
        let selection = self.selector.lock().unwrap_or_else(|p| p.into_inner()).select(sessions, &cfg, Instant::now());
        *self.recheck.lock().unwrap_or_else(|p| p.into_inner()) = selection.recheck_in;
        selection
    }

    fn finish(
        &self,
        guard: &mut std::sync::RwLockWriteGuard<'_, Arc<HubState>>,
        prev: Arc<HubState>,
        mut next: HubState,
        selection: Selection,
        mut kinds: Vec<EventKind>,
    ) {
        let now = SystemTime::now();
        next.selected_session_id = selection.session_id.clone();
        next.selection_reason = selection.reason;
        next.media = selection
            .session_id
            .as_ref()
            .and_then(|id| next.sessions.iter().find(|s| &s.session.id == id))
            .cloned();

        kinds.extend(diff(prev.media.as_ref(), next.media.as_ref(), now));
        if structure_changed(&prev.sessions, &next.sessions) {
            kinds.push(EventKind::SessionsChanged);
        }
        if prev.selected_session_id != next.selected_session_id || prev.selection_reason != next.selection_reason {
            kinds.push(EventKind::SelectionChanged);
        }

        if kinds.is_empty() {
            // Posição mais recente guardada em silêncio: consultas HTTP ficam
            // precisas sem gerar tráfego para os overlays.
            next.updated_at = prev.updated_at;
            **guard = Arc::new(next);
            return;
        }
        next.updated_at = now;
        let next = Arc::new(next);
        **guard = next.clone();
        // Sem assinantes, `send` falha; isso é normal.
        let _ = self.tx.send(HubEvent { kinds, state: next });
    }
}

/// Diferença estrutural: ignora o avanço natural da posição.
fn structure_changed(a: &[MediaSnapshot], b: &[MediaSnapshot]) -> bool {
    a.len() != b.len()
        || a.iter().zip(b).any(|(x, y)| x.session != y.session || x.status != y.status || x.track != y.track || x.artwork != y.artwork)
}

fn diff(prev: Option<&MediaSnapshot>, next: Option<&MediaSnapshot>, now: SystemTime) -> Vec<EventKind> {
    match (prev, next) {
        (None, None) => vec![],
        (Some(_), None) | (None, Some(_)) => vec![EventKind::TrackChanged],
        (Some(p), Some(n)) => {
            if !p.same_track(n) {
                return vec![EventKind::TrackChanged];
            }
            let mut kinds = Vec::new();
            if p.artwork != n.artwork {
                // Capa chegou depois dos metadados: atualização da faixa.
                kinds.push(EventKind::TrackChanged);
            }
            if p.status != n.status {
                kinds.push(EventKind::PlaybackChanged);
            } else if is_seek(p, n, now) {
                kinds.push(EventKind::PositionChanged);
            }
            kinds
        }
    }
}

fn is_seek(prev: &MediaSnapshot, next: &MediaSnapshot, now: SystemTime) -> bool {
    // Um salto de verdade sempre muda a posição informada pela fonte. Se ela repete
    // o mesmo valor (player que não atualiza a posição), não há informação nova e
    // isso não pode virar uma enxurrada de eventos a cada leitura.
    if prev.position_ms == next.position_ms {
        return false;
    }
    let (Some(expected), Some(actual)) = (prev.estimated_position_ms(now), next.estimated_position_ms(now)) else {
        return prev.position_ms != next.position_ms;
    };
    expected.abs_diff(actual) > SEEK_TOLERANCE_MS
        || (next.status != PlaybackStatus::Playing && prev.position_ms != next.position_ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::model::{SessionInfo, TrackInfo};
    use crate::settings::{AppRef, SelectionMode};

    pub fn snapshot_for(app: &str, title: &str, status: PlaybackStatus, pos: u64, at: SystemTime) -> MediaSnapshot {
        MediaSnapshot {
            session: SessionInfo { id: format!("{app}#0"), app_id: app.into(), player_id: app.into(), player_name: app.into() },
            status,
            track: TrackInfo {
                id: None,
                title: Some(title.into()),
                artist: Some("Artist".into()),
                artists: None,
                album: None,
                duration_ms: Some(200_000),
            },
            position_ms: Some(pos),
            position_updated_at: Some(at),
            artwork: None,
        }
    }

    fn one(title: &str, status: PlaybackStatus, pos: u64, at: SystemTime) -> Vec<MediaSnapshot> {
        vec![snapshot_for("spotify", title, status, pos, at)]
    }

    fn hub() -> (MediaHub, broadcast::Receiver<HubEvent>) {
        let hub = MediaHub::new(Some("test"), SourceState::Connected, SelectionSettings::default());
        let rx = hub.subscribe();
        (hub, rx)
    }

    fn kinds(rx: &mut broadcast::Receiver<HubEvent>) -> Vec<EventKind> {
        rx.try_recv().unwrap().kinds
    }

    #[test]
    fn new_track_emits_overlay_event() {
        let (hub, mut rx) = hub();
        hub.apply(AdapterEvent::Sessions(one("A", PlaybackStatus::Playing, 0, SystemTime::now())));
        let k = kinds(&mut rx);
        assert!(k.contains(&EventKind::TrackChanged) && k.contains(&EventKind::SessionsChanged));
    }

    #[test]
    fn natural_progress_is_silent() {
        let (hub, mut rx) = hub();
        let t0 = SystemTime::now() - Duration::from_secs(10);
        hub.apply(AdapterEvent::Sessions(one("A", PlaybackStatus::Playing, 0, t0)));
        kinds(&mut rx);
        hub.apply(AdapterEvent::Sessions(one("A", PlaybackStatus::Playing, 10_000, SystemTime::now())));
        assert!(rx.try_recv().is_err());
        assert_eq!(hub.snapshot().media.as_ref().unwrap().position_ms, Some(10_000));
    }

    #[test]
    fn seek_and_pause_are_reported() {
        let (hub, mut rx) = hub();
        let now = SystemTime::now();
        hub.apply(AdapterEvent::Sessions(one("A", PlaybackStatus::Playing, 0, now)));
        kinds(&mut rx);
        hub.apply(AdapterEvent::Sessions(one("A", PlaybackStatus::Playing, 90_000, now)));
        assert_eq!(kinds(&mut rx), vec![EventKind::PositionChanged]);
        hub.apply(AdapterEvent::Sessions(one("A", PlaybackStatus::Paused, 90_000, now)));
        let k = kinds(&mut rx);
        assert!(k.contains(&EventKind::PlaybackChanged));
    }

    #[test]
    fn stale_position_from_the_player_does_not_flood() {
        let (hub, mut rx) = hub();
        let t0 = SystemTime::now() - Duration::from_secs(30);
        hub.apply(AdapterEvent::Sessions(one("A", PlaybackStatus::Playing, 68_000, t0)));
        kinds(&mut rx);
        // 30 s depois o player ainda diz 68 s (não atualiza a posição): sem eventos.
        for i in 0..3 {
            let at = t0 + Duration::from_secs(10 * (i + 1));
            hub.apply(AdapterEvent::Sessions(one("A", PlaybackStatus::Playing, 68_000, at)));
        }
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn identical_update_is_ignored() {
        let (hub, mut rx) = hub();
        let s = one("A", PlaybackStatus::Paused, 5, SystemTime::now());
        hub.apply(AdapterEvent::Sessions(s.clone()));
        kinds(&mut rx);
        hub.apply(AdapterEvent::Sessions(s));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn source_loss_clears_everything() {
        let (hub, mut rx) = hub();
        hub.apply(AdapterEvent::Sessions(one("A", PlaybackStatus::Playing, 0, SystemTime::now())));
        kinds(&mut rx);
        hub.apply(AdapterEvent::Source(SourceState::Error("x".into())));
        assert!(kinds(&mut rx).contains(&EventKind::SourceDisconnected));
        let s = hub.snapshot();
        assert!(s.media.is_none() && s.sessions.is_empty());
    }

    #[test]
    fn other_session_changes_do_not_touch_overlay() {
        let (hub, mut rx) = hub();
        let now = SystemTime::now();
        let spotify = snapshot_for("spotify", "A", PlaybackStatus::Playing, 0, now);
        hub.apply(AdapterEvent::Sessions(vec![spotify.clone()]));
        kinds(&mut rx);
        // Um navegador pausado aparece: só a lista de sessões muda.
        let edge = snapshot_for("edge", "Video", PlaybackStatus::Paused, 0, now);
        hub.apply(AdapterEvent::Sessions(vec![spotify, edge]));
        let ev = rx.try_recv().unwrap();
        // O motivo da seleção muda (só uma sessão → mantendo a atual), mas nada disso
        // altera o que o overlay mostra.
        assert!(ev.kinds.contains(&EventKind::SessionsChanged));
        assert!(!ev.affects_overlay(), "{:?}", ev.kinds);
        assert_eq!(ev.state.sessions.len(), 2);
    }

    #[test]
    fn switching_selected_source_is_an_overlay_event() {
        let (hub, mut rx) = hub();
        let now = SystemTime::now();
        hub.apply(AdapterEvent::Sessions(vec![
            snapshot_for("spotify", "A", PlaybackStatus::Playing, 0, now),
            snapshot_for("edge", "V", PlaybackStatus::Paused, 0, now),
        ]));
        kinds(&mut rx);
        hub.set_selection_settings(SelectionSettings {
            mode: SelectionMode::Manual,
            manual_app: Some("edge".into()),
            ..Default::default()
        });
        let ev = rx.try_recv().unwrap();
        assert!(ev.kinds.contains(&EventKind::TrackChanged) && ev.kinds.contains(&EventKind::SelectionChanged));
        assert_eq!(ev.state.media.as_ref().unwrap().session.app_id, "edge");
        assert_eq!(ev.state.selection_reason, SelectionReason::Manual);
    }

    #[test]
    fn ignoring_the_selected_app_moves_the_selection() {
        let (hub, mut rx) = hub();
        let now = SystemTime::now();
        hub.apply(AdapterEvent::Sessions(vec![
            snapshot_for("spotify", "A", PlaybackStatus::Playing, 0, now),
            snapshot_for("edge", "V", PlaybackStatus::Paused, 0, now),
        ]));
        kinds(&mut rx);
        hub.set_selection_settings(SelectionSettings {
            ignored: vec![AppRef { id: "spotify".into(), name: "Spotify".into() }],
            ..Default::default()
        });
        let ev = rx.try_recv().unwrap();
        assert_eq!(ev.state.media.as_ref().unwrap().session.app_id, "edge");
    }
}
