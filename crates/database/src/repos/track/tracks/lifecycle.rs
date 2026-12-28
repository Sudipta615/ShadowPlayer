//! TrackRepo lifecycle: deletes, metadata updates, scan entries, search, folders.

use super::super::{TrackRepo, TrackScanEntry};
use crate::repos::common::{fts_query, like_prefix, map_track, parse_id};
use domain::ids::*;
use domain::models::*;
use domain::paths::decode_path_key;
use rusqlite::{params, Result};
use std::path::{Path, PathBuf};

impl TrackRepo {
    pub fn increment_play_count(&self, id: &TrackId) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "UPDATE tracks SET play_count = play_count + 1, last_played_at = strftime('%s', 'now') WHERE id = ?1;",
                params![id.to_string()],
            )?;
            Ok(())
        })
    }

    /// Keep a file left on disk out of automatic scans, atomically with removal.
    pub fn remove_from_library(&self, id: &TrackId) -> Result<()> {
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT OR REPLACE INTO library_removals(path) SELECT path FROM tracks WHERE id = ?1",
                params![id.to_string()],
            )?;
            tx.execute("DELETE FROM tracks WHERE id = ?1", params![id.to_string()])?;
            tx.commit()
        })
    }

    pub fn removal_generation(&self) -> Result<i64> {
        self.db.with_read_conn(|conn| {
            conn.query_row(
                "SELECT COALESCE(MAX(generation), 0) FROM library_removals",
                [],
                |row| row.get(0),
            )
        })
    }

    pub fn removed_paths(&self) -> Result<std::collections::HashSet<PathBuf>> {
        self.db.with_read_conn(|conn| {
            let mut stmt = conn.prepare("SELECT path FROM library_removals")?;
            let rows = stmt.query_map([], |row| Ok(decode_path_key(&row.get::<_, String>(0)?)))?;
            rows.collect()
        })
    }

    pub fn delete(&self, id: &TrackId) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute("DELETE FROM tracks WHERE id = ?1;", params![id.to_string()])?;
            Ok(())
        })
    }

    /// Delete multiple tracks in a single transaction to reduce disk sync overhead.
    pub fn delete_batch(&self, ids: &[TrackId]) -> Result<usize> {
        if ids.is_empty() {
            return Ok(0);
        }
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            let mut count = 0;
            {
                let mut stmt = tx.prepare_cached("DELETE FROM tracks WHERE id = ?1;")?;
                for id in ids {
                    count += stmt.execute(params![id.to_string()])?;
                }
            }
            tx.commit()?;
            Ok(count)
        })
    }

    /// Update the user-editable metadata tags of a track. Content that is
    /// derived from the file itself (path, duration, format, ...) is untouched.
    pub fn update_metadata(&self, track: &Track) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "UPDATE tracks SET
                    title = ?1, artist = ?2, album = ?3, genre = ?4, year = ?5,
                    track_number = ?6, disc_number = ?7
                 WHERE id = ?8;",
                params![
                    track.title,
                    track.artist,
                    track.album,
                    track.genre,
                    track.year,
                    track.track_number,
                    track.disc_number,
                    track.id.to_string(),
                ],
            )?;
            Ok(())
        })
    }

    /// Deletes every track *inside* `prefix`. Returns the number of rows
    /// removed. Foreign-key cascades clean up favorites, playlist entries, play
    /// history and lyrics; the FTS delete trigger fires too.
    ///
    /// The prefix is matched up to and including its trailing separator, so
    /// deleting `/music/rock` leaves `/music/rockabilly` alone.
    pub fn delete_by_path_prefix(&self, prefix: &Path) -> Result<usize> {
        let like = like_prefix(prefix);
        self.db.with_conn(|conn| {
            let n = conn.execute(
                "DELETE FROM tracks WHERE path LIKE ?1 ESCAPE '\\';",
                params![like],
            )?;
            Ok(n)
        })
    }

    /// Every (id, path) pair inside `prefix`, for reconciling a scan root with
    /// what is actually on disk.
    pub fn list_paths_under_prefix(&self, prefix: &Path) -> Result<Vec<(TrackId, PathBuf)>> {
        let like = like_prefix(prefix);
        self.db.with_read_conn(|conn| {
            let mut stmt =
                conn.prepare("SELECT id, path FROM tracks WHERE path LIKE ?1 ESCAPE '\\';")?;
            let iter = stmt.query_map(params![like], |row| {
                let id: String = row.get(0)?;
                let path: String = row.get(1)?;
                Ok((parse_id(&id, "tracks.id")?, decode_path_key(&path)))
            })?;
            let mut out = Vec::new();
            for r in iter {
                out.push(r?);
            }
            Ok(out)
        })
    }

    /// Fast census of all tracks in `prefix` with their file identity and timestamp info.
    /// Used by the library scanner to check for unchanged tracks in memory without issuing
    /// thousands of individual SELECT queries over spinning disk.
    pub fn list_scan_entries_under_prefix(
        &self,
        prefix: &Path,
    ) -> Result<std::collections::HashMap<PathBuf, TrackScanEntry>> {
        let like = like_prefix(prefix);
        self.db.with_read_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, path, mtime_unix_secs, mtime_nanos, file_size_bytes, content_hash, file_id
                 FROM tracks WHERE path LIKE ?1 ESCAPE '\\';",
            )?;
            let iter = stmt.query_map(params![like], |row| {
                let id_str: String = row.get(0)?;
                let path_str: String = row.get(1)?;
                let mtime_unix_secs: i64 = row.get(2)?;
                let mtime_nanos: u32 = row.get(3)?;
                let file_size_bytes: i64 = row.get(4)?;
                let content_hash: Option<String> = row.get(5)?;
                let file_id: Option<String> = row.get(6)?;
                let id = parse_id(&id_str, "tracks.id")?;
                let path = decode_path_key(&path_str);
                Ok((
                    path.clone(),
                    TrackScanEntry {
                        id,
                        path,
                        mtime_unix_secs,
                        mtime_nanos,
                        file_size_bytes: file_size_bytes.max(0) as u64,
                        content_hash,
                        file_id,
                    },
                ))
            })?;
            let mut map = std::collections::HashMap::new();
            for r in iter {
                let (k, v) = r?;
                map.insert(k, v);
            }
            Ok(map)
        })
    }

    pub fn search_fts(&self, query: &str, limit: usize) -> Result<Vec<Track>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        self.db.with_read_conn(|conn| {
            let Some(fts_query) = fts_query(trimmed) else {
                return Ok(Vec::new());
            };
            let mut stmt = conn.prepare(
                "SELECT t.* FROM tracks t
                 JOIN tracks_fts fts ON fts.track_id = t.id
                 WHERE tracks_fts MATCH ?1
                 ORDER BY bm25(tracks_fts)
                 LIMIT ?2;",
            )?;
            let iter = stmt.query_map(params![fts_query, limit as i64], map_track)?;
            let mut tracks = Vec::new();
            for t in iter {
                tracks.push(t?);
            }
            Ok(tracks)
        })
    }

    pub fn get_tracks_by_folder(&self, folder_path: &Path) -> Result<Vec<Track>> {
        let search = like_prefix(folder_path);
        self.db.with_read_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT * FROM tracks WHERE path LIKE ?1 ESCAPE '\\' ORDER BY path ASC;",
            )?;
            let iter = stmt.query_map(params![search], map_track)?;
            let mut tracks = Vec::new();
            for t in iter {
                tracks.push(t?);
            }
            Ok(tracks)
        })
    }
}
