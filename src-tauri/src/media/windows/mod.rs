//! Adaptador Windows: Global System Media Transport Controls (GSMTC).
//!
//! Detecta **todas** as sessões ao mesmo tempo (um aplicativo não esconde o outro).
//! Roda numa thread dedicada (as chamadas WinRT são bloqueantes). Os eventos
//! nativos do GSMTC apenas sinalizam "algo mudou"; a thread então lê o estado
//! completo uma vez, agrupando rajadas de eventos. Uma releitura periódica
//! leve cobre players que não disparam eventos de linha do tempo.

mod artwork;
mod players;

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::core::{Result as WinResult, RuntimeType, HSTRING};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as WinStatus,
};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

use super::model::{AdapterEvent, Artwork, MediaSnapshot, PlaybackStatus, SessionInfo, SourceState, TrackInfo};

/// Releitura de segurança quando há sessão tocando / quando não há.
const POLL_ACTIVE: Duration = Duration::from_secs(2);
const POLL_IDLE: Duration = Duration::from_secs(5);
/// Espera para agrupar rajadas de eventos nativos (um player costuma disparar vários).
const DEBOUNCE: Duration = Duration::from_millis(80);
const RETRY_INIT: Duration = Duration::from_secs(10);
/// Tentativas de ler a capa de uma faixa que ainda não a publicou.
const ARTWORK_ATTEMPTS: u8 = 6;

/// Diferença entre 1601-01-01 (FILETIME) e 1970-01-01, em segundos.
const FILETIME_UNIX_OFFSET_SECS: i64 = 11_644_473_600;

enum Signal {
    /// Algo mudou numa sessão: reler.
    Refresh,
    /// A lista de sessões mudou: reler e reinscrever os eventos de cada sessão.
    Resync,
    Shutdown,
}

pub struct GsmtcHandle {
    tx: Sender<Signal>,
}

impl Drop for GsmtcHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(Signal::Shutdown);
    }
}

pub fn spawn(emit: impl Fn(AdapterEvent) + Send + 'static) -> GsmtcHandle {
    let (tx, rx) = mpsc::channel();
    let thread_tx = tx.clone();
    let spawned = std::thread::Builder::new()
        .name("ornidget-gsmtc".into())
        .spawn(move || run(rx, thread_tx, emit));
    if let Err(err) = spawned {
        log::error!("não foi possível iniciar a thread do GSMTC: {err}");
        crate::diagnostics::record(format!("GSMTC: thread não iniciou: {err}"));
    }
    GsmtcHandle { tx }
}

fn run(rx: mpsc::Receiver<Signal>, tx: Sender<Signal>, emit: impl Fn(AdapterEvent)) {
    // SAFETY: inicializa o WinRT nesta thread, que é exclusiva do adaptador.
    if let Err(err) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        log::warn!("RoInitialize falhou ({err}); seguindo com a inicialização implícita");
    }

    loop {
        emit(AdapterEvent::Source(SourceState::Connecting));
        match Tracker::new(tx.clone()) {
            Ok(mut tracker) => {
                log::info!("GSMTC conectado");
                emit(AdapterEvent::Source(SourceState::Connected));
                if tracker.run_loop(&rx, &emit) == LoopEnd::Shutdown {
                    return;
                }
            }
            Err(err) => {
                log::warn!("GSMTC indisponível: {err}");
                crate::diagnostics::record(format!("GSMTC indisponível: {}", err.message()));
                emit(AdapterEvent::Source(SourceState::Error(err.message().to_string())));
            }
        }
        match rx.recv_timeout(RETRY_INIT) {
            Ok(Signal::Shutdown) | Err(RecvTimeoutError::Disconnected) => return,
            _ => {}
        }
    }
}

#[derive(PartialEq, Eq)]
enum LoopEnd {
    Shutdown,
    Restart,
}

/// Inscrições de eventos numa sessão, removidas ao descartar.
struct SessionSub {
    session: Session,
    media_token: i64,
    playback_token: i64,
    timeline_token: i64,
}

impl SessionSub {
    fn new(session: &Session, tx: &Sender<Signal>) -> WinResult<Self> {
        Ok(Self {
            session: session.clone(),
            media_token: session.MediaPropertiesChanged(&refresh_on(tx))?,
            playback_token: session.PlaybackInfoChanged(&refresh_on(tx))?,
            timeline_token: session.TimelinePropertiesChanged(&refresh_on(tx))?,
        })
    }
}

impl Drop for SessionSub {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.media_token);
        let _ = self.session.RemovePlaybackInfoChanged(self.playback_token);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.timeline_token);
    }
}

/// Capa em cache de uma sessão, para não reler a imagem a cada evento.
#[derive(Default)]
struct ArtCache {
    key: u64,
    artwork: Option<Artwork>,
    attempts: u8,
}

struct Tracker {
    manager: SessionManager,
    tx: Sender<Signal>,
    tokens: (i64, i64),
    subs: Vec<SessionSub>,
    resync: bool,
    art: HashMap<String, ArtCache>,
    consecutive_errors: u32,
}

impl Drop for Tracker {
    fn drop(&mut self) {
        self.subs.clear();
        let _ = self.manager.RemoveSessionsChanged(self.tokens.0);
        let _ = self.manager.RemoveCurrentSessionChanged(self.tokens.1);
    }
}

impl Tracker {
    fn new(tx: Sender<Signal>) -> WinResult<Self> {
        let manager = SessionManager::RequestAsync()?.join()?;
        let sessions_token = manager.SessionsChanged(&resync_on(&tx))?;
        let current_token = manager.CurrentSessionChanged(&refresh_on(&tx))?;
        Ok(Self {
            manager,
            tx,
            tokens: (sessions_token, current_token),
            subs: Vec::new(),
            resync: true,
            art: HashMap::new(),
            consecutive_errors: 0,
        })
    }

    fn run_loop(&mut self, rx: &mpsc::Receiver<Signal>, emit: &impl Fn(AdapterEvent)) -> LoopEnd {
        let mut last: Option<Vec<MediaSnapshot>> = None;
        loop {
            match self.read() {
                Ok(sessions) => {
                    self.consecutive_errors = 0;
                    if last.as_ref() != Some(&sessions) {
                        emit(AdapterEvent::Sessions(sessions.clone()));
                        last = Some(sessions);
                    }
                }
                Err(err) => {
                    self.consecutive_errors += 1;
                    // Falhas isoladas são comuns quando um player fecha no meio da leitura.
                    if self.consecutive_errors == 1 || self.consecutive_errors.is_multiple_of(30) {
                        log::warn!("leitura do GSMTC falhou ({} seguidas): {err}", self.consecutive_errors);
                    }
                    if self.consecutive_errors >= 10 {
                        crate::diagnostics::record(format!("GSMTC: leituras falhando: {}", err.message()));
                        emit(AdapterEvent::Source(SourceState::Error(err.message().to_string())));
                        return LoopEnd::Restart;
                    }
                }
            }

            let any_playing = last.as_ref().is_some_and(|v| v.iter().any(|s| s.status == PlaybackStatus::Playing));
            let wait = if any_playing { POLL_ACTIVE } else { POLL_IDLE };
            match rx.recv_timeout(wait) {
                Ok(Signal::Shutdown) | Err(RecvTimeoutError::Disconnected) => return LoopEnd::Shutdown,
                Ok(first) => {
                    self.note(&first);
                    std::thread::sleep(DEBOUNCE);
                    while let Ok(signal) = rx.try_recv() {
                        if matches!(signal, Signal::Shutdown) {
                            return LoopEnd::Shutdown;
                        }
                        self.note(&signal);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn note(&mut self, signal: &Signal) {
        if matches!(signal, Signal::Resync) {
            self.resync = true;
        }
    }

    /// Lê todas as sessões. Uma sessão com problema é ignorada sem derrubar as outras.
    fn read(&mut self) -> WinResult<Vec<MediaSnapshot>> {
        let list: Vec<Session> = self.manager.GetSessions()?.into_iter().collect();
        if self.resync {
            self.resync = false;
            self.subs.clear();
            for session in &list {
                match SessionSub::new(session, &self.tx) {
                    Ok(sub) => self.subs.push(sub),
                    Err(err) => log::debug!("não foi possível assinar eventos de uma sessão: {err}"),
                }
            }
        }

        let mut seen: HashMap<String, usize> = HashMap::new();
        let mut out = Vec::new();
        let mut ids = Vec::new();
        for session in &list {
            let Some(aumid) = aumid(session) else { continue };
            let n = seen.entry(aumid.clone()).or_insert(0);
            let id = format!("{aumid}#{n}");
            *n += 1;
            ids.push(id.clone());
            match self.read_one(session, &aumid, id) {
                Ok(Some(snapshot)) => out.push(snapshot),
                Ok(None) => {}
                Err(err) => log::debug!("sessão ignorada nesta leitura: {err}"),
            }
        }
        self.art.retain(|id, _| ids.contains(id));
        Ok(out)
    }

    fn read_one(&mut self, session: &Session, aumid: &str, id: String) -> WinResult<Option<MediaSnapshot>> {
        let status = match session.GetPlaybackInfo()?.PlaybackStatus()? {
            WinStatus::Playing => PlaybackStatus::Playing,
            WinStatus::Paused => PlaybackStatus::Paused,
            WinStatus::Stopped | WinStatus::Opened | WinStatus::Changing => PlaybackStatus::Stopped,
            // Sessão encerrada: tratada como ausente.
            _ => return Ok(None),
        };

        let props = session.TryGetMediaPropertiesAsync()?.join()?;
        let title = clean(props.Title().ok());
        let artist = clean(props.Artist().ok());
        let album = clean(props.AlbumTitle().ok());

        let timeline = session.GetTimelineProperties()?;
        let start = timeline.StartTime()?.Duration;
        let end = timeline.EndTime()?.Duration;
        let duration_ms = (end > start).then(|| ticks_to_ms(end - start));
        // Sem duração, a posição informada costuma ser zero/indefinida (ex.: alguns
        // navegadores); nesse caso ela é omitida em vez de exibida errada.
        let position_ms = match duration_ms {
            Some(_) => Some(ticks_to_ms(timeline.Position()?.Duration - start)),
            None => None,
        };
        let updated = timeline.LastUpdatedTime().ok().and_then(|dt| filetime_to_system(dt.UniversalTime));

        // O GSMTC não fornece id de faixa nem artistas separados.
        let player_name = players::display_name(aumid);
        crate::text::check_fields(&player_name, [title.as_deref(), artist.as_deref(), album.as_deref()]);
        let track = TrackInfo { id: None, title, artist, artists: None, album, duration_ms };
        let key = track_key(aumid, &track);
        let cache = self.art.entry(id.clone()).or_default();
        if cache.key != key {
            *cache = ArtCache { key, ..Default::default() };
        }
        if cache.artwork.is_none() && cache.attempts < ARTWORK_ATTEMPTS {
            cache.attempts += 1;
            cache.artwork = artwork::read(&props);
        }

        Ok(Some(MediaSnapshot {
            session: SessionInfo {
                id,
                app_id: aumid.to_owned(),
                player_id: players::player_id(aumid),
                player_name,
            },
            status,
            track,
            position_ms,
            position_updated_at: position_ms.map(|_| updated.unwrap_or_else(SystemTime::now)),
            artwork: cache.artwork.clone(),
        }))
    }
}

/// Handler nativo que só sinaliza a thread do adaptador; a leitura acontece lá.
fn signal_on<S, A>(tx: &Sender<Signal>, make: fn() -> Signal) -> TypedEventHandler<S, A>
where
    S: RuntimeType + 'static,
    A: RuntimeType + 'static,
{
    let tx = tx.clone();
    TypedEventHandler::new(move |_, _| {
        let _ = tx.send(make());
        Ok(())
    })
}

fn refresh_on<S: RuntimeType + 'static, A: RuntimeType + 'static>(tx: &Sender<Signal>) -> TypedEventHandler<S, A> {
    signal_on(tx, || Signal::Refresh)
}

fn resync_on<S: RuntimeType + 'static, A: RuntimeType + 'static>(tx: &Sender<Signal>) -> TypedEventHandler<S, A> {
    signal_on(tx, || Signal::Resync)
}

fn aumid(session: &Session) -> Option<String> {
    session.SourceAppUserModelId().ok().map(|h| h.to_string()).filter(|s| !s.is_empty())
}

/// O WinRT entrega UTF-16, convertido para UTF-8 sem perdas. Só se removem NULs,
/// controles e espaços das pontas; texto vazio vira ausente. Nada é corrigido.
fn clean(value: Option<HSTRING>) -> Option<String> {
    value.and_then(|h| crate::text::sanitize(&h.to_string()))
}

fn ticks_to_ms(ticks: i64) -> u64 {
    (ticks.max(0) / 10_000) as u64
}

fn filetime_to_system(ticks: i64) -> Option<SystemTime> {
    let unix_100ns = ticks.checked_sub(FILETIME_UNIX_OFFSET_SECS * 10_000_000)?;
    if unix_100ns <= 0 {
        return None;
    }
    let t = UNIX_EPOCH + Duration::from_nanos(unix_100ns as u64 * 100);
    // Horários no futuro indicam relógio inconsistente do player.
    (t <= SystemTime::now() + Duration::from_secs(5)).then_some(t)
}

fn track_key(aumid: &str, track: &TrackInfo) -> u64 {
    let mut h = DefaultHasher::new();
    aumid.hash(&mut h);
    track.hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_filetime() {
        // 2026-01-01T00:00:00Z
        let unix = 1_767_225_600i64;
        let ticks = (unix + FILETIME_UNIX_OFFSET_SECS) * 10_000_000;
        let t = filetime_to_system(ticks).unwrap();
        assert_eq!(t.duration_since(UNIX_EPOCH).unwrap().as_secs() as i64, unix);
        assert!(filetime_to_system(0).is_none());
    }

    #[test]
    fn ticks_are_milliseconds() {
        assert_eq!(ticks_to_ms(2_450_000_000), 245_000);
        assert_eq!(ticks_to_ms(-5), 0);
    }
}
