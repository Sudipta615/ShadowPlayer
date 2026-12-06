//! TrackRepo writes: upsert and mtime maintenance.

use super::super::{TrackRepo, UPSERT_TRACK_SQL};
use crate::db::Database;
use domain::ids::*;
use domain::models::*;
use domain::paths::encode_path_key;
use rusqlite::{params, Result};

impl TrackRepo {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub fn upsert(&self, track: &Track) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                UPSERT_TRACK_SQL,
                params![
                    track.id.to_string(),
                    encode_path_key(&track.path),
                    track.title,
                    track.artist,
                    track.album,
                    track.genre,
                    track.year,
                    track.track_number,
                    track.disc_number,
                    track.duration_secs,
                    track.sample_rate,
                    track.channels as i64,
                    track.format,
                    track.bitrate_kbps,
                    track.bit_depth,
                    if track.is_lossless { 1 } else { 0 },
                    track.replaygain_track_db,
                    track.replaygain_track_peak,
                    track.r128_loudness_lufs,
                    track.replaygain_album_db,
                    track.replaygain_album_peak,
                    track.file_size_bytes as i64,
                    track.mtime_unix_secs,
                    track.mtime_nanos,
                    track.content_hash,
                    track.file_id,
                    if track.is_favorite { 1 } else { 0 },
                    track.rating.min(5) as i64,
                    if track.has_lyrics { 1 } else { 0 },
                    track.play_count,
                    track.skip_count as i64,
                    track.last_played_at,
                    track.added_at,
                    track.bpm,
                ],
            )?;

            Ok(())
        })
    }

    /// Upsert multiple tracks in a single transaction. Drastically reduces
    /// disk sync overhead on spinning HDDs and low-spec storage during scans.
    pub fn upsert_batch(&self, tracks: &[Track]) -> Result<()> {
        if tracks.is_empty() {
            return Ok(());
        }
        self.db.with_conn(|conn| {
            let tx = conn.transaction()?;
            {
                let mut stmt = tx.prepare_cached(UPSERT_TRACK_SQL)?;
                for track in tracks {
                    stmt.execute(params![
                        track.id.to_string(),
                        encode_path_key(&track.path),
                        track.title,
                        track.artist,
                        track.album,
                        track.genre,
                        track.year,
                        track.track_number,
                        track.disc_number,
                        track.duration_secs,
                        track.sample_rate,
                        track.channels as i64,
                        track.format,
                        track.bitrate_kbps,
                        track.bit_depth,
                        if track.is_lossless { 1 } else { 0 },
                        track.replaygain_track_db,
                        track.replaygain_track_peak,
                        track.r128_loudness_lufs,
                        track.replaygain_album_db,
                        track.replaygain_album_peak,
                        track.file_size_bytes as i64,
                        track.mtime_unix_secs,
                        track.mtime_nanos,
                        track.content_hash,
                        track.file_id,
                        if track.is_favorite { 1 } else { 0 },
                        track.rating.min(5) as i64,
                        if track.has_lyrics { 1 } else { 0 },
                        track.play_count,
                        track.skip_count as i64,
                        track.last_played_at,
                        track.added_at,
                        track.bpm,
                    ])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }

    /// Record a file's sub-second modification time.
    ///
    /// Used by the scanner when it accepts a second-granularity match from a row
    /// written before the column existed: the file is not re-decoded, but the
    /// next scan compares the finer value. Touches no indexed column, so it does
    /// not rewrite the search index.
    pub fn set_mtime_nanos(&self, id: &TrackId, nanos: u32) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "UPDATE tracks SET mtime_nanos = ?1 WHERE id = ?2;",
                params![nanos as i64, id.to_string()],
            )?;
            Ok(())
        })
    }
}
