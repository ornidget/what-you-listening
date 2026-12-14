//! Modelo interno de mídia, independente do sistema operacional.
//! Os adaptadores produzem a lista de sessões (`MediaSnapshot`); o seletor
//! escolhe uma; o servidor converte para os contratos públicos (`server/api.rs`).

use std::sync::Arc;
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackStatus {
    Playing,
    Paused,
    Stopped,
}

impl PlaybackStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Playing => "playing",
            Self::Paused => "paused",
            Self::Stopped => "stopped",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInfo {
    /// Identifica a sessão enquanto ela existir (ex.: AUMID#0, nome no D-Bus).
    pub id: String,
    /// Identificador estável do aplicativo, usado em prioridades e exclusões
    /// (AppUserModelId no Windows, nome MPRIS sem o sufixo de instância no Linux).
    pub app_id: String,
    /// Identificador curto do player para o overlay (`spotify`, `chrome`…).
    pub player_id: String,
    pub player_name: String,
}

/// Metadados exatamente como a fonte informou. Campos ausentes ficam `None`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TrackInfo {
    /// Identificador original da faixa, se a fonte fornecer (ex.: `mpris:trackid`).
    pub id: Option<String>,
    pub title: Option<String>,
    /// Texto de artista no formato da fonte (o overlay usa este campo).
    pub artist: Option<String>,
    /// Artistas individuais, somente quando a fonte os separa (MPRIS).
    /// O GSMTC entrega um único texto, então aqui fica `None`.
    pub artists: Option<Vec<String>>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
}

/// Capa original da fonte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Artwork {
    /// Bytes entregues pela fonte, sem recodificação.
    Bytes { bytes: Arc<[u8]>, mime_type: &'static str, etag: String },
    /// URL http(s) publicada pela própria fonte (ex.: MPRIS `mpris:artUrl`).
    /// O endpoint redireciona para ela; nenhuma imagem externa é buscada.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Remote { url: String, etag: String },
}

impl Artwork {
    pub fn etag(&self) -> &str {
        match self {
            Self::Bytes { etag, .. } | Self::Remote { etag, .. } => etag,
        }
    }

    pub fn mime_type(&self) -> Option<&'static str> {
        match self {
            Self::Bytes { mime_type, .. } => Some(mime_type),
            Self::Remote { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MediaSnapshot {
    pub session: SessionInfo,
    pub status: PlaybackStatus,
    pub track: TrackInfo,
    /// Posição confirmada pela fonte no instante `position_updated_at`.
    pub position_ms: Option<u64>,
    pub position_updated_at: Option<SystemTime>,
    pub artwork: Option<Artwork>,
}

impl MediaSnapshot {
    /// Mesma sessão e mesmos metadados = mesma faixa.
    pub fn same_track(&self, other: &MediaSnapshot) -> bool {
        self.session.id == other.session.id && self.track == other.track
    }

    pub fn has_metadata(&self) -> bool {
        self.track.title.is_some() || self.track.artist.is_some()
    }

    /// Posição estimada para `now`, interpolando quando está tocando.
    pub fn estimated_position_ms(&self, now: SystemTime) -> Option<u64> {
        let base = self.position_ms?;
        let mut pos = base;
        if self.status == PlaybackStatus::Playing {
            if let Some(at) = self.position_updated_at {
                let elapsed = now.duration_since(at).unwrap_or_default().as_millis() as u64;
                pos = base.saturating_add(elapsed);
            }
        }
        Some(match self.track.duration_ms {
            Some(d) if d > 0 => pos.min(d),
            _ => pos,
        })
    }
}

/// Estado do adaptador de mídia (a fonte local).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceState {
    Connecting,
    Connected,
    /// A integração do sistema existe mas falhou; a mensagem é diagnóstica.
    Error(String),
    /// Não há adaptador para esta plataforma nesta versão.
    #[cfg_attr(any(windows, target_os = "linux"), allow(dead_code))]
    NotSupported,
}

impl SourceState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Connecting => "connecting",
            Self::Connected => "connected",
            Self::Error(_) => "connection_error",
            Self::NotSupported => "not_supported",
        }
    }
}

/// Mensagens do adaptador para o gerenciador de estado.
#[derive(Debug, Clone)]
pub enum AdapterEvent {
    Source(SourceState),
    /// Todas as sessões detectadas agora (lista vazia = nenhuma).
    Sessions(Vec<MediaSnapshot>),
}
