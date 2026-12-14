use std::path::PathBuf;
use std::time::SystemTime;

use super::discovery::{Discovery, InstalledApp, Proc};
use super::knowledge::Knowledge;
use super::probe::FsProbe;
use super::*;
use crate::media::model::{Artwork, SessionInfo, TrackInfo};

fn proc(name: &str, exe: Option<&str>, audio: bool) -> Proc {
    Proc { name: name.into(), exe: exe.map(PathBuf::from), pid: 1, audio_active: audio }
}

fn session(app_id: &str, player: &str, title: Option<&str>, artist: Option<&str>) -> MediaSnapshot {
    MediaSnapshot {
        session: SessionInfo { id: format!("{app_id}#0"), app_id: app_id.into(), player_id: app_id.to_lowercase(), player_name: player.into() },
        status: PlaybackStatus::Playing,
        track: TrackInfo { id: None, title: title.map(Into::into), artist: artist.map(Into::into), artists: None, album: None, duration_ms: Some(1000) },
        position_ms: Some(0),
        position_updated_at: Some(SystemTime::now()),
        artwork: Some(Artwork::Remote { url: "https://x/y".into(), etag: "e".into() }),
    }
}

use crate::media::model::PlaybackStatus;

fn run(os: &str, discovery: Discovery, sessions: Vec<MediaSnapshot>, connected: bool, exists: bool) -> CompatReport {
    let kb = Knowledge::embedded();
    evaluate(&Inputs { os, kb: &kb, discovery: &discovery, sessions: &sessions, adapter_connected: connected, adapter_exists: exists, probe: &FsProbe })
}

fn app<'a>(r: &'a CompatReport, id: &str) -> &'a AppCompat {
    r.apps.iter().find(|a| a.id == id).unwrap_or_else(|| panic!("app {id} ausente: {:?}", r.apps.iter().map(|a| &a.id).collect::<Vec<_>>()))
}

#[test]
fn supported_only_when_a_session_is_observed() {
    let d = Discovery { processes: vec![proc("spotify", None, false)], ..Default::default() };
    let r = run("windows", d.clone(), vec![session("Spotify.exe", "Spotify", Some("T"), Some("A"))], true, true);
    let s = app(&r, "spotify");
    assert_eq!((s.status, s.reason), (CompatStatus::Supported, "session_observed"));
    assert!(s.evidence.iter().any(|e| e.kind == "session_observed" && e.confirmed));
    let caps = s.observed.as_ref().unwrap();
    assert!(caps.title && caps.artist && caps.cover && !caps.track_id);
    assert!(r.problems.is_empty());

    // Aberto, sem sessão agora: NÃO é "incompatível" nem gera alerta.
    let r = run("windows", d, vec![], true, true);
    let s = app(&r, "spotify");
    assert_eq!((s.status, s.reason), (CompatStatus::NotTested, "no_session_now"));
    assert!(r.problems.is_empty());
}

#[test]
fn catalog_lists_only_players_of_the_current_os() {
    let r = run("windows", Discovery::default(), vec![], true, true);
    assert!(r.apps.iter().any(|a| a.id == "vlc") && r.apps.iter().all(|a| a.id != "rhythmbox" && a.id != "mpv"));
    let r = run("linux", Discovery::default(), vec![], true, true);
    assert!(r.apps.iter().any(|a| a.id == "rhythmbox") && r.apps.iter().all(|a| a.id != "edge"));
    // Nada executando: tudo "não testado", nunca "suportado".
    assert!(r.apps.iter().all(|a| a.status == CompatStatus::NotTested));
}

#[test]
fn vlc_on_windows_without_the_plugin_is_a_confirmed_blocking_problem() {
    let root = std::env::temp_dir().join(format!("ornidget-vlc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("VLC/plugins/control")).unwrap();
    let exe = root.join("VLC/vlc.exe");
    let d = Discovery { processes: vec![proc("vlc", exe.to_str(), false)], ..Default::default() };

    let r = run("windows", d.clone(), vec![], true, true);
    let v = app(&r, "vlc");
    assert_eq!((v.status, v.reason), (CompatStatus::MissingPlugin, "plugin_not_found"));
    assert_eq!(v.requirements[0].name, "vlc-win10smtc");
    assert_eq!(v.requirements[0].satisfied, Some(false));
    assert_eq!(v.docs_url.as_deref(), Some("https://github.com/spmn/vlc-win10smtc"));
    assert!(v.steps.contains(&"install_plugin") && v.steps.contains(&"restart_player"));
    assert!(v.limitations.iter().any(|l| l == "plugin_version_must_match"));
    assert_eq!(r.problems.len(), 1);
    assert_eq!((r.problems[0].severity, r.problems[0].confirmed), ("blocking", true));

    // O usuário instala o plugin: a nova verificação reconhece, mas NÃO declara
    // "suportado" sem observar uma sessão.
    std::fs::write(root.join("VLC/plugins/control/libwin10smtc_plugin.dll"), b"x").unwrap();
    let r = run("windows", d.clone(), vec![], true, true);
    let v = app(&r, "vlc");
    assert_eq!((v.status, v.reason), (CompatStatus::NotTested, "plugin_found_no_session"));
    assert!(r.problems.is_empty());

    // Com uma sessão observada, vira Supported e o alerta some.
    let r = run("windows", d, vec![session("vlc", "VLC", Some("T"), Some("A"))], true, true);
    assert_eq!(app(&r, "vlc").status, CompatStatus::Supported);
    assert!(r.problems.is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn plugin_check_without_exe_path_is_unknown_not_missing() {
    let d = Discovery { processes: vec![proc("vlc", None, false)], ..Default::default() };
    let r = run("windows", d, vec![], true, true);
    let v = app(&r, "vlc");
    assert_eq!((v.status, v.reason), (CompatStatus::SupportedWithConfiguration, "plugin_required_unknown"));
    assert_eq!(v.requirements[0].satisfied, None);
    assert_eq!(r.problems[0].severity, "info");
}

#[test]
fn vlc_not_running_does_not_alert_even_without_plugin() {
    let r = run("windows", Discovery::default(), vec![], true, true);
    let v = app(&r, "vlc");
    assert_eq!((v.status, v.reason), (CompatStatus::NotTested, "not_running"));
    assert!(r.problems.is_empty());
}

#[test]
fn unknown_apps_are_investigated_not_condemned() {
    let d = Discovery {
        processes: vec![proc("mystery-player", Some("/opt/m/mystery-player"), true), proc("bash", None, false)],
        installed: vec![
            InstalledApp { id: "other".into(), name: "Other Player".into(), exec: "other".into(), media_like: true },
            InstalledApp { id: "bash".into(), name: "Terminal".into(), exec: "bash".into(), media_like: false },
        ],
        limits: vec!["no_version_detection"],
    };
    let r = run("windows", d, vec![], true, true);
    let m = app(&r, "mystery-player");
    // Toca áudio mas não publica sessão: hipótese e orientação, nunca "não suportado".
    assert_eq!((m.status, m.reason, m.known), (CompatStatus::NotTested, "audio_without_session", false));
    assert!(m.evidence.iter().any(|e| e.kind == "audio_activity" && e.confirmed));
    assert!(m.steps.contains(&"check_documentation"));
    assert!(r.apps.iter().all(|a| a.id != "bash"), "apps comuns não devem poluir a lista");
    assert_eq!(r.problems.iter().filter(|p| p.app_id == "mystery-player").count(), 1);
    assert_eq!(r.discovery_limits, vec!["no_version_detection"]);
}

#[test]
fn unknown_session_is_supported_by_observation_and_partial_when_incomplete() {
    let r = run("linux", Discovery::default(), vec![session("fooplayer", "Foo", Some("T"), Some("A"))], true, true);
    let f = app(&r, "fooplayer");
    assert_eq!((f.status, f.known), (CompatStatus::Supported, false));
    let r = run("linux", Discovery::default(), vec![session("fooplayer", "Foo", Some("T"), None)], true, true);
    assert_eq!(app(&r, "fooplayer").status, CompatStatus::PartialSupport);
}

#[test]
fn no_adapter_means_not_tested_with_a_clear_reason() {
    let d = Discovery { processes: vec![proc("spotify", None, false)], ..Default::default() };
    let r = run("macos", d, vec![], false, false);
    let s = app(&r, "spotify");
    assert_eq!((s.status, s.reason, s.method.as_deref()), (CompatStatus::NotTested, "adapter_missing", Some("applescript")));
    assert!(r.problems.is_empty());
    // Adapter existe mas caiu: motivo diferente.
    let d = Discovery { processes: vec![proc("spotify", None, false)], ..Default::default() };
    let r = run("windows", d, vec![], false, true);
    assert_eq!(app(&r, "spotify").reason, "source_not_connected");
}

#[test]
fn report_comparison_ignores_the_check_time() {
    let a = run("linux", Discovery::default(), vec![], true, true);
    let mut b = a.clone();
    b.checked_at = "2000-01-01T00:00:00.000Z".into();
    assert!(a.same_content(&b));
}

#[test]
fn paths_are_redacted_for_export() {
    let home = probe::home().unwrap();
    let p = home.join("apps/vlc").to_string_lossy().into_owned();
    assert!(redact_path(&p).starts_with('~'));
    assert_eq!(redact_path("/usr/bin/vlc"), "/usr/bin/vlc");
}

#[test]
fn engine_only_produces_declared_translation_keys() {
    use std::collections::HashSet;
    let reasons: HashSet<_> = REASONS.iter().copied().collect();
    let steps: HashSet<_> = STEPS.iter().copied().collect();
    let kinds: HashSet<_> = EVIDENCE_KINDS.iter().copied().collect();
    let kb = Knowledge::embedded();
    let limits: HashSet<_> = discovery::DISCOVERY_LIMITS.iter().copied().collect();

    // Varre vários cenários (sistemas, sessões, plugins, adaptador ausente/caído).
    let vlc_dir = std::env::temp_dir().join(format!("ornidget-keys-{}", std::process::id()));
    std::fs::create_dir_all(vlc_dir.join("plugins")).unwrap();
    let exe = vlc_dir.join("vlc.exe");
    let mut reports = Vec::new();
    for os in ["windows", "linux", "macos"] {
        for (connected, exists) in [(true, true), (false, true), (false, false)] {
            for with_session in [false, true] {
                let procs = vec![
                    proc("vlc", exe.to_str(), false), proc("spotify", None, false), proc("mpv", None, false),
                    proc("mystery", None, true), proc("other", None, false),
                ];
                let disc = Discovery {
                    processes: procs,
                    installed: vec![InstalledApp { id: "o".into(), name: "O".into(), exec: "other".into(), media_like: true }],
                    limits: discovery::DISCOVERY_LIMITS.to_vec(),
                };
                let sessions = if with_session { vec![session("Spotify.exe", "Spotify", Some("T"), None), session("zzz", "Z", None, None)] } else { vec![] };
                reports.push(evaluate(&Inputs { os, kb: &kb, discovery: &disc, sessions: &sessions, adapter_connected: connected, adapter_exists: exists, probe: &FsProbe }));
            }
        }
    }
    for r in &reports {
        for l in &r.discovery_limits { assert!(limits.contains(l), "limite fora da lista: {l}"); }
        for a in &r.apps {
            assert!(reasons.contains(a.reason), "motivo fora da lista: {}", a.reason);
            for st in &a.steps { assert!(steps.contains(st), "passo fora da lista: {st}"); }
            for e in &a.evidence { assert!(kinds.contains(e.kind), "evidência fora da lista: {}", e.kind); }
        }
    }
    let _ = std::fs::remove_dir_all(&vlc_dir);
}

#[test]
fn an_observed_session_proves_the_app_is_running_even_under_another_process_name() {
    // Nenhum processo com o nome do catálogo, mas existe uma sessão do Spotify.
    let r = run("windows", Discovery::default(), vec![session("SpotifyAB.SpotifyMusic_x!Spotify", "Spotify", Some("T"), Some("A"))], true, true);
    let s = app(&r, "spotify");
    assert!(s.running);
    assert_eq!(s.status, CompatStatus::Supported);
}
