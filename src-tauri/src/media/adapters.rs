//! Adapter Registry: descreve os adaptadores disponíveis neste sistema e o que
//! cada integração **realmente** entrega (não o que o player poderia oferecer).

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub title: bool,
    pub artist: bool,
    /// Artistas separados (lista). Falso quando a fonte entrega um único texto.
    pub artists_individual: bool,
    pub album: bool,
    pub cover: bool,
    pub playback_state: bool,
    pub position: bool,
    pub duration: bool,
    pub track_id: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterDescriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub version: &'static str,
    pub os: &'static str,
    pub method: &'static str,
    /// Nível da hierarquia de integração (1 = nativo do sistema).
    pub level: u8,
    pub capabilities: Capabilities,
}

/// Adaptadores existentes nesta plataforma (independente de estarem conectados).
#[allow(clippy::vec_init_then_push)]
pub fn available() -> Vec<AdapterDescriptor> {
    #[allow(unused_mut)]
    let mut list = Vec::new();
    #[cfg(windows)]
    list.push(AdapterDescriptor {
        id: "gsmtc",
        name: "Windows Global System Media Transport Controls",
        version: "1",
        os: "windows",
        method: "gsmtc",
        level: 1,
        capabilities: Capabilities {
            title: true,
            artist: true,
            artists_individual: false,
            album: true,
            cover: true,
            playback_state: true,
            // Posição e duração só existem quando o player publica a linha do tempo.
            position: true,
            duration: true,
            track_id: false,
        },
    });
    #[cfg(target_os = "linux")]
    list.push(AdapterDescriptor {
        id: "mpris",
        name: "MPRIS over D-Bus",
        version: "1",
        os: "linux",
        method: "mpris",
        level: 1,
        capabilities: Capabilities {
            title: true,
            artist: true,
            artists_individual: true,
            album: true,
            cover: true,
            playback_state: true,
            position: true,
            duration: true,
            track_id: true,
        },
    });
    list
}
