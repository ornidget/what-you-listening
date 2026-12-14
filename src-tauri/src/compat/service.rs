use std::sync::{Arc, RwLock};
use std::time::Duration;

use tokio::sync::broadcast;

use super::discovery;
use super::knowledge::Knowledge;
use super::probe::FsProbe;
use super::{evaluate, CompatReport, Inputs};
use crate::media::adapters;
use crate::media::model::SourceState;
use crate::media::state::{EventKind, MediaHub};

/// Intervalo mínimo entre verificações automáticas.
const MIN_AUTO_INTERVAL: Duration = Duration::from_secs(8);
const DEBOUNCE: Duration = Duration::from_secs(2);

pub struct CompatService {
    kb: Knowledge,
    hub: Arc<MediaHub>,
    report: RwLock<Arc<CompatReport>>,
    tx: broadcast::Sender<Arc<CompatReport>>,
}

impl CompatService {
    pub fn new(hub: Arc<MediaHub>) -> Arc<Self> {
        let (tx, _) = broadcast::channel(8);
        Arc::new(Self {
            kb: Knowledge::embedded(),
            hub,
            report: RwLock::new(Arc::new(CompatReport::empty(std::env::consts::OS))),
            tx,
        })
    }

    pub fn is_known_url(&self, url: &str) -> bool {
        self.kb.is_known_url(url)
    }

    pub fn report(&self) -> Arc<CompatReport> {
        self.report.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<CompatReport>> {
        self.tx.subscribe()
    }

    /// Investiga de novo (descoberta + classificação). Só emite evento se algo mudou.
    pub async fn check(&self) -> Arc<CompatReport> {
        let discovery = tokio::task::spawn_blocking(discovery::discover).await.unwrap_or_default();
        let state = self.hub.snapshot();
        let report = evaluate(&Inputs {
            os: std::env::consts::OS,
            kb: &self.kb,
            discovery: &discovery,
            sessions: &state.sessions,
            adapter_connected: state.source == SourceState::Connected,
            adapter_exists: !adapters::available().is_empty(),
            probe: &FsProbe,
        });
        let report = Arc::new(report);
        let changed = !self.report().same_content(&report);
        *self.report.write().unwrap_or_else(|p| p.into_inner()) = report.clone();
        if changed {
            let _ = self.tx.send(report.clone());
        }
        report
    }
}

/// Verificação automática: ao iniciar e quando a lista de sessões muda
/// (sem polling periódico; a interface pede uma nova verificação ao abrir a tela).
pub async fn run(service: Arc<CompatService>) {
    let mut rx = service.hub.subscribe();
    tokio::time::sleep(DEBOUNCE).await;
    service.check().await;
    let mut last = tokio::time::Instant::now();
    loop {
        match rx.recv().await {
            Ok(ev) if ev.kinds.contains(&EventKind::SessionsChanged) || ev.kinds.contains(&EventKind::SourceConnected) => {}
            Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => continue,
            Err(broadcast::error::RecvError::Closed) => return,
        }
        tokio::time::sleep(DEBOUNCE).await;
        let wait = MIN_AUTO_INTERVAL.saturating_sub(last.elapsed());
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
        // Descarta eventos acumulados durante a espera: uma verificação cobre todos.
        while rx.try_recv().is_ok() {}
        service.check().await;
        last = tokio::time::Instant::now();
    }
}
