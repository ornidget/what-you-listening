//! Socket.IO real (protocolo Engine.IO v4 / Socket.IO v5), compatível com o
//! `socket.io-client` usado pelo overlay. Não é um WebSocket puro.
//!
//! Evento: `state-update`, com o mesmo contrato de `/api/v1/playing`, enviado
//! na conexão e a cada mudança que afeta o overlay.

use std::net::SocketAddr;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axum::extract::ConnectInfo;
use socketioxide::extract::{SocketRef, State};
use socketioxide::layer::SocketIoLayer;
use socketioxide::SocketIo;
use tokio::sync::broadcast::error::RecvError;

use super::{api, ClientInfo, ServerCtx};

pub const MAX_CLIENTS: usize = 32;

/// Namespaces aceitos. A URL base (`io(baseURL)`) usa `/`. O overlay existente
/// conecta com `io(baseURL + "/api/v1/playing")`, que o Socket.IO interpreta como
/// namespace; aceitar os dois evita alterar o overlay.
pub const NAMESPACES: [&str; 2] = ["/", "/api/v1/playing"];
/// Mensagens do cliente são ignoradas; o limite protege contra abuso.
const MAX_PAYLOAD_BYTES: u64 = 4 * 1024;
const MAX_HEADER_CHARS: usize = 200;

pub fn build(ctx: Arc<ServerCtx>) -> (SocketIoLayer, SocketIo) {
    let (layer, io) = SocketIo::builder()
        .with_state(ctx)
        .max_payload(MAX_PAYLOAD_BYTES)
        .ping_interval(Duration::from_secs(25))
        .ping_timeout(Duration::from_secs(20))
        .build_layer();
    for ns in NAMESPACES {
        io.ns(ns, on_connect);
    }
    (layer, io)
}

async fn on_connect(socket: SocketRef, State(ctx): State<Arc<ServerCtx>>) {
    let parts = socket.req_parts();
    let header = |name: &str| {
        parts
            .headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.chars().take(MAX_HEADER_CHARS).collect::<String>())
    };
    let id = socket.id.to_string();
    let info = ClientInfo {
        id: id.clone(),
        remote_addr: parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.to_string()),
        origin: header("origin"),
        user_agent: header("user-agent"),
        connected_at: SystemTime::now(),
    };
    if !ctx.add_client(info) {
        log::warn!("conexão Socket.IO recusada: limite de {MAX_CLIENTS} clientes");
        let _ = socket.disconnect();
        return;
    }
    let ctx_for_disconnect = ctx.clone();
    socket.on_disconnect(move || {
        let ctx = ctx_for_disconnect.clone();
        let id = id.clone();
        async move { ctx.remove_client(&id) }
    });
    // Estado atual imediatamente após conectar.
    if let Err(err) = socket.emit("state-update", &ctx.playing_dto()) {
        log::debug!("falha ao enviar o estado inicial: {err}");
    }
}

/// Serializa cada mudança relevante uma vez e transmite a todos os clientes.
pub async fn publish(ctx: Arc<ServerCtx>) {
    let mut rx = ctx.hub.subscribe();
    loop {
        match rx.recv().await {
            Ok(event) if !event.affects_overlay() => {}
            Ok(event) => broadcast(&ctx, api::playing(&event.state, &ctx.base_url())).await,
            // Receptor atrasado: reenvia o estado atual em vez de eventos perdidos.
            Err(RecvError::Lagged(_)) => broadcast(&ctx, ctx.playing_dto()).await,
            Err(RecvError::Closed) => return,
        }
    }
}

async fn broadcast(ctx: &ServerCtx, dto: api::PlayingDto) {
    if ctx.client_count() == 0 {
        return;
    }
    let Some(io) = ctx.io() else { return };
    for ns in NAMESPACES {
        let Some(scope) = io.of(ns) else { continue };
        match scope.emit("state-update", &dto).await {
            Ok(()) => {
                ctx.events_sent.fetch_add(1, Ordering::Relaxed);
            }
            Err(err) => log::debug!("falha ao transmitir state-update ({ns}): {err}"),
        }
    }
}
