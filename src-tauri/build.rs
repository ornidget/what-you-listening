fn main() {
    // Declarar os comandos no manifesto faz com que cada um exija permissão
    // explícita em `capabilities/` (privilégio mínimo do Tauri 2).
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
            "get_app_info",
            "app_ready",
            "get_app_settings",
            "save_app_settings",
            "get_media_state",
            "get_autostart_enabled",
            "get_server_status",
            "restart_server",
            "open_endpoint",
            "open_project_page",
            "get_compat_report",
            "run_compat_check",
            "get_diagnostics",
            "set_tray_language",
            "open_docs_link",
        ])),
    )
    .expect("falha ao executar tauri-build");
}
