//! Compatibility Database: catálogo local (embutido no executável) de
//! mecanismos de integração, requisitos e limitações **documentados**.
//! Ele orienta a investigação; não prova compatibilidade.

use serde::{Deserialize, Serialize};

const EMBEDDED: &str = include_str!("../../knowledge/players.json");

#[derive(Debug, Clone, Deserialize)]
pub struct Knowledge {
    #[allow(dead_code)]
    pub schema: u32,
    pub reviewed: String,
    pub players: Vec<Player>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Player {
    pub id: String,
    pub name: String,
    #[serde(rename = "match")]
    pub matcher: Matcher,
    pub integrations: Vec<Integration>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Matcher {
    /// Nomes de processo (minúsculos, sem `.exe`).
    #[serde(default)]
    pub processes: Vec<String>,
    /// Trechos (minúsculos) do identificador de aplicativo/sessão.
    #[serde(default)]
    pub app_ids: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Integration {
    pub os: String,
    pub method: String,
    /// Nível da hierarquia da seção 3.5 (1 = nativo do sistema … 5 = experimental).
    pub level: u8,
    #[serde(default)]
    pub requires: Vec<Requirement>,
    /// Chaves de tradução (`compat.limit.<chave>`).
    #[serde(default)]
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Requirement {
    /// `plugin`, `dependency` ou `permission`.
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub probe: Option<ProbeSpec>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProbeSpec {
    /// Procura arquivos dentro de pastas relativas à pasta do executável do player.
    FileGlobNearExe { dirs: Vec<String>, pattern: String },
    /// Procura arquivos em pastas absolutas (`~` = pasta do usuário).
    FileGlobInDirs { dirs: Vec<String>, pattern: String },
}

impl Knowledge {
    pub fn embedded() -> Self {
        serde_json::from_str(EMBEDDED).expect("knowledge/players.json inválido (verificado nos testes)")
    }

    /// Só endereços que constam no catálogo podem ser abertos pela interface.
    pub fn is_known_url(&self, url: &str) -> bool {
        self.players.iter().flat_map(|p| &p.integrations).flat_map(|i| &i.requires).any(|r| r.url.as_deref() == Some(url))
    }

    pub fn players_for<'a>(&'a self, os: &'a str) -> impl Iterator<Item = (&'a Player, &'a Integration)> + 'a {
        self.players.iter().filter_map(move |p| p.integrations.iter().find(|i| i.os == os).map(|i| (p, i)))
    }
}

impl Player {
    pub fn matches_process(&self, name: &str) -> bool {
        self.matcher.processes.iter().any(|p| p == name)
    }

    pub fn matches_app_id(&self, app_id: &str) -> bool {
        let id = app_id.to_ascii_lowercase();
        self.matcher.app_ids.iter().any(|a| id.contains(a.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_knowledge_is_valid_and_consistent() {
        let kb = Knowledge::embedded();
        assert!(!kb.players.is_empty());
        let mut ids = std::collections::HashSet::new();
        for p in &kb.players {
            assert!(ids.insert(p.id.clone()), "id duplicado: {}", p.id);
            assert!(!p.integrations.is_empty());
            for i in &p.integrations {
                assert!(["windows", "linux", "macos"].contains(&i.os.as_str()), "os inválido em {}", p.id);
                assert!((1..=5).contains(&i.level));
                // Nunca marcar nada como validado pelo Ornidget dentro da base.
                for r in &i.requires {
                    assert!(["plugin", "dependency", "permission"].contains(&r.kind.as_str()));
                }
            }
        }
        // O exemplo da especificação: VLC no Windows depende de plugin comunitário.
        let (vlc, int) = kb.players_for("windows").find(|(p, _)| p.id == "vlc").unwrap();
        assert_eq!(int.level, 4);
        assert_eq!(int.requires[0].name, "vlc-win10smtc");
        assert!(vlc.matches_process("vlc"));
    }

    #[test]
    fn matching_is_case_insensitive_for_app_ids() {
        let kb = Knowledge::embedded();
        let spotify = kb.players.iter().find(|p| p.id == "spotify").unwrap();
        assert!(spotify.matches_app_id("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
        assert!(!spotify.matches_app_id("org.mpris.MediaPlayer2.vlc"));
    }
}
