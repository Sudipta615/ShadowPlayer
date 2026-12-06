//! Playlist repository: manual playlists and their membership.
//! Smart playlists live in [`smart`].

mod smart;

pub use smart::SmartPlaylistRepo;

use crate::db::Database;
use domain::ids::*;
use domain::models::*;
use rusqlite::{params, Result};

use super::common::{like_substring, map_track, parse_id};

pub struct PlaylistRepo {
    db: Database,
}

impl PlaylistRepo {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub fn create(&self, name: &str, description: Option<&str>) -> Result<Playlist> {
        let id = PlaylistId::new();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        self.db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO playlists (id, name, description, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5);",
                params![id.to_string(), name, description, now, now],
            )?;
            Ok(Playlist {
                id,
                name: name.to_string(),
                description: description.map(|s| s.to_string()),
                track_count: 0,
                created_at: now,
                updated_at: now,
            })
        })
    }

    /// Playlists whose name matches `query`.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Playlist>> {
        let like = like_substring(query);
        self.db.with_read_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT p.id, p.name, p.description, p.created_at, p.updated_at,
                        COUNT(pt.track_id) as track_count
                 FROM playlists p
                 LEFT JOIN playlist_tracks pt ON pt.playlist_id = p.id
                 WHERE p.name LIKE ?1 ESCAPE '\\'
                 GROUP BY p.id
                 ORDER BY p.name COLLATE NOCASE
                 LIMIT ?2;",
            )?;
            let iter = stmt.query_map(params![like, limit as i64], |row| {
                let id_str: String = row.get(0)?;
                Ok(Playlist {
                    id: parse_id(&id_str, "playlists.id")?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    created_at: row.get(3)?,
                    updated_at: row.get(4)?,
                    track_count: row.get(5)?,
                })
            })?;
            let mut playlists = Vec::new();
            for p in iter {
                playlists.push(p?);
            }
            Ok(playlists)
        })
    }

    pub fn list(&self) -> Result<Vec<Playlist>> {
        self.db.with_read_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT p.id, p.name, p.description, p.created_at, p.updated_at,
                        COUNT(pt.track_id) as track_count
                 FROM playlists p
                 LEFT JOIN playlist_tracks pt ON pt.playlist_id = p.id
                 GROUP BY p.id
                 ORDER BY p.name COLLATE NOCASE;",
            )?;
            let iter = stmt.query_map([], |row| {
                let id_str: String = row.get(0)?;
                Ok(Playlist {
                    id: parse_id(&id_str, "playlists.id")?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    created_at: row.get(3)?,
                    updated_at: row.get(4)?,
                    track_count: row.get(5)?,
                })
            })?;
            let mut playlists = Vec::new();
            for p in iter {
                playlists.push(p?);
            }
            Ok(playlists)
        })
    }

    pub fn add_track(&self, playlist_id: &PlaylistId, track_id: &TrackId) -> Result<()> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        self.db.with_conn(|conn| {
            let next_pos: i64 = conn.query_row(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_tracks WHERE playlist_id = ?1;",
                params![playlist_id.to_string()],
                |r| r.get(0),
            )?;
            conn.execute(
                "INSERT INTO playlist_tracks (id, playlist_id, track_id, position, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5);",
                params![
                    uuid::Uuid::new_v4().to_string(),
                    playlist_id.to_string(),
                    track_id.to_string(),
                    next_pos,
                    now
                ],
            )?;
            conn.execute(
                "UPDATE playlists SET updated_at = ?1 WHERE id = ?2;",
                params![now, playlist_id.to_string()],
            )?;
            Ok(())
        })
    }

    /// Move a playlist track from one position to another, then renumber the
    /// remaining rows so the stored order stays contiguous.
    pub fn move_track(&self, playlist_id: &PlaylistId, from: usize, to: usize) -> Result<()> {
        if from == to {
            return Ok(());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            // Fast path when stored positions are the contiguous 0..n-1 the
            // writers below maintain: only the rows between `from` and `to`
            // shift, by one slot. The old code rewrote every row's position
            // (100k UPDATEs for one drag on a huge playlist). Anything
            // non-contiguous (legacy data) falls back to the full renumber,
            // which also repairs the invariant.
            let (count, max_position): (i64, i64) = tx.query_row(
                "SELECT COUNT(*), COALESCE(MAX(position), -1)
                 FROM playlist_tracks WHERE playlist_id = ?1;",
                params![playlist_id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            if count > 0 && max_position == count - 1 {
                if from >= count as usize || to >= count as usize {
                    return Ok(());
                }
                let moved_id: String = tx.query_row(
                    "SELECT id FROM playlist_tracks WHERE playlist_id = ?1 AND position = ?2;",
                    params![playlist_id.to_string(), from as i64],
                    |r| r.get(0),
                )?;
                if from < to {
                    tx.execute(
                        "UPDATE playlist_tracks SET position = position - 1
                         WHERE playlist_id = ?1 AND position > ?2 AND position <= ?3;",
                        params![playlist_id.to_string(), from as i64, to as i64],
                    )?;
                } else {
                    tx.execute(
                        "UPDATE playlist_tracks SET position = position + 1
                         WHERE playlist_id = ?1 AND position >= ?2 AND position < ?3;",
                        params![playlist_id.to_string(), to as i64, from as i64],
                    )?;
                }
                tx.execute(
                    "UPDATE playlist_tracks SET position = ?1 WHERE id = ?2;",
                    params![to as i64, moved_id],
                )?;
                tx.execute(
                    "UPDATE playlists SET updated_at = ?1 WHERE id = ?2;",
                    params![now, playlist_id.to_string()],
                )?;
                tx.commit()?;
                return Ok(());
            }
            let mut row_ids: Vec<String> = {
                let mut stmt = tx.prepare(
                    "SELECT id FROM playlist_tracks
                     WHERE playlist_id = ?1
                     ORDER BY position ASC, id ASC;",
                )?;
                let rows = stmt.query_map(params![playlist_id.to_string()], |row| {
                    row.get::<_, String>(0)
                })?;
                rows.collect::<Result<Vec<_>>>()?
            };
            if from >= row_ids.len() || to >= row_ids.len() {
                return Ok(());
            }
            let moved = row_ids.remove(from);
            row_ids.insert(to, moved);
            {
                let mut update =
                    tx.prepare("UPDATE playlist_tracks SET position = ?1 WHERE id = ?2;")?;
                for (position, row_id) in row_ids.iter().enumerate() {
                    update.execute(params![position as i64, row_id])?;
                }
            }
            tx.execute(
                "UPDATE playlists SET updated_at = ?1 WHERE id = ?2;",
                params![now, playlist_id.to_string()],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn get_tracks(&self, playlist_id: &PlaylistId) -> Result<Vec<Track>> {
        self.db.with_read_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT t.* FROM tracks t
                 JOIN playlist_tracks pt ON pt.track_id = t.id
                 WHERE pt.playlist_id = ?1
                 ORDER BY pt.position ASC;",
            )?;
            let iter = stmt.query_map(params![playlist_id.to_string()], map_track)?;
            let mut tracks = Vec::new();
            for t in iter {
                tracks.push(t?);
            }
            Ok(tracks)
        })
    }

    /// Tracks as they actually play: the playlist's own tracks followed by the
    /// contents of every linked playlist, recursively. Each playlist
    /// contributes once, at its first visit — in a diamond (A links B and C,
    /// both link D) D's tracks play once, not once per path. A link that
    /// would loop is ignored if it was written before the guard existed (the
    /// guard is in [`Self::add_link`]); a deleted linked playlist simply
    /// contributes nothing.
    pub fn get_tracks_resolved(&self, playlist_id: &PlaylistId) -> Result<Vec<Track>> {
        let mut out = Vec::new();
        let mut visited = std::collections::HashSet::new();
        self.resolve_into(playlist_id, &mut visited, &mut out)?;
        Ok(out)
    }

    fn resolve_into(
        &self,
        playlist_id: &PlaylistId,
        visited: &mut std::collections::HashSet<PlaylistId>,
        out: &mut Vec<Track>,
    ) -> Result<()> {
        // Global (not per-path) visited set: besides matching what a user
        // linking two playlists that share a third expects, a per-path set
        // re-walks shared subgraphs exponentially on layered diamonds —
        // a crafted or imported link graph could hang playback.
        if !visited.insert(*playlist_id) {
            return Ok(());
        }
        out.extend(self.get_tracks(playlist_id)?);
        for linked in self.links(playlist_id)? {
            self.resolve_into(&linked, visited, out)?;
        }
        Ok(())
    }

    /// Playlists directly referenced by `playlist_id`, in link order.
    pub fn links(&self, playlist_id: &PlaylistId) -> Result<Vec<PlaylistId>> {
        self.db.with_read_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT linked_playlist_id FROM playlist_links
                 WHERE playlist_id = ?1
                 ORDER BY position ASC, added_at ASC;",
            )?;
            let rows = stmt.query_map(params![playlist_id.to_string()], |row| {
                let raw: String = row.get(0)?;
                parse_id(&raw, "playlist_links.linked_playlist_id")
            })?;
            rows.collect::<Result<Vec<_>>>()
        })
    }

    /// Link `linked` into `playlist_id`. Returns an error if that would create
    /// a cycle. Linking the same playlist twice is a no-op.
    pub fn add_link(&self, playlist_id: &PlaylistId, linked: &PlaylistId) -> Result<()> {
        if playlist_id == linked {
            return Err(rusqlite::Error::InvalidParameterName(
                "a playlist cannot link to itself".into(),
            ));
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        self.db.with_conn(|conn| {
            let cycles: bool = conn.query_row(
                "WITH RECURSIVE reachable(id) AS (
                    SELECT linked_playlist_id FROM playlist_links WHERE playlist_id = ?1
                    UNION
                    SELECT pl.linked_playlist_id
                    FROM playlist_links pl JOIN reachable r ON pl.playlist_id = r.id
                 )
                 SELECT EXISTS(SELECT 1 FROM reachable WHERE id = ?2);",
                params![linked.to_string(), playlist_id.to_string()],
                |r| r.get(0),
            )?;
            if cycles {
                return Err(rusqlite::Error::InvalidParameterName(
                    "playlist link would create a cycle".into(),
                ));
            }
            let next: i64 = conn.query_row(
                "SELECT COALESCE(MAX(position), -1) + 1
                 FROM playlist_links WHERE playlist_id = ?1;",
                params![playlist_id.to_string()],
                |r| r.get(0),
            )?;
            conn.execute(
                "INSERT OR IGNORE INTO playlist_links
                    (playlist_id, linked_playlist_id, position, added_at)
                 VALUES (?1, ?2, ?3, ?4);",
                params![playlist_id.to_string(), linked.to_string(), next, now],
            )?;
            conn.execute(
                "UPDATE playlists SET updated_at = ?1 WHERE id = ?2;",
                params![now, playlist_id.to_string()],
            )?;
            Ok(())
        })
    }

    pub fn remove_link(&self, playlist_id: &PlaylistId, linked: &PlaylistId) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "DELETE FROM playlist_links
                 WHERE playlist_id = ?1 AND linked_playlist_id = ?2;",
                params![playlist_id.to_string(), linked.to_string()],
            )?;
            Ok(())
        })
    }

    pub fn delete(&self, id: &PlaylistId) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "DELETE FROM playlists WHERE id = ?1;",
                params![id.to_string()],
            )?;
            Ok(())
        })
    }

    /// Rename a playlist (and bump its `updated_at`). Returns an error if the
    /// new name collides with an existing playlist.
    pub fn rename(&self, id: &PlaylistId, new_name: &str) -> Result<()> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        self.db.with_conn(|conn| {
            conn.execute(
                "UPDATE playlists SET name = ?1, updated_at = ?2 WHERE id = ?3;",
                params![new_name, now, id.to_string()],
            )?;
            Ok(())
        })
    }

    /// Remove a single track from a playlist and compact the remaining
    /// positions so ordering stays contiguous.
    pub fn remove_track(&self, playlist_id: &PlaylistId, track_id: &TrackId) -> Result<()> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            // Contiguous fast path: note the gap positions first, delete,
            // then shift each gap's successors down by one (largest gap
            // first, so earlier shifts never disturb a later gap's
            // threshold). The old code rewrote every row's position —
            // 100k UPDATEs for one delete on a huge playlist. Order within
            // ties is deterministic, unlike the correlated-subquery
            // renumber this replaced (its result depended on SQLite's
            // unspecified scan order). Non-contiguous legacy data falls
            // through to the explicit ordered renumber below.
            let (count, max_position): (i64, i64) = tx.query_row(
                "SELECT COUNT(*), COALESCE(MAX(position), -1)
                 FROM playlist_tracks WHERE playlist_id = ?1;",
                params![playlist_id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            if count > 0 && max_position == count - 1 {
                let gaps: Vec<i64> = {
                    let mut stmt = tx.prepare(
                        "SELECT position FROM playlist_tracks
                         WHERE playlist_id = ?1 AND track_id = ?2
                         ORDER BY position DESC;",
                    )?;
                    let rows = stmt.query_map(
                        params![playlist_id.to_string(), track_id.to_string()],
                        |row| row.get::<_, i64>(0),
                    )?;
                    rows.collect::<Result<Vec<_>>>()?
                };
                tx.execute(
                    "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2;",
                    params![playlist_id.to_string(), track_id.to_string()],
                )?;
                for gap in gaps {
                    tx.execute(
                        "UPDATE playlist_tracks SET position = position - 1
                         WHERE playlist_id = ?1 AND position > ?2;",
                        params![playlist_id.to_string(), gap],
                    )?;
                }
                tx.execute(
                    "UPDATE playlists SET updated_at = ?1 WHERE id = ?2;",
                    params![now, playlist_id.to_string()],
                )?;
                tx.commit()?;
                return Ok(());
            }
            tx.execute(
                "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2;",
                params![playlist_id.to_string(), track_id.to_string()],
            )?;
            // Re-number positions to keep them contiguous. Done in Rust from an
            // explicitly ordered read: the previous correlated
            // `UPDATE ... (SELECT COUNT(*) FROM playlist_tracks ...)` counted the
            // rows of the table it was updating, so which number each row ended
            // up with depended on SQLite's unspecified row order within the
            // statement — the running order could survive a delete of the track
            // currently playing, or not, run to run.
            let ordered_ids: Vec<String> = {
                let mut stmt = tx.prepare(
                    "SELECT id FROM playlist_tracks
                     WHERE playlist_id = ?1
                     ORDER BY position ASC, id ASC;",
                )?;
                let rows = stmt.query_map(params![playlist_id.to_string()], |row| {
                    row.get::<_, String>(0)
                })?;
                rows.collect::<Result<Vec<_>>>()?
            };
            {
                let mut update =
                    tx.prepare("UPDATE playlist_tracks SET position = ?1 WHERE id = ?2;")?;
                for (position, row_id) in ordered_ids.iter().enumerate() {
                    update.execute(params![position as i64, row_id])?;
                }
            }
            tx.execute(
                "UPDATE playlists SET updated_at = ?1 WHERE id = ?2;",
                params![now, playlist_id.to_string()],
            )?;
            tx.commit()?;
            Ok(())
        })
    }
}
