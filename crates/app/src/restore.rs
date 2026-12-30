//! Startup data stewardship: staged library-restore swaps and the
//! one-shot purges of demo/eval fixture data.

use std::path::PathBuf;

use database::{Database, QueueRepo, ScrobbleRepo, SettingsRepo, TrackRepo};
use log::info;

/// Every running library user holds a shared lease, even secondary windows.
/// Only a process with an exclusive lease may replace the database.
pub(super) fn open_library_lease(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    let lease = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(sibling_with_suffix(path, ".lease"))?;
    if database::pending_restore_path(path).try_exists()? {
        match lease.try_lock() {
            Ok(()) => {
                if let Err(error) = apply_pending_restore(path) {
                    // A failed atomic install leaves the previous file intact.
                    // Never let Database::open silently create an empty library.
                    if !path.try_exists()? {
                        return Err(error);
                    }
                    log::warn!("Restore deferred, keeping current library: {error}");
                }
                lease.unlock()?;
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                log::warn!("Restore deferred until all library users exit")
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
    }
    lease.lock_shared()?;
    Ok(lease)
}

fn apply_pending_restore(db_path: &std::path::Path) -> std::io::Result<()> {
    install_restore(db_path, |from, to| std::fs::rename(from, to))
}

fn install_restore(
    db_path: &std::path::Path,
    install: impl FnOnce(&std::path::Path, &std::path::Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let pending = database::pending_restore_path(db_path);
    if !pending.try_exists()? {
        return Ok(());
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    if let Err(e) = database::prepare_restore(&pending) {
        let quarantine = sibling_with_suffix(&pending, &format!(".invalid-{ts}"));
        std::fs::rename(&pending, &quarantine)?;
        log::warn!(
            "Rejected restore ({e}), quarantined as {}",
            quarantine.display()
        );
        return Ok(());
    }
    // Never move the original out of the way. Checkpoint it, keep a
    // standalone copy and atomically replace it in a single same-dir rename.
    if db_path.try_exists()? {
        database::checkpoint_library(db_path).map_err(std::io::Error::other)?;
    }
    for path in [db_path, pending.as_path()] {
        for suffix in ["-wal", "-shm", "-journal"] {
            if sibling_with_suffix(path, suffix).try_exists()? {
                return Err(std::io::Error::other(
                    "Restore deferred: SQLite sidecar still present",
                ));
            }
        }
    }
    if db_path.try_exists()? {
        let keep = sibling_with_suffix(db_path, &format!(".pre-restore-{ts}"));
        let mut file = std::fs::File::create_new(&keep)?;
        std::io::copy(&mut std::fs::File::open(db_path)?, &mut file)?;
        file.sync_all()?;
    }
    install(&pending, db_path)?;
    info!("Installed staged library restore");
    Ok(())
}

pub(super) fn sibling_with_suffix(path: &std::path::Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

pub(super) fn purge_legacy_demo_data(db: &Database, data_dir: &std::path::Path) {
    const KEY: &str = "legacy_demo_data_purged_v1";

    let settings = SettingsRepo::new(db.clone());
    if matches!(settings.get_value(KEY), Ok(Some(_))) {
        return;
    }

    let demo_dir = data_dir.join("demo_sample_music");

    match TrackRepo::new(db.clone()).delete_by_path_prefix(&demo_dir) {
        Ok(n) if n > 0 => info!("Removed {} legacy demo track(s)", n),
        Err(e) => log::warn!("Could not purge legacy demo tracks: {}", e),
        _ => {}
    }
    if let Err(e) = QueueRepo::new(db.clone()).purge_path_prefix(&demo_dir) {
        log::warn!("Could not purge legacy demo queue entries: {e}");
    }

    if demo_dir.exists() {
        match std::fs::remove_dir_all(&demo_dir) {
            Ok(()) => info!("Removed legacy demo media directory"),
            Err(e) => log::warn!("Could not remove demo media directory: {}", e),
        }
    }

    // Record that the purge ran, so later launches do not repeat it. Failing
    // to record it only means trying again next time.
    if let Err(e) = settings.set_value(KEY, "1") {
        log::warn!("Could not record the legacy demo purge: {e}");
    }
}

/// Remove synthetic rows written by the screenshot/evaluation fixtures.
///
/// These rows describe `/eval/track_*.flac` and `/eval/scrobble_*.flac`
/// files that never existed. They were written straight through
/// `TrackRepo` by older eval builds, so a screenshot run against the
/// real profile left unplayable songs in the library. The purge runs
/// once (recorded like the demo purge): running it on every launch
/// would keep deleting rows under `/eval` — including a real library a
/// user mounted there. The prefixes stay narrowed to the exact fixture
/// shapes the eval hooks write, never the whole `/eval` tree.
pub(super) fn purge_eval_fixture_data(db: &Database) {
    const KEY: &str = "eval_fixture_data_purged_v1";

    let settings = SettingsRepo::new(db.clone());
    if matches!(settings.get_value(KEY), Ok(Some(_))) {
        return;
    }

    // Select by fixture file shape, not by raw path prefix: the LIKE
    // prefix helper appends a separator (directory semantics), which
    // cannot express "track_*" file names, and a blanket /eval purge
    // would also take a real library mounted there.
    let tracks = TrackRepo::new(db.clone());
    let fixture_ids: Vec<domain::ids::TrackId> =
        match tracks.list_paths_under_prefix(std::path::Path::new("/eval")) {
            Ok(pairs) => pairs
                .into_iter()
                .filter(|(_, p)| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("track_") || n.starts_with("scrobble_"))
                })
                .map(|(id, _)| id)
                .collect(),
            Err(e) => {
                log::warn!("Could not list evaluation fixture tracks: {e}");
                Vec::new()
            }
        };

    if !fixture_ids.is_empty() {
        // Queue entries first (mirroring the old order), then scrobbles,
        // then the tracks themselves.
        let queue = QueueRepo::new(db.clone());
        match queue.load_queue() {
            Ok(loaded) => {
                let keep: Vec<domain::ids::TrackId> = loaded
                    .iter()
                    .map(|t| t.id)
                    .filter(|id| !fixture_ids.contains(id))
                    .collect();
                if keep.len() != loaded.len() {
                    if let Err(e) = queue.save_queue(&keep) {
                        log::warn!("Could not purge evaluation queue entries: {e}");
                    }
                }
            }
            Err(e) => log::warn!("Could not read the queue to purge fixtures: {e}"),
        }

        let scrobbles = ScrobbleRepo::new(db.clone());
        for id in &fixture_ids {
            if let Err(e) = scrobbles.delete_by_track_id(id) {
                log::warn!("Could not purge evaluation scrobbles: {e}");
            }
        }

        let mut removed = 0usize;
        for id in &fixture_ids {
            match tracks.delete(id) {
                Ok(()) => removed += 1,
                Err(e) => log::warn!("Could not purge evaluation fixture track: {e}"),
            }
        }
        if removed > 0 {
            info!("Removed {removed} evaluation fixture track(s)");
        }
    }

    if let Err(e) = settings.set_value(KEY, "1") {
        log::warn!("Could not record the evaluation fixture purge: {e}");
    }
}

/// A data directory for the development evaluation hooks.
///
/// Screenshot runs seed synthetic tracks and scrobbles. If they use the real
/// profile, those rows survive the process and appear in the user's library as
/// songs whose files do not exist. When `SHADOWPLAYER_EVAL` is set, redirect
/// the whole run to a temporary profile; the real database is never opened.
#[cfg(feature = "eval-tools")]
pub(super) fn eval_mode_data_dir() -> Option<PathBuf> {
    std::env::var_os("SHADOWPLAYER_EVAL")?;
    Some(std::env::temp_dir().join("shadowplayer-eval"))
}

#[cfg(not(feature = "eval-tools"))]
pub(super) fn eval_mode_data_dir() -> Option<PathBuf> {
    None
}

// The window floor lives in `ui::layout` next to the breakpoints it has to
// agree with: the old local 1080 px floor made the 720 px sidebar rail
// unreachable. The mini player has its own smaller floor.

#[cfg(test)]
mod tests {
    use super::*;

    /// A staged restore swaps in at startup, keeps the previous
    /// database beside it, and a staged invalid file is quarantined
    /// rather than swapped over a working library.
    #[test]
    fn staged_restore_swaps_in_and_invalid_is_quarantined() {
        let dir = std::env::temp_dir().join(format!("sp_restore_swap_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("library.db");

        // Live library with marker A; backup source with marker B.
        let live = Database::open(&db_path).unwrap();
        SettingsRepo::new(live.clone())
            .set_value("marker", "live")
            .unwrap();
        drop(live);
        let src_path = dir.join("backup.db");
        let src = Database::open(&src_path).unwrap();
        SettingsRepo::new(src.clone())
            .set_value("marker", "backup")
            .unwrap();
        src.backup_to(src_path.with_extension("copy.db")).unwrap();
        drop(src);
        let backup_copy = src_path.with_extension("copy.db");

        database::stage_restore(&db_path, &backup_copy).unwrap();
        apply_pending_restore(&db_path).unwrap();

        let restored = Database::open(&db_path).unwrap();
        assert_eq!(
            SettingsRepo::new(restored.clone())
                .get_value("marker")
                .unwrap(),
            Some("backup".to_string())
        );
        drop(restored);
        let kept: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".pre-restore-") && !n.contains("-wal") && !n.contains("-shm"))
            .collect();
        assert_eq!(kept.len(), 1, "previous database kept: {kept:?}");

        // An invalid staged file must not replace the working library.
        let pending = database::pending_restore_path(&db_path);
        std::fs::write(&pending, b"not a database").unwrap();
        apply_pending_restore(&db_path).unwrap();
        let still = Database::open(&db_path).unwrap();
        assert_eq!(
            SettingsRepo::new(still).get_value("marker").unwrap(),
            Some("backup".to_string())
        );
        assert!(!pending.exists(), "invalid staged file quarantined");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn secondary_lease_defers_until_last_user_closes() {
        let dir = std::env::temp_dir().join(format!("sp_lease_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("library.db");
        let owner = open_library_lease(&path).unwrap();
        let pending = database::pending_restore_path(&path);
        Database::open(&path).unwrap().backup_to(&pending).unwrap();
        let secondary = open_library_lease(&path).unwrap();
        drop(owner);
        drop(open_library_lease(&path).unwrap());
        assert!(pending.exists());
        drop(secondary);
        drop(open_library_lease(&path).unwrap());
        assert!(!pending.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_install_preserves_committed_wal_rows() {
        let dir = std::env::temp_dir().join(format!("sp_fail_restore_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("library.db");
        let pending = database::pending_restore_path(&path);
        let db = Database::open(&path).unwrap();
        db.backup_to(&pending).unwrap();
        SettingsRepo::new(db.clone())
            .set_value("marker", "last write")
            .unwrap();
        // Recreate the files left after an unclean exit.
        let wal = sibling_with_suffix(&path, "-wal");
        let frames = std::fs::read(&wal).unwrap();
        assert!(!frames.is_empty());
        let main = std::fs::read(&path).unwrap();
        drop(db);
        std::fs::write(&path, main).unwrap();
        std::fs::write(wal, frames).unwrap();
        let err =
            install_restore(&path, |_, _| Err(std::io::Error::other("injected"))).unwrap_err();
        assert_eq!(err.to_string(), "injected");
        assert!(pending.exists());
        assert_eq!(
            SettingsRepo::new(Database::open(&path).unwrap())
                .get_value("marker")
                .unwrap()
                .as_deref(),
            Some("last write")
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn incompatible_candidate_never_replaces_live_library() {
        let dir = std::env::temp_dir().join(format!("sp_bad_schema_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("library.db");
        SettingsRepo::new(Database::open(&path).unwrap())
            .set_value("marker", "live")
            .unwrap();
        let pending = database::pending_restore_path(&path);
        Database::open(&pending)
            .unwrap()
            .with_conn(|c| {
                c.execute_batch("ALTER TABLE tracks RENAME COLUMN title TO incompatible;")
            })
            .unwrap();
        apply_pending_restore(&path).unwrap();
        assert!(!pending.exists());
        for _ in 0..2 {
            assert_eq!(
                SettingsRepo::new(Database::open(&path).unwrap())
                    .get_value("marker")
                    .unwrap()
                    .as_deref(),
                Some("live")
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn sample_track(id: domain::ids::TrackId, path: &std::path::Path) -> domain::models::Track {
        domain::models::Track {
            id,
            path: path.to_path_buf(),
            title: "Song".to_string(),
            artist: "Artist".to_string(),
            album: "Album".to_string(),
            genre: None,
            year: None,
            track_number: None,
            disc_number: None,
            duration_secs: 60.0,
            bpm: None,
            sample_rate: 44_100,
            channels: 2,
            format: "FLAC".to_string(),
            bitrate_kbps: None,
            bit_depth: None,
            is_lossless: true,
            replaygain_track_db: None,
            replaygain_track_peak: None,
            replaygain_album_db: None,
            replaygain_album_peak: None,
            r128_loudness_lufs: None,
            file_size_bytes: 1_000,
            mtime_unix_secs: 1_700_000_000,
            mtime_nanos: 0,
            content_hash: None,
            file_id: None,
            is_favorite: false,
            rating: 0,
            has_lyrics: false,
            play_count: 0,
            skip_count: 0,
            last_played_at: None,
            added_at: 1_700_000_000,
        }
    }

    /// The purge removes what it claims to remove and nothing else: only rows
    /// under the demo directory, and it runs once.
    #[test]
    fn the_legacy_demo_purge_removes_only_the_demo_library() {
        let data_dir = std::env::temp_dir().join(format!(
            "sp_app_purge_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let demo_dir = data_dir.join("demo_sample_music");
        std::fs::create_dir_all(&demo_dir).unwrap();
        std::fs::write(demo_dir.join("demo.flac"), b"demo").unwrap();

        let db = Database::in_memory().unwrap();
        let tracks = TrackRepo::new(db.clone());
        let demo_id = domain::ids::TrackId::new();
        tracks
            .upsert(&sample_track(demo_id, &demo_dir.join("demo.flac")))
            .unwrap();
        let real_id = domain::ids::TrackId::new();
        let real_path = data_dir.join("my music").join("real.flac");
        std::fs::create_dir_all(real_path.parent().unwrap()).unwrap();
        tracks.upsert(&sample_track(real_id, &real_path)).unwrap();

        purge_legacy_demo_data(&db, &data_dir);

        assert!(
            tracks.get_by_id(&demo_id).unwrap().is_none(),
            "demo row gone"
        );
        assert!(
            tracks.get_by_id(&real_id).unwrap().is_some(),
            "real row kept"
        );
        assert!(!demo_dir.exists(), "demo directory removed");

        // A second run is a no-op rather than a second attempt.
        purge_legacy_demo_data(&db, &data_dir);
        assert!(tracks.get_by_id(&real_id).unwrap().is_some());

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    /// The eval purge removes the unplayable fixture rows and everything that
    /// pointed at them, while leaving real imports and their history alone.
    #[test]
    fn the_eval_purge_removes_fixture_tracks_queue_and_scrobbles_only() {
        let db = Database::in_memory().unwrap();
        let tracks = TrackRepo::new(db.clone());
        let queue = QueueRepo::new(db.clone());
        let scrobbles = ScrobbleRepo::new(db.clone());

        let eval_id = domain::ids::TrackId::new();
        let eval = sample_track(eval_id, std::path::Path::new("/eval/track_0.flac"));
        let real_id = domain::ids::TrackId::new();
        let real = sample_track(real_id, std::path::Path::new("/music/real.flac"));
        for track in [&eval, &real] {
            tracks.upsert(track).unwrap();
            scrobbles.record_at(track, 1_700_000_000, 90.0).unwrap();
        }
        queue.save_queue(&[eval_id, real_id]).unwrap();

        purge_eval_fixture_data(&db);

        assert!(
            tracks.get_by_id(&eval_id).unwrap().is_none(),
            "fixture row removed"
        );
        assert!(
            tracks.get_by_id(&real_id).unwrap().is_some(),
            "real row kept"
        );
        let queued: Vec<_> = queue
            .load_queue()
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(queued, vec![real_id], "only the real queue entry survives");

        let history = scrobbles.list_all().unwrap();
        assert_eq!(history.len(), 1, "only the real scrobble survives");
        assert_eq!(history[0].track_id, Some(real_id));

        // The purge is safe to repeat; the second pass finds nothing.
        purge_eval_fixture_data(&db);
        assert!(tracks.get_by_id(&real_id).unwrap().is_some());
    }
}
