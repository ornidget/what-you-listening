//! Ornidget — What you listening?
//!
//! Ponto de montagem: registra plugins, inicia a detecção de mídia e o
//! endpoint (que vivem no backend, independentes da janela) e liga os
//! eventos internos à interface e à bandeja.

mod commands;
mod compat;
mod diagnostics;
mod error;
mod media;
mod privacy;
mod server;
mod settings;
mod source;
mod text;
mod tray;
mod window;

use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_log::{Target, TargetKind};

use compat::CompatService;
use media::model::SourceState;
use media::state::MediaHub;
use server::{ServerManager, ServerStatus};
use settings::SettingsStore;
use window::WindowGate;

/// Mantém o adaptador vivo até o encerramento.
struct AdapterSlot(Mutex<Option<media::AdapterHandle>>);

pub fn run() {
    let app = tauri::Builder::default()
        // Deve ser o primeiro plugin: uma segunda execução só traz a janela à frente.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show_main_window(app);
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .max_file_size(2 * 1024 * 1024)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(3))
                .targets([
                    Target::new(TargetKind::Stdout),
                    Target::new(TargetKind::LogDir { file_name: Some("ornidget".into()) }),
                ])
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        // Iniciar com o sistema abre o app oculto (apenas bandeja + endpoint).
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![window::HIDDEN_ARG])))
        .setup(|app| {
            log::info!(
                "Ornidget {} iniciando ({} / {})",
                app.package_info().version,
                std::env::consts::OS,
                std::env::consts::ARCH
            );
            let handle = app.handle().clone();

            let store = SettingsStore::load(&handle);
            let settings = store.get();
            app.manage(store);
            let gate = WindowGate::default();
            gate.set_start_hidden(std::env::args().any(|a| a == window::HIDDEN_ARG));
            app.manage(gate);

            let (hub, adapter) = media::start(settings.selection.clone());
            app.manage(AdapterSlot(Mutex::new(Some(adapter))));
            tauri::async_runtime::spawn(media::run_rechecks(hub.clone()));
            app.manage(hub.clone());

            let compat = CompatService::new(hub.clone());
            app.manage(compat.clone());
            tauri::async_runtime::spawn(compat::run_service(compat.clone()));

            let server = tauri::async_runtime::block_on(async {
                let server = ServerManager::new(hub.clone(), &settings.endpoint, &app.package_info().version.to_string(), compat.clone());
                server.start().await;
                server
            });
            app.manage(server.clone());

            match tray::create(&handle) {
                Ok(tray) => {
                    app.manage(tray);
                    app.state::<WindowGate>().set_close_to_tray(true);
                }
                // Sem bandeja (alguns ambientes Linux), fechar a janela encerra o app,
                // para ele não ficar rodando sem forma de ser reaberto.
                Err(err) => log::warn!("bandeja indisponível: {err}"),
            }

            sync_autostart(&handle, settings.start_with_system);
            bridge_events(handle.clone(), hub, server, compat);
            window::apply_native_theme(&handle, settings.theme);
            window::schedule_fallback_show(handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                window::on_close_requested(window, api);
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::get_app_info,
            commands::app::app_ready,
            commands::settings::get_app_settings,
            commands::settings::save_app_settings,
            commands::endpoint::get_media_state,
            commands::endpoint::get_autostart_enabled,
            commands::endpoint::get_server_status,
            commands::endpoint::restart_server,
            commands::endpoint::open_endpoint,
            commands::endpoint::open_project_page,
            commands::compat::get_compat_report,
            commands::compat::run_compat_check,
            commands::compat::get_diagnostics,
            commands::compat::set_tray_language,
            commands::compat::open_docs_link,
        ])
        .build(tauri::generate_context!())
        .expect("erro fatal ao iniciar o Ornidget");

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            log::info!("encerrando: parando endpoint e detecção");
            let server = app.state::<Arc<ServerManager>>().inner().clone();
            tauri::async_runtime::block_on(server.stop());
            if let Ok(mut slot) = app.state::<AdapterSlot>().0.lock() {
                slot.take();
            }
        }
    });
}

/// Alinha o registro de inicialização do sistema com a preferência salva.
fn sync_autostart(app: &AppHandle, wanted: bool) {
    let manager = app.autolaunch();
    match manager.is_enabled() {
        Ok(actual) if actual != wanted => {
            let result = if wanted { manager.enable() } else { manager.disable() };
            if let Err(err) = result {
                log::warn!("não foi possível ajustar a inicialização com o sistema: {err}");
                diagnostics::record(format!("Inicialização com o sistema: {err}"));
            }
        }
        Ok(_) => {}
        Err(err) => log::debug!("estado da inicialização com o sistema indisponível: {err}"),
    }
}

/// Repassa mudanças de mídia e do servidor para a janela e a bandeja.
fn bridge_events(app: AppHandle, hub: Arc<MediaHub>, server: Arc<ServerManager>, compat: Arc<CompatService>) {
    let mut media_rx = hub.subscribe();
    let mut status_rx = server.subscribe_status();
    let mut compat_rx = compat.subscribe();
    tauri::async_runtime::spawn(async move {
        update_tray(&app, &hub, &server.status());
        loop {
            tokio::select! {
                event = media_rx.recv() => match event {
                    // A interface recebe o estado completo (inclui todas as sessões).
                    Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        let _ = app.emit("media-state", server.ctx().state_dto());
                    }
                    Err(_) => return,
                },
                report = compat_rx.recv() => match report {
                    Ok(report) => { let _ = app.emit("compat-report", &*report); continue; }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => return,
                },
                changed = status_rx.changed() => {
                    if changed.is_err() { return; }
                    let status = status_rx.borrow_and_update().clone();
                    let _ = app.emit("server-status", &status);
                }
            }
            update_tray(&app, &hub, &server.status());
        }
    });
}

fn update_tray(app: &AppHandle, hub: &MediaHub, status: &ServerStatus) {
    let Some(tray) = app.try_state::<tray::TrayHandles>() else { return };
    let source = match hub.snapshot().source {
        SourceState::Connected => tray::SourceLabel::Connected,
        SourceState::Connecting => tray::SourceLabel::Connecting,
        SourceState::Error(_) => tray::SourceLabel::Error,
        SourceState::NotSupported => tray::SourceLabel::NotSupported,
    };
    let endpoint = match status.state {
        "running" => tray::EndpointLabel::Running(status.port),
        "error" => tray::EndpointLabel::Error(status.port),
        "starting" => tray::EndpointLabel::Starting,
        _ => tray::EndpointLabel::Stopped,
    };
    tray.update(source, endpoint);
}
