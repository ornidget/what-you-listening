//! Controle da janela principal.
//!
//! Fechar a janela apenas a oculta quando a bandeja está disponível; o
//! endpoint e a detecção continuam rodando no backend.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::settings::ThemePreference;

pub const MAIN_WINDOW: &str = "main";

/// Argumento passado pela inicialização com o sistema: não abre a janela.
pub const HIDDEN_ARG: &str = "--hidden";

/// Tempo máximo para o frontend sinalizar que está pronto antes de a janela
/// ser exibida mesmo assim.
const FALLBACK_SHOW_DELAY: Duration = Duration::from_secs(4);

/// Garante que a exibição inicial aconteça uma única vez.
#[derive(Default)]
pub struct WindowGate {
    initial_show_done: AtomicBool,
    /// Só oculta ao fechar se houver bandeja para reabrir a janela.
    close_to_tray: AtomicBool,
    start_hidden: AtomicBool,
}

impl WindowGate {
    pub fn set_close_to_tray(&self, value: bool) {
        self.close_to_tray.store(value, Ordering::SeqCst);
    }

    pub fn set_start_hidden(&self, value: bool) {
        self.start_hidden.store(value, Ordering::SeqCst);
    }
}

/// Trata o pedido de fechar: oculta (mantendo o app ativo) ou deixa encerrar.
pub fn on_close_requested(window: &tauri::Window, api: &tauri::CloseRequestApi) {
    let gate = window.state::<WindowGate>();
    if window.label() == MAIN_WINDOW && gate.close_to_tray.load(Ordering::SeqCst) {
        api.prevent_close();
        if let Err(err) = window.hide() {
            log::error!("falha ao ocultar a janela: {err}");
        }
    }
}

/// Exibe a janela principal na primeira chamada; chamadas seguintes não fazem nada.
pub fn show_main_window_once(app: &AppHandle) {
    let gate = app.state::<WindowGate>();
    if gate.initial_show_done.swap(true, Ordering::SeqCst) {
        return;
    }
    // Aberto pela inicialização do sistema: fica só na bandeja.
    if gate.start_hidden.load(Ordering::SeqCst) {
        log::info!("início oculto (inicialização com o sistema)");
        return;
    }
    show_main_window(app);
}

pub fn show_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        log::error!("janela principal não encontrada");
        return;
    };
    let _ = window.unminimize();
    if let Err(err) = window.show() {
        log::error!("falha ao exibir a janela principal: {err}");
    }
    if let Err(err) = window.set_focus() {
        log::warn!("falha ao focar a janela principal: {err}");
    }
}

pub fn schedule_fallback_show(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(FALLBACK_SHOW_DELAY);
        let gate = app.state::<WindowGate>();
        if !gate.initial_show_done.load(Ordering::SeqCst) {
            log::warn!("frontend não sinalizou prontidão a tempo; exibindo a janela");
            let handle = app.clone();
            // Operações de janela devem rodar na thread principal.
            if let Err(err) = app.run_on_main_thread(move || show_main_window_once(&handle)) {
                log::error!("falha ao agendar a exibição da janela: {err}");
            }
        }
    });
}

/// Alinha a barra de título nativa ao tema escolhido. `System` devolve o
/// controle ao sistema operacional. Em alguns ambientes Linux o pedido é
/// ignorado; isso não é tratado como erro.
pub fn apply_native_theme(app: &AppHandle, theme: ThemePreference) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    let native = match theme {
        ThemePreference::System => None,
        ThemePreference::Light => Some(tauri::Theme::Light),
        ThemePreference::Dark => Some(tauri::Theme::Dark),
    };
    if let Err(err) = window.set_theme(native) {
        log::debug!("tema nativo não aplicado: {err}");
    }
}
