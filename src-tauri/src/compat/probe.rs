//! Verificação (somente leitura) de plugins no sistema de arquivos.
//! Nunca instala, move nem modifica nada.

use std::path::{Path, PathBuf};

use super::knowledge::ProbeSpec;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeResult {
    Found(PathBuf),
    /// Procurou nos locais conhecidos e não encontrou (não prova que não existe em outro local).
    NotFound,
    /// Não foi possível procurar (ex.: caminho do executável desconhecido).
    Unknown,
}

pub trait Probe {
    fn run(&self, spec: &ProbeSpec, exe: Option<&Path>) -> ProbeResult;
}

pub struct FsProbe;

const MAX_DEPTH: usize = 3;

impl Probe for FsProbe {
    fn run(&self, spec: &ProbeSpec, exe: Option<&Path>) -> ProbeResult {
        match spec {
            ProbeSpec::FileGlobNearExe { dirs, pattern } => {
                let Some(base) = exe.and_then(Path::parent) else { return ProbeResult::Unknown };
                search(dirs.iter().map(|d| base.join(d)), pattern)
            }
            ProbeSpec::FileGlobInDirs { dirs, pattern } => search(dirs.iter().map(|d| expand_home(d)), pattern),
        }
    }
}

fn search(dirs: impl Iterator<Item = PathBuf>, pattern: &str) -> ProbeResult {
    for dir in dirs {
        if let Some(found) = find_in(&dir, pattern, 0) {
            return ProbeResult::Found(found);
        }
    }
    ProbeResult::NotFound
}

fn find_in(dir: &Path, pattern: &str, depth: usize) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            subdirs.push(path);
        } else if glob_match(&pattern.to_ascii_lowercase(), &name) {
            return Some(path);
        }
    }
    if depth + 1 < MAX_DEPTH {
        for sub in subdirs {
            if let Some(found) = find_in(&sub, pattern, depth + 1) {
                return Some(found);
            }
        }
    }
    None
}

fn expand_home(dir: &str) -> PathBuf {
    match dir.strip_prefix("~/") {
        Some(rest) => home().map(|h| h.join(rest)).unwrap_or_else(|| PathBuf::from(dir)),
        None => PathBuf::from(dir),
    }
}

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)
}

/// Casamento simples com `*` (qualquer sequência). Ambos já em minúsculas.
pub fn glob_match(pattern: &str, name: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == name;
    }
    let mut rest = name;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if i == 0 {
            let Some(r) = rest.strip_prefix(part) else { return false };
            rest = r;
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            let Some(pos) = rest.find(part) else { return false };
            rest = &rest[pos + part.len()..];
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob() {
        assert!(glob_match("*smtc*", "libwin10smtc_plugin.dll"));
        assert!(glob_match("mpris*", "mpris.so"));
        assert!(!glob_match("mpris*", "notmpris.so"));
        assert!(glob_match("a*b*c", "aXXbYYc"));
        assert!(!glob_match("a*b*c", "aXXcYYb"));
        assert!(glob_match("exact.dll", "exact.dll"));
    }

    #[test]
    fn finds_plugin_near_exe_and_reports_missing() {
        let root = std::env::temp_dir().join(format!("ornidget-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let control = root.join("VLC/plugins/control");
        std::fs::create_dir_all(&control).unwrap();
        let exe = root.join("VLC/vlc.exe");
        let spec = ProbeSpec::FileGlobNearExe { dirs: vec!["plugins".into()], pattern: "*smtc*".into() };

        assert_eq!(FsProbe.run(&spec, Some(&exe)), ProbeResult::NotFound);
        std::fs::write(control.join("libwin10smtc_plugin.dll"), b"x").unwrap();
        assert!(matches!(FsProbe.run(&spec, Some(&exe)), ProbeResult::Found(p) if p.ends_with("libwin10smtc_plugin.dll")));
        // Sem o caminho do executável não dá para procurar: "desconhecido", não "ausente".
        assert_eq!(FsProbe.run(&spec, None), ProbeResult::Unknown);
        let _ = std::fs::remove_dir_all(&root);
    }
}
