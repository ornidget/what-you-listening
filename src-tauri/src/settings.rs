//! Configurações persistentes em JSON no diretório de configuração do sistema
//! (nunca no diretório de instalação). A gravação é atômica: arquivo temporário
//! seguido de `rename`, para não corromper o arquivo se o app cair no meio.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::error::AppError;

const FILE_NAME: &str = "settings.json";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

pub const DEFAULT_PORT: u16 = 1997;
const MAX_ORIGINS: usize = 20;
const MAX_ORIGIN_LEN: usize = 200;

/// Configuração do endpoint local. O host é fixo em 127.0.0.1 nesta versão;
/// o acesso pela rede (com token) virá numa etapa posterior.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct EndpointSettings {
    pub port: u16,
    /// Origens web extras autorizadas a ler o endpoint (ex.: o site que
    /// hospeda o overlay). Origens locais e `null` são sempre aceitas.
    pub allowed_origins: Vec<String>,
}

impl Default for EndpointSettings {
    fn default() -> Self {
        Self { port: DEFAULT_PORT, allowed_origins: Vec::new() }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SelectionMode {
    #[default]
    Auto,
    Manual,
}

/// Aplicativo identificado por ID estável; o nome é só para exibição
/// (permite listar apps que não estão abertos no momento).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppRef {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct SelectionSettings {
    pub mode: SelectionMode,
    /// Aplicativo escolhido no modo manual.
    pub manual_app: Option<String>,
    /// Ordem de prioridade do modo automático (primeiro = maior prioridade).
    pub priorities: Vec<AppRef>,
    /// Aplicativos que o Ornidget nunca considera. Vazio por padrão.
    pub ignored: Vec<AppRef>,
}

const MAX_APPS: usize = 100;

impl SelectionSettings {
    fn validate(&mut self) -> Result<(), AppError> {
        for list in [&mut self.priorities, &mut self.ignored] {
            if list.len() > MAX_APPS {
                return Err(AppError::Invalid(format!("no máximo {MAX_APPS} aplicativos por lista")));
            }
            let mut seen = Vec::new();
            list.retain(|a| {
                let ok = !a.id.is_empty() && a.id.len() <= 300 && a.name.len() <= 200 && !seen.contains(&a.id);
                if ok {
                    seen.push(a.id.clone());
                }
                ok
            });
        }
        // Um app ignorado não pode ser prioridade nem fonte manual.
        let ignored: Vec<String> = self.ignored.iter().map(|a| a.id.clone()).collect();
        self.priorities.retain(|a| !ignored.contains(&a.id));
        if self.manual_app.as_ref().is_some_and(|m| ignored.contains(m)) {
            self.manual_app = None;
        }
        Ok(())
    }
}

/// `#[serde(default)]` permite ler arquivos de versões anteriores quando novos
/// campos forem adicionados.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: ThemePreference,
    pub endpoint: EndpointSettings,
    pub selection: SelectionSettings,
    /// Preferência de iniciar com o sistema (o estado real é consultado no SO).
    pub start_with_system: bool,
    /// `auto` (idioma do sistema) ou um dos idiomas de [`LANGUAGES`].
    pub language: String,
}

/// Idiomas da interface (inglês é o padrão e o fallback).
pub const LANGUAGES: [&str; 6] = ["en", "pt-BR", "pt-PT", "es-ES", "ja", "ko"];

impl AppSettings {
    /// Valida e normaliza valores vindos do frontend ou do arquivo.
    pub fn validated(mut self) -> Result<Self, AppError> {
        if self.endpoint.port < 1024 {
            return Err(AppError::Invalid("a porta deve estar entre 1024 e 65535".into()));
        }
        if self.endpoint.allowed_origins.len() > MAX_ORIGINS {
            return Err(AppError::Invalid(format!("no máximo {MAX_ORIGINS} origens")));
        }
        let mut origins = Vec::new();
        for raw in &self.endpoint.allowed_origins {
            let origin = normalize_origin(raw)
                .ok_or_else(|| AppError::Invalid(format!("origem inválida: {raw}")))?;
            if !origins.contains(&origin) {
                origins.push(origin);
            }
        }
        self.endpoint.allowed_origins = origins;
        self.selection.validate()?;
        if self.language.is_empty() {
            self.language = "auto".into();
        }
        if self.language != "auto" && !LANGUAGES.contains(&self.language.as_str()) {
            return Err(AppError::Invalid(format!("idioma inválido: {}", self.language)));
        }
        Ok(self)
    }
}

/// Aceita somente `http(s)://host[:porta]`, sem caminho, query ou credenciais.
pub fn normalize_origin(raw: &str) -> Option<String> {
    let value = raw.trim().trim_end_matches('/').to_ascii_lowercase();
    if value.is_empty() || value.len() > MAX_ORIGIN_LEN {
        return None;
    }
    let rest = value.strip_prefix("https://").or_else(|| value.strip_prefix("http://"))?;
    let valid_chars = rest.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
    if rest.is_empty() || !valid_chars || rest.starts_with(':') || rest.starts_with('.') {
        return None;
    }
    if let Some((_, port)) = rest.rsplit_once(':').filter(|_| !rest.ends_with(']')) {
        port.parse::<u16>().ok()?;
    }
    Some(value)
}

pub struct SettingsStore {
    /// `None` quando o diretório de configuração não pôde ser resolvido:
    /// o app continua funcionando, só não persiste.
    path: Option<PathBuf>,
    current: Mutex<AppSettings>,
}

impl SettingsStore {
    pub fn load(app: &AppHandle) -> Self {
        match app.path().app_config_dir() {
            Ok(dir) => Self::load_from(dir.join(FILE_NAME)),
            Err(err) => {
                log::error!("diretório de configuração indisponível: {err}; usando padrões em memória");
                Self { path: None, current: Mutex::new(AppSettings::default()) }
            }
        }
    }

    pub fn load_from(path: PathBuf) -> Self {
        let settings = match read_settings(&path) {
            Ok(Some(s)) => s.validated().unwrap_or_else(|err| {
                log::warn!("configurações inválidas ({err}); restaurando padrões");
                AppSettings::default()
            }),
            Ok(None) => AppSettings::default(),
            Err(err) => {
                log::warn!("configurações ilegíveis ({err}); restaurando padrões");
                preserve_corrupt_file(&path);
                AppSettings::default()
            }
        };
        Self { path: Some(path), current: Mutex::new(settings) }
    }

    pub fn get(&self) -> AppSettings {
        self.lock().clone()
    }

    pub fn update(&self, settings: AppSettings) -> Result<AppSettings, AppError> {
        let settings = settings.validated()?;
        let path = self.path.as_ref().ok_or(AppError::StorageUnavailable)?;
        // O lock é mantido durante a escrita para serializar gravações concorrentes.
        let mut current = self.lock();
        write_atomic(path, &serde_json::to_vec_pretty(&settings)?)?;
        *current = settings.clone();
        log::info!("configurações salvas");
        Ok(settings)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, AppSettings> {
        // Um pânico em outra thread não deve impedir a leitura das configurações.
        self.current.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn read_settings(path: &Path) -> Result<Option<AppSettings>, AppError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.into()),
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    // No Windows, `std::fs::rename` substitui o destino existente.
    fs::rename(&tmp, path)?;
    Ok(())
}

fn preserve_corrupt_file(path: &Path) {
    let backup = path.with_extension("corrupt.json");
    if let Err(err) = fs::rename(path, &backup) {
        log::warn!("não foi possível preservar o arquivo corrompido: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ornidget-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join(FILE_NAME)
    }

    #[test]
    fn missing_file_yields_defaults() {
        let store = SettingsStore::load_from(temp_path("missing"));
        assert_eq!(store.get(), AppSettings::default());
        assert_eq!(store.get().theme, ThemePreference::System);
    }

    #[test]
    fn saved_settings_survive_reload() {
        let path = temp_path("roundtrip");
        let store = SettingsStore::load_from(path.clone());
        store.update(AppSettings { theme: ThemePreference::Dark, ..Default::default() }).unwrap();
        let reloaded = SettingsStore::load_from(path);
        assert_eq!(reloaded.get().theme, ThemePreference::Dark);
    }

    #[test]
    fn corrupt_file_falls_back_and_is_preserved() {
        let path = temp_path("corrupt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"{ not json").unwrap();
        let store = SettingsStore::load_from(path.clone());
        assert_eq!(store.get(), AppSettings::default());
        assert!(path.with_extension("corrupt.json").exists());
    }

    #[test]
    fn old_file_without_endpoint_gets_default_port() {
        let parsed: AppSettings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(parsed.endpoint.port, DEFAULT_PORT);
    }

    #[test]
    fn origins_are_validated_and_normalized() {
        assert_eq!(normalize_origin("HTTPS://Overlay.Example.com/"), Some("https://overlay.example.com".into()));
        assert_eq!(normalize_origin("http://localhost:5173"), Some("http://localhost:5173".into()));
        assert_eq!(normalize_origin("https://a.com/path"), None);
        assert_eq!(normalize_origin("ftp://a.com"), None);
        assert_eq!(normalize_origin("https://user@a.com"), None);
        assert_eq!(normalize_origin("https://a.com:99999"), None);
    }

    #[test]
    fn selection_is_sanitized() {
        let app = |id: &str| AppRef { id: id.into(), name: id.into() };
        let mut s = AppSettings::default();
        s.selection.priorities = vec![app("a"), app("a"), app("b"), app("")];
        s.selection.ignored = vec![app("b")];
        s.selection.mode = SelectionMode::Manual;
        s.selection.manual_app = Some("b".into());
        let v = s.validated().unwrap();
        assert_eq!(v.selection.priorities, vec![app("a")]);
        assert_eq!(v.selection.manual_app, None);
    }

    #[test]
    fn language_is_validated_and_defaults_to_auto() {
        let s = AppSettings::default().validated().unwrap();
        assert_eq!(s.language, "auto");
        assert!(AppSettings { language: "xx".into(), ..Default::default() }.validated().is_err());
        assert!(AppSettings { language: "ja".into(), ..Default::default() }.validated().is_ok());
    }

    #[test]
    fn low_port_is_rejected() {
        let mut s = AppSettings::default();
        s.endpoint.port = 80;
        assert!(s.validated().is_err());
    }

    #[test]
    fn unknown_theme_is_rejected() {
        let parsed: Result<AppSettings, _> = serde_json::from_str(r#"{"theme":"purple"}"#);
        assert!(parsed.is_err());
    }
}
