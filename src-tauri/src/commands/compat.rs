use std::sync::Arc;

use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::compat::{CompatReport, CompatService};
use crate::privacy::{export_app_id, export_exe, scrub_text};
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

/// Pasta pessoal da máquina (só para classificar/limpar; nunca é exportada).
fn home_dir() -> Option<String> {
    crate::compat::probe::home().and_then(|h| h.to_str().map(str::to_owned))
}

pub fn build_diagnostics(
    version: &str,
    hub: &crate::media::state::HubState,
    status: &crate::server::ServerStatus,
    report: &CompatReport,
    settings: &crate::settings::AppSettings,
) -> Value {
    let home = home_dir();
    let home = home.as_deref();
    let sessions: Vec<Value> = hub
        .sessions
        .iter()
        .map(|s| {
            json!({
                "appId": export_app_id(&s.session.app_id), "player": export_app_id(&s.session.player_name), "status": s.status.as_str(),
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
                "id": export_app_id(&a.id), "name": export_app_id(&a.name), "known": a.known, "running": a.running, "method": a.method,
                "status": a.status, "reason": a.reason, "sessions": a.sessions,
                // Nunca o caminho: só o nome do executável e a categoria do local.
                "exe": a.exe_path.as_deref().map(|p| export_exe(p, home)),
                "requirements": a.requirements,
                "evidence": a.evidence.iter().map(|e| json!({ "kind": e.kind, "confirmed": e.confirmed })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let problems: Vec<Value> = report
        .problems
        .iter()
        .map(|p| json!({ "appId": export_app_id(&p.app_id), "appName": export_app_id(&p.app_name), "severity": p.severity,
                         "reason": p.reason, "confirmed": p.confirmed }))
        .collect();
    json!({
        "generatedAt": api::timestamp(std::time::SystemTime::now()),
        "app": { "name": "Ornidget", "version": version, "apiVersion": api::API_VERSION },
        "system": { "os": std::env::consts::OS, "arch": std::env::consts::ARCH },
        "server": { "state": status.state, "host": status.host, "port": status.port, "clients": status.clients,
                    "error": status.error.as_ref().map(|e| json!({ "kind": e.kind, "message": scrub_text(&e.message, home) })) },
        "source": { "adapter": hub.adapter, "state": hub.source.as_str(),
                    "error": if let crate::media::model::SourceState::Error(e) = &hub.source { Some(scrub_text(e, home)) } else { None } },
        "adapters": crate::media::adapters::available(),
        "selection": { "mode": settings.selection.mode, "reason": hub.selection_reason.as_str(),
                       "priorities": settings.selection.priorities.len(), "ignored": settings.selection.ignored.len() },
        "settings": { "language": settings.language, "startWithSystem": settings.start_with_system,
                      "userAllowedOrigins": settings.endpoint.allowed_origins.len() },
        "sessions": sessions,
        "compatibility": { "checkedAt": report.checked_at, "knowledgeReviewed": report.knowledge_reviewed,
                           "apps": apps, "problems": problems, "discoveryLimits": report.discovery_limits },
        "recentErrors": crate::diagnostics::recent().into_iter()
            .map(|e| json!({ "at": api::timestamp(e.at), "message": scrub_text(&e.message, home) })).collect::<Vec<_>>(),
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

    /// Monta o diagnóstico com o executável em `exe` e devolve o JSON serializado.
    fn export_with_exe(exe: &str) -> String {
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
        let disc = Discovery {
            processes: vec![Proc { name: "spotify".into(), exe: Some(std::path::PathBuf::from(exe)), pid: 1, audio_active: false }],
            ..Default::default()
        };
        let kb = Knowledge::embedded();
        let report = crate::compat::evaluate(&Inputs {
            os: "linux", kb: &kb, discovery: &disc, sessions: &[secret_session], adapter_connected: true, adapter_exists: true, probe: &FsProbe,
        });
        let status = ServerStatus { state: "running", host: "127.0.0.1", port: 1997, base_url: "http://127.0.0.1:1997".into(), clients: 0, connections: vec![], error: None };
        build_diagnostics("0.0.0", &hub.snapshot(), &status, &report, &AppSettings::default()).to_string()
    }

    /// Formas em que um caminho pode aparecer no JSON: cru e com `\` escapado.
    fn forms(path: &str) -> Vec<String> {
        vec![path.to_owned(), path.replace('\\', "\\\\"), path.replace('\\', "/")]
    }

    #[test]
    fn exported_diagnostics_never_contain_track_data_or_user_names() {
        let home = crate::compat::probe::home().unwrap();
        let home_str = home.to_str().unwrap().to_owned();
        // Mesmo cenário do CI: executável dentro da pasta pessoal, em subdiretório pessoal.
        let exe = home.join("private-user-dir/spotify");
        let out = export_with_exe(exe.to_str().unwrap());

        for secret in ["Secret Song Title", "Secret Artist", "Secret Album", "secret-track-id"] {
            assert!(!out.contains(secret), "vazou: {secret}");
        }
        // A pasta pessoal NÃO pode aparecer em nenhuma grafia (crua ou com `\` escapado)...
        for form in forms(&home_str) {
            assert!(!out.contains(&form), "pasta pessoal exportada ({form}): {out}");
        }
        // ...nem qualquer subdiretório pessoal, nem o marcador `~` com resto do caminho.
        assert!(!out.contains("private-user-dir"), "subdiretório pessoal exportado: {out}");
        assert!(!out.contains("exePath"), "o caminho não deve mais ser exportado: {out}");
        // Dado técnico preservado: nome do executável e categoria do local.
        // (lido como JSON: não depende da ordem das chaves, que varia com as features do serde_json)
        let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
        let spotify = parsed["compatibility"]["apps"].as_array().unwrap().iter().find(|a| a["id"] == "spotify").expect("spotify no relatório");
        assert_eq!(spotify["exe"]["name"], "spotify", "{out}");
        assert_eq!(spotify["exe"]["location"], "user_profile", "{out}");
        assert_eq!(spotify["exe"].as_object().unwrap().len(), 2, "o exe só pode ter nome e local: {out}");
        // Capacidades observadas aparecem como booleanos, não como conteúdo.
        assert!(out.contains("\"hasTitle\":true"));
    }

    #[test]
    fn exported_diagnostics_do_not_leak_windows_paths() {
        // Windows, inclusive o caso real do CI: separadores mistos e subdiretório pessoal.
        for exe in [
            r"C:\Users\runneradmin\private-user-dir/spotify",
            r"C:\Users\Alice\AppData\Local\Programs\Spotify\Spotify.exe",
            r"c:\users\alice\desktop\secret-project\player.exe",
            r"\\?\C:\Users\Bob\Music\private-folder\vlc.exe",
        ] {
            let out = export_with_exe(exe);
            for leak in ["runneradmin", "Alice", "alice", "Bob", "private-user-dir", "private-folder", "secret-project", "AppData", "Desktop", "desktop", "Music"] {
                assert!(!out.contains(leak), "vazou `{leak}` de {exe}: {out}");
            }
            assert!(out.contains(r#""location":"user_profile""#), "{exe}: {out}");
        }
        // Instalação em Program Files: nenhuma pasta é exportada, só nome + categoria.
        let out = export_with_exe(r"C:\Program Files\VideoLAN\VLC\vlc.exe");
        assert!(out.contains(r#""location":"program_files""#) && out.contains(r#""name":"vlc.exe""#), "{out}");
        assert!(!out.contains("VideoLAN") && !out.contains("Program Files"), "{out}");
    }

    #[test]
    fn exported_diagnostics_do_not_leak_linux_and_macos_paths() {
        for (exe, location) in [
            ("/home/alice/.local/share/private-dir/spotify", "user_profile"),
            ("/var/home/alice/bin/spotify", "user_profile"),
            ("/Users/alice/Applications/Secret.app/Contents/MacOS/Spotify", "user_profile"),
            ("/root/tools/spotify", "user_profile"),
            ("/usr/bin/spotify", "system"),
            ("/opt/spotify/spotify", "program_files"),
        ] {
            let out = export_with_exe(exe);
            for leak in ["alice", "private-dir", "Secret.app", "tools", ".local", "/home", "/Users"] {
                assert!(!out.contains(leak), "vazou `{leak}` de {exe}: {out}");
            }
            assert!(out.contains(&format!(r#""location":"{location}""#)), "{exe}: {out}");
        }
    }

    #[test]
    fn exported_errors_are_scrubbed_of_personal_paths() {
        crate::diagnostics::record("MPRIS: Failed to connect to socket /run/user/1000/bus: No such file");
        crate::diagnostics::record(r"Plugin load failed: C:\Users\Alice\AppData\x.dll");
        let hub = MediaHub::new(Some("test"), SourceState::Error("cannot open /home/alice/.cache/x".into()), SelectionSettings::default());
        let report = crate::compat::CompatReport::empty("linux");
        let status = ServerStatus {
            state: "error", host: "127.0.0.1", port: 1997, base_url: "http://127.0.0.1:1997".into(), clients: 0, connections: vec![],
            error: Some(crate::server::ServerError { kind: "other", message: "bind failed at /Users/bob/x".into() }),
        };
        let out = build_diagnostics("0.0.0", &hub.snapshot(), &status, &report, &AppSettings::default()).to_string();
        for leak in ["/run/user/1000", "Alice", "alice", "/home/", "bob", "AppData"] {
            assert!(!out.contains(leak), "vazou `{leak}`: {out}");
        }
        // A informação técnica útil (o tipo de falha) continua lá.
        assert!(out.contains("Failed to connect to socket"), "{out}");
        assert!(out.contains("[redacted-path]"));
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
