//! Media Discovery: aplicativos em execução e instalados, sem executar nada
//! deles e sem tocar na memória de outros processos.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

use std::path::PathBuf;

/// Limitações que a descoberta pode informar (`compat.limit.*`).
#[cfg_attr(not(test), allow(dead_code))] // lida pelos testes e por scripts/check-i18n.mjs
pub const DISCOVERY_LIMITS: &[&str] = &[
    "no_audio_activity_discovery", "no_version_detection", "no_installed_apps_discovery",
    "audio_default_device_only", "discovery_not_implemented",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proc {
    /// Nome normalizado (minúsculo, sem `.exe`).
    pub name: String,
    pub exe: Option<PathBuf>,
    #[allow(dead_code)]
    pub pid: u32,
    /// O processo tem sessão de áudio ativa (Windows/Core Audio).
    pub audio_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    /// Nome do executável (minúsculo) usado para casar com processos.
    pub exec: String,
    /// A categoria do aplicativo sugere player de áudio/vídeo.
    pub media_like: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Discovery {
    pub processes: Vec<Proc>,
    pub installed: Vec<InstalledApp>,
    /// O que NÃO foi possível investigar neste sistema (chaves de tradução).
    pub limits: Vec<&'static str>,
}

/// Executa a descoberta do sistema atual (bloqueante; rode em `spawn_blocking`).
pub fn discover() -> Discovery {
    #[cfg(target_os = "linux")]
    {
        linux::discover()
    }
    #[cfg(windows)]
    {
        windows::discover()
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        Discovery { limits: vec!["discovery_not_implemented"], ..Default::default() }
    }
}
