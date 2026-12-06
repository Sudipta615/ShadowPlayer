//! TrackRepo loudness and ReplayGain storage.

use super::super::TrackRepo;
use crate::repos::common::parse_id;
use domain::ids::*;
use domain::paths::decode_path_key;
use rusqlite::{params, Result};
use std::path::PathBuf;

impl TrackRepo {
    /// Store measured loudness values for a track (ReplayGain scan results).
    pub fn set_loudness(
        &self,
        id: &TrackId,
        replaygain_track_db: Option<f32>,
        replaygain_track_peak: Option<f32>,
        r128_loudness_lufs: Option<f32>,
    ) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "UPDATE tracks
                    SET replaygain_track_db = ?1,
                        replaygain_track_peak = ?2,
                        r128_loudness_lufs = ?3
                  WHERE id = ?4;",
                params![
                    replaygain_track_db,
                    replaygain_track_peak,
                    r128_loudness_lufs,
                    id.to_string()
                ],
            )?;
            Ok(())
        })
    }

    /// Store an album's ReplayGain gain for every track of that album.
    ///
    /// ReplayGain 2.0's album gain belongs to the album, not to a track, so
    /// every track of the album carries the same value. The album is
    /// identified by name and artist, which is how the library groups it.
    pub fn set_album_loudness(
        &self,
        album: &str,
        artist: &str,
        replaygain_album_db: Option<f32>,
        replaygain_album_peak: Option<f32>,
    ) -> Result<usize> {
        self.db.with_conn(|conn| {
            let updated = conn.execute(
                "UPDATE tracks
                    SET replaygain_album_db = ?1,
                        replaygain_album_peak = ?2
                  WHERE album = ?3 AND artist = ?4;",
                params![replaygain_album_db, replaygain_album_peak, album, artist],
            )?;
            Ok(updated)
        })
    }

    /// Tracks that have no measured loudness yet, for a library-wide scan.
    pub fn list_missing_replaygain(&self) -> Result<Vec<(TrackId, PathBuf)>> {
        Ok(self
            .list_missing_replaygain_with_album()?
            .into_iter()
            .map(|(id, path, _, _)| (id, path))
            .collect())
    }

    /// Tracks that have no measured loudness yet, with the album they belong
    /// to.
    ///
    /// The album and artist are needed because ReplayGain's album gain is a
    /// property of the album, so the scan has to group its results by album
    /// before it can compute one.
    pub fn list_missing_replaygain_with_album(
        &self,
    ) -> Result<Vec<(TrackId, PathBuf, String, String)>> {
        self.db.with_read_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, path, album, artist FROM tracks
                  WHERE replaygain_track_db IS NULL
                  ORDER BY artist COLLATE NOCASE ASC, album COLLATE NOCASE ASC;",
            )?;
            let iter = stmt.query_map([], |row| {
                let id: String = row.get(0)?;
                let path: String = row.get(1)?;
                let album: String = row.get(2)?;
                let artist: String = row.get(3)?;
                Ok((
                    parse_id(&id, "tracks.id")?,
                    decode_path_key(&path),
                    album,
                    artist,
                ))
            })?;
            let mut out = Vec::new();
            for r in iter {
                out.push(r?);
            }
            Ok(out)
        })
    }
}
