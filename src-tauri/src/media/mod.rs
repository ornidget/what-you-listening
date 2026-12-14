//! Detecção de mídia. Cada sistema operacional tem um adaptador próprio
//! que alimenta o `MediaHub` com as sessões detectadas (modelo de `model.rs`).
//!
//! - Windows: GSMTC (`windows/`).
//! - Linux: MPRIS via D-Bus (`linux/`).
//! - macOS: sem API pública geral para ler a mídia de outros aplicativos;
//!   o Ornidget roda, mas informa `not_supported` em vez de simular suporte.

pub mod adapters;
pub mod model;
pub mod state;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

use std::sync::Arc;
use std::time::Duration;

use crate::settings::SelectionSettings;
use model::SourceState;
#[cfg(any(windows, target_os = "linux"))]
use model::AdapterEvent;
use state::MediaHub;

/// Mantém o adaptador vivo; ao ser descartado, pede o encerramento.
pub enum AdapterHandle {
    /// O handle só precisa existir: ao ser descartado, encerra a thread do GSMTC.
    #[cfg(windows)]
    Gsmtc(#[allow(dead_code)] windows::GsmtcHandle),
    #[cfg(target_os = "linux")]
    Mpris(tauri::async_runtime::JoinHandle<()>),
    #[cfg(not(any(windows, target_os = "linux")))]
    None,
}

#[cfg(target_os = "linux")]
impl Drop for AdapterHandle {
    fn drop(&mut self) {
        #[allow(irrefutable_let_patterns)]
        if let Self::Mpris(task) = self {
            task.abort();
        }
    }
}

/// Cria o hub e inicia o adaptador da plataforma atual.
pub fn start(selection: SelectionSettings) -> (Arc<MediaHub>, AdapterHandle) {
    #[cfg(windows)]
    {
        let hub = Arc::new(MediaHub::new(Some("gsmtc"), SourceState::Connecting, selection));
        let sink = hub.clone();
        let handle = windows::spawn(move |event: AdapterEvent| sink.apply(event));
        (hub, AdapterHandle::Gsmtc(handle))
    }
    #[cfg(target_os = "linux")]
    {
        let hub = Arc::new(MediaHub::new(Some("mpris"), SourceState::Connecting, selection));
        let sink = hub.clone();
        let task = tauri::async_runtime::spawn(linux::run(move |event: AdapterEvent| sink.apply(event)));
        (hub, AdapterHandle::Mpris(task))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        (Arc::new(MediaHub::new(None, SourceState::NotSupported, selection)), AdapterHandle::None)
    }
}

/// Reavalia a seleção quando termina a tolerância do seletor (a atual parou
/// e outra sessão está tocando), sem depender de um novo evento do adaptador.
pub async fn run_rechecks(hub: Arc<MediaHub>) {
    let mut rx = hub.subscribe();
    let mut pending: Option<Duration> = None;
    loop {
        let sleep = async {
            match pending {
                Some(d) => tokio::time::sleep(d).await,
                None => std::future::pending::<()>().await,
            }
        };
        tokio::select! {
            event = rx.recv() => {
                if matches!(event, Err(tokio::sync::broadcast::error::RecvError::Closed)) {
                    return;
                }
                pending = hub.take_recheck();
            }
            _ = sleep => {
                hub.reevaluate();
                pending = hub.take_recheck();
            }
        }
    }
}

/// Identifica o formato da imagem pelos primeiros bytes.
pub fn sniff_image(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        [b'B', b'M', ..] => Some("image/bmp"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::sniff_image;

    #[test]
    fn sniffs_common_formats() {
        assert_eq!(sniff_image(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(sniff_image(b"\x89PNG\r\n"), Some("image/png"));
        assert_eq!(sniff_image(b"RIFF\0\0\0\0WEBPVP8"), Some("image/webp"));
        assert_eq!(sniff_image(b"<svg"), None);
    }
}
