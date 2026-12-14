//! Adaptador Linux: MPRIS via D-Bus.
//!
//! Detecta todos os players `org.mpris.MediaPlayer2.*` ao mesmo tempo. Reage a
//! sinais do D-Bus (entrada/saída de players, mudança de propriedades, seek);
//! uma releitura leve a cada poucos segundos cobre players que não emitem
//! todos os sinais.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use futures_util::future::join_all;
use futures_util::StreamExt;
use zbus::zvariant::{OwnedValue, Value};
use zbus::{message::Type as MsgType, Connection, MatchRule, MessageStream};

use super::model::{AdapterEvent, Artwork, MediaSnapshot, PlaybackStatus, SessionInfo, SourceState, TrackInfo};

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";
const ROOT_IFACE: &str = "org.mpris.MediaPlayer2";
const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";

const POLL_ACTIVE: Duration = Duration::from_secs(2);
const POLL_IDLE: Duration = Duration::from_secs(5);
const DEBOUNCE: Duration = Duration::from_millis(80);
const RETRY: Duration = Duration::from_secs(10);
/// Um player travado não pode atrasar a leitura dos demais.
const CALL_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_ART_BYTES: u64 = 8 * 1024 * 1024;

/// Executa o adaptador até a tarefa ser cancelada.
pub async fn run(emit: impl Fn(AdapterEvent) + Send + Sync + 'static) {
    loop {
        emit(AdapterEvent::Source(SourceState::Connecting));
        match session(&emit).await {
            Ok(()) => {}
            Err(err) => {
                log::warn!("MPRIS indisponível: {err}");
                crate::diagnostics::record(format!("MPRIS: {err}"));
                emit(AdapterEvent::Source(SourceState::Error(err.to_string())));
            }
        }
        tokio::time::sleep(RETRY).await;
    }
}

async fn session(emit: &(impl Fn(AdapterEvent) + Send + Sync)) -> zbus::Result<()> {
    let conn = Connection::session().await?;
    let rule = |iface: &str, member: &str, path: Option<&str>| -> zbus::Result<MatchRule<'static>> {
        let mut b = MatchRule::builder().msg_type(MsgType::Signal).interface(iface.to_owned())?.member(member.to_owned())?;
        if let Some(p) = path {
            b = b.path(p.to_owned())?;
        }
        Ok(b.build())
    };
    // Entrada/saída de players, mudança de propriedades e seeks.
    let owner = MatchRule::builder()
        .msg_type(MsgType::Signal)
        .sender("org.freedesktop.DBus")?
        .interface("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg0ns("org.mpris.MediaPlayer2")?
        .build();
    let mut s_owner = MessageStream::for_match_rule(owner, &conn, Some(32)).await?;
    let mut s_props =
        MessageStream::for_match_rule(rule("org.freedesktop.DBus.Properties", "PropertiesChanged", Some(OBJECT_PATH))?, &conn, Some(64))
            .await?;
    let mut s_seek = MessageStream::for_match_rule(rule(PLAYER_IFACE, "Seeked", None)?, &conn, Some(32)).await?;

    log::info!("MPRIS conectado");
    emit(AdapterEvent::Source(SourceState::Connected));

    let mut art = ArtCache::default();
    let mut last: Option<Vec<MediaSnapshot>> = None;
    loop {
        let sessions = read_all(&conn, &mut art).await?;
        if last.as_ref() != Some(&sessions) {
            emit(AdapterEvent::Sessions(sessions.clone()));
            last = Some(sessions);
        }
        let any_playing = last.as_ref().is_some_and(|v| v.iter().any(|s| s.status == PlaybackStatus::Playing));
        let wait = if any_playing { POLL_ACTIVE } else { POLL_IDLE };
        tokio::select! {
            m = s_owner.next() => { if m.is_none() { return Ok(()); } }
            m = s_props.next() => { if m.is_none() { return Ok(()); } }
            m = s_seek.next() => { if m.is_none() { return Ok(()); } }
            _ = tokio::time::sleep(wait) => {}
        }
        tokio::time::sleep(DEBOUNCE).await;
    }
}

async fn read_all(conn: &Connection, art: &mut ArtCache) -> zbus::Result<Vec<MediaSnapshot>> {
    let dbus = zbus::fdo::DBusProxy::new(conn).await?;
    let mut names: Vec<String> =
        dbus.list_names().await?.into_iter().map(|n| n.to_string()).filter(|n| n.starts_with(PREFIX)).collect();
    names.sort();

    let reads = names.iter().map(|name| async move {
        match tokio::time::timeout(CALL_TIMEOUT, read_player(conn, name)).await {
            Ok(Ok(parsed)) => parsed.map(|p| (name.clone(), p)),
            Ok(Err(err)) => {
                log::debug!("player MPRIS ignorado ({name}): {err}");
                None
            }
            Err(_) => {
                log::debug!("player MPRIS não respondeu: {name}");
                None
            }
        }
    });
    let mut out = Vec::new();
    let mut alive = Vec::new();
    for (name, parsed) in join_all(reads).await.into_iter().flatten() {
        alive.push(name.clone());
        out.push(parsed.into_snapshot(&name, art));
    }
    art.retain(&alive);
    Ok(out)
}

/// Dados lidos do player, antes de resolver a capa.
struct Parsed {
    identity: Option<String>,
    status: PlaybackStatus,
    track: TrackInfo,
    position_ms: Option<u64>,
    art_url: Option<String>,
}

async fn read_player(conn: &Connection, name: &str) -> zbus::Result<Option<Parsed>> {
    let props = zbus::fdo::PropertiesProxy::builder(conn).destination(name.to_owned())?.path(OBJECT_PATH)?.build().await?;
    let all = props.get_all(PLAYER_IFACE.try_into()?).await?;
    let identity = props
        .get(ROOT_IFACE.try_into()?, "Identity")
        .await
        .ok()
        .and_then(|v| if let Value::Str(s) = &*v { Some(s.to_string()) } else { None })
        .filter(|s| !s.trim().is_empty());
    Ok(parse(&all, identity))
}

fn parse(all: &HashMap<String, OwnedValue>, identity: Option<String>) -> Option<Parsed> {
    let status = match all.get("PlaybackStatus").and_then(as_str)?.as_str() {
        "Playing" => PlaybackStatus::Playing,
        "Paused" => PlaybackStatus::Paused,
        _ => PlaybackStatus::Stopped,
    };
    let md: HashMap<String, OwnedValue> =
        all.get("Metadata").and_then(|v| v.try_clone().ok()).and_then(|v| HashMap::try_from(v).ok()).unwrap_or_default();

    let title = md.get("xesam:title").and_then(as_str).and_then(non_empty);
    let artists = md.get("xesam:artist").map(as_string_list).filter(|v| !v.is_empty());
    let album = md.get("xesam:album").and_then(as_str).and_then(non_empty);
    let duration_ms = md.get("mpris:length").and_then(as_micros).map(|us| us / 1000).filter(|ms| *ms > 0);
    let id = md
        .get("mpris:trackid")
        .and_then(|v| match &**v {
            Value::ObjectPath(p) => Some(p.to_string()),
            Value::Str(s) => Some(s.to_string()),
            _ => None,
        })
        .filter(|s| !s.ends_with("/TrackList/NoTrack"));
    let art_url = md.get("mpris:artUrl").and_then(as_str).and_then(non_empty);

    // Sem faixa nenhuma e parado: não há mídia.
    if title.is_none() && artists.is_none() && album.is_none() && status == PlaybackStatus::Stopped {
        return None;
    }
    let position_ms = all.get("Position").and_then(as_micros).map(|us| us / 1000);
    Some(Parsed {
        identity,
        status,
        track: TrackInfo { id, title, artist: artists.as_ref().map(|a| a.join(", ")), artists, album, duration_ms },
        position_ms,
        art_url,
    })
}

fn as_str(v: &OwnedValue) -> Option<String> {
    if let Value::Str(s) = &**v {
        Some(s.to_string())
    } else {
        None
    }
}

/// D-Bus garante UTF-8; aqui só se removem NULs, controles e espaços das pontas.
fn non_empty(s: String) -> Option<String> {
    crate::text::sanitize(&s)
}

/// Aceita lista de strings (padrão) ou uma string única (players fora do padrão).
fn as_string_list(v: &OwnedValue) -> Vec<String> {
    match &**v {
        Value::Array(a) => a
            .iter()
            .filter_map(|item| if let Value::Str(s) = item { non_empty(s.to_string()) } else { None })
            .collect(),
        Value::Str(s) => non_empty(s.to_string()).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// Microssegundos; players divergem entre i64 e u64.
fn as_micros(v: &OwnedValue) -> Option<u64> {
    match &**v {
        Value::I64(n) => u64::try_from(*n).ok(),
        Value::U64(n) => Some(*n),
        Value::I32(n) => u64::try_from(*n).ok(),
        Value::U32(n) => Some(u64::from(*n)),
        _ => None,
    }
}

impl Parsed {
    fn into_snapshot(self, bus_name: &str, art: &mut ArtCache) -> MediaSnapshot {
        let app_id = app_id(bus_name);
        let artwork = art.resolve(bus_name, &self.track, self.art_url.as_deref());
        let player_name = self.identity.clone().unwrap_or_else(|| app_id.clone());
        let artists = self.track.artists.iter().flatten().map(String::as_str);
        crate::text::check_fields(
            &player_name,
            [self.track.title.as_deref(), self.track.album.as_deref()].into_iter().chain(artists.map(Some)),
        );
        MediaSnapshot {
            session: SessionInfo {
                id: bus_name.to_owned(),
                player_id: app_id.to_ascii_lowercase(),
                player_name,
                app_id,
            },
            status: self.status,
            track: self.track,
            position_ms: self.position_ms,
            position_updated_at: self.position_ms.map(|_| SystemTime::now()),
            artwork,
        }
    }
}

/// `org.mpris.MediaPlayer2.firefox.instance_1_23` → `firefox`.
pub fn app_id(bus_name: &str) -> String {
    let rest = bus_name.strip_prefix(PREFIX).unwrap_or(bus_name);
    match rest.find(".instance") {
        Some(i) => rest[..i].to_owned(),
        None => rest.to_owned(),
    }
}

/// Capas por player; só relê quando a faixa ou a URL mudam.
#[derive(Default)]
struct ArtCache(HashMap<String, (u64, Option<Artwork>)>);

impl ArtCache {
    fn retain(&mut self, alive: &[String]) {
        self.0.retain(|k, _| alive.contains(k));
    }

    fn resolve(&mut self, bus_name: &str, track: &TrackInfo, url: Option<&str>) -> Option<Artwork> {
        let url = url?;
        let mut h = DefaultHasher::new();
        (track, url).hash(&mut h);
        let key = h.finish();
        if let Some((k, art)) = self.0.get(bus_name) {
            if *k == key {
                return art.clone();
            }
        }
        let art = load_artwork(url);
        self.0.insert(bus_name.to_owned(), (key, art.clone()));
        art
    }
}

fn load_artwork(url: &str) -> Option<Artwork> {
    if url.starts_with("http://") || url.starts_with("https://") {
        let mut h = DefaultHasher::new();
        url.hash(&mut h);
        return Some(Artwork::Remote { url: url.to_owned(), etag: format!("{:016x}", h.finish()) });
    }
    let encoded = url.strip_prefix("file://")?;
    let path = percent_encoding::percent_decode_str(encoded).decode_utf8().ok()?.into_owned();
    // O caminho vem do player. Só é lido se for um arquivo comum, pequeno e
    // cujos bytes sejam realmente uma imagem; o caminho nunca é exposto.
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_ART_BYTES {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    let mime_type = crate::media::sniff_image(&bytes)?;
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    Some(Artwork::Bytes { bytes: Arc::from(bytes), mime_type, etag: format!("{:016x}", h.finish()) })
}

#[cfg(test)]
mod tests;
