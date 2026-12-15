use super::*;

const ALICE: &str = r"C:\Users\Alice";

fn exported(path: &str, home: Option<&str>) -> (String, String) {
    let v = export_exe(path, home);
    (v["name"].as_str().unwrap().to_owned(), v["location"].as_str().unwrap().to_owned())
}

#[test]
fn windows_paths_are_reduced_to_name_and_location() {
    let cases = [
        (r"C:\Users\Alice\AppData\Local\Programs\Spotify\Spotify.exe", "Spotify.exe", "user_profile"),
        // Caso do CI: separadores mistos e subdiretório pessoal.
        (r"C:\Users\Alice\private-user-dir/spotify", "spotify", "user_profile"),
        // Caixa diferente da pasta pessoal conhecida.
        (r"c:\users\alice\desktop\player.exe", "player.exe", "user_profile"),
        // Outro usuário da mesma máquina.
        (r"C:\Users\Bob\Music\vlc.exe", "vlc.exe", "user_profile"),
        // Prefixo verbatim.
        (r"\\?\C:\Users\Alice\x\foobar2000.exe", "foobar2000.exe", "user_profile"),
        (r"C:\Program Files\VideoLAN\VLC\vlc.exe", "vlc.exe", "program_files"),
        (r"C:\Program Files (x86)\Foo\foo.exe", "foo.exe", "program_files"),
        (r"C:\Windows\System32\wmplayer.exe", "wmplayer.exe", "system"),
        (r"D:\Tools\player.exe", "player.exe", "other"),
        (r"\\server\share\finance\app.exe", "app.exe", "other"),
    ];
    for (path, name, location) in cases {
        assert_eq!(exported(path, Some(ALICE)), (name.to_owned(), location.to_owned()), "{path}");
    }
}

#[test]
fn unix_paths_are_reduced_to_name_and_location() {
    let cases = [
        ("/home/alice/.local/share/Steam/steam", "steam", "user_profile"),
        ("/var/home/alice/bin/x", "x", "user_profile"),
        ("/Users/alice/Applications/Foo.app/Contents/MacOS/Foo", "Foo", "user_profile"),
        ("/root/tools/x", "x", "user_profile"),
        ("/usr/bin/vlc", "vlc", "system"),
        ("/snap/spotify/current/usr/share/spotify/spotify", "spotify", "system"),
        ("/nix/store/abc-vlc/bin/vlc", "vlc", "system"),
        ("/opt/spotify/spotify", "spotify", "program_files"),
        ("/Applications/Music.app/Contents/MacOS/Music", "Music", "program_files"),
        ("relative/dir/vlc", "vlc", "other"),
    ];
    for (path, name, location) in cases {
        assert_eq!(exported(path, Some("/home/alice")), (name.to_owned(), location.to_owned()), "{path}");
    }
}

#[test]
fn known_home_is_recognised_even_in_unusual_places() {
    // Pasta pessoal fora dos padrões (ex.: dados em outro disco).
    assert_eq!(exported("/data/members/zed/apps/player", Some("/data/members/zed")).1, "user_profile");
    assert_eq!(exported(r"D:\Profiles\Zed\apps\player.exe", Some(r"D:\Profiles\Zed")).1, "user_profile");
    // Prefixo parecido não conta ("alice2" não é "alice").
    assert_eq!(exported("/home/alice2/x", Some("/home/alice")).1, "user_profile"); // padrão /home/ ainda é pessoal
    assert_eq!(exported("/srv/alice2/x", Some("/srv/alice")).1, "other");
}

#[test]
fn exported_value_never_contains_a_directory_segment() {
    let paths = [
        r"C:\Users\Alice\AppData\Local\Programs\Spotify\Spotify.exe",
        r"C:\Users\Alice\private-user-dir/spotify",
        r"C:\Program Files\VideoLAN\VLC\vlc.exe",
        "/home/alice/.local/share/Steam/steam",
        "/usr/lib/spotify-client/spotify",
        r"\\server\share\finance\app.exe",
    ];
    for path in paths {
        let out = export_exe(path, Some(ALICE)).to_string();
        let n = normalize(path);
        let segs = segments(&n);
        let file_name = segs.last().unwrap().to_lowercase();
        for dir in &segs[..segs.len() - 1] {
            let d = dir.to_lowercase();
            // Uma pasta cujo nome é parte do nome do arquivo (ex.: `Spotify\Spotify.exe`) aparece
            // dentro do nome do executável, que é exportado de propósito; as demais não podem aparecer.
            if d.len() >= 4 && !file_name.contains(&d) && !LOCATIONS.iter().any(|l| l.contains(&d)) {
                assert!(!out.to_lowercase().contains(&d), "segmento `{dir}` vazou de {path}: {out}");
            }
        }
        // Em todos os casos, o valor é só {name, location}: nada além disso.
        let v = export_exe(path, Some(ALICE));
        assert_eq!(v.as_object().unwrap().len(), 2, "{path}");
    }
}

#[test]
fn unusable_paths_are_redacted_not_guessed() {
    for bad in ["", "   ", "/", r"\", "C:\\", "dir/..", "a/\u{0007}b"] {
        let v = export_exe(bad, None);
        assert_eq!(v["name"], REDACTED, "{bad:?}");
        assert_eq!(v["location"], "other");
    }
}

#[test]
fn app_ids_that_are_paths_become_file_names() {
    assert_eq!(export_app_id("Spotify.exe"), "Spotify.exe");
    assert_eq!(export_app_id("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify");
    assert_eq!(export_app_id(r"C:\Users\Alice\private\player.exe"), "player.exe");
    assert_eq!(export_app_id("/home/alice/bin/player"), "player");
    assert_eq!(export_app_id("org.mpris.MediaPlayer2.vlc"), "org.mpris.MediaPlayer2.vlc");
    assert_eq!(export_app_id(r"C:\Users\Alice\x\"), "x");
    assert_eq!(export_app_id("/"), REDACTED);
    assert_eq!(export_app_id("C:\\"), REDACTED);
}

#[test]
fn scrub_text_removes_personal_paths_but_keeps_the_message() {
    let home = Some("/home/alice");
    let cases = [
        ("Failed to connect to socket /run/user/1000/bus: No such file", "Failed to connect to socket [redacted-path]: No such file"),
        ("unix:path=/run/user/1000/bus", "unix:path=[redacted-path]"),
        (r"load failed: C:\Users\Alice\AppData\x.dll.", "load failed: [redacted-path]."),
        ("cannot read /home/alice/.config/mpv/scripts/mpris.so", "cannot read [redacted-path]"),
        ("Address already in use (os error 98)", "Address already in use (os error 98)"),
        ("failed with HRESULT 0x80070005", "failed with HRESULT 0x80070005"),
        ("\"/Users/bob/x\" not found", "\"[redacted-path]\" not found"),
    ];
    for (input, expected) in cases {
        assert_eq!(scrub_text(input, home), expected, "{input}");
    }
    // Pasta pessoal conhecida em local incomum também é removida.
    assert_eq!(scrub_text("open /data/zed/file", Some("/data/zed")), "open [redacted-path]");
    // Pasta pessoal desconhecida/curta não vira regra que apague texto comum.
    assert_eq!(scrub_text("a b c", Some("/")), "a b c");
}
