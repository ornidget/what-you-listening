use serde::Serialize;
use tauri::AppHandle;

use crate::window;

#[derive(Debug, Serialize)]
pub struct AppInfo {
    name: &'static str,
    slogan: &'static str,
    version: String,
    platform: &'static str,
    arch: &'static str,
}

#[tauri::command]
pub fn get_app_info(app: AppHandle) -> AppInfo {
    AppInfo {
        name: "Ornidget",
        slogan: "What you listening?",
        version: app.package_info().version.to_string(),
        platform: std::env::consts::OS,
        arch: std::env::consts::ARCH,
    }
}

/// Chamado pelo frontend depois de aplicar o tema e renderizar a primeira tela.
#[tauri::command]
pub fn app_ready(app: AppHandle) {
    window::show_main_window_once(&app);
}
