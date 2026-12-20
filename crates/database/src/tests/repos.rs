#[cfg(test)]
mod unit {
    use crate::db::Database;
    use crate::repos::*;
    use domain::ids::TrackId;
    use domain::models::{AppSettings, SortField, SortOrder, Track, TrackDspProfile, ViewMode};

    use std::path::PathBuf;

    fn sample_track(id: TrackId, path_str: &str, title: &str, artist: &str, album: &str) -> Track {
        Track {
            id,
            path: PathBuf::from(path_str),
            title: title.to_string(),
            artist: artist.to_string(),
            album: album.to_string(),
            genre: Some("Synthwave".to_string()),
            year: Some(2024),
            track_number: Some(1),
            disc_number: Some(1),
            duration_secs: 238.0,
            bpm: None,
            sample_rate: 44100,
            channels: 2,
            format: "FLAC".to_string(),
            bitrate_kbps: Some(950),
            bit_depth: Some(16),
            is_lossless: true,
            replaygain_track_db: Some(-6.5),
            replaygain_track_peak: Some(0.98),
            replaygain_album_db: None,
            replaygain_album_peak: None,
            r128_loudness_lufs: Some(-16.0),
            file_size_bytes: 25_000_000,
            mtime_unix_secs: 1700000000,
            mtime_nanos: 0,
            content_hash: None,
            file_id: None,
            is_favorite: false,
            rating: 0,
            has_lyrics: false,
            play_count: 0,
            skip_count: 0,
            last_played_at: None,
            added_at: 1700000000,
        }
    }

    /// Two files whose names differ only in bytes that are not valid UTF-8 must
    /// be two rows, each reachable by its own path. `to_string_lossy()` used to
    /// turn both into the same U+FFFD text, so the second upsert overwrote the
    /// first and the file simply never appeared.
    #[cfg(unix)]
    #[test]
    fn non_utf8_paths_are_distinct_rows() {
        use std::os::unix::ffi::OsStrExt;

        let db = Database::in_memory().expect("In-memory DB creation failed");
        let repo = TrackRepo::new(db.clone());

        let raw_path = |bytes: &[u8]| PathBuf::from(std::ffi::OsStr::from_bytes(bytes));

        let a_path = raw_path(b"/music/song-\x8a.flac");
        let b_path = raw_path(b"/music/song-\x8b.flac");
        let a = Track {
            path: a_path.clone(),
            ..sample_track(TrackId::new(), "/unused", "A", "Artist", "Album")
        };
        let b = Track {
            path: b_path.clone(),
            ..sample_track(TrackId::new(), "/unused", "B", "Artist", "Album")
        };

        repo.upsert(&a).expect("first upsert");
        repo.upsert(&b).expect("second upsert");
        assert_eq!(repo.count().unwrap(), 2, "both rows survive");

        // The exact bytes come back out of the database.
        assert_eq!(repo.get_by_path(&a_path).unwrap().unwrap().path, a_path);
        assert_eq!(repo.get_by_path(&b_path).unwrap().unwrap().path, b_path);

        // The lossy text they share is not a key for either of them.
        assert!(repo
            .get_by_path(&PathBuf::from("/music/song-\u{fffd}.flac"))
            .unwrap()
            .is_none());

        // Renaming is also lossless.
        let renamed = raw_path(b"/music/renamed-\x8a.flac");
        assert!(repo.relink_path(&a.id, &renamed, None).unwrap());
        assert_eq!(repo.get_by_path(&renamed).unwrap().unwrap().path, renamed);
    }

    /// Paths that are ordinary text keep their key: a row indexed by an older
    /// build is still found by `get_by_path` after the upgrade.
    #[test]
    fn ordinary_paths_keep_their_key() {
        let db = Database::in_memory().expect("In-memory DB creation failed");
        let repo = TrackRepo::new(db.clone());

        for path in ["/music/100% real.flac", "/music/song%20name.flac"] {
            let track = sample_track(TrackId::new(), path, "T", "A", "B");
            repo.upsert(&track).unwrap();
            assert_eq!(
                repo.get_by_path(std::path::Path::new(path))
                    .unwrap()
                    .unwrap()
                    .id,
                track.id
            );
        }
    }

    #[test]
    fn settings_batch_rolls_back_earlier_keys_on_failure() {
        let db = Database::in_memory().unwrap();
        let repo = SettingsRepo::new(db.clone());
        repo.set_value("app_settings", "original").unwrap();
        db.with_conn(|conn| {
            conn.execute_batch(
                "CREATE TRIGGER reject_dsp BEFORE INSERT ON settings
             WHEN NEW.key = 'dsp_settings' BEGIN SELECT RAISE(ABORT, 'write failed'); END;",
            )
        })
        .unwrap();
        let values = [
            ("app_settings", "changed".to_owned()),
            ("dsp_settings", "new".to_owned()),
        ];
        assert!(repo.save_batch(&values).is_err());
        assert_eq!(
            repo.get_value("app_settings").unwrap().as_deref(),
            Some("original")
        );
        db.with_conn(|conn| conn.execute_batch("DROP TRIGGER reject_dsp"))
            .unwrap();
        repo.save_batch(&values).unwrap();
        assert_eq!(
            repo.get_value("app_settings").unwrap().as_deref(),
            Some("changed")
        );
        assert_eq!(
            repo.get_value("dsp_settings").unwrap().as_deref(),
            Some("new")
        );
    }

    #[test]
    fn test_settings_persistence() {
        let db = Database::in_memory().expect("In-memory DB creation failed");
        let settings_repo = SettingsRepo::new(db.clone());

        let s = AppSettings {
            volume: 0.92,
            sort_field: SortField::Duration,
            sort_order: SortOrder::Descending,
            collection_view: ViewMode::Grid,
            ..AppSettings::default()
        };

        settings_repo.save(&s).unwrap();
        let loaded = settings_repo.load().unwrap();

        assert!((loaded.volume - 0.92).abs() < 1e-4);
        assert_eq!(loaded.sort_field, SortField::Duration);
        assert_eq!(loaded.sort_order, SortOrder::Descending);
        assert_eq!(loaded.collection_view, ViewMode::Grid);

        // Test arbitrary key-value persistence for EQ and Studio Settings
        settings_repo
            .set_value(
                "eq_panel_v1",
                r#"{"layout":"TenBand","graphic_gains":[1.5,-2.0]}"#,
            )
            .unwrap();
        let eq_json = settings_repo.get_value("eq_panel_v1").unwrap();
        assert_eq!(
            eq_json,
            Some(r#"{"layout":"TenBand","graphic_gains":[1.5,-2.0]}"#.to_string())
        );

        let non_existent = settings_repo.get_value("non_existent_key").unwrap();
        assert_eq!(non_existent, None);
    }

    #[test]
    fn untagged_tracks_are_browsable_without_hiding_a_real_genre_named_untagged() {
        let db = Database::in_memory().unwrap();
        let tracks = TrackRepo::new(db.clone());
        let genres = GenreRepo::new(db);
        for (i, tag) in [
            None,
            Some(""),
            Some("   "),
            Some("Untagged"),
            Some(" Jazz "),
            Some("Jazz"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut t = sample_track(
                TrackId::new(),
                &format!("/music/{i}.flac"),
                "Song",
                "Artist",
                "Album",
            );
            t.genre = tag.map(str::to_owned);
            tracks.upsert(&t).unwrap();
        }
        let rows = genres.list().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows.last().unwrap().track_count, 3);
        assert_eq!(genres.get_tracks_by_genre("").unwrap().len(), 3);
        assert_eq!(genres.get_tracks_by_genre("Jazz").unwrap().len(), 2);
        assert_eq!(genres.get_tracks_by_genre("Untagged").unwrap().len(), 1);
    }

    #[test]
    fn test_album_artist_genre_and_folder_repos() {
        let db = Database::in_memory().expect("In-memory DB creation failed");
        let track_repo = TrackRepo::new(db.clone());
        let album_repo = AlbumRepo::new(db.clone());
        let artist_repo = ArtistRepo::new(db.clone());
        let genre_repo = GenreRepo::new(db.clone());

        let t1 = sample_track(
            TrackId::new(),
            "/music/rock/1.flac",
            "Song 1",
            "Artist A",
            "Album X",
        );
        let t2 = sample_track(
            TrackId::new(),
            "/music/rock/2.flac",
            "Song 2",
            "Artist A",
            "Album X",
        );
        let mut t3 = sample_track(
            TrackId::new(),
            "/music/jazz/3.flac",
            "Song 3",
            "Artist B",
            "Album Y",
        );
        t3.genre = Some("Jazz".to_string());

        track_repo.upsert(&t1).unwrap();
        track_repo.upsert(&t2).unwrap();
        track_repo.upsert(&t3).unwrap();

        // Album repo list and get tracks
        let albums = album_repo.list().unwrap();
        assert_eq!(albums.len(), 2);
        let x_tracks = album_repo
            .get_tracks_by_album("Album X", "Artist A")
            .unwrap();
        assert_eq!(x_tracks.len(), 2);

        // Artist repo list and get tracks
        let artists = artist_repo.list().unwrap();
        assert_eq!(artists.len(), 2);
        let a_tracks = artist_repo.get_tracks_by_artist("Artist A").unwrap();
        assert_eq!(a_tracks.len(), 2);

        // Genre repo list and get tracks
        let genres = genre_repo.list().unwrap();
        assert_eq!(genres.len(), 2);
        let jazz_tracks = genre_repo.get_tracks_by_genre("Jazz").unwrap();
        assert_eq!(jazz_tracks.len(), 1);
        assert_eq!(jazz_tracks[0].title, "Song 3");

        // Folder querying
        let rock_tracks = track_repo
            .get_tracks_by_folder(&PathBuf::from("/music/rock"))
            .unwrap();
        assert_eq!(rock_tracks.len(), 2);
        let jazz_folder_tracks = track_repo
            .get_tracks_by_folder(&PathBuf::from("/music/jazz"))
            .unwrap();
        assert_eq!(jazz_folder_tracks.len(), 1);
    }

    #[test]
    fn test_loudness_scan_bookkeeping() {
        let db = Database::in_memory().expect("In-memory DB creation failed");
        let repo = TrackRepo::new(db.clone());

        let mut t1 = sample_track(TrackId::new(), "/m/a.flac", "A", "Artist", "Album");
        t1.replaygain_track_db = None;
        t1.replaygain_track_peak = None;
        t1.r128_loudness_lufs = None;
        let mut t2 = sample_track(TrackId::new(), "/m/b.flac", "B", "Artist", "Album");
        t2.replaygain_track_db = Some(-3.0);
        repo.upsert(&t1).unwrap();
        repo.upsert(&t2).unwrap();

        // Only the track without loudness data is queued for scanning.
        let missing = repo.list_missing_replaygain().unwrap();
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].1, PathBuf::from("/m/a.flac"));

        repo.set_loudness(&missing[0].0, Some(-7.5), Some(0.91), Some(-14.2))
            .unwrap();
        let got = repo.get_by_id(&missing[0].0).unwrap().unwrap();
        assert_eq!(got.replaygain_track_db, Some(-7.5));
        assert_eq!(got.replaygain_track_peak, Some(0.91));
        assert_eq!(got.r128_loudness_lufs, Some(-14.2));

        assert_eq!(repo.list_missing_replaygain().unwrap().len(), 0);
    }

    #[test]
    fn test_album_gain_is_stored_for_every_track_of_the_album() {
        let db = Database::in_memory().expect("In-memory DB creation failed");
        let repo = TrackRepo::new(db.clone());

        let a = sample_track(TrackId::new(), "/m/a.flac", "A", "Artist", "Album");
        let b = sample_track(TrackId::new(), "/m/b.flac", "B", "Artist", "Album");
        let other = sample_track(TrackId::new(), "/m/c.flac", "C", "Artist", "Other");
        repo.upsert(&a).unwrap();
        repo.upsert(&b).unwrap();
        repo.upsert(&other).unwrap();

        let updated = repo
            .set_album_loudness("Album", "Artist", Some(-6.25), Some(0.51))
            .unwrap();
        assert_eq!(updated, 2, "both tracks of the album are updated");

        for id in [a.id, b.id] {
            let got = repo.get_by_id(&id).unwrap().unwrap();
            assert_eq!(got.replaygain_album_db, Some(-6.25));
            assert_eq!(got.replaygain_album_peak, Some(0.51));
        }
        // A different album is untouched.
        let got = repo.get_by_id(&other.id).unwrap().unwrap();
        assert_eq!(got.replaygain_album_db, None);
    }

    #[test]
    fn test_skip_count_and_dsp_profile_round_trip() {
        let db = Database::in_memory().expect("In-memory DB creation failed");
        let repo = TrackRepo::new(db.clone());
        let dsp = TrackDspRepo::new(db.clone());

        let track = sample_track(TrackId::new(), "/m/a.flac", "A", "Artist", "Album");
        repo.upsert(&track).unwrap();

        // A skip is counted.
        repo.increment_skip_count(&track.id).unwrap();
        repo.increment_skip_count(&track.id).unwrap();
        let got = repo.get_by_id(&track.id).unwrap().unwrap();
        assert_eq!(got.skip_count, 2);
        assert_eq!(got.play_count, 0, "a skip is not a play");

        // The most-skipped list finds it.
        let skipped = repo.list_most_skipped(10).unwrap();
        assert_eq!(skipped.len(), 1);
        assert_eq!(skipped[0].id, track.id);

        // A per-track DSP profile round-trips.
        let profile = TrackDspProfile {
            graphic_gains: vec![1.5, -2.0],
            graphic_enabled: true,
            graphic_preamp_db: -3.0,
            overrides: None,
            replaygain_override_db: Some(-2.5),
        };
        dsp.set(&track.id, &profile).unwrap();
        let read = dsp
            .get(&track.id)
            .unwrap()
            .expect("the profile must be there");
        assert_eq!(read, profile);
        assert!(!read.is_neutral());

        // And it can be removed.
        dsp.clear(&track.id).unwrap();
        assert!(dsp.get(&track.id).unwrap().is_none());
    }

    #[test]
    fn test_wal_concurrent_read_while_writing() {
        let temp_path =
            std::env::temp_dir().join(format!("shadow_wal_test_{}.db", uuid::Uuid::new_v4()));
        let db = Database::open(&temp_path).expect("failed to open disk DB");
        let repo = TrackRepo::new(db.clone());

        let track = sample_track(TrackId::new(), "/m/wal_test.flac", "WAL", "Artist", "Album");
        repo.upsert(&track).expect("upsert failed");

        let (tx_started, rx_started) = std::sync::mpsc::channel();
        let (tx_finish, rx_finish) = std::sync::mpsc::channel();

        let db_writer = db.clone();
        let track_id_str = track.id.to_string();
        let writer_handle = std::thread::spawn(move || {
            db_writer
                .with_write_conn(|conn| {
                    let tx = conn.transaction().expect("begin tx");
                    tx.execute(
                        "UPDATE tracks SET play_count = 99 WHERE id = ?1;",
                        rusqlite::params![track_id_str],
                    )
                    .expect("update");
                    tx_started.send(()).unwrap();
                    rx_finish.recv().unwrap();
                    tx.commit().expect("commit");
                    Ok(())
                })
                .unwrap();
        });

        // Wait until writer is inside the transaction holding the writer lock
        rx_started.recv().unwrap();

        // While writer is still in-flight, reader queries via with_read_conn immediately without blocking
        let start = std::time::Instant::now();
        let count = repo.count().expect("read during active write transaction");
        let duration = start.elapsed();

        assert_eq!(count, 1);
        assert!(
            duration < std::time::Duration::from_millis(500),
            "read must not be blocked by writer lock"
        );

        // Release writer
        tx_finish.send(()).unwrap();
        writer_handle.join().unwrap();

        let _ = std::fs::remove_file(&temp_path);
        let _ = std::fs::remove_file(format!("{}-wal", temp_path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", temp_path.display()));
    }

    /// list_feedback returns the MOST RECENT window (oldest-first within
    /// it), not the first events ever recorded.
    #[test]
    fn list_feedback_returns_the_recent_window() {
        use recommendation::{FeedbackEvent, FeedbackKind};
        let db = Database::in_memory().expect("in-memory DB");
        let repo = RecommendationRepo::new(db.clone());
        // Feedback rows FK to tracks: seed the three tracks first.
        let track_repo = TrackRepo::new(db);
        for n in 1..=3u128 {
            track_repo
                .upsert(&sample_track(
                    TrackId::from_u128(n),
                    &format!("/music/feedback-{n}.flac"),
                    "Song",
                    "Artist",
                    "Album",
                ))
                .expect("seed track");
        }
        for (ts, track) in [(100i64, 1u128), (200, 2), (300, 3)] {
            repo.record_feedback(&FeedbackEvent {
                track_id: track,
                timestamp_ms: ts,
                session_id: Some(1),
                kind: FeedbackKind::Liked,
            })
            .expect("record");
        }
        let recent = repo.list_feedback(2).expect("list recent");
        let stamps: Vec<i64> = recent.iter().map(|e| e.timestamp_ms).collect();
        assert_eq!(stamps, [200, 300]);
    }

    /// A corrupt settings blob loads as defaults (launch must not fail),
    /// but the raw payload is preserved under a timestamped key instead
    /// of being destroyed by the next save.
    #[test]
    fn corrupt_settings_are_preserved_before_defaulting() {
        let db = Database::in_memory().expect("in-memory DB");
        let repo = SettingsRepo::new(db.clone());
        repo.set_value("app_settings", "{not valid json")
            .expect("seed corrupt");

        let loaded = repo.load().expect("load falls back to defaults");
        assert_eq!(loaded, AppSettings::default());

        let preserved: Vec<String> = db
            .with_read_conn(|conn| {
                let mut stmt = conn
                    .prepare("SELECT key FROM settings WHERE key LIKE 'app_settings_corrupt_%';")
                    .expect("prepare");
                let rows = stmt
                    .query_map([], |r| r.get::<_, String>(0))
                    .expect("query");
                Ok(rows.flatten().collect::<Vec<_>>())
            })
            .expect("list preserved keys");
        assert_eq!(
            preserved.len(),
            1,
            "exactly one preserved copy: {preserved:?}"
        );
        let raw = repo
            .get_value(&preserved[0])
            .expect("read preserved")
            .expect("preserved value exists");
        assert_eq!(raw, "{not valid json");
    }

    /// Regression guard for the read-connection split: on a file-backed
    /// database the reader connection is READ_ONLY, so any repo method
    /// switched to it that secretly writes fails loudly here. (In-memory
    /// databases share one connection and cannot catch that mistake.)
    /// Every read method across the repos must succeed against the
    /// read-only connection.
    #[test]
    fn every_switched_reader_runs_on_the_read_only_connection() {
        let temp_path = std::env::temp_dir().join(format!(
            "shadowplayer_reader_repos_{}.db",
            std::process::id()
        ));
        let db = Database::open(&temp_path).expect("file DB");
        let track = sample_track(
            TrackId::from_u128(42),
            "/music/reader/01.flac",
            "Reader Song",
            "Reader Artist",
            "Reader Album",
        );
        TrackRepo::new(db.clone())
            .upsert(&track)
            .expect("seed track");

        // Playlist reads.
        let playlists = PlaylistRepo::new(db.clone());
        playlists.create("Mix", None).expect("seed playlist");
        assert!(!playlists.list().expect("list").is_empty());
        assert!(!playlists.search("Mix", 5).expect("search").is_empty());
        let pl_id = playlists.list().expect("list again")[0].id;
        let _ = playlists.get_tracks(&pl_id).expect("get_tracks");
        let _ = playlists.get_tracks_resolved(&pl_id).expect("resolved");
        let _ = playlists.links(&pl_id).expect("links");

        // Smart playlist reads.
        let smart = SmartPlaylistRepo::new(db.clone());
        let _ = smart.list().expect("smart list");
        let _ = smart.get(&pl_id).expect("smart get");
        let sp = domain::smart::SmartPlaylist {
            id: pl_id,
            name: "Smart".to_string(),
            match_all: true,
            rules: Vec::new(),
            limit_count: None,
            sort_by: None,
            sort_desc: false,
            created_at: 0,
            updated_at: 0,
            rules_unreadable: false,
        };
        let _ = smart.evaluate(&sp).expect("smart evaluate");

        // History / queue reads.
        let history = HistoryRepo::new(db.clone());
        let _ = history.list_recently_played(5).expect("recently played");
        let _ = history.list_most_played(5).expect("most played");
        let _ = history.list_scrobbles(5).expect("scrobbles");
        assert_eq!(history.count_scrobbles().expect("scrobble count"), 0);
        let queue = QueueRepo::new(db.clone());
        let _ = queue.load_queue().expect("load queue");

        // Library node reads.
        let _ = ScanRootsRepo::new(db.clone()).list().expect("scan roots");
        let albums = AlbumRepo::new(db.clone());
        let _ = albums.list().expect("albums");
        let _ = albums
            .get_tracks_by_album("Reader Album", "Reader Artist")
            .expect("tracks by album");
        let notes = AlbumNotesRepo::new(db.clone());
        let _ = notes.list().expect("notes");
        let _ = notes.ids_with_notes().expect("ids with notes");
        let artists = ArtistRepo::new(db.clone());
        let _ = artists.list().expect("artists");
        let _ = artists
            .get_tracks_by_artist("Reader Artist")
            .expect("tracks by artist");
        let genres = GenreRepo::new(db.clone());
        let _ = genres.list().expect("genres");
        let _ = genres
            .get_tracks_by_genre("Synthwave")
            .expect("tracks by genre");

        // Recommendation reads.
        let rec = RecommendationRepo::new(db.clone());
        let _ = rec.track_count().expect("track count");
        let _ = rec.feature_count(1).expect("feature count");
        let _ = rec.list_catalog_tracks(1).expect("catalog");
        let _ = rec.list_tracks_missing_features(1).expect("missing");
        let _ = rec.list_feedback(5).expect("feedback");
        assert_eq!(rec.feedback_count().expect("feedback count"), 0);

        // Settings, EQ presets, zones, media, DSP profile reads.
        let settings = SettingsRepo::new(db.clone());
        let _ = settings.load().expect("settings load");
        let _ = settings.get_value("nope").expect("settings get");
        let eq = EqPresetsRepo::new(db.clone());
        let _ = eq.list().expect("eq list");
        let _ = eq.get("nope").expect("eq get");
        let _ = eq.default_preset().expect("eq default");
        let _ = eq.find_for_output("nope").expect("eq for output");
        let zone = ZoneRepo::new(db.clone());
        let _ = zone.list_zones().expect("zones");
        let _ = zone.list_rules().expect("rules");
        let _ = WaveformRepo::new(db.clone())
            .get(&track.id)
            .expect("waveform get");
        assert_eq!(
            WaveformRepo::new(db.clone())
                .count()
                .expect("waveform count"),
            0
        );
        let _ = BiographyRepo::new(db.clone())
            .get("artist", "Reader Artist")
            .expect("biography get");
        let _ = TrackDspRepo::new(db.clone())
            .get(&track.id)
            .expect("dsp get");
        let _ = TrackDspRepo::new(db.clone()).list().expect("dsp list");

        drop(db);
        let _ = std::fs::remove_file(&temp_path);
        let _ = std::fs::remove_file(format!("{}-wal", temp_path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", temp_path.display()));
    }
}
