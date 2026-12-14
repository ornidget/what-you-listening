//! Proteções do endpoint local:
//! - Host: só aceita nomes de loopback, bloqueando ataques de DNS rebinding.
//! - Origin: navegadores só leem o endpoint a partir de origens locais,
//!   `null` (arquivo local/OBS) ou origens cadastradas pelo usuário.
//!   CORS aqui não é autenticação; apenas limita quais páginas web leem os dados.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::ServerCtx;

/// Origens HTTPS do overlay oficial, autorizadas por padrão para o usuário não
/// precisar cadastrá-las. Lista interna (não aparece nas configurações): a
/// comparação é pela origem **exata** (esquema + domínio + porta), sem curingas.
/// Para migrar para `ornidget.com.br`, acrescente a nova origem aqui quando o
/// domínio estiver publicado e validado.
pub const OFFICIAL_OVERLAY_ORIGINS: &[&str] = &["https://music-widget.netlify.app"];

pub fn host_allowed(host: Option<&str>, port: u16) -> bool {
    let Some(host) = host else { return false };
    let host = host.to_ascii_lowercase();
    let (name, host_port) = match host.rsplit_once(':') {
        Some((n, p)) if !host.ends_with(']') => (n.to_owned(), p.parse::<u16>().ok()),
        _ => (host.clone(), Some(80)),
    };
    matches!(name.as_str(), "127.0.0.1" | "localhost" | "[::1]") && host_port == Some(port)
}

pub fn origin_allowed(origin: &str, extra: &[String]) -> bool {
    let origin = origin.trim().to_ascii_lowercase();
    if origin == "null" {
        return true;
    }
    let Some(rest) = origin.strip_prefix("http://").or_else(|| origin.strip_prefix("https://")) else {
        return false;
    };
    let name = if rest.starts_with('[') {
        rest.split(']').next().map(|n| format!("{n}]")).unwrap_or_default()
    } else {
        rest.split(':').next().unwrap_or_default().to_owned()
    };
    matches!(name.as_str(), "localhost" | "127.0.0.1" | "[::1]")
        || OFFICIAL_OVERLAY_ORIGINS.contains(&origin.as_str())
        || extra.contains(&origin)
}

fn deny(code: &'static str) -> Response {
    (StatusCode::FORBIDDEN, Json(serde_json::json!({ "error": code }))).into_response()
}

pub async fn guard(State(ctx): State<Arc<ServerCtx>>, req: Request, next: Next) -> Response {
    let (port, extra) = {
        let cfg = ctx.config();
        (cfg.port, cfg.allowed_origins.clone())
    };
    let headers: &HeaderMap = req.headers();
    if !host_allowed(headers.get(header::HOST).and_then(|v| v.to_str().ok()), port) {
        return deny("forbidden_host");
    }
    let origin = headers.get(header::ORIGIN).cloned();
    if let Some(origin) = &origin {
        if !origin.to_str().map(|o| origin_allowed(o, &extra)).unwrap_or(false) {
            return deny("forbidden_origin");
        }
    }

    if req.method() == Method::OPTIONS {
        let private = headers.contains_key("access-control-request-private-network");
        let mut res = Response::builder()
            .status(StatusCode::NO_CONTENT)
            .header(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD, OPTIONS")
            .header(header::ACCESS_CONTROL_ALLOW_HEADERS, "Content-Type")
            .header(header::ACCESS_CONTROL_MAX_AGE, "600");
        if private {
            // Private Network Access (Chromium/OBS): páginas públicas lendo localhost.
            res = res.header("Access-Control-Allow-Private-Network", "true");
        }
        let mut res = res.body(Body::empty()).unwrap_or_default();
        add_cors(res.headers_mut(), origin.as_ref());
        return res;
    }

    let mut res = next.run(req).await;
    add_cors(res.headers_mut(), origin.as_ref());
    res.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    res
}

fn add_cors(headers: &mut HeaderMap, origin: Option<&HeaderValue>) {
    if let Some(origin) = origin {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin.clone());
        headers.append(header::VARY, HeaderValue::from_static("Origin"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        assert!(host_allowed(Some("127.0.0.1:1997"), 1997));
        assert!(host_allowed(Some("localhost:1997"), 1997));
        assert!(host_allowed(Some("[::1]:1997"), 1997));
        assert!(!host_allowed(Some("evil.com:1997"), 1997));
        assert!(!host_allowed(Some("127.0.0.1:2000"), 1997));
        assert!(!host_allowed(None, 1997));
    }

    #[test]
    fn origins() {
        let extra = vec!["https://overlay.example.com".to_owned()];
        assert!(origin_allowed("null", &[]));
        assert!(origin_allowed("http://localhost:5173", &[]));
        assert!(origin_allowed("http://127.0.0.1", &[]));
        assert!(origin_allowed("https://overlay.example.com", &extra));
        assert!(!origin_allowed("https://evil.com", &extra));
        assert!(!origin_allowed("http://localhost.evil.com", &[]));
    }

    #[test]
    fn official_overlay_origin_is_allowed_by_default_and_only_exactly() {
        assert!(origin_allowed("https://music-widget.netlify.app", &[]));
        assert!(origin_allowed("HTTPS://Music-Widget.Netlify.App", &[]));
        // Esquema, subdomínio, sufixo, porta ou caminho diferentes: recusado.
        assert!(!origin_allowed("http://music-widget.netlify.app", &[]));
        assert!(!origin_allowed("https://music-widget.netlify.app:8443", &[]));
        assert!(!origin_allowed("https://evil.music-widget.netlify.app", &[]));
        assert!(!origin_allowed("https://music-widget.netlify.app.evil.com", &[]));
        assert!(!origin_allowed("https://deploy-preview-1--music-widget.netlify.app", &[]));
        assert!(!origin_allowed("https://netlify.app", &[]));
    }
}
