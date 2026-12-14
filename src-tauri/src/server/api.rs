//! Contratos públicos da API v1 (documentados em docs/api.md).
//!
//! - `/api/v1/playing` e o evento Socket.IO `state-update`: contrato simples e
//!   compatível com o overlay existente (`PlayingDto`).
//! - `/api/v1/state`: estado normalizado complementar (`StateDto`).
//! - `/api/v1/status`: diagnóstico operacional completo (`StatusDto`).

use std::time::SystemTime;

use serde::Serialize;
use time::OffsetDateTime;

use crate::media::model::{Artwork, MediaSnapshot, SourceState};
use crate::media::state::HubState;

pub const API_VERSION: u32 = 1;

// ── /api/v1/playing ─────────────────────────────────────────

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PlayingDto {
    /// Identificador do player (`spotify`, `chrome`…) ou `null` sem mídia.
    pub source: Option<String>,
    pub is_playing: bool,
    /// Posição em segundos, estimada no momento da resposta.
    pub progress: f64,
    pub track: Option<PlayingTrack>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PlayingTrack {
    pub id: Option<String>,
    pub name: Option<String>,
    /// Mesmo valor de `name` (compatibilidade).
    pub title: Option<String>,
    pub artist: Option<String>,
    pub artists: Option<Vec<String>>,
    /// Segundos.
    pub duration: Option<f64>,
    pub album: PlayingAlbum,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PlayingAlbum {
    pub name: Option<String>,
    pub image: Option<String>,
}

fn secs(ms: u64) -> f64 {
    ms as f64 / 1000.0
}

pub fn playing(hub: &HubState, base_url: &str) -> PlayingDto {
    let now = SystemTime::now();
    let Some(m) = hub.media.as_ref() else {
        return PlayingDto { source: None, is_playing: false, progress: 0.0, track: None };
    };
    PlayingDto {
        source: Some(m.session.player_id.clone()),
        is_playing: m.status == crate::media::model::PlaybackStatus::Playing,
        progress: m.estimated_position_ms(now).map(secs).unwrap_or(0.0),
        track: Some(PlayingTrack {
            id: m.track.id.clone(),
            name: m.track.title.clone(),
            title: m.track.title.clone(),
            artist: m.track.artist.clone(),
            artists: m.track.artists.clone(),
            duration: m.track.duration_ms.map(secs),
            album: PlayingAlbum { name: m.track.album.clone(), image: m.artwork.as_ref().map(|a| cover_url(base_url, a)) },
        }),
    }
}

fn cover_url(base_url: &str, art: &Artwork) -> String {
    // `v` muda a cada capa nova, o que invalida o cache do navegador/OBS.
    format!("{base_url}/covers/current?v={}", art.etag())
}

// ── /api/v1/state ───────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateDto {
    pub api_version: u32,
    /// A fonte de mídia (adaptador do sistema) está funcionando.
    pub connected: bool,
    pub has_media: bool,
    /// `playing`, `paused`, `stopped` ou `none`.
    pub status: &'static str,
    pub updated_at: String,
    pub source: SourceDto,
    pub selection: SelectionDto,
    /// Sessão selecionada.
    pub session: Option<SessionDto>,
    pub track: Option<TrackDto>,
    /// Todas as sessões detectadas (a selecionada marcada).
    pub sessions: Vec<SessionDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceDto {
    pub id: &'static str,
    pub name: &'static str,
    pub platform: &'static str,
    pub adapter: Option<&'static str>,
    pub state: &'static str,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionDto {
    pub selected_session_id: Option<String>,
    pub reason: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDto {
    pub id: String,
    pub app_id: String,
    pub player_id: String,
    pub player_name: String,
    pub status: &'static str,
    pub has_metadata: bool,
    pub selected: bool,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub kind: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackDto {
    pub title: Option<String>,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub artwork: Option<ArtworkDto>,
    pub duration_ms: Option<u64>,
    /// Última posição confirmada pela fonte...
    pub position_ms: Option<u64>,
    /// ...no instante indicado aqui.
    pub position_updated_at: Option<String>,
    /// Estimativa para o momento da resposta (interpolada se tocando).
    pub estimated_position_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkDto {
    pub url: String,
    pub mime_type: Option<&'static str>,
}

fn session_dto(m: &MediaSnapshot, selected: bool) -> SessionDto {
    SessionDto {
        id: m.session.id.clone(),
        app_id: m.session.app_id.clone(),
        player_id: m.session.player_id.clone(),
        player_name: m.session.player_name.clone(),
        status: m.status.as_str(),
        has_metadata: m.has_metadata(),
        selected,
        title: m.track.title.clone(),
        artist: m.track.artist.clone(),
        kind: "local",
    }
}

pub fn state(hub: &HubState, base_url: &str) -> StateDto {
    let now = SystemTime::now();
    let media = hub.media.as_ref();
    let selected = hub.selected_session_id.as_deref();
    StateDto {
        api_version: API_VERSION,
        connected: hub.source == SourceState::Connected,
        has_media: media.is_some(),
        status: media.map(|m| m.status.as_str()).unwrap_or("none"),
        updated_at: timestamp(hub.updated_at),
        source: SourceDto {
            id: "local",
            name: "Local device",
            platform: hub.platform,
            adapter: hub.adapter,
            state: hub.source.as_str(),
            error: if let SourceState::Error(e) = &hub.source { Some(e.clone()) } else { None },
        },
        selection: SelectionDto { selected_session_id: hub.selected_session_id.clone(), reason: hub.selection_reason.as_str() },
        session: media.map(|m| session_dto(m, true)),
        track: media.map(|m| TrackDto {
            title: m.track.title.clone(),
            // O texto da fonte é preservado quando ela não separa os artistas.
            artists: m.track.artists.clone().or_else(|| m.track.artist.clone().map(|a| vec![a])).unwrap_or_default(),
            album: m.track.album.clone(),
            artwork: m.artwork.as_ref().map(|a| ArtworkDto { url: cover_url(base_url, a), mime_type: a.mime_type() }),
            duration_ms: m.track.duration_ms,
            position_ms: m.position_ms,
            position_updated_at: m.position_updated_at.map(timestamp),
            estimated_position_ms: m.estimated_position_ms(now),
        }),
        sessions: hub.sessions.iter().map(|s| session_dto(s, Some(s.session.id.as_str()) == selected)).collect(),
    }
}

// ── /api/v1/status ──────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientDto {
    pub id: String,
    pub remote_addr: Option<String>,
    pub origin: Option<String>,
    pub user_agent: Option<String>,
    /// Identificação amigável deduzida do User-Agent; `null` se desconhecida.
    pub client: Option<&'static str>,
    pub connected_at: String,
    pub connected_for_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticDto {
    pub at: String,
    pub message: String,
}

pub fn timestamp(t: SystemTime) -> String {
    let dt = OffsetDateTime::from(t);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        dt.year(),
        dt.month() as u8,
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second(),
        dt.millisecond()
    )
}

/// Deduz o cliente pelo User-Agent. Só devolve nomes que o próprio UA declara;
/// na dúvida, `None` (a interface mostra "Desconhecido").
pub fn friendly_client(user_agent: Option<&str>) -> Option<&'static str> {
    let ua = user_agent?;
    let has = |s: &str| ua.contains(s);
    if has("OBS/") {
        Some("OBS Studio")
    } else if has("Edg/") || has("EdgA/") {
        Some("Microsoft Edge")
    } else if has("OPR/") || has("Opera") {
        Some("Opera")
    } else if has("Vivaldi/") {
        Some("Vivaldi")
    } else if has("Firefox/") {
        Some("Firefox")
    } else if has("Chrome/") || has("Chromium/") {
        Some("Chrome/Chromium")
    } else if has("Safari/") {
        Some("Safari")
    } else if has("node") {
        Some("Node.js")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn formats_timestamp() {
        let t = UNIX_EPOCH + Duration::from_millis(1_781_121_600_123);
        assert_eq!(timestamp(t), "2026-06-10T20:00:00.123Z");
    }

    #[test]
    fn recognizes_clients_without_guessing() {
        assert_eq!(friendly_client(Some("Mozilla/5.0 ... Chrome/126 Safari/537 OBS/30.2.0")), Some("OBS Studio"));
        assert_eq!(friendly_client(Some("Mozilla/5.0 Chrome/126 Safari/537.36 Edg/126.0")), Some("Microsoft Edge"));
        assert_eq!(friendly_client(Some("curl/8.0")), None);
        assert_eq!(friendly_client(None), None);
    }
}
