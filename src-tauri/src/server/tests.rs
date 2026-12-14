//! Testes do servidor real: socket TCP de verdade, sem mocks de rede.
//! O teste de compatibilidade usa o `socket.io-client` oficial (via Node).

use std::net::TcpListener as StdListener;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::process::Command;

use super::ServerManager;
use crate::compat::CompatService;
use crate::media::model::{AdapterEvent, Artwork, MediaSnapshot, PlaybackStatus, SessionInfo, SourceState, TrackInfo};
use crate::media::state::MediaHub;
use crate::settings::{AppRef, EndpointSettings, SelectionMode, SelectionSettings};

fn free_port() -> u16 {
    StdListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

async fn server() -> (Arc<ServerManager>, Arc<MediaHub>, u16) {
    let hub = Arc::new(MediaHub::new(Some("test"), SourceState::Connected, SelectionSettings::default()));
    let port = free_port();
    let settings = EndpointSettings { port, allowed_origins: vec!["https://overlay.example.com".into()] };
    let server = ServerManager::new(hub.clone(), &settings, "0.0.0-test", CompatService::new(hub.clone()));
    assert_eq!(server.start().await.state, "running");
    (server, hub, port)
}

struct Reply {
    status: u16,
    head: String,
    body: Vec<u8>,
}

async fn get(port: u16, path: &str, extra: &str) -> Reply {
    get_as(port, path, &format!("127.0.0.1:{port}"), extra, "GET").await
}

async fn get_as(port: u16, path: &str, host: &str, extra: &str, method: &str) -> Reply {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let req = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{extra}\r\n");
    s.write_all(req.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).await.unwrap();
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&raw[..split]).to_lowercase();
    let status = head[9..12].parse().unwrap();
    Reply { status, head, body: raw[split + 4..].to_vec() }
}

fn json(r: &Reply) -> serde_json::Value {
    serde_json::from_slice(&r.body).unwrap()
}

fn session(app: &str, title: &str, status: PlaybackStatus, art: Option<Artwork>) -> MediaSnapshot {
    MediaSnapshot {
        session: SessionInfo { id: format!("{app}#0"), app_id: app.into(), player_id: app.into(), player_name: app.to_uppercase() },
        status,
        track: TrackInfo {
            id: Some("track-123".into()),
            title: Some(title.into()),
            artist: Some("Artist One, Artist Two".into()),
            artists: None,
            album: Some("Album".into()),
            duration_ms: Some(251_000),
        },
        position_ms: Some(68_300),
        position_updated_at: Some(SystemTime::now()),
        artwork: art,
    }
}

fn jpeg() -> Artwork {
    Artwork::Bytes { bytes: vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3].into(), mime_type: "image/jpeg", etag: "abc123".into() }
}

#[tokio::test]
async fn health_and_empty_playing_contract() {
    let (server, _hub, port) = server().await;
    let r = get(port, "/api/v1/health", "").await;
    assert_eq!((r.status, json(&r)["ok"].clone()), (200, true.into()));

    // Contrato de "sem mídia": exatamente como a especificação.
    let p = json(&get(port, "/api/v1/playing", "").await);
    assert_eq!(p, serde_json::json!({ "source": null, "is_playing": false, "progress": 0.0, "track": null }));
    server.stop().await;
}

#[tokio::test]
async fn playing_contract_with_media() {
    let (server, hub, port) = server().await;
    hub.apply(AdapterEvent::Sessions(vec![session("spotify", "The Logical Song", PlaybackStatus::Playing, Some(jpeg()))]));

    let p = json(&get(port, "/api/v1/playing", "").await);
    assert_eq!(p["source"], "spotify");
    assert_eq!(p["is_playing"], true);
    assert!(p["progress"].as_f64().unwrap() >= 68.3 && p["progress"].as_f64().unwrap() < 70.0);
    let t = &p["track"];
    assert_eq!(t["id"], "track-123");
    assert_eq!(t["name"], "The Logical Song");
    assert_eq!(t["title"], "The Logical Song");
    // Texto de artista preservado; sem separação inventada.
    assert_eq!(t["artist"], "Artist One, Artist Two");
    assert!(t["artists"].is_null());
    assert_eq!(t["duration"], 251.0);
    assert_eq!(t["album"]["name"], "Album");
    assert_eq!(t["album"]["image"], format!("http://127.0.0.1:{port}/covers/current?v=abc123"));

    // Estado complementar e status completo.
    let s = json(&get(port, "/api/v1/state", "").await);
    assert_eq!(s["hasMedia"], true);
    assert_eq!(s["sessions"].as_array().unwrap().len(), 1);
    let st = json(&get(port, "/api/v1/status", "").await);
    assert_eq!(st["server"]["port"], port);
    assert_eq!(st["server"]["appVersion"], "0.0.0-test");
    assert_eq!(st["sources"]["sessions"][0]["selected"], true);
    assert_eq!(st["selection"]["reason"], "only_session");
    assert_eq!(st["connections"]["count"], 0);
    server.stop().await;
}

#[tokio::test]
async fn international_text_is_preserved_end_to_end() {
    let (server, hub, port) = server().await;
    let mut s = session("spotify", "日本語のタイトル — São Paulo 한국어 中文", PlaybackStatus::Playing, None);
    s.track.artist = Some("宇多田ヒカル, 방탄소년단, Zé Ramalho".into());
    s.track.artists = Some(vec!["宇多田ヒカル".into(), "방탄소년단".into(), "Zé Ramalho".into()]);
    s.track.album = Some("Ñandú — ação".into());
    hub.apply(AdapterEvent::Sessions(vec![s]));

    let r = get(port, "/api/v1/playing", "").await;
    assert!(r.head.contains("content-type: application/json"));
    // O corpo é UTF-8 legível (não escapado) e idêntico ao que a fonte entregou.
    let body = String::from_utf8(r.body.clone()).expect("corpo deve ser UTF-8 válido");
    assert!(body.contains("日本語のタイトル — São Paulo 한국어 中文"), "{body}");
    let p = json(&r);
    assert_eq!(p["track"]["name"], "日本語のタイトル — São Paulo 한국어 中文");
    assert_eq!(p["track"]["artists"][1], "방탄소년단");
    assert_eq!(p["track"]["album"]["name"], "Ñandú — ação");
    server.stop().await;
}

#[tokio::test]
async fn cover_bytes_etag_remote_redirect_and_missing() {
    let (server, hub, port) = server().await;
    assert_eq!(get(port, "/covers/current", "").await.status, 404);

    hub.apply(AdapterEvent::Sessions(vec![session("spotify", "T", PlaybackStatus::Playing, Some(jpeg()))]));
    let c = get(port, "/covers/current", "").await;
    assert_eq!(c.status, 200);
    assert!(c.head.contains("content-type: image/jpeg"));
    assert_eq!(c.body, vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]);
    assert_eq!(get(port, "/covers/current", "If-None-Match: \"abc123\"\r\n").await.status, 304);

    let remote = Artwork::Remote { url: "https://i.scdn.co/image/xyz".into(), etag: "r1".into() };
    hub.apply(AdapterEvent::Sessions(vec![session("spotify", "T2", PlaybackStatus::Playing, Some(remote))]));
    let c = get(port, "/covers/current", "").await;
    assert_eq!(c.status, 302);
    assert!(c.head.contains("location: https://i.scdn.co/image/xyz"));
    server.stop().await;
}

#[tokio::test]
async fn multiple_sessions_selection_and_overlay_follows_selected() {
    let (server, hub, port) = server().await;
    hub.apply(AdapterEvent::Sessions(vec![
        session("edge", "Video", PlaybackStatus::Playing, None),
        session("spotify", "Song", PlaybackStatus::Paused, None),
    ]));
    let st = json(&get(port, "/api/v1/status", "").await);
    assert_eq!(st["sources"]["sessions"].as_array().unwrap().len(), 2);
    assert_eq!(json(&get(port, "/api/v1/playing", "").await)["source"], "edge");

    hub.set_selection_settings(SelectionSettings {
        mode: SelectionMode::Manual,
        manual_app: Some("spotify".into()),
        ..Default::default()
    });
    let p = json(&get(port, "/api/v1/playing", "").await);
    assert_eq!((p["source"].clone(), p["is_playing"].clone()), ("spotify".into(), false.into()));

    hub.set_selection_settings(SelectionSettings {
        ignored: vec![AppRef { id: "edge".into(), name: "Edge".into() }],
        ..Default::default()
    });
    assert_eq!(json(&get(port, "/api/v1/playing", "").await)["source"], "spotify");
    let st = json(&get(port, "/api/v1/status", "").await);
    assert_eq!(st["selection"]["ignored"][0]["id"], "edge");
    server.stop().await;
}

#[tokio::test]
async fn host_and_origin_are_enforced() {
    let (server, _hub, port) = server().await;
    let r = get_as(port, "/api/v1/playing", &format!("evil.example:{port}"), "", "GET").await;
    assert_eq!(r.status, 403);
    assert_eq!(get(port, "/api/v1/playing", "Origin: https://evil.example\r\n").await.status, 403);
    let r = get(port, "/api/v1/playing", "Origin: https://overlay.example.com\r\n").await;
    assert_eq!(r.status, 200);
    assert!(r.head.contains("access-control-allow-origin: https://overlay.example.com"));
    assert_eq!(get(port, "/api/v1/playing", "Origin: null\r\n").await.status, 200);
    // O overlay oficial funciona sem cadastro (a lista de usuário deste teste não o inclui).
    let r = get(port, "/api/v1/playing", "Origin: https://music-widget.netlify.app\r\n").await;
    assert_eq!(r.status, 200);
    assert!(r.head.contains("access-control-allow-origin: https://music-widget.netlify.app"));
    assert_eq!(get(port, "/api/v1/playing", "Origin: https://music-widget.netlify.app.evil.com\r\n").await.status, 403);
    let pre = "Origin: https://overlay.example.com\r\nAccess-Control-Request-Method: GET\r\nAccess-Control-Request-Private-Network: true\r\n";
    let r = get_as(port, "/api/v1/playing", &format!("127.0.0.1:{port}"), pre, "OPTIONS").await;
    assert_eq!(r.status, 204);
    assert!(r.head.contains("access-control-allow-private-network: true"));
    server.stop().await;
}

#[tokio::test]
async fn port_conflict_is_reported_and_stop_releases_port() {
    let port = free_port();
    let blocker = StdListener::bind(("127.0.0.1", port)).unwrap();
    let hub = Arc::new(MediaHub::new(None, SourceState::NotSupported, SelectionSettings::default()));
    let server = ServerManager::new(hub.clone(), &EndpointSettings { port, allowed_origins: vec![] }, "t", CompatService::new(hub));
    let st = server.start().await;
    assert_eq!(st.state, "error");
    assert_eq!(st.error.unwrap().kind, "port_in_use");

    drop(blocker);
    assert_eq!(server.restart().await.state, "running");
    server.stop().await;
    StdListener::bind(("127.0.0.1", port)).expect("porta deveria estar livre após stop");
}

/// Lê a próxima linha JSON impressa pelo cliente Node.
async fn next_event(lines: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>) -> serde_json::Value {
    let line = tokio::time::timeout(Duration::from_secs(8), lines.next_line())
        .await
        .expect("timeout aguardando o cliente Socket.IO")
        .unwrap()
        .expect("o cliente Socket.IO encerrou");
    serde_json::from_str(&line).unwrap_or_else(|_| panic!("linha inesperada: {line}"))
}

/// O overlay existente conecta em `${baseURL}/api/v1/playing` (namespace).
#[tokio::test]
#[ignore = "requer Node.js e `npm ci`"]
async fn socketio_legacy_namespace_url() {
    let (server, hub, port) = server().await;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut child = Command::new("node")
        .arg("tests/socketio-client.mjs")
        .arg(format!("http://127.0.0.1:{port}/api/v1/playing"))
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("node não encontrado");
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();

    assert_eq!(next_event(&mut lines).await["ev"], "connect");
    assert_eq!(next_event(&mut lines).await["data"]["source"], serde_json::Value::Null);
    assert_eq!(server.status().clients, 1);

    hub.apply(AdapterEvent::Sessions(vec![session("spotify", "Legacy", PlaybackStatus::Playing, None)]));
    let ev = next_event(&mut lines).await;
    assert_eq!(ev["data"]["track"]["name"], "Legacy");
    server.stop().await;
}

/// Compatibilidade com o `socket.io-client` real (rode `npm ci` antes).
/// Ignorado por padrão porque exige Node.js; o CI roda com `--include-ignored`.
#[tokio::test]
#[ignore = "requer Node.js e `npm ci`"]
async fn socketio_client_compatibility() {
    let (server, hub, port) = server().await;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut child = Command::new("node")
        .arg("tests/socketio-client.mjs")
        .arg(format!("http://127.0.0.1:{port}"))
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("node não encontrado");
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();

    // 1. Conecta e recebe o estado inicial (sem mídia).
    assert_eq!(next_event(&mut lines).await["ev"], "connect");
    let first = next_event(&mut lines).await;
    assert_eq!(first["ev"], "state-update");
    // (o Node reimprime 0.0 como 0; o conteúdo é o mesmo do contrato)
    assert_eq!(first["data"], serde_json::json!({ "source": null, "is_playing": false, "progress": 0, "track": null }));

    // 2. A lista de clientes mostra a origem real da conexão.
    let st = json(&get(port, "/api/v1/status", "").await);
    assert_eq!(st["connections"]["count"], 1);
    assert!(st["connections"]["clients"][0]["remoteAddr"].as_str().unwrap().starts_with("127.0.0.1:"));
    assert_eq!(st["connections"]["clients"][0]["client"], serde_json::Value::Null);

    // 3. Troca de faixa é transmitida.
    hub.apply(AdapterEvent::Sessions(vec![session("spotify", "First", PlaybackStatus::Playing, None)]));
    let ev = next_event(&mut lines).await;
    assert_eq!((ev["data"]["source"].clone(), ev["data"]["track"]["name"].clone()), ("spotify".into(), "First".into()));
    assert_eq!(ev["data"]["is_playing"], true);

    // 4. Outra sessão (não selecionada) NÃO gera atualização para o overlay;
    //    a próxima mensagem que chega é a pausa da selecionada.
    hub.apply(AdapterEvent::Sessions(vec![
        session("spotify", "First", PlaybackStatus::Playing, None),
        session("edge", "Other", PlaybackStatus::Paused, None),
    ]));
    hub.apply(AdapterEvent::Sessions(vec![
        session("spotify", "First", PlaybackStatus::Paused, None),
        session("edge", "Other", PlaybackStatus::Paused, None),
    ]));
    let ev = next_event(&mut lines).await;
    assert_eq!((ev["data"]["source"].clone(), ev["data"]["is_playing"].clone()), ("spotify".into(), false.into()));

    // 5. Reiniciar o servidor: o cliente desconecta e reconecta sozinho.
    server.restart().await;
    let mut seen = Vec::new();
    for _ in 0..4 {
        let e = next_event(&mut lines).await;
        let name = e["ev"].as_str().unwrap().to_owned();
        seen.push(name.clone());
        if name == "state-update" {
            assert_eq!(e["data"]["source"], "spotify");
            break;
        }
    }
    assert!(seen.contains(&"disconnect".to_owned()) && seen.contains(&"connect".to_owned()), "eventos: {seen:?}");

    // 6. Encerrar o servidor desconecta o cliente.
    server.stop().await;
    assert_eq!(next_event(&mut lines).await["ev"], "disconnect");
}

/// Roda o conector do overlay (`tests/overlay-harness`) contra o servidor real e
/// confere o que ele entregaria à interface. O arquivo vem de `ORNIDGET_CONNECTOR`
/// (padrão: a versão corrigida).
#[tokio::test]
#[ignore = "requer Node.js e `npm ci`"]
async fn overlay_connector_follows_media_cover_and_clears() {
    let connector = std::env::var("ORNIDGET_CONNECTOR").unwrap_or_else(|_| "universal.patched.js".into());
    let (server, hub, port) = server().await;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut child = Command::new("node")
        .arg("tests/overlay-harness/run.mjs")
        .arg(&connector)
        .env("HARNESS_QS", format!("host=127.0.0.1&port={port}"))
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("node não encontrado");
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();

    // Espera um estado que satisfaça a condição (ignora os intermediários).
    async fn until(
        lines: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
        what: &str,
        ok: impl Fn(&serde_json::Value) -> bool,
    ) -> serde_json::Value {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
        let mut seen = Vec::new();
        loop {
            let Ok(Ok(Some(line))) = tokio::time::timeout_at(deadline, lines.next_line()).await else {
                panic!("[{what}] não aconteceu. Estados vistos: {seen:?}");
            };
            // O conector também imprime logs (console.log) que não são JSON.
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
                seen.push(line);
                continue;
            };
            if v["ev"] == "state" && ok(&v["state"]) {
                return v["state"].clone();
            }
            seen.push(line);
        }
    }

    // 1. Faixa sem capa ainda (comum no Windows: a miniatura chega depois).
    hub.apply(AdapterEvent::Sessions(vec![session("spotify", "Song", PlaybackStatus::Playing, None)]));
    let s = until(&mut lines, "faixa aparece", |s| s["title"] == "Song").await;
    assert_eq!(s["cover"], "");

    // 2. A capa chega depois dos metadados: precisa aparecer na interface.
    hub.apply(AdapterEvent::Sessions(vec![session("spotify", "Song", PlaybackStatus::Playing, Some(jpeg()))]));
    let expected = format!("http://127.0.0.1:{port}/covers/current?v=abc123");
    until(&mut lines, "capa tardia aparece", |s| s["cover"] == expected.as_str()).await;

    // 3. A música para de vez (sessão some): a interface não pode manter a anterior.
    hub.apply(AdapterEvent::Sessions(vec![]));
    until(&mut lines, "estado limpo sem mídia", |s| s.is_null()).await;
    server.stop().await;
}
