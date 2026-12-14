//! Overlay Server: HTTP/JSON + Socket.IO na mesma porta (padrão 1997).
//!
//! Pertence ao backend e roda no runtime assíncrono do app, independente da
//! janela/WebView: fechar ou destruir a janela não afeta o servidor.

pub mod api;
mod routes;
mod security;
mod socket;

use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, RwLock, RwLockReadGuard};
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use tokio::net::TcpListener;
use tokio::sync::{oneshot, watch};
use tokio::task::JoinHandle;

use crate::compat::CompatService;
use crate::media::state::MediaHub;
use crate::settings::EndpointSettings;

pub const HOST: &str = "127.0.0.1";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerError {
    /// `port_in_use`, `permission_denied` ou `other`.
    pub kind: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    /// `starting`, `running`, `stopped` ou `error`.
    pub state: &'static str,
    pub host: &'static str,
    pub port: u16,
    pub base_url: String,
    pub clients: usize,
    /// Conexões Socket.IO ativas, com a origem quando identificável.
    pub connections: Vec<api::ClientDto>,
    pub error: Option<ServerError>,
}

/// Conexão Socket.IO ativa.
#[derive(Debug, Clone)]
pub struct ClientInfo {
    pub id: String,
    pub remote_addr: Option<String>,
    pub origin: Option<String>,
    pub user_agent: Option<String>,
    pub connected_at: SystemTime,
}

impl ClientInfo {
    pub fn dto(&self) -> api::ClientDto {
        api::ClientDto {
            id: self.id.clone(),
            remote_addr: self.remote_addr.clone(),
            origin: self.origin.clone(),
            user_agent: self.user_agent.clone(),
            client: api::friendly_client(self.user_agent.as_deref()),
            connected_at: api::timestamp(self.connected_at),
            connected_for_secs: SystemTime::now().duration_since(self.connected_at).unwrap_or_default().as_secs(),
        }
    }
}

/// Contexto compartilhado entre rotas, Socket.IO e o gerenciador.
pub struct ServerCtx {
    pub hub: Arc<MediaHub>,
    pub compat: Arc<CompatService>,
    pub app_version: String,
    config: RwLock<EndpointSettings>,
    clients: Mutex<Vec<ClientInfo>>,
    /// Instância Socket.IO do listener atual (muda a cada reinício).
    io: RwLock<Option<socketioxide::SocketIo>>,
    status: watch::Sender<ServerStatus>,
    started_at: Mutex<Option<Instant>>,
    /// Quantidade de `state-update` enviados desde o início do app.
    pub events_sent: AtomicU64,
}

impl ServerCtx {
    pub fn config(&self) -> RwLockReadGuard<'_, EndpointSettings> {
        self.config.read().unwrap_or_else(|p| p.into_inner())
    }

    pub fn base_url(&self) -> String {
        format!("http://{HOST}:{}", self.config().port)
    }

    pub fn clients(&self) -> Vec<ClientInfo> {
        self.clients.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn client_count(&self) -> usize {
        self.clients.lock().unwrap_or_else(|p| p.into_inner()).len()
    }

    pub fn uptime_secs(&self) -> u64 {
        self.started_at.lock().unwrap_or_else(|p| p.into_inner()).map(|t| t.elapsed().as_secs()).unwrap_or(0)
    }

    /// Registra a conexão; `false` se o limite foi atingido.
    pub(crate) fn add_client(&self, info: ClientInfo) -> bool {
        let mut list = self.clients.lock().unwrap_or_else(|p| p.into_inner());
        if list.len() >= socket::MAX_CLIENTS {
            return false;
        }
        list.push(info);
        self.publish_clients(&list);
        true
    }

    pub(crate) fn remove_client(&self, id: &str) {
        let mut list = self.clients.lock().unwrap_or_else(|p| p.into_inner());
        list.retain(|c| c.id != id);
        self.publish_clients(&list);
    }

    fn publish_clients(&self, list: &[ClientInfo]) {
        self.status.send_modify(|s| {
            s.clients = list.len();
            s.connections = list.iter().map(ClientInfo::dto).collect();
        });
    }

    fn clear_clients(&self) {
        let mut list = self.clients.lock().unwrap_or_else(|p| p.into_inner());
        list.clear();
        self.publish_clients(&list);
    }

    pub fn state_dto(&self) -> api::StateDto {
        api::state(&self.hub.snapshot(), &self.base_url())
    }

    pub fn playing_dto(&self) -> api::PlayingDto {
        api::playing(&self.hub.snapshot(), &self.base_url())
    }

    fn io(&self) -> Option<socketioxide::SocketIo> {
        self.io.read().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

struct Running {
    shutdown: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

pub struct ServerManager {
    ctx: Arc<ServerCtx>,
    running: tokio::sync::Mutex<Option<Running>>,
}

impl ServerManager {
    pub fn new(hub: Arc<MediaHub>, settings: &EndpointSettings, app_version: &str, compat: Arc<CompatService>) -> Arc<Self> {
        let port = settings.port;
        let ctx = Arc::new(ServerCtx {
            hub,
            compat,
            app_version: app_version.to_owned(),
            config: RwLock::new(settings.clone()),
            clients: Mutex::new(Vec::new()),
            io: RwLock::new(None),
            started_at: Mutex::new(None),
            events_sent: AtomicU64::new(0),
            status: watch::Sender::new(ServerStatus {
                state: "stopped",
                host: HOST,
                port,
                base_url: format!("http://{HOST}:{port}"),
                clients: 0,
                connections: Vec::new(),
                error: None,
            }),
        });
        tokio::spawn(socket::publish(ctx.clone()));
        Arc::new(Self { ctx, running: tokio::sync::Mutex::new(None) })
    }

    pub fn status(&self) -> ServerStatus {
        self.ctx.status.borrow().clone()
    }

    pub fn subscribe_status(&self) -> watch::Receiver<ServerStatus> {
        self.ctx.status.subscribe()
    }

    pub fn ctx(&self) -> &Arc<ServerCtx> {
        &self.ctx
    }

    pub async fn start(&self) -> ServerStatus {
        let mut running = self.running.lock().await;
        if running.is_some() {
            return self.status();
        }
        let port = self.ctx.config().port;
        let base_url = self.ctx.base_url();
        self.ctx.status.send_modify(|s| {
            s.state = "starting";
            s.port = port;
            s.base_url = base_url.clone();
            s.error = None;
        });

        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let listener = match TcpListener::bind(addr).await {
            Ok(l) => l,
            Err(err) => {
                let kind = match err.kind() {
                    ErrorKind::AddrInUse => "port_in_use",
                    ErrorKind::PermissionDenied => "permission_denied",
                    _ => "other",
                };
                log::error!("endpoint não iniciou em {addr}: {err}");
                crate::diagnostics::record(format!("Endpoint não iniciou na porta {port}: {err}"));
                self.ctx.status.send_modify(|s| {
                    s.state = "error";
                    s.error = Some(ServerError { kind, message: err.to_string() });
                });
                return self.status();
            }
        };

        let (shutdown, shutdown_rx) = oneshot::channel();
        let (app, io) = routes::router(self.ctx.clone());
        *self.ctx.io.write().unwrap_or_else(|p| p.into_inner()) = Some(io);
        *self.ctx.started_at.lock().unwrap_or_else(|p| p.into_inner()) = Some(Instant::now());
        let task = tokio::spawn(async move {
            let service = app.into_make_service_with_connect_info::<SocketAddr>();
            let serve = axum::serve(listener, service).with_graceful_shutdown(async {
                let _ = shutdown_rx.await;
            });
            if let Err(err) = serve.await {
                log::error!("endpoint encerrou com erro: {err}");
            }
        });
        *running = Some(Running { shutdown, task });
        log::info!("endpoint ativo em {base_url}");
        self.ctx.status.send_modify(|s| s.state = "running");
        self.status()
    }

    pub async fn stop(&self) {
        let Some(running) = self.running.lock().await.take() else { return };
        // Fecha as conexões Socket.IO abertas (os overlays reconectam sozinhos).
        let io = self.ctx.io.write().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(io) = io {
            io.close().await;
        }
        self.ctx.clear_clients();
        *self.ctx.started_at.lock().unwrap_or_else(|p| p.into_inner()) = None;
        let _ = running.shutdown.send(());
        let mut task = running.task;
        if tokio::time::timeout(Duration::from_secs(3), &mut task).await.is_err() {
            log::warn!("endpoint não encerrou a tempo; abortando");
            task.abort();
        }
        self.ctx.status.send_modify(|s| {
            s.state = "stopped";
            s.error = None;
        });
        log::info!("endpoint parado");
    }

    pub async fn restart(&self) -> ServerStatus {
        self.stop().await;
        self.start().await
    }

    /// Aplica novas configurações; reinicia só se a porta mudou.
    pub async fn apply(&self, settings: &EndpointSettings) -> ServerStatus {
        let port_changed = {
            let mut cfg = self.ctx.config.write().unwrap_or_else(|p| p.into_inner());
            let changed = cfg.port != settings.port;
            *cfg = settings.clone();
            changed
        };
        if port_changed || self.status().state == "error" {
            self.restart().await
        } else {
            self.status()
        }
    }
}

#[cfg(test)]
mod tests;
