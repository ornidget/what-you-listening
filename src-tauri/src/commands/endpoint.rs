use std::sync::Arc;

use serde::Deserialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::error::AppError;
use crate::server::api::StateDto;
use crate::server::{ServerManager, ServerStatus};

#[tauri::command]
pub fn get_media_state(server: State<'_, Arc<ServerManager>>) -> StateDto {
    server.ctx().state_dto()
}

#[tauri::command]
pub fn get_autostart_enabled(app: AppHandle) -> bool {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
pub fn get_server_status(server: State<'_, Arc<ServerManager>>) -> ServerStatus {
    server.status()
}

#[tauri::command]
pub async fn restart_server(server: State<'_, Arc<ServerManager>>) -> Result<ServerStatus, AppError> {
    Ok(server.restart().await)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EndpointTarget {
    Base,
    Playing,
    Health,
    State,
    Status,
    Cover,
}

/// Abre uma URL do próprio endpoint no navegador. O frontend escolhe apenas
/// o alvo; a URL é montada aqui, então não é possível abrir endereços arbitrários.
#[tauri::command]
pub fn open_endpoint(app: AppHandle, server: State<'_, Arc<ServerManager>>, target: EndpointTarget) -> Result<(), AppError> {
    let base = server.ctx().base_url();
    let url = match target {
        EndpointTarget::Base => base,
        EndpointTarget::Playing => format!("{base}/api/v1/playing"),
        EndpointTarget::Health => format!("{base}/api/v1/health"),
        EndpointTarget::State => format!("{base}/api/v1/state"),
        EndpointTarget::Status => format!("{base}/api/v1/status"),
        EndpointTarget::Cover => format!("{base}/covers/current"),
    };
    app.opener().open_url(url, None::<&str>).map_err(|e| AppError::Invalid(e.to_string()))
}

/// Página do criador, endereço fixo (seção About).
#[tauri::command]
pub fn open_project_page(app: AppHandle) -> Result<(), AppError> {
    app.opener()
        .open_url("https://github.com/clovis-junior", None::<&str>)
        .map_err(|e| AppError::Invalid(e.to_string()))
}
