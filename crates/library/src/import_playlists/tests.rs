use super::*;

#[test]
fn parses_rhythmbox_playlists() {
    let xml = r#"<?xml version="1.0"?>
    <rhythmbox-playlists>
      <playlist name="Chill &amp; Rain" type="location">
        <location>file:///home/u/Music/a%20song&amp;mix.flac</location>
        <location>file:///home/u/Music/b.flac</location>
      </playlist>
      <playlist name="Empty" type="location"/>
    </rhythmbox-playlists>"#;
    let found = parse_rhythmbox(xml);
    assert_eq!(found.len(), 1, "a playlist with no tracks is not offered");
    assert_eq!(found[0].name, "Chill & Rain");
    assert_eq!(found[0].paths.len(), 2);
    assert_eq!(
        found[0].paths[0],
        PathBuf::from("/home/u/Music/a song&mix.flac")
    );
}

#[test]
fn parses_xspf_playlists() {
    let xml = r#"<?xml version="1.0"?>
    <playlist version="1" xmlns="http://xspf.org/ns/0/">
      <title>Road trip</title>
      <trackList>
        <track><location>file:///music/one.flac</location></track>
        <track><location>file:///music/two.flac</location></track>
      </trackList>
    </playlist>"#;
    let found = parse_xspf(xml);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Road trip");
    assert_eq!(found[0].paths.len(), 2);
}

#[test]
fn parses_audacious_playlists() {
    let text = "[Favourites]\n/music/one.flac\n/music/two.flac\n\n[Later]\n/music/three.flac\n";
    let found = parse_audacious(text);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].name, "Favourites");
    assert_eq!(found[0].paths.len(), 2);
    assert_eq!(found[1].name, "Later");
    assert_eq!(found[1].paths.len(), 1);
}

#[test]
fn decodes_percent_escapes() {
    assert_eq!(
        file_url_to_path("file:///a%20b/c%2Bd.flac"),
        Some(PathBuf::from("/a b/c+d.flac"))
    );
    assert_eq!(file_url_to_path("http://example.com/x.mp3"), None);
}

#[test]
fn unc_file_urls_keep_their_share_authority() {
    assert_eq!(
        file_url_to_path("file://server/share/Music/My%20Song.flac"),
        Some(PathBuf::from("//server/share/Music/My Song.flac"))
    );
    assert_eq!(
        file_url_to_path("file://LOCALHOST/music/a.flac"),
        Some(PathBuf::from("/music/a.flac"))
    );
    assert_eq!(
        file_url_to_path("file:///C:/Users/me/Music/a.flac"),
        Some(PathBuf::from("C:/Users/me/Music/a.flac"))
    );
}

#[test]
fn discovery_reads_a_directory_and_deduplicates_a_pointer_to_it() {
    let root = std::env::temp_dir().join(format!(
        "sp_discovery_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let playlists = root.join("Playlists");
    std::fs::create_dir_all(&playlists).unwrap();
    std::fs::write(
        playlists.join("mix.pls"),
        "[playlist]\nFile1=/music/a.flac\nNumberOfEntries=1\n",
    )
    .unwrap();
    std::fs::write(
        playlists.join("other.wpl"),
        "<?wpl version=\"1.0\"?><smil><body><seq><media src=\"/music/b.flac\"/></seq></body></smil>",
    )
    .unwrap();
    // A non-playlist file is not offered.
    std::fs::write(playlists.join("notes.txt"), "not a playlist").unwrap();

    let pointer = root.join("playlists.txt");
    // The pointer names the same PLS by absolute path so deduplication is
    // exercised against the directory scan.
    let pls_url = format!(
        "file://{}",
        playlists
            .join("mix.pls")
            .to_string_lossy()
            .replace(' ', "%20")
    );
    std::fs::write(&pointer, format!("[Saved]\n{pls_url}\n")).unwrap();

    let found = find_playlists_in([
        ("TestPlayer", playlists.clone(), CandidateKind::Directory),
        ("TestPlayer", pointer, CandidateKind::Pointer("winamp")),
        // The same directory can be reached by two candidate paths.
        ("TestPlayer", playlists, CandidateKind::Directory),
    ]);
    let names: Vec<_> = found.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["mix", "other"], "{found:?}");
    assert!(found
        .iter()
        .all(|p| p.source == "TestPlayer" && !p.paths.is_empty()));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn recognises_audio_extensions() {
    assert!(looks_like_audio(Path::new("/a/b.flac")));
    assert!(looks_like_audio(Path::new("/a/b.MP3")));
    assert!(!looks_like_audio(Path::new("/a/b.txt")));
    assert!(!looks_like_audio(Path::new("/a/b")));
}
