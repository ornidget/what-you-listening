use std::sync::Arc;

use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::compat::{redact_path, CompatReport, CompatService};
use crate::media::state::MediaHub;
use crate::server::{api, ServerManager};
use crate::settings::SettingsStore;

#[tauri::command]
pub fn get_compat_report(compat: State<'_, Arc<CompatService>>) -> CompatReport {
    (*compat.report()).clone()
}

/// Investiga novamente (descoberta de aplicativos + verificação de requisitos).
#[tauri::command]
pub async fn run_compat_check(compat: State<'_, Arc<CompatService>>) -> Result<CompatReport, String> {
    Ok((*compat.check().await).clone())
}

/// Atualiza o idioma da bandeja (a interface informa o idioma efetivo).
#[tauri::command]
pub fn set_tray_language(app: AppHandle, language: String) {
    if let Some(tray) = app.try_state::<crate::tray::TrayHandles>() {
        tray.set_language(&language);
    }
}

/// Diagnóstico para suporte. Não inclui título/artista/álbum, histórico, tokens
/// nem nomes de usuário em caminhos de arquivo.
#[tauri::command]
pub async fn get_diagnostics(
    app: AppHandle,
    hub: State<'_, Arc<MediaHub>>,
    server: State<'_, Arc<ServerManager>>,
    compat: State<'_, Arc<CompatService>>,
    store: State<'_, SettingsStore>,
) -> Result<Value, String> {
    let report = compat.check().await;
    Ok(build_diagnostics(
        &app.package_info().version.to_string(),
        &hub.snapshot(),
        &server.status(),
        &report,
        &store.get(),
    ))
}

pub fn build_diagnostics(
    version: &str,
    hub: &crate::media::state::HubState,
    status: &crate::server::ServerStatus,
    report: &CompatReport,
    settings: &crate::settings::AppSettings,
) -> Value {
    let sessions: Vec<Value> = hub
        .sessions
        .iter()
        .map(|s| {
            json!({
                "appId": s.session.app_id, "player": s.session.player_name, "status": s.status.as_str(),
                "hasTitle": s.track.title.is_some(), "hasArtist": s.track.artist.is_some(),
                "hasAlbum": s.track.album.is_some(), "hasCover": s.artwork.is_some(),
                "hasPosition": s.position_ms.is_some(), "hasDuration": s.track.duration_ms.is_some(),
                "selected": hub.selected_session_id.as_deref() == Some(s.session.id.as_str()),
            })
        })
        .collect();
    let apps: Vec<Value> = report
        .apps
        .iter()
        .map(|a| {
            json!({
                "id": a.id, "name": a.name, "known": a.known, "running": a.running, "method": a.method,
                "status": a.status, "reason": a.reason, "sessions": a.sessions,
                "exePath": a.exe_path.as_deref().map(redact_path),
                "requirements": a.requirements,
                "evidence": a.evidence.iter().map(|e| json!({ "kind": e.kind, "confirmed": e.confirmed })).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "generatedAt": api::timestamp(std::time::SystemTime::now()),
        "app": { "name": "Ornidget", "version": version, "apiVersion": api::API_VERSION },
        "system": { "os": std::env::consts::OS, "arch": std::env::consts::ARCH },
        "server": { "state": status.state, "host": status.host, "port": status.port, "clients": status.clients,
                    "error": status.error },
        "source": { "adapter": hub.adapter, "state": hub.source.as_str(),
                    "error": if let crate::media::model::SourceState::Error(e) = &hub.source { Some(e) } else { None } },
        "adapters": crate::media::adapters::available(),
        "selection": { "mode": settings.selection.mode, "reason": hub.selection_reason.as_str(),
                       "priorities": settings.selection.priorities.len(), "ignored": settings.selection.ignored.len() },
        "settings": { "language": settings.language, "startWithSystem": settings.start_with_system,
                      "userAllowedOrigins": settings.endpoint.allowed_origins.len() },
        "sessions": sessions,
        "compatibility": { "checkedAt": report.checked_at, "knowledgeReviewed": report.knowledge_reviewed,
                           "apps": apps, "problems": report.problems, "discoveryLimits": report.discovery_limits },
        "recentErrors": crate::diagnostics::recent().into_iter()
            .map(|e| json!({ "at": api::timestamp(e.at), "message": e.message })).collect::<Vec<_>>(),
        "privacy": "No track titles, artists, albums, history, tokens or user names are included.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat::discovery::{Discovery, Proc};
    use crate::compat::knowledge::Knowledge;
    use crate::compat::probe::FsProbe;
    use crate::compat::Inputs;
    use crate::media::model::{PlaybackStatus, SessionInfo, SourceState, TrackInfo};
    use crate::media::state::MediaHub;
    use crate::server::ServerStatus;
    use crate::settings::{AppSettings, SelectionSettings};

    #[test]
    fn exported_diagnostics_never_contain_track_data_or_user_names() {
        let hub = MediaHub::new(Some("test"), SourceState::Connected, SelectionSettings::default());
        let secret_session = crate::media::model::MediaSnapshot {
            session: SessionInfo { id: "spotify#0".into(), app_id: "spotify".into(), player_id: "spotify".into(), player_name: "Spotify".into() },
            status: PlaybackStatus::Playing,
            track: TrackInfo {
                id: Some("secret-track-id".into()), title: Some("Secret Song Title".into()), artist: Some("Secret Artist".into()),
                artists: None, album: Some("Secret Album".into()), duration_ms: Some(1000),
            },
            position_ms: Some(0),
            position_updated_at: None,
            artwork: None,
        };
        hub.apply(crate::media::model::AdapterEvent::Sessions(vec![secret_session.clone()]));
        let home = crate::compat::probe::home().unwrap();
        let exe = home.join("private-user-dir/spotify");
        let disc = Discovery {
            processes: vec![Proc { name: "spotify".into(), exe: Some(exe), pid: 1, audio_active: false }],
            ..Default::default()
        };
        let kb = Knowledge::embedded();
        let report = crate::compat::evaluate(&Inputs {
            os: "linux", kb: &kb, discovery: &disc, sessions: &[secret_session], adapter_connected: true, adapter_exists: true, probe: &FsProbe,
        });
        let status = ServerStatus { state: "running", host: "127.0.0.1", port: 1997, base_url: "http://127.0.0.1:1997".into(), clients: 0, connections: vec![], error: None };
        let out = build_diagnostics("0.0.0", &hub.snapshot(), &status, &report, &AppSettings::default()).to_string();

        for secret in ["Secret Song Title", "Secret Artist", "Secret Album", "secret-track-id"] {
            assert!(!out.contains(secret), "vazou: {secret}");
        }
        // O caminho do executável aparece, mas sem a pasta pessoal.
        assert!(out.contains("~/private-user-dir/spotify"), "{out}");
        assert!(!out.contains(home.to_str().unwrap()));
        // Capacidades observadas aparecem como booleanos, não como conteúdo.
        assert!(out.contains("\"hasTitle\":true"));
    }
}

/// Abre no navegador um endereço de documentação **do catálogo** (nenhum outro).
#[tauri::command]
pub fn open_docs_link(app: AppHandle, compat: State<'_, Arc<CompatService>>, url: String) -> Result<(), String> {
    if !compat.is_known_url(&url) {
        return Err("endereço não permitido".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}
