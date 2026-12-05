use crate::schema::run_migrations;
use parking_lot::Mutex;
use rusqlite::{Connection, OpenFlags, Result};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone)]
pub struct Database {
    writer: Arc<Mutex<Connection>>,
    reader: Arc<Mutex<Connection>>,
    /// On-disk location for file-backed databases, `None` in-memory.
    /// Backup/restore need it: a backup must never be taken from (or a
    /// restore staged over) a path nobody can name afterwards.
    path: Option<PathBuf>,
}

impl Database {
    /// Open or create SQLite database at file path with separate writer and reader
    /// connections for non-blocking WAL reads on low-end dual-core hardware.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path_ref = path.as_ref();
        let mut writer = Connection::open(path_ref)?;
        run_migrations(&mut writer)?;

        // Open a dedicated read connection with read-only flags.
        // In WAL mode, this connection can query without locking or being locked
        // by background writer transactions (e.g. scanner or loudness passes).
        let reader = Connection::open_with_flags(
            path_ref,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        reader.busy_timeout(std::time::Duration::from_secs(5))?;
        let _ = reader.execute_batch(
            "PRAGMA cache_size = -8000;
             PRAGMA temp_store = MEMORY;
             PRAGMA mmap_size = 33554432;
             PRAGMA foreign_keys = ON;",
        );

        Ok(Self {
            writer: Arc::new(Mutex::new(writer)),
            reader: Arc::new(Mutex::new(reader)),
            path: Some(path_ref.to_path_buf()),
        })
    }

    /// Open an in-memory SQLite database (ideal for tests).
    pub fn in_memory() -> Result<Self> {
        let mut conn = Connection::open_in_memory()?;
        run_migrations(&mut conn)?;
        let shared = Arc::new(Mutex::new(conn));
        Ok(Self {
            writer: shared.clone(),
            reader: shared,
            path: None,
        })
    }

    /// The on-disk path of a file-backed database, if any.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Write a consistent backup copy of this database to `dest` using
    /// SQLite's online backup API: a point-in-time snapshot that is safe
    /// to take while scans and playback are running, unlike copying the
    /// `.db` file (which misses committed WAL contents).
    pub fn backup_to(&self, dest: impl AsRef<Path>) -> Result<()> {
        let dest = dest.as_ref();
        self.with_conn(|conn| conn.backup("main", dest, None::<fn(rusqlite::backup::Progress)>))
    }

    /// Execute a closure against the primary/writer connection.
    pub fn with_conn<F, R>(&self, f: F) -> Result<R>
    where
        F: FnOnce(&mut Connection) -> Result<R>,
    {
        let mut conn = self.writer.lock();
        f(&mut conn)
    }

    /// Explicit alias for `with_conn` for writing queries.
    pub fn with_write_conn<F, R>(&self, f: F) -> Result<R>
    where
        F: FnOnce(&mut Connection) -> Result<R>,
    {
        self.with_conn(f)
    }

    /// Execute a read-only closure against the dedicated reader connection.
    /// In WAL mode, this executes concurrently with active background writes.
    pub fn with_read_conn<F, R>(&self, f: F) -> Result<R>
    where
        F: FnOnce(&mut Connection) -> Result<R>,
    {
        let mut conn = self.reader.lock();
        f(&mut conn)
    }
}

/// Whether `path` is a usable ShadowPlayer library backup: it opens
/// read-only, passes SQLite's integrity check, and carries the core
/// tables. Restore staging runs this before anything is swapped, so a
/// random SQLite file (or a truncated copy) can never replace the
/// library at the next launch.
pub fn validate_backup_file(path: impl AsRef<Path>) -> Result<(), String> {
    let path = path.as_ref();
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("{} is not a readable database: {e}", path.display()))?;
    let integrity: String = conn
        .query_row("PRAGMA integrity_check;", [], |r| r.get(0))
        .map_err(|e| format!("integrity check failed: {e}"))?;
    if integrity != "ok" {
        return Err(format!(
            "{} failed its integrity check ({integrity})",
            path.display()
        ));
    }
    for table in ["tracks", "playlists", "settings"] {
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1);",
                [table],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if !exists {
            return Err(format!(
                "{} is missing the {table} table; it is not a ShadowPlayer library backup",
                path.display()
            ));
        }
    }
    Ok(())
}

/// The sibling path a staged restore waits at until the next launch.
pub fn pending_restore_path(db_path: &Path) -> PathBuf {
    let mut os = db_path.as_os_str().to_os_string();
    os.push(".restore-pending");
    PathBuf::from(os)
}

/// Stage `src` (a validated backup file) as the pending restore for the
/// database at `db_path`.
///
/// The swap itself happens in the app at startup, before any connection
/// opens the library: replacing a live WAL database under a running app
/// would corrupt both sides. Staging copies through SQLite's backup API
/// (so the pending file is a consistent snapshot even if `src` is a live
/// database elsewhere) and refuses anything that fails validation.
pub fn stage_restore(db_path: impl AsRef<Path>, src: impl AsRef<Path>) -> Result<(), String> {
    let src = src.as_ref();
    validate_backup_file(src)?;
    let pending = pending_restore_path(db_path.as_ref());
    let conn = Connection::open_with_flags(
        src,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("could not open {}: {e}", src.display()))?;
    conn.backup("main", &pending, None::<fn(rusqlite::backup::Progress)>)
        .map_err(|e| format!("could not stage the restore: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod backup_tests {
    use super::*;

    fn temp_db(tag: &str) -> (PathBuf, Database) {
        let path = std::env::temp_dir().join(format!(
            "sp_backup_{tag}_{}_{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let db = Database::open(&path).expect("open temp db");
        (path, db)
    }

    #[test]
    fn backup_round_trips_and_validates() {
        let (path, db) = temp_db("roundtrip");
        crate::repos::SettingsRepo::new(db.clone())
            .set_value("marker", "hello")
            .expect("write marker");
        let dest = path.with_extension("backup.db");
        db.backup_to(&dest).expect("backup");
        validate_backup_file(&dest).expect("backup validates");

        let restored = Database::open(&dest).expect("open backup");
        assert_eq!(
            crate::repos::SettingsRepo::new(restored)
                .get_value("marker")
                .expect("read marker"),
            Some("hello".to_string())
        );
        drop(db);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(format!("{}-wal", path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", path.display()));
        let _ = std::fs::remove_file(&dest);
    }

    #[test]
    fn validation_rejects_non_databases_and_missing_tables() {
        let dir = std::env::temp_dir().join(format!("sp_backup_bad_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let junk = dir.join("junk.db");
        std::fs::write(&junk, b"not a database at all").expect("write junk");
        assert!(validate_backup_file(&junk).is_err());

        let empty = dir.join("empty.db");
        let conn = Connection::open(&empty).expect("empty db");
        drop(conn);
        assert!(validate_backup_file(&empty).is_err(), "no tracks table");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn staging_refuses_invalid_sources() {
        let (path, _db) = temp_db("stagebad");
        let junk = path.with_extension("junk");
        std::fs::write(&junk, b"nope").expect("junk");
        assert!(stage_restore(&path, &junk).is_err());
        assert!(!pending_restore_path(&path).exists());
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&junk);
    }
}
