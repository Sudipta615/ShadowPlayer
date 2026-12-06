//! TrackRepo identity lookups and relinking.

use super::super::TrackRepo;
use crate::repos::common::{map_track, parse_id};
use domain::ids::*;
use domain::models::*;
use domain::paths::{decode_path_key, encode_path_key};
use rusqlite::{params, OptionalExtension, Result};
use std::path::{Path, PathBuf};

impl TrackRepo {
    pub fn get_by_id(&self, id: &TrackId) -> Result<Option<Track>> {
        self.db.with_read_conn(|conn| {
            let mut stmt = conn.prepare("SELECT * FROM tracks WHERE id = ?1;")?;
            stmt.query_row(params![id.to_string()], map_track)
                .optional()
        })
    }

    pub fn get_by_path(&self, path: &Path) -> Result<Option<Track>> {
        self.db.with_read_conn(|conn| {
            let mut stmt = conn.prepare("SELECT * FROM tracks WHERE path = ?1;")?;
            stmt.query_row(params![encode_path_key(path)], map_track)
                .optional()
        })
    }

    /// The identity of the track that already owns this content fingerprint.
    ///
    /// Returns `None` when the hash is unknown, or when it matches more than one
    /// row: an ambiguous match is ignored rather than risking the wrong relink.
    pub fn find_by_content_hash(&self, hash: &str) -> Result<Option<(TrackId, PathBuf)>> {
        self.db.with_read_conn(|conn| {
            let mut stmt =
                conn.prepare("SELECT id, path FROM tracks WHERE content_hash = ?1 LIMIT 2;")?;
            let mut rows = stmt.query(params![hash])?;
            let mut found: Vec<(TrackId, PathBuf)> = Vec::new();
            while let Some(row) = rows.next()? {
                let id: String = row.get(0)?;
                let path: String = row.get(1)?;
                found.push((parse_id(&id, "tracks.id")?, decode_path_key(&path)));
            }
            Ok(if found.len() == 1 { found.pop() } else { None })
        })
    }

    /// Point an existing track at a new location, preserving its id and hence
    /// its play counts, favourite flag, playlist membership, lyrics and
    /// artwork. Returns `false` when no such track exists.
    pub fn relink_path(
        &self,
        id: &TrackId,
        new_path: &Path,
        content_hash: Option<&str>,
    ) -> Result<bool> {
        self.db.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE tracks SET path = ?1, content_hash = ?2 WHERE id = ?3;",
                params![encode_path_key(new_path), content_hash, id.to_string()],
            )?;
            Ok(changed > 0)
        })
    }

    /// Store (or clear) a track's content fingerprint without touching anything
    /// else. Used to backfill rows indexed before fingerprints existed.
    pub fn set_content_hash(&self, id: &TrackId, content_hash: Option<&str>) -> Result<()> {
        self.db.with_conn(|conn| {
            conn.execute(
                "UPDATE tracks SET content_hash = ?1 WHERE id = ?2;",
                params![content_hash, id.to_string()],
            )?;
            Ok(())
        })
    }

    /// The rows that the filesystem says are this file.
    ///
    /// This is the lookup that survives a rename — including a rename that
    /// only changed the case, which a case-insensitive filesystem (Windows,
    /// macOS by default) treats as the same file under two spellings. The
    /// returned rows may have more than one entry only if the library was
    /// already holding duplicates before the file-identity migration merged
    /// them; the caller gets them all so it can decide.
    pub fn find_by_file_id(&self, file_id: &str) -> Result<Vec<Track>> {
        self.db.with_read_conn(|conn| {
            let mut stmt = conn.prepare("SELECT * FROM tracks WHERE file_id = ?1;")?;
            let mapped = stmt.query_map(params![file_id], map_track)?;
            let mut out = Vec::new();
            for row in mapped {
                out.push(row?);
            }
            Ok(out)
        })
    }

    /// Record a track's filesystem identity, and/or point it at a new path.
    ///
    /// The two are updated together because they change together: a file that
    /// moved keeps its identity and gains a new path.
    pub fn set_file_id_and_path(
        &self,
        id: &TrackId,
        file_id: Option<&str>,
        new_path: Option<&Path>,
    ) -> Result<bool> {
        self.db.with_conn(|conn| {
            let changed = match (file_id, new_path) {
                (Some(file_id), Some(path)) => conn.execute(
                    "UPDATE tracks SET file_id = ?1, path = ?2 WHERE id = ?3;",
                    params![file_id, encode_path_key(path), id.to_string()],
                )?,
                (Some(file_id), None) => conn.execute(
                    "UPDATE tracks SET file_id = ?1 WHERE id = ?2;",
                    params![file_id, id.to_string()],
                )?,
                (None, Some(path)) => conn.execute(
                    "UPDATE tracks SET path = ?1 WHERE id = ?2;",
                    params![encode_path_key(path), id.to_string()],
                )?,
                (None, None) => 0,
            };
            Ok(changed > 0)
        })
    }
}
