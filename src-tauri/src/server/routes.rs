use std::sync::atomic::Ordering;
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{middleware, Json, Router};
use serde_json::json;
use socketioxide::SocketIo;
use tower::limit::ConcurrencyLimitLayer;

use super::api::{self, API_VERSION};
use super::{security, socket, ServerCtx, HOST};
use crate::media::model::Artwork;

/// Limite de requisições HTTP simultâneas.
const MAX_CONCURRENT_REQUESTS: usize = 64;

pub fn router(ctx: Arc<ServerCtx>) -> (Router, SocketIo) {
    let (io_layer, io) = socket::build(ctx.clone());
    let router = Router::new()
        .route("/", get(index))
        .route("/api/v1/health", get(health))
        .route("/api/v1/playing", get(playing))
        .route("/api/v1/state", get(state))
        .route("/api/v1/status", get(status))
        .route("/covers/current", get(cover))
        .fallback(not_found)
        .layer(io_layer)
        .layer(middleware::from_fn_with_state(ctx.clone(), security::guard))
        .layer(ConcurrencyLimitLayer::new(MAX_CONCURRENT_REQUESTS))
        .with_state(ctx);
    (router, io)
}

fn no_store(body: impl IntoResponse) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], body).into_response()
}

async fn index(State(ctx): State<Arc<ServerCtx>>) -> Response {
    let base = ctx.base_url();
    no_store(Json(json!({
        "service": "ornidget",
        "apiVersion": API_VERSION,
        "version": ctx.app_version,
        "endpoints": {
            "playing": format!("{base}/api/v1/playing"),
            "status": format!("{base}/api/v1/status"),
            "health": format!("{base}/api/v1/health"),
            "state": format!("{base}/api/v1/state"),
            "cover": format!("{base}/covers/current"),
            "socketio": base,
        },
        "socketioEvent": "state-update",
    })))
}

async fn health() -> Response {
    no_store(Json(json!({ "ok": true, "service": "ornidget", "apiVersion": API_VERSION, "status": "running" })))
}

async fn playing(State(ctx): State<Arc<ServerCtx>>) -> Response {
    no_store(Json(ctx.playing_dto()))
}

async fn state(State(ctx): State<Arc<ServerCtx>>) -> Response {
    no_store(Json(ctx.state_dto()))
}

/// Diagnóstico completo, sem tokens nem metadados além do necessário.
async fn status(State(ctx): State<Arc<ServerCtx>>) -> Response {
    let hub = ctx.hub.snapshot();
    let cfg = ctx.config().clone();
    let selection = ctx.hub.selection_settings();
    let state = ctx.state_dto();
    let clients: Vec<api::ClientDto> = ctx.clients().iter().map(|c| c.dto()).collect();
    let recent: Vec<api::DiagnosticDto> = crate::diagnostics::recent()
        .into_iter()
        .map(|e| api::DiagnosticDto { at: api::timestamp(e.at), message: e.message })
        .collect();
    let mode = match selection.mode {
        crate::settings::SelectionMode::Auto => "auto",
        crate::settings::SelectionMode::Manual => "manual",
    };
    no_store(Json(json!({
        "apiVersion": API_VERSION,
        "server": {
            "state": "running",
            "listener": "bound",
            "host": HOST,
            "port": cfg.port,
            "baseUrl": ctx.base_url(),
            "appVersion": ctx.app_version,
            "uptimeSecs": ctx.uptime_secs(),
        },
        "connections": { "count": clients.len(), "clients": clients },
        "sources": {
            "local": state.source,
            "remote": null,
            "sessions": state.sessions,
        },
        "selection": {
            "mode": mode,
            "manualApp": selection.manual_app,
            "selectedSessionId": hub.selected_session_id,
            "reason": hub.selection_reason.as_str(),
            "priorities": selection.priorities,
            "ignored": selection.ignored,
        },
        "playback": { "status": state.status, "player": state.session.as_ref().map(|s| s.player_name.clone()) },
        "adapters": crate::media::adapters::available(),
        "compatibility": compat_summary(&ctx.compat.report()),
        "allowedOrigins": cfg.allowed_origins,
        "diagnostics": {
            "recentErrors": recent,
            "adapterError": state.source.error,
            "stateUpdatesSent": ctx.events_sent.load(Ordering::Relaxed),
        },
    })))
}

async fn cover(State(ctx): State<Arc<ServerCtx>>, headers: HeaderMap) -> Response {
    let hub = ctx.hub.snapshot();
    let Some(art) = hub.media.as_ref().and_then(|m| m.artwork.clone()) else {
        return (StatusCode::NOT_FOUND, no_store(Json(json!({ "error": "no_artwork" })))).into_response();
    };
    match art {
        // A capa é uma URL publicada pela própria fonte: o endpoint apenas redireciona.
        Artwork::Remote { url, etag } => {
            ([(header::LOCATION, url), (header::ETAG, format!("\"{etag}\"")), (header::CACHE_CONTROL, "no-cache".into())], StatusCode::FOUND)
                .into_response()
        }
        Artwork::Bytes { bytes, mime_type, etag } => {
            let etag = format!("\"{etag}\"");
            let matches = headers
                .get(header::IF_NONE_MATCH)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.split(',').any(|t| t.trim() == etag || t.trim() == "*"));
            // `no-cache`: o cliente pode guardar, mas revalida com ETag (resposta 304 é leve).
            let base = [(header::ETAG, etag), (header::CACHE_CONTROL, "no-cache".to_owned())];
            if matches {
                return (StatusCode::NOT_MODIFIED, base).into_response();
            }
            let body = Body::from(Bytes::from_owner(bytes));
            (base, [(header::CONTENT_TYPE, mime_type)], body).into_response()
        }
    }
}

async fn not_found() -> Response {
    (StatusCode::NOT_FOUND, Json(json!({ "error": "not_found" }))).into_response()
}

/// Resumo para o endpoint (legível por origens autorizadas): sem caminhos de
/// arquivo, sem versões e sem dados pessoais. O relatório completo fica só na interface.
fn compat_summary(r: &crate::compat::CompatReport) -> serde_json::Value {
    json!({
        "checkedAt": r.checked_at,
        "apps": r.apps.iter().map(|a| json!({
            "id": a.id, "name": a.name, "known": a.known, "running": a.running,
            "method": a.method, "status": a.status, "reason": a.reason, "sessions": a.sessions,
        })).collect::<Vec<_>>(),
        "problems": r.problems.iter().map(|p| json!({
            "appId": p.app_id, "severity": p.severity, "reason": p.reason, "confirmed": p.confirmed,
        })).collect::<Vec<_>>(),
        "discoveryLimits": r.discovery_limits,
    })
}
