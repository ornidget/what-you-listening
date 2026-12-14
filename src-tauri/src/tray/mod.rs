//! Bandeja do sistema: reabrir, ver estados e sair de verdade.
//! Os textos seguem o idioma escolhido na interface.

mod labels;

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Wry};

use crate::window;
pub use labels::{EndpointLabel, SourceLabel};

pub struct TrayHandles {
    open: MenuItem<Wry>,
    source: MenuItem<Wry>,
    endpoint: MenuItem<Wry>,
    quit: MenuItem<Wry>,
    state: Mutex<(String, SourceLabel, EndpointLabel)>,
}

pub fn create(app: &AppHandle) -> tauri::Result<TrayHandles> {
    let l = labels::strings("en");
    let open = MenuItem::with_id(app, "open", l.open, true, None::<&str>)?;
    let source = MenuItem::with_id(app, "source", "…", false, None::<&str>)?;
    let endpoint = MenuItem::with_id(app, "endpoint", "…", false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", l.quit, true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&open, &PredefinedMenuItem::separator(app)?, &source, &endpoint, &PredefinedMenuItem::separator(app)?, &quit],
    )?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Ornidget — What you listening?")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => window::show_main_window(app),
            "quit" => {
                log::info!("exit requested from the tray");
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                window::show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(TrayHandles {
        open,
        source,
        endpoint,
        quit,
        state: Mutex::new(("en".into(), SourceLabel::Connecting, EndpointLabel::Starting)),
    })
}

impl TrayHandles {
    pub fn set_language(&self, lang: &str) {
        let mut st = self.state.lock().unwrap_or_else(|p| p.into_inner());
        st.0 = lang.to_owned();
        self.render(&st);
    }

    pub fn update(&self, source: SourceLabel, endpoint: EndpointLabel) {
        let mut st = self.state.lock().unwrap_or_else(|p| p.into_inner());
        st.1 = source;
        st.2 = endpoint;
        self.render(&st);
    }

    fn render(&self, st: &(String, SourceLabel, EndpointLabel)) {
        let l = labels::strings(&st.0);
        let _ = self.open.set_text(l.open);
        let _ = self.quit.set_text(l.quit);
        let _ = self.source.set_text(format!("{} {}", l.source, labels::source_text(&l, st.1)));
        let _ = self.endpoint.set_text(format!("{} {}", l.endpoint, labels::endpoint_text(&l, st.2)));
    }
}
