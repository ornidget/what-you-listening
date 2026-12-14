use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::error::AppError;
use crate::media::state::MediaHub;
use crate::server::ServerManager;
use crate::settings::{AppSettings, SettingsStore};
use crate::window;

#[tauri::command]
pub fn get_app_settings(store: State<'_, SettingsStore>) -> AppSettings {
    store.get()
}

/// Valida, persiste e aplica as configurações. Se a porta mudou, o endpoint
/// é reiniciado de forma controlada; o resultado aparece no status do servidor.
#[tauri::command]
pub async fn save_app_settings(
    app: AppHandle,
    store: State<'_, SettingsStore>,
    server: State<'_, Arc<ServerManager>>,
    hub: State<'_, Arc<MediaHub>>,
    settings: AppSettings,
) -> Result<AppSettings, AppError> {
    let saved = store.update(settings)?;
    window::apply_native_theme(&app, saved.theme);
    hub.set_selection_settings(saved.selection.clone());
    apply_autostart(&app, saved.start_with_system);
    server.apply(&saved.endpoint).await;
    Ok(saved)
}

fn apply_autostart(app: &AppHandle, wanted: bool) {
    use tauri_plugin_autostart::ManagerExt;
    let manager = app.autolaunch();
    if manager.is_enabled().unwrap_or(!wanted) == wanted {
        return;
    }
    let result = if wanted { manager.enable() } else { manager.disable() };
    if let Err(err) = result {
        log::warn!("inicialização com o sistema: {err}");
        crate::diagnostics::record(format!("Inicialização com o sistema: {err}"));
    }
}
