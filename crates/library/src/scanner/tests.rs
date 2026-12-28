use super::*;
use database::{FavoritesRepo, TrackRepo};
use domain::models::{SortField, SortOrder};
use std::path::PathBuf;

/// Minimal 16-bit mono PCM WAV carrying a sine tone.
fn write_wav(path: &Path, freq: f32, secs: f32) {
    let sr = 44_100u32;
    let n = (sr as f32 * secs) as u32;
    let mut data = Vec::with_capacity(n as usize * 2);
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let s = (2.0 * std::f32::consts::PI * freq * t).sin();
        data.extend_from_slice(&((s * 0.4 * i16::MAX as f32) as i16).to_le_bytes());
    }
    let data_len = data.len() as u32;
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sr.to_le_bytes());
    out.extend_from_slice(&(sr * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&data);
    std::fs::write(path, out).expect("write wav");
}

fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "sp_scan_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

fn scan(scanner: &LibraryScanner, root: &Path) {
    scanner.scan_directory(root, Arc::new(AtomicBool::new(false)), None);
}

/// End-to-end: moving a file to a new folder must not orphan its identity.
#[test]
fn moved_file_keeps_its_identity() {
    let root = temp_root("relink");
    let dir_a = root.join("a");
    let dir_b = root.join("b");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();
    let original = dir_a.join("track.wav");
    write_wav(&original, 440.0, 1.0);

    let db = Database::in_memory().expect("in-memory db");
    let scanner = LibraryScanner::new(db.clone(), Arc::new(ArtworkManager::new(root.join("art"))));
    let repo = TrackRepo::new(db.clone());

    scan(&scanner, &root);
    assert_eq!(repo.count().unwrap(), 1);
    let before = repo
        .list(SortField::Title, SortOrder::Ascending)
        .unwrap()
        .remove(0);
    assert!(
        before.content_hash.is_some(),
        "the scan must fingerprint the file"
    );
    FavoritesRepo::new(db.clone()).add(&before.id).unwrap();

    // Rows indexed before fingerprints existed are backfilled by a plain
    // re-scan even though the file itself is unchanged.
    repo.set_content_hash(&before.id, None).unwrap();
    scan(&scanner, &root);
    assert!(
        repo.get_by_id(&before.id)
            .unwrap()
            .unwrap()
            .content_hash
            .is_some(),
        "an unchanged file must have its fingerprint backfilled"
    );

    // Move the file into another folder under the same root.
    let moved = dir_b.join("renamed.wav");
    std::fs::rename(&original, &moved).unwrap();

    scan(&scanner, &root);

    assert_eq!(
        repo.count().unwrap(),
        1,
        "a moved file must not be indexed twice"
    );
    let after = repo
        .get_by_id(&before.id)
        .expect("the original id must survive")
        .expect("row still present");
    assert_eq!(after.path, moved, "the row follows the file");
    assert!(
        FavoritesRepo::new(db.clone())
            .list()
            .unwrap()
            .iter()
            .any(|t| t.id == before.id),
        "favourite must survive the move"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// A file shorter than a second used to divide by zero while deriving its
/// bitrate, which aborted the whole scan.
#[test]
fn sub_second_files_do_not_abort_the_scan() {
    let root = temp_root("short");
    write_wav(&root.join("jingle.wav"), 440.0, 0.5);

    let db = Database::in_memory().expect("in-memory db");
    let scanner = LibraryScanner::new(db.clone(), Arc::new(ArtworkManager::new(root.join("art"))));
    let repo = TrackRepo::new(db.clone());

    scan(&scanner, &root);

    assert_eq!(repo.count().unwrap(), 1);
    assert!(repo.list_paths_under_prefix(&root).unwrap()[0]
        .1
        .ends_with("jingle.wav"));

    let _ = std::fs::remove_dir_all(&root);
}

/// A parallel scan of many files must index every one exactly once —
/// the extraction pool must not drop or duplicate results under
/// backpressure.
#[test]
fn many_files_are_all_indexed_once() {
    let root = temp_root("many");
    for i in 0..40 {
        write_wav(&root.join(format!("track{i:02}.wav")), 440.0, 0.2);
    }

    let db = Database::in_memory().expect("in-memory db");
    let scanner = LibraryScanner::new(db.clone(), Arc::new(ArtworkManager::new(root.join("art"))));
    let repo = TrackRepo::new(db.clone());

    scan(&scanner, &root);
    assert_eq!(repo.count().unwrap(), 40);
    let paths = repo.list_paths_under_prefix(&root).unwrap();
    assert_eq!(paths.len(), 40);
    let mut names: Vec<String> = paths
        .iter()
        .map(|(_, p)| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 40, "every file indexed exactly once");

    let _ = std::fs::remove_dir_all(&root);
}

/// A scan cancelled before it starts must index nothing and must not
/// hang waiting on the extraction pool.
#[test]
fn preset_cancellation_indexes_nothing() {
    let root = temp_root("cancel");
    write_wav(&root.join("track.wav"), 440.0, 0.5);

    let db = Database::in_memory().expect("in-memory db");
    let scanner = LibraryScanner::new(db.clone(), Arc::new(ArtworkManager::new(root.join("art"))));
    let repo = TrackRepo::new(db.clone());

    scanner.scan_directory(&root, Arc::new(AtomicBool::new(true)), None);
    assert_eq!(repo.count().unwrap(), 0);

    let _ = std::fs::remove_dir_all(&root);
}

/// One album image plus its `.cue` sheet must produce the sheet's tracks
/// only — not the tracks *and* a full-length copy of the image.
#[test]
fn a_cue_album_is_indexed_once() {
    let root = temp_root("cue");
    write_wav(&root.join("image.wav"), 440.0, 2.0);
    std::fs::write(
        root.join("album.cue"),
        "PERFORMER \"Someone\"\nTITLE \"An Album\"\nFILE \"image.wav\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"One\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Two\"\n    INDEX 01 00:01:00\n",
    )
    .unwrap();

    let db = Database::in_memory().expect("in-memory db");
    let scanner = LibraryScanner::new(db.clone(), Arc::new(ArtworkManager::new(root.join("art"))));
    let repo = TrackRepo::new(db.clone());

    scan(&scanner, &root);

    let rows = repo.list_paths_under_prefix(&root).unwrap();
    assert_eq!(rows.len(), 2, "two CUE tracks, no separate album image");
    for (_, path) in &rows {
        let parsed = domain::cue::parse_cue_virtual_path(path.to_str().unwrap())
            .expect("a CUE virtual path");
        assert!(
            parsed.sheet.is_some(),
            "the sheet must be recorded so playback does not have to guess"
        );
    }

    // A second scan must be stable (nothing new, nothing pruned).
    scan(&scanner, &root);
    assert_eq!(repo.count().unwrap(), 2);

    let _ = std::fs::remove_dir_all(&root);
}

/// An unchanged track still rebuilds a missing per-track artwork thumbnail.
#[test]
fn unchanged_tracks_restore_missing_artwork() {
    let root = temp_root("artwork_backfill");
    let song = root.join("track.wav");
    write_wav(&song, 440.0, 0.2);
    let cover = root.join("cover.png");
    image::RgbImage::from_pixel(8, 8, image::Rgb([0x40, 0x80, 0xC0]))
        .save(&cover)
        .expect("write cover");

    let db = Database::in_memory().expect("in-memory db");
    let artwork_mgr = Arc::new(ArtworkManager::new(root.join("art")));
    let scanner = LibraryScanner::new(db.clone(), artwork_mgr.clone());
    let repo = TrackRepo::new(db.clone());

    scan(&scanner, &root);
    let track = repo
        .list(SortField::Title, SortOrder::Ascending)
        .unwrap()
        .remove(0);
    let cached = artwork_mgr.get_cached_thumbnail_path(&track.id);
    assert!(cached.exists(), "the first scan creates per-track artwork");

    std::fs::remove_file(&cached).unwrap();
    scan(&scanner, &root);
    assert!(
        cached.exists(),
        "an unchanged track re-extracts when its cached artwork is missing"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// Files removed from disk must leave the library on the next scan.
#[test]
fn files_deleted_from_disk_are_pruned() {
    let root = temp_root("prune");
    write_wav(&root.join("keep.wav"), 440.0, 1.0);
    write_wav(&root.join("drop.wav"), 660.0, 1.0);

    let db = Database::in_memory().expect("in-memory db");
    let scanner = LibraryScanner::new(db.clone(), Arc::new(ArtworkManager::new(root.join("art"))));
    let repo = TrackRepo::new(db.clone());

    scan(&scanner, &root);
    assert_eq!(repo.count().unwrap(), 2);

    std::fs::remove_file(root.join("drop.wav")).unwrap();
    scan(&scanner, &root);

    assert_eq!(
        repo.count().unwrap(),
        1,
        "the missing file is reconciled away"
    );
    assert!(repo.list_paths_under_prefix(&root).unwrap()[0]
        .1
        .ends_with("keep.wav"));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn disk_for_path_picks_the_longest_mount_and_strips_partitions() {
    let mounts = "\
/dev/sda1 / ext4 rw,relatime 0 0
tmpfs /run tmpfs rw 0 0
/dev/nvme0n1p2 /home ext4 rw 0 0
/dev/sdb1 /mnt/media\\040drive ext4 rw 0 0
overlay /var/lib/docker overlay rw 0 0
";
    // Longest matching mountpoint wins; NVMe partition suffix stripped.
    assert_eq!(
        disk_for_path(mounts, Path::new("/home/user/Music")),
        Some("nvme0n1".to_string())
    );
    // Root filesystem device, partition digit stripped.
    assert_eq!(
        disk_for_path(mounts, Path::new("/etc")),
        Some("sda".to_string())
    );
    // Escaped-space mountpoint still matches.
    assert_eq!(
        disk_for_path(mounts, Path::new("/mnt/media drive/album.flac")),
        Some("sdb".to_string())
    );
    // Non-device mounts (overlay) resolve to no disk.
    assert_eq!(disk_for_path(mounts, Path::new("/var/lib/docker/x")), None);
}

#[test]
fn removals_survive_reopen_and_automatic_scans_until_explicit_import_or_rescan() {
    let root = temp_root("removed");
    let music = root.join("music");
    let album = music.join("album");
    let sibling = music.join("album-2");
    std::fs::create_dir_all(&album).unwrap();
    std::fs::create_dir_all(&sibling).unwrap();
    let a = album.join("one.wav");
    let b = sibling.join("two.wav");
    let new = album.join("new.wav");
    write_wav(&a, 440.0, 1.0);
    write_wav(&b, 220.0, 1.0);
    let open = || {
        let db = Database::open(root.join("library.sqlite")).unwrap();
        let scanner =
            LibraryScanner::new(db.clone(), Arc::new(ArtworkManager::new(root.join("art"))));
        (TrackRepo::new(db), scanner)
    };
    let original = {
        let (repo, scanner) = open();
        scan(&scanner, &music);
        let first = repo.get_by_path(&a).unwrap().unwrap();
        let second = repo.get_by_path(&b).unwrap().unwrap();
        repo.remove_from_library(&first.id).unwrap();
        repo.remove_from_library(&second.id).unwrap();
        first
    };
    assert!(a.exists() && b.exists());
    write_wav(&new, 880.0, 1.0);
    {
        let (repo, scanner) = open();
        scan(&scanner, &music);
        assert!(repo.get_by_path(&a).unwrap().is_none());
        assert!(repo.get_by_path(&b).unwrap().is_none());
        assert!(repo.get_by_path(&new).unwrap().is_some());
        repo.import_track(&original).unwrap();
        assert!(repo.get_by_path(&a).unwrap().is_some());
        assert!(repo.get_by_path(&b).unwrap().is_none());
        let before = repo.removal_generation().unwrap();
        repo.remove_from_library(&original.id).unwrap();
        repo.upsert_scanned_batch(&[original], before).unwrap();
        assert!(
            repo.get_by_path(&a).unwrap().is_none(),
            "stale batch resurrected a track"
        );
        scanner.scan_with_mode(
            &album,
            Arc::new(AtomicBool::new(false)),
            None,
            ScanMode::Manual,
        );
        assert!(repo.get_by_path(&a).unwrap().is_some());
        assert!(repo.get_by_path(&b).unwrap().is_none());
    }
    {
        let (repo, scanner) = open();
        scan(&scanner, &music);
        assert!(repo.get_by_path(&a).unwrap().is_some());
        assert!(repo.get_by_path(&b).unwrap().is_none());
        assert_eq!(repo.removed_paths().unwrap(), HashSet::from([b]));
    }
    std::fs::remove_dir_all(root).unwrap();
}
