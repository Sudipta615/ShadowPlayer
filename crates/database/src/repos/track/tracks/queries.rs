//! TrackRepo listings: duplicates, count, sorted list.

use super::super::TrackRepo;
use crate::repos::common::map_track;
use domain::models::*;
use rusqlite::Result;

impl TrackRepo {
    /// Groups of tracks whose contents are byte-identical (same fingerprint).
    ///
    /// Only fingerprinted tracks participate, so nothing is guessed from tags or
    /// file names. Groups are ordered by size (largest first).
    pub fn find_duplicates(&self) -> Result<Vec<Vec<Track>>> {
        self.db.with_read_conn(|conn| {
            // One query for the whole census. The old shape listed the hashes
            // first and then ran a full-track `SELECT` per hash — N+1 queries
            // over a table that can hold a whole library.
            let mut stmt = conn.prepare(
                "SELECT * FROM tracks
                 WHERE content_hash IN (
                     SELECT content_hash FROM tracks
                     WHERE content_hash IS NOT NULL AND content_hash <> ''
                     GROUP BY content_hash HAVING COUNT(*) > 1
                 )
                 ORDER BY content_hash, id;",
            )?;
            let tracks: Vec<Track> = stmt.query_map([], map_track)?.collect::<Result<_, _>>()?;

            // The rows arrive grouped: start a new group whenever the hash
            // changes.
            let mut groups: Vec<Vec<Track>> = Vec::new();
            for track in tracks {
                match groups.last_mut() {
                    Some(group) if group[0].content_hash == track.content_hash => {
                        group.push(track);
                    }
                    _ => groups.push(vec![track]),
                }
            }

            // Largest groups first (as documented), then by hash so the order is
            // deterministic between runs.
            groups.sort_by(|a, b| {
                b.len()
                    .cmp(&a.len())
                    .then_with(|| a[0].content_hash.cmp(&b[0].content_hash))
            });
            Ok(groups)
        })
    }

    pub fn count(&self) -> Result<usize> {
        self.db.with_read_conn(|conn| {
            let count: i64 = conn.query_row("SELECT COUNT(*) FROM tracks;", [], |r| r.get(0))?;
            Ok(count.max(0) as usize)
        })
    }

    pub fn list(&self, sort: SortField, order: SortOrder) -> Result<Vec<Track>> {
        self.db.with_read_conn(|conn| {
            let sort_col = match sort {
                SortField::Title => "title COLLATE NOCASE",
                SortField::Artist => "artist COLLATE NOCASE, album COLLATE NOCASE, track_number",
                SortField::Album => "album COLLATE NOCASE, track_number",
                SortField::Duration => "duration_secs",
                SortField::TrackNumber => "disc_number, track_number",
                SortField::DateAdded => "added_at",
                // One-sided by design: favourites first, then title, in both
                // directions the caller may ask for.
                SortField::Favorite => "is_favorite DESC, title COLLATE NOCASE",
                SortField::Rating => "rating, title COLLATE NOCASE",
                SortField::Year => "year, album COLLATE NOCASE, track_number",
                SortField::Genre => {
                    "genre COLLATE NOCASE, artist COLLATE NOCASE, album COLLATE NOCASE, track_number"
                }
                SortField::PlayCount => "play_count, title COLLATE NOCASE",
                SortField::Bpm => "bpm, title COLLATE NOCASE",
                SortField::BitDepth => "bit_depth, title COLLATE NOCASE",
                SortField::SampleRate => "sample_rate, title COLLATE NOCASE",
            };
            let dir = match order {
                SortOrder::Ascending => "ASC",
                SortOrder::Descending => "DESC",
            };
            // The direction applies to every key, not just the last one.
            // `ORDER BY rating, title DESC` sorts the rating ascending and
            // only breaks ties the other way, which made "sort by rating,
            // highest first" quietly do nothing.
            let order_expr = if sort == SortField::Favorite {
                sort_col.to_string()
            } else {
                sort_col
                    .split(", ")
                    .map(|column| format!("{column} {dir}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let query = format!("SELECT * FROM tracks ORDER BY {order_expr};");
            let mut stmt = conn.prepare(&query)?;
            let iter = stmt.query_map([], map_track)?;
            let mut tracks = Vec::new();
            for t in iter {
                tracks.push(t?);
            }
            Ok(tracks)
        })
    }
}
