//! Compatibility Engine: junta o que foi **observado** (sessões, processos,
//! plugins no disco) com o que a base de conhecimento **documenta** e produz,
//! para cada aplicativo, um estado, as evidências, os requisitos e os próximos passos.
//!
//! Regras de honestidade:
//! - `Supported` só aparece quando uma sessão do player foi observada aqui.
//! - O que vem só da documentação nunca é apresentado como testado.
//! - Causa confirmada e hipótese são diferenciadas (`Evidence::confirmed`).
//! - Ausência de sessão sozinha nunca vira "incompatível".
//! - Nada é instalado, baixado ou executado: só leitura e orientação.

pub mod discovery;
pub mod knowledge;
pub mod probe;
mod service;

pub use service::{run as run_service, CompatService};

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::SystemTime;

use serde::Serialize;

use crate::media::model::MediaSnapshot;
use crate::server::api::timestamp;
use discovery::{Discovery, Proc};
use knowledge::{Integration, Knowledge, Player, Requirement};
use probe::{Probe, ProbeResult};

/// Os nove estados da especificação. Quatro deles ainda não são produzidos pelo
/// motor: dependem de integrações que não existem nesta versão (permissões do
/// macOS, dependências de sistema, integrações experimentais e a conclusão de
/// "nenhuma integração viável" após uma investigação completa).
/// Chaves de tradução que o motor pode produzir (`compat.reason.*`, `compat.step.*`,
/// `compat.evidence.*`). `scripts/check-i18n.mjs` confere que todas existem nos seis
/// idiomas e os testes confirmam que o motor nunca produz algo fora destas listas.
#[cfg_attr(not(test), allow(dead_code))] // lida pelos testes e por scripts/check-i18n.mjs
pub const REASONS: &[&str] = &[
    "session_observed", "partial_metadata", "adapter_missing", "source_not_connected", "plugin_not_found",
    "plugin_found_no_session", "plugin_required_unknown", "no_session_now", "not_running",
    "audio_without_session", "unknown_media_app",
];
#[cfg_attr(not(test), allow(dead_code))] // lida pelos testes e por scripts/check-i18n.mjs
pub const STEPS: &[&str] = &["install_plugin", "enable_plugin", "restart_player", "start_playback", "check_documentation", "recheck"];
#[cfg_attr(not(test), allow(dead_code))] // lida pelos testes e por scripts/check-i18n.mjs
pub const EVIDENCE_KINDS: &[&str] = &[
    "documented", "process_running", "session_observed", "plugin_found", "plugin_not_found", "plugin_unknown",
    "audio_activity", "no_session", "adapter_unavailable",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum CompatStatus {
    Supported,
    SupportedWithConfiguration,
    MissingDependency,
    MissingPlugin,
    PermissionRequired,
    PartialSupport,
    Experimental,
    NotSupported,
    NotTested,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    /// `session_observed`, `process_running`, `plugin_found`, `plugin_not_found`,
    /// `plugin_unknown`, `audio_activity`, `no_session`, `documented`, `adapter_unavailable`.
    pub kind: &'static str,
    /// `true` = fato verificado nesta máquina; `false` = hipótese/documentação.
    pub confirmed: bool,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequirementState {
    pub kind: String,
    pub name: String,
    pub url: Option<String>,
    /// `Some(true)` encontrado, `Some(false)` não encontrado, `None` não foi possível verificar.
    pub satisfied: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObservedCapabilities {
    pub title: bool,
    pub artist: bool,
    pub album: bool,
    pub cover: bool,
    pub playback_state: bool,
    pub position: bool,
    pub duration: bool,
    pub track_id: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppCompat {
    pub id: String,
    pub name: String,
    /// Está no catálogo local.
    pub known: bool,
    pub running: bool,
    pub exe_path: Option<String>,
    pub method: Option<String>,
    pub level: Option<u8>,
    pub status: CompatStatus,
    /// Chave de tradução do motivo (`compat.reason.<chave>`).
    pub reason: &'static str,
    pub evidence: Vec<Evidence>,
    pub requirements: Vec<RequirementState>,
    /// Capacidades observadas numa sessão real (não as teóricas do player).
    pub observed: Option<ObservedCapabilities>,
    /// Chaves de tradução (`compat.limit.<chave>`).
    pub limitations: Vec<String>,
    /// Chaves de tradução (`compat.step.<chave>`).
    pub steps: Vec<&'static str>,
    pub docs_url: Option<String>,
    pub sessions: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub app_id: String,
    pub app_name: String,
    /// `blocking` impede a integração; `info` é só orientação.
    pub severity: &'static str,
    pub reason: &'static str,
    /// `true` = causa confirmada; `false` = causa provável.
    pub confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatReport {
    pub os: String,
    pub checked_at: String,
    pub knowledge_reviewed: String,
    pub apps: Vec<AppCompat>,
    pub problems: Vec<Problem>,
    /// O que não pôde ser investigado neste sistema (chaves `compat.limit.<chave>`).
    pub discovery_limits: Vec<&'static str>,
}

impl CompatReport {
    pub fn empty(os: &str) -> Self {
        Self {
            os: os.into(),
            checked_at: timestamp(SystemTime::now()),
            knowledge_reviewed: String::new(),
            apps: Vec::new(),
            problems: Vec::new(),
            discovery_limits: Vec::new(),
        }
    }

    /// Igualdade ignorando a data da verificação (para evitar eventos redundantes).
    pub fn same_content(&self, other: &Self) -> bool {
        self.os == other.os && self.apps == other.apps && self.problems == other.problems && self.discovery_limits == other.discovery_limits
    }
}

pub struct Inputs<'a> {
    pub os: &'a str,
    pub kb: &'a Knowledge,
    pub discovery: &'a Discovery,
    pub sessions: &'a [MediaSnapshot],
    /// Existe um adaptador conectado que lê as sessões do sistema.
    pub adapter_connected: bool,
    /// Existe um adaptador para este sistema nesta versão.
    pub adapter_exists: bool,
    pub probe: &'a dyn Probe,
}

pub fn evaluate(i: &Inputs<'_>) -> CompatReport {
    let mut apps = Vec::new();
    let mut claimed_sessions: HashSet<String> = HashSet::new();
    let mut claimed_procs: HashSet<String> = HashSet::new();

    for (player, integ) in i.kb.players_for(i.os) {
        let procs: Vec<&Proc> = i.discovery.processes.iter().filter(|p| player.matches_process(&p.name)).collect();
        let sessions: Vec<&MediaSnapshot> = i.sessions.iter().filter(|s| player.matches_app_id(&s.session.app_id)).collect();
        claimed_sessions.extend(sessions.iter().map(|s| s.session.id.clone()));
        claimed_procs.extend(procs.iter().map(|p| p.name.clone()));
        apps.push(known_app(i, player, integ, &procs, &sessions));
    }

    // Aplicativos fora do catálogo que mostram sinais de serem fontes de mídia.
    let mut others: Vec<AppCompat> = Vec::new();
    for s in i.sessions.iter().filter(|s| !claimed_sessions.contains(&s.session.id)) {
        if others.iter().any(|a| a.id == s.session.app_id) {
            continue;
        }
        let sessions: Vec<&MediaSnapshot> = i.sessions.iter().filter(|x| x.session.app_id == s.session.app_id).collect();
        let proc = i.discovery.processes.iter().find(|p| {
            let id = s.session.app_id.to_ascii_lowercase();
            id.contains(&p.name) && p.name.len() >= 3
        });
        if let Some(p) = proc {
            claimed_procs.insert(p.name.clone());
        }
        others.push(unknown_with_sessions(i, &s.session.app_id, &s.session.player_name, proc, &sessions));
    }
    for p in &i.discovery.processes {
        if claimed_procs.contains(&p.name) {
            continue;
        }
        let installed = i.discovery.installed.iter().find(|a| a.exec == p.name);
        let media_like = installed.is_some_and(|a| a.media_like);
        if !(p.audio_active || media_like) {
            continue;
        }
        let name = installed.map(|a| a.name.clone()).unwrap_or_else(|| p.name.clone());
        others.push(unknown_running(i, p, name));
    }
    others.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps.extend(others);

    // Relevantes primeiro: com sessão, depois em execução, depois o resto (ordem estável).
    apps.sort_by_key(|a| (std::cmp::Reverse(a.sessions > 0), std::cmp::Reverse(a.running), !a.known));

    let problems = apps.iter().filter_map(problem_of).collect();
    CompatReport {
        os: i.os.into(),
        checked_at: timestamp(SystemTime::now()),
        knowledge_reviewed: i.kb.reviewed.clone(),
        apps,
        problems,
        discovery_limits: i.discovery.limits.clone(),
    }
}

fn observed(sessions: &[&MediaSnapshot]) -> Option<ObservedCapabilities> {
    if sessions.is_empty() {
        return None;
    }
    let any = |f: &dyn Fn(&MediaSnapshot) -> bool| sessions.iter().any(|s| f(s));
    Some(ObservedCapabilities {
        title: any(&|s| s.track.title.is_some()),
        artist: any(&|s| s.track.artist.is_some()),
        album: any(&|s| s.track.album.is_some()),
        cover: any(&|s| s.artwork.is_some()),
        playback_state: true,
        position: any(&|s| s.position_ms.is_some()),
        duration: any(&|s| s.track.duration_ms.is_some()),
        track_id: any(&|s| s.track.id.is_some()),
    })
}

fn path_string(p: Option<&PathBuf>) -> Option<String> {
    p.map(|p| p.to_string_lossy().into_owned())
}

fn known_app(i: &Inputs<'_>, player: &Player, integ: &Integration, procs: &[&Proc], sessions: &[&MediaSnapshot]) -> AppCompat {
    // Uma sessão ativa prova que o app está aberto, mesmo que o nome do processo
    // seja diferente do catálogo (pacotes, wrappers, navegadores com vários processos).
    let running = !procs.is_empty() || !sessions.is_empty();
    let exe = procs.iter().find_map(|p| p.exe.as_ref());
    let mut evidence = vec![Evidence { kind: "documented", confirmed: false, detail: Some(integ.method.clone()) }];
    if running {
        evidence.push(Evidence { kind: "process_running", confirmed: true, detail: None });
    }

    // Requisitos verificáveis (plugins) e o resultado da verificação.
    let requirements: Vec<(RequirementState, ProbeResult)> = integ
        .requires
        .iter()
        .map(|r| {
            let result = match &r.probe {
                Some(spec) if running => i.probe.run(spec, exe.map(PathBuf::as_path)),
                Some(_) => ProbeResult::Unknown,
                None => ProbeResult::Unknown,
            };
            (requirement_state(r, &result), result)
        })
        .collect();

    let observed = observed(sessions);
    let mut steps: Vec<&'static str> = Vec::new();
    let (status, reason);

    if !sessions.is_empty() {
        evidence.push(Evidence { kind: "session_observed", confirmed: true, detail: Some(i.os.into()) });
        let full = observed.as_ref().is_some_and(|o| o.title && o.artist);
        status = if full { CompatStatus::Supported } else { CompatStatus::PartialSupport };
        reason = if full { "session_observed" } else { "partial_metadata" };
        if !full {
            steps.push("start_playback");
        }
    } else if !i.adapter_exists {
        evidence.push(Evidence { kind: "adapter_unavailable", confirmed: true, detail: None });
        status = CompatStatus::NotTested;
        reason = "adapter_missing";
    } else if !i.adapter_connected {
        evidence.push(Evidence { kind: "adapter_unavailable", confirmed: true, detail: None });
        status = CompatStatus::NotTested;
        reason = "source_not_connected";
    } else if integ.requires.iter().any(|r| r.kind == "plugin") && running {
        let plugin = requirements.iter().find(|(r, _)| r.kind == "plugin");
        match plugin.map(|(_, res)| res) {
            Some(ProbeResult::NotFound) => {
                evidence.push(Evidence { kind: "plugin_not_found", confirmed: true, detail: plugin.map(|(r, _)| r.name.clone()) });
                evidence.push(Evidence { kind: "no_session", confirmed: true, detail: None });
                status = CompatStatus::MissingPlugin;
                reason = "plugin_not_found";
                steps.extend(["install_plugin", "enable_plugin", "restart_player", "recheck"]);
            }
            Some(ProbeResult::Found(path)) => {
                evidence.push(Evidence { kind: "plugin_found", confirmed: true, detail: Some(path.to_string_lossy().into_owned()) });
                status = CompatStatus::NotTested;
                reason = "plugin_found_no_session";
                steps.extend(["start_playback", "recheck"]);
            }
            _ => {
                evidence.push(Evidence { kind: "plugin_unknown", confirmed: false, detail: None });
                status = CompatStatus::SupportedWithConfiguration;
                reason = "plugin_required_unknown";
                steps.extend(["check_documentation", "recheck"]);
            }
        }
    } else if running {
        evidence.push(Evidence { kind: "no_session", confirmed: true, detail: None });
        status = CompatStatus::NotTested;
        reason = "no_session_now";
        steps.extend(["start_playback"]);
    } else {
        status = CompatStatus::NotTested;
        reason = "not_running";
    }

    AppCompat {
        id: player.id.clone(),
        name: player.name.clone(),
        known: true,
        running,
        exe_path: path_string(exe),
        method: Some(integ.method.clone()),
        level: Some(integ.level),
        status,
        reason,
        evidence,
        requirements: requirements.into_iter().map(|(r, _)| r).collect(),
        observed,
        limitations: integ.limitations.clone(),
        steps,
        docs_url: integ.requires.iter().find_map(|r| r.url.clone()),
        sessions: sessions.len(),
    }
}

fn requirement_state(r: &Requirement, result: &ProbeResult) -> RequirementState {
    RequirementState {
        kind: r.kind.clone(),
        name: r.name.clone(),
        url: r.url.clone(),
        satisfied: match result {
            ProbeResult::Found(_) => Some(true),
            ProbeResult::NotFound => Some(false),
            ProbeResult::Unknown => None,
        },
    }
}

fn unknown_with_sessions(i: &Inputs<'_>, app_id: &str, name: &str, proc: Option<&Proc>, sessions: &[&MediaSnapshot]) -> AppCompat {
    let observed = observed(sessions);
    let full = observed.as_ref().is_some_and(|o| o.title && o.artist);
    let method = crate::media::adapters::available().first().map(|a| a.method.to_owned());
    AppCompat {
        id: app_id.to_owned(),
        name: name.to_owned(),
        known: false,
        running: proc.is_some(),
        exe_path: path_string(proc.and_then(|p| p.exe.as_ref())),
        method,
        level: Some(1),
        status: if full { CompatStatus::Supported } else { CompatStatus::PartialSupport },
        reason: if full { "session_observed" } else { "partial_metadata" },
        evidence: vec![Evidence { kind: "session_observed", confirmed: true, detail: Some(i.os.into()) }],
        requirements: Vec::new(),
        observed,
        limitations: Vec::new(),
        steps: if full { vec![] } else { vec!["start_playback"] },
        docs_url: None,
        sessions: sessions.len(),
    }
}

fn unknown_running(i: &Inputs<'_>, p: &Proc, name: String) -> AppCompat {
    let mut evidence = vec![Evidence { kind: "process_running", confirmed: true, detail: None }];
    if p.audio_active {
        evidence.push(Evidence { kind: "audio_activity", confirmed: true, detail: None });
    }
    evidence.push(Evidence { kind: "no_session", confirmed: true, detail: None });
    let (reason, steps): (&'static str, Vec<&'static str>) = if !i.adapter_connected {
        ("source_not_connected", vec![])
    } else if p.audio_active {
        ("audio_without_session", vec!["check_documentation", "recheck"])
    } else {
        ("unknown_media_app", vec!["start_playback", "check_documentation"])
    };
    AppCompat {
        id: p.name.clone(),
        name,
        known: false,
        running: true,
        exe_path: path_string(p.exe.as_ref()),
        method: None,
        level: None,
        // Sem sessão não é "incompatível": ainda não foi investigado a fundo.
        status: CompatStatus::NotTested,
        reason,
        evidence,
        requirements: Vec::new(),
        observed: None,
        limitations: Vec::new(),
        steps,
        docs_url: None,
        sessions: 0,
    }
}

fn problem_of(a: &AppCompat) -> Option<Problem> {
    let confirmed = a.evidence.iter().any(|e| matches!(e.kind, "plugin_not_found") && e.confirmed);
    match a.status {
        // Só alerta quando o app está aberto E existe um impedimento concreto.
        CompatStatus::MissingPlugin | CompatStatus::MissingDependency | CompatStatus::PermissionRequired if a.running => {
            Some(Problem { app_id: a.id.clone(), app_name: a.name.clone(), severity: "blocking", reason: a.reason, confirmed })
        }
        CompatStatus::SupportedWithConfiguration if a.running => {
            Some(Problem { app_id: a.id.clone(), app_name: a.name.clone(), severity: "info", reason: a.reason, confirmed: false })
        }
        CompatStatus::NotTested if a.reason == "audio_without_session" => {
            Some(Problem { app_id: a.id.clone(), app_name: a.name.clone(), severity: "info", reason: a.reason, confirmed: false })
        }
        _ => None,
    }
}

/// Mascara a pasta do usuário nos caminhos (para diagnósticos exportados).
pub fn redact_path(path: &str) -> String {
    match probe::home().and_then(|h| h.to_str().map(str::to_owned)) {
        Some(home) if !home.is_empty() && path.starts_with(&home) => format!("~{}", &path[home.len()..]),
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests;
