//! Testa o adaptador MPRIS contra um barramento D-Bus real (dbus-daemon
//! privado) com dois "players" de teste que falam o protocolo MPRIS de verdade.
//! Os players são stand-ins controlados pelo teste: não substituem a validação
//! com players reais (Spotify, VLC, navegadores), que está documentada à parte.

use std::collections::HashMap;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use zbus::zvariant::{OwnedValue, Value};
use zbus::{interface, Connection};

use super::*;

const PATH: &str = "/org/mpris/MediaPlayer2";

struct Root(&'static str);

#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    #[zbus(property)]
    fn identity(&self) -> String {
        self.0.to_owned()
    }
}

struct Player {
    status: String,
    title: String,
    artists: Vec<String>,
    art_url: String,
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    #[zbus(property)]
    fn playback_status(&self) -> String {
        self.status.clone()
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        let mut m: HashMap<String, OwnedValue> = HashMap::new();
        m.insert("mpris:trackid".into(), Value::from(zbus::zvariant::ObjectPath::try_from("/track/1").unwrap()).try_into().unwrap());
        m.insert("xesam:title".into(), Value::from(self.title.clone()).try_into().unwrap());
        m.insert("xesam:artist".into(), Value::from(self.artists.clone()).try_into().unwrap());
        m.insert("xesam:album".into(), Value::from("Album X").try_into().unwrap());
        m.insert("mpris:length".into(), Value::from(200_000_000i64).try_into().unwrap());
        m.insert("mpris:artUrl".into(), Value::from(self.art_url.clone()).try_into().unwrap());
        m
    }

    #[zbus(property)]
    fn position(&self) -> i64 {
        12_500_000
    }
}

async fn start_player(bus: &str, identity: &'static str, status: &str, title: &str, artists: &[&str], art: &str) -> Connection {
    let player = Player {
        status: status.into(),
        title: title.into(),
        artists: artists.iter().map(|s| s.to_string()).collect(),
        art_url: art.into(),
    };
    zbus::connection::Builder::session()
        .unwrap()
        .name(bus.to_owned())
        .unwrap()
        .serve_at(PATH, Root(identity))
        .unwrap()
        .serve_at(PATH, player)
        .unwrap()
        .build()
        .await
        .unwrap()
}

async fn next_sessions(rx: &mut mpsc::UnboundedReceiver<AdapterEvent>, want: impl Fn(&[MediaSnapshot]) -> bool) -> Vec<MediaSnapshot> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
    loop {
        let ev = tokio::time::timeout_at(deadline, rx.recv()).await.expect("timeout aguardando sessões").expect("canal fechado");
        if let AdapterEvent::Sessions(s) = ev {
            if want(&s) {
                return s;
            }
        }
    }
}

#[test]
fn bus_names_become_stable_app_ids() {
    assert_eq!(app_id("org.mpris.MediaPlayer2.spotify"), "spotify");
    assert_eq!(app_id("org.mpris.MediaPlayer2.firefox.instance_1_23"), "firefox");
    assert_eq!(app_id("org.mpris.MediaPlayer2.vlc.instance4242"), "vlc");
}

#[test]
fn artwork_from_files_is_validated() {
    let dir = std::env::temp_dir().join(format!("ornidget-art-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png = dir.join("a b.png");
    std::fs::write(&png, b"\x89PNG\r\n\x1a\nxxxx").unwrap();
    let text = dir.join("secret.txt");
    std::fs::write(&text, b"senha=123").unwrap();

    let url = |p: &std::path::Path| format!("file://{}", p.to_string_lossy().replace(' ', "%20"));
    assert!(matches!(load_artwork(&url(&png)), Some(Artwork::Bytes { mime_type: "image/png", .. })));
    // Arquivo que não é imagem nunca é entregue, mesmo que o player aponte para ele.
    assert!(load_artwork(&url(&text)).is_none());
    assert!(load_artwork("file:///etc").is_none());
    assert!(matches!(load_artwork("https://i.scdn.co/image/x"), Some(Artwork::Remote { .. })));
    assert!(load_artwork("ftp://x/y").is_none());
}

#[tokio::test]
#[ignore = "requer dbus-daemon instalado"]
async fn detects_multiple_players_and_follows_changes() {
    // Barramento privado, sem tocar no D-Bus do usuário.
    let mut daemon = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("dbus-daemon não encontrado");
    let mut lines = BufReader::new(daemon.stdout.take().unwrap()).lines();
    let address = lines.next_line().await.unwrap().expect("sem endereço do barramento");
    // SAFETY: nenhum outro teste usa o barramento de sessão.
    unsafe { std::env::set_var("DBUS_SESSION_BUS_ADDRESS", address) };

    let dir = std::env::temp_dir().join(format!("ornidget-mpris-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let art = dir.join("cover.png");
    std::fs::write(&art, b"\x89PNG\r\n\x1a\ncover").unwrap();

    let a = start_player(
        "org.mpris.MediaPlayer2.fakeA",
        "Fake A",
        "Playing",
        "Song A",
        &["Artist One", "Artist Two"],
        &format!("file://{}", art.display()),
    )
    .await;
    let b = start_player("org.mpris.MediaPlayer2.fakeB.instance_1_2", "Fake B", "Paused", "Video B", &["Channel"], "https://img.example/b.jpg").await;

    let (tx, mut rx) = mpsc::unbounded_channel();
    let task = tokio::spawn(run(move |e| {
        let _ = tx.send(e);
    }));

    // 1. As duas sessões aparecem ao mesmo tempo.
    let both = next_sessions(&mut rx, |s| s.len() == 2).await;
    let sa = both.iter().find(|s| s.session.app_id == "fakeA").unwrap();
    let sb = both.iter().find(|s| s.session.app_id == "fakeB").unwrap();
    assert_eq!(sa.session.player_name, "Fake A");
    assert_eq!(sa.status, PlaybackStatus::Playing);
    assert_eq!(sa.track.title.as_deref(), Some("Song A"));
    // Artistas individuais preservados (MPRIS separa) e texto unido para o overlay.
    assert_eq!(sa.track.artists.as_deref(), Some(&["Artist One".to_owned(), "Artist Two".to_owned()][..]));
    assert_eq!(sa.track.artist.as_deref(), Some("Artist One, Artist Two"));
    assert_eq!(sa.track.id.as_deref(), Some("/track/1"));
    assert_eq!(sa.track.duration_ms, Some(200_000));
    assert_eq!(sa.position_ms, Some(12_500));
    assert!(matches!(sa.artwork, Some(Artwork::Bytes { mime_type: "image/png", .. })));
    assert_eq!(sb.status, PlaybackStatus::Paused);
    assert_eq!(sb.session.id, "org.mpris.MediaPlayer2.fakeB.instance_1_2");
    assert!(matches!(sb.artwork, Some(Artwork::Remote { .. })));

    // 2. B passa a tocar: a mudança chega por sinal D-Bus (PropertiesChanged).
    let iface = b.object_server().interface::<_, Player>(PATH).await.unwrap();
    {
        let mut p = iface.get_mut().await;
        p.status = "Playing".into();
        p.title = "Video B2".into();
        p.playback_status_changed(iface.signal_emitter()).await.unwrap();
        p.metadata_changed(iface.signal_emitter()).await.unwrap();
    }
    let updated = next_sessions(&mut rx, |s| s.iter().any(|x| x.session.app_id == "fakeB" && x.status == PlaybackStatus::Playing && x.track.title.as_deref() == Some("Video B2"))).await;
    assert_eq!(updated.len(), 2);

    // 2b. Texto internacional chega íntegro pelo D-Bus (UTF-8), sem alteração.
    {
        let mut p = iface.get_mut().await;
        p.title = "日本語のタイトル — São Paulo / 한국어 제목 / 中文标题".into();
        p.artists = vec!["宇多田ヒカル".into(), "방탄소년단".into(), "Zé Ramalho".into()];
        p.metadata_changed(iface.signal_emitter()).await.unwrap();
    }
    let intl = next_sessions(&mut rx, |s| s.iter().any(|x| x.track.title.as_deref().is_some_and(|t| t.starts_with("日本語")))).await;
    let t = &intl.iter().find(|x| x.session.app_id == "fakeB").unwrap().track;
    assert_eq!(t.title.as_deref(), Some("日本語のタイトル — São Paulo / 한국어 제목 / 中文标题"));
    assert_eq!(t.artists.as_deref(), Some(&["宇多田ヒカル".to_owned(), "방탄소년단".to_owned(), "Zé Ramalho".to_owned()][..]));
    assert_eq!(t.artist.as_deref(), Some("宇多田ヒカル, 방탄소년단, Zé Ramalho"));

    // 3. A fecha: sai da lista sem afetar B.
    a.graceful_shutdown().await;
    let only_b = next_sessions(&mut rx, |s| s.len() == 1).await;
    assert_eq!(only_b[0].session.app_id, "fakeB");

    task.abort();
    drop(b);
}
