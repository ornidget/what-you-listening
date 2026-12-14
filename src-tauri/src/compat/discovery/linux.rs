//! Linux: processos via /proc e aplicativos instalados via arquivos .desktop.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::{Discovery, InstalledApp, Proc};

pub fn discover() -> Discovery {
    Discovery {
        processes: processes(Path::new("/proc")),
        installed: installed(&desktop_dirs()),
        // PipeWire/PulseAudio e demais mecanismos ainda não são investigados.
        limits: vec!["no_audio_activity_discovery", "no_version_detection"],
    }
}

pub fn processes(proc_root: &Path) -> Vec<Proc> {
    let mut by_name: HashMap<String, Proc> = HashMap::new();
    let Ok(entries) = fs::read_dir(proc_root) else { return Vec::new() };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
        let dir = entry.path();
        let exe = fs::read_link(dir.join("exe")).ok();
        // Processos do kernel não têm executável: não interessam.
        let Some(exe_path) = exe.clone() else { continue };
        let name = exe_path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.trim_end_matches(" (deleted)").to_ascii_lowercase())
            .filter(|n| !n.is_empty())
            .or_else(|| fs::read_to_string(dir.join("comm")).ok().map(|c| c.trim().to_ascii_lowercase()));
        let Some(name) = name else { continue };
        by_name.entry(name.clone()).or_insert(Proc { name, exe, pid, audio_active: false });
    }
    let mut list: Vec<Proc> = by_name.into_values().collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

fn desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match std::env::var_os("XDG_DATA_HOME") {
        Some(d) if !d.is_empty() => dirs.push(PathBuf::from(d).join("applications")),
        _ => {
            if let Some(h) = &home {
                dirs.push(h.join(".local/share/applications"));
            }
        }
    }
    let data_dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    dirs.extend(data_dirs.split(':').filter(|d| !d.is_empty()).map(|d| PathBuf::from(d).join("applications")));
    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    dirs.push(PathBuf::from("/var/lib/snapd/desktop/applications"));
    if let Some(h) = &home {
        dirs.push(h.join(".local/share/flatpak/exports/share/applications"));
    }
    dirs
}

pub fn installed(dirs: &[PathBuf]) -> Vec<InstalledApp> {
    let mut apps: HashMap<String, InstalledApp> = HashMap::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else { continue };
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else { continue };
            if let Some(app) = parse_desktop(id, &text) {
                apps.entry(app.id.clone()).or_insert(app);
            }
        }
    }
    let mut list: Vec<InstalledApp> = apps.into_values().collect();
    list.sort_by(|a, b| a.id.cmp(&b.id));
    list
}

/// Lê só a seção `[Desktop Entry]`; ignora entradas ocultas e que não são aplicativos.
pub fn parse_desktop(id: &str, text: &str) -> Option<InstalledApp> {
    let (mut name, mut exec, mut cats) = (None, None, String::new());
    let (mut kind_ok, mut hidden) = (true, false);
    let mut in_entry = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        match k {
            "Name" => name = Some(v.to_owned()),
            "Exec" => exec = Some(v.to_owned()),
            "Categories" => cats = v.to_owned(),
            "Type" => kind_ok = v == "Application",
            "NoDisplay" | "Hidden" => hidden |= v.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    if !kind_ok || hidden {
        return None;
    }
    let exec = exec_basename(&exec?)?;
    let media_like = cats.split(';').any(|c| matches!(c, "Player" | "Music" | "Audio"));
    Some(InstalledApp { id: id.to_owned(), name: name?, exec, media_like })
}

/// `env FOO=1 /usr/bin/vlc --started-from-file %U` → `vlc`.
fn exec_basename(exec: &str) -> Option<String> {
    let token = exec
        .split_whitespace()
        .find(|t| *t != "env" && !t.contains('=') && !t.starts_with('%'))?
        .trim_matches('"');
    Path::new(token).file_name().and_then(|n| n.to_str()).map(|n| n.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_desktop_entries() {
        let vlc = "[Desktop Entry]\nType=Application\nName=VLC media player\nExec=/usr/bin/vlc --started-from-file %U\nCategories=AudioVideo;Player;Recorder;\n";
        let app = parse_desktop("vlc", vlc).unwrap();
        assert_eq!((app.name.as_str(), app.exec.as_str(), app.media_like), ("VLC media player", "vlc", true));

        let editor = "[Desktop Entry]\nType=Application\nName=Editor\nExec=env LANG=C editor %F\nCategories=Utility;TextEditor;\n";
        let app = parse_desktop("editor", editor).unwrap();
        assert_eq!((app.exec.as_str(), app.media_like), ("editor", false));

        assert!(parse_desktop("x", "[Desktop Entry]\nType=Application\nName=X\nExec=x\nNoDisplay=true\n").is_none());
        assert!(parse_desktop("x", "[Desktop Entry]\nType=Link\nName=X\nExec=x\n").is_none());
        // Linhas de outras seções não contam.
        assert!(parse_desktop("x", "[Desktop Action a]\nName=A\nExec=a\n").is_none());
    }

    #[test]
    fn lists_real_processes_of_this_machine() {
        let procs = processes(Path::new("/proc"));
        assert!(!procs.is_empty());
        // O próprio teste está em execução, então seu executável aparece.
        let me = std::env::current_exe().unwrap();
        let name = me.file_name().unwrap().to_str().unwrap().to_ascii_lowercase();
        assert!(procs.iter().any(|p| p.name == name), "processo atual não encontrado: {name}");
    }
}
