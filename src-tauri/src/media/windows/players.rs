//! Nomes amigáveis para os AppUserModelIds mais comuns. Isto identifica o
//! aplicativo que publicou a sessão, não o serviço musical: um navegador pode
//! estar tocando qualquer site.

const KNOWN: &[(&str, &str, &str)] = &[
    // (trecho do AUMID em minúsculas, id estável, nome exibido)
    ("spotify", "spotify", "Spotify"),
    ("youtube-music", "youtube-music", "YouTube Music"),
    ("youtubemusic", "youtube-music", "YouTube Music"),
    ("pear-desktop", "youtube-music", "YouTube Music"),
    ("cider", "cider", "Cider"),
    ("applemusic", "apple-music", "Apple Music"),
    ("zunemusic", "media-player", "Media Player"),
    ("chrome", "chrome", "Google Chrome"),
    ("msedge", "edge", "Microsoft Edge"),
    ("firefox", "firefox", "Firefox"),
    ("opera", "opera", "Opera"),
    ("brave", "brave", "Brave"),
    ("vivaldi", "vivaldi", "Vivaldi"),
    ("vlc", "vlc", "VLC"),
    ("foobar2000", "foobar2000", "foobar2000"),
    ("tidal", "tidal", "TIDAL"),
    ("deezer", "deezer", "Deezer"),
    ("amazon music", "amazon-music", "Amazon Music"),
];

fn known(aumid: &str) -> Option<(&'static str, &'static str)> {
    let lower = aumid.to_ascii_lowercase();
    KNOWN.iter().find(|(needle, _, _)| lower.contains(needle)).map(|(_, id, name)| (*id, *name))
}

/// Parte legível do AUMID: `Spotify.exe` → `Spotify`, `Pacote!App` → `Pacote`.
fn fallback_name(aumid: &str) -> String {
    let base = aumid.rsplit(['\\', '/']).next().unwrap_or(aumid);
    let base = base.split('!').next().unwrap_or(base);
    let base = base.strip_suffix(".exe").or_else(|| base.strip_suffix(".EXE")).unwrap_or(base);
    let base = base.split('_').next().unwrap_or(base);
    if base.is_empty() { aumid.to_owned() } else { base.to_owned() }
}

pub fn player_id(aumid: &str) -> String {
    known(aumid).map(|(id, _)| id.to_owned()).unwrap_or_else(|| fallback_name(aumid).to_ascii_lowercase())
}

pub fn display_name(aumid: &str) -> String {
    known(aumid).map(|(_, name)| name.to_owned()).unwrap_or_else(|| fallback_name(aumid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(display_name("Spotify.exe"), "Spotify");
        assert_eq!(player_id("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "spotify");
        assert_eq!(display_name("Chrome"), "Google Chrome");
        assert_eq!(display_name("C:\\Apps\\MyPlayer.exe"), "MyPlayer");
        assert_eq!(display_name("Vendor.Player_abc123!App"), "Vendor.Player");
    }
}
