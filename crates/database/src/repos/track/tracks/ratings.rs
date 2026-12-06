//! TrackRepo ratings, favourites, and play/skip counters.

use super::super::TrackRepo;
use crate::repos::common::map_track;
use domain::ids::*;
use domain::models::*;
use rusqlite::{params, Result};

impl TrackRepo {
    pub fn set_favorite(&self, id: &TrackId, is_favorite: bool) -> Result<()> {
        self.db.with_conn(|conn| {
            let fav_int = if is_favorite { 1 } else { 0 };
            conn.execute(
                "UPDATE tracks SET is_favorite = ?1 WHERE id = ?2;",
                params![fav_int, id.to_string()],
            )?;
            if is_favorite {
                conn.execute(
                    "INSERT OR IGNORE INTO favorites (track_id, created_at) VALUES (?1, strftime('%s', 'now'));",
                    params![id.to_string()],
                )?;
            } else {
                conn.execute(
                    "DELETE FROM favorites WHERE track_id = ?1;",
                    params![id.to_string()],
                )?;
            }
            Ok(())
        })
    }

    /// Store a listener's star rating. `0` means unrated; values above five
    /// are clamped rather than becoming an unreachable sixth star.
    pub fn set_rating(&self, id: &TrackId, rating: u8) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "UPDATE tracks SET rating = ?1 WHERE id = ?2;",
                params![rating.min(5) as i64, id.to_string()],
            )?;
            Ok(())
        })
    }

    /// Rate several tracks in one transaction.
    ///
    /// Bulk rating is a common gesture (select an album, press Ctrl+4); doing
    /// one transaction per row would fsync the database once per track.
    pub fn rate_many(&self, ids: &[TrackId], rating: u8) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            {
                let mut stmt = tx.prepare("UPDATE tracks SET rating = ?1 WHERE id = ?2;")?;
                for id in ids {
                    stmt.execute(params![rating.min(5) as i64, id.to_string()])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }

    /// Clear a track's rating (set it back to unrated).
    pub fn clear_rating(&self, id: &TrackId) -> Result<()> {
        self.set_rating(id, 0)
    }

    /// Record whether a lyric was found for this track.
    pub fn set_has_lyrics(&self, id: &TrackId, has_lyrics: bool) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "UPDATE tracks SET has_lyrics = ?1 WHERE id = ?2;",
                params![if has_lyrics { 1 } else { 0 }, id.to_string()],
            )?;
            Ok(())
        })
    }

    /// Note that a track was skipped before it was heard.
    pub fn increment_skip_count(&self, id: &TrackId) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "UPDATE tracks SET skip_count = skip_count + 1 WHERE id = ?1;",
                params![id.to_string()],
            )?;
            Ok(())
        })
    }

    /// The tracks that are skipped most often.
    pub fn list_most_skipped(&self, limit: usize) -> Result<Vec<Track>> {
        self.db.with_read_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT * FROM tracks
                  WHERE skip_count > 0
                  ORDER BY skip_count DESC, title COLLATE NOCASE ASC
                  LIMIT ?1;",
            )?;
            let iter = stmt.query_map(params![limit as i64], map_track)?;
            let mut tracks = Vec::new();
            for t in iter {
                tracks.push(t?);
            }
            Ok(tracks)
        })
    }
}
