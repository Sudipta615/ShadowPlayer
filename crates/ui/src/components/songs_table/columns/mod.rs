//! Column definitions, saved presets, layout geometry, and the header row.
//!
//! Façade: `SongColumn` lives here; geometry (`layout`) and the header row
//! (`header`) are submodules, next to the existing `preset` submodule.

mod header;
mod layout;
mod preset;

pub use preset::ColumnPreset;

pub(super) use header::{render_header, HeaderContext};
pub(super) use layout::{TableColumns, COL_FAV_W, COL_MENU_W};

use domain::models::{SortField, Track};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SongColumn {
    Title,
    Artist,
    Album,
    Year,
    Genre,
    BitDepth,
    SampleRate,
    Codec,
    Bpm,
    PlayCount,
}

impl SongColumn {
    /// Columns the preset editor can add. `Title` is fixed first.
    pub const OPTIONAL: [SongColumn; 9] = [
        SongColumn::Artist,
        SongColumn::Album,
        SongColumn::Year,
        SongColumn::Genre,
        SongColumn::BitDepth,
        SongColumn::SampleRate,
        SongColumn::Codec,
        SongColumn::Bpm,
        SongColumn::PlayCount,
    ];

    pub fn label(self) -> String {
        match self {
            SongColumn::Title => tr!("Title"),
            SongColumn::Artist => tr!("Artist"),
            SongColumn::Album => tr!("Album"),
            SongColumn::Year => tr!("Year"),
            SongColumn::Genre => tr!("Genre"),
            SongColumn::BitDepth => tr!("Bit Depth"),
            SongColumn::SampleRate => tr!("Sample Rate"),
            SongColumn::Codec => tr!("Codec"),
            SongColumn::Bpm => tr!("BPM"),
            SongColumn::PlayCount => tr!("Plays"),
        }
    }

    /// The sort key this column maps to, if the table supports sorting by it.
    /// Codec is display-only: grouping by format is a filter concern, and a
    /// codec ordering would scatter every album across the list.
    pub fn sort_field(self) -> Option<SortField> {
        match self {
            SongColumn::Title => Some(SortField::Title),
            SongColumn::Artist => Some(SortField::Artist),
            SongColumn::Album => Some(SortField::Album),
            SongColumn::Year => Some(SortField::Year),
            SongColumn::Genre => Some(SortField::Genre),
            SongColumn::BitDepth => Some(SortField::BitDepth),
            SongColumn::SampleRate => Some(SortField::SampleRate),
            SongColumn::Bpm => Some(SortField::Bpm),
            SongColumn::PlayCount => Some(SortField::PlayCount),
            SongColumn::Codec => None,
        }
    }

    /// A column's share of the flexible width before normalisation.
    pub(super) fn default_weight(self) -> f32 {
        match self {
            SongColumn::Title => 0.42,
            SongColumn::Artist => 0.25,
            SongColumn::Album => 0.25,
            SongColumn::Year => 0.08,
            SongColumn::Genre => 0.14,
            SongColumn::BitDepth => 0.10,
            SongColumn::SampleRate => 0.12,
            SongColumn::Codec => 0.10,
            SongColumn::Bpm => 0.08,
            SongColumn::PlayCount => 0.09,
        }
    }

    /// The cell text for a track. Empty values become an em dash so the row
    /// does not look like it is missing a column.
    ///
    /// Borrowed wherever the cell is a plain tag field: this runs once
    /// per visible row per frame, and cloning three strings per row was
    /// a measurable slice of the frame budget for zero benefit.
    pub fn value<'a>(self, track: &'a Track) -> std::borrow::Cow<'a, str> {
        use std::borrow::Cow;
        let value: Cow<'a, str> = match self {
            SongColumn::Title => Cow::Borrowed(&track.title),
            SongColumn::Artist => Cow::Borrowed(&track.artist),
            SongColumn::Album => Cow::Borrowed(&track.album),
            SongColumn::Year => track
                .year
                .map(|year| Cow::Owned(year.to_string()))
                .unwrap_or(Cow::Borrowed("")),
            SongColumn::Genre => track
                .genre
                .as_deref()
                .map_or(Cow::Borrowed(""), Cow::Borrowed),
            SongColumn::BitDepth => track
                .bit_depth
                .map(|bits| Cow::Owned(format!("{bits}-bit")))
                .unwrap_or(Cow::Borrowed("")),
            SongColumn::SampleRate => {
                if track.sample_rate == 0 {
                    Cow::Borrowed("")
                } else {
                    Cow::Owned(format!("{:.1} kHz", track.sample_rate as f32 / 1000.0))
                }
            }
            SongColumn::Codec => Cow::Borrowed(&track.format),
            SongColumn::Bpm => track
                .bpm
                .map(|bpm| Cow::Owned(bpm.to_string()))
                .unwrap_or(Cow::Borrowed("")),
            SongColumn::PlayCount => Cow::Owned(track.play_count.to_string()),
        };
        if value.trim().is_empty() {
            Cow::Borrowed("—")
        } else {
            value
        }
    }
}

// ── Table geometry ──────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::layout::{ColumnSpan, COL_TIME_W};
    use super::*;
    use crate::components::songs_table::prefs::{
        ColumnWidths, RowDensity, COL_RATING_W, COL_RATING_W_MAX,
    };

    #[test]
    fn default_columns_sum_to_one_and_favour_the_title() {
        let widths = ColumnWidths::default().normalized();
        let sum = widths.title + widths.artist + widths.album;
        assert!((sum - 1.0).abs() < 1e-6, "sum was {sum}");
        assert!(widths.title > widths.artist);
        assert!(widths.title > widths.album);
    }

    #[test]
    fn dragging_a_separator_keeps_the_shares_non_negative() {
        let widths = ColumnWidths::default().normalized();
        // Try to drag the title boundary far past the artist column. The
        // artist's minimum share is what stops it.
        let next = widths.drag(0, 5.0);
        assert!(next.artist >= ColumnWidths::MIN - 1e-6);
        let sum = next.title + next.artist + next.album;
        assert!((sum - 1.0).abs() < 1e-6, "sum was {sum}");
        // The other boundary did not move.
        assert!((next.album - widths.album).abs() < 1e-6);
    }

    #[test]
    fn a_corrupt_settings_file_falls_back_to_the_defaults() {
        let broken = ColumnWidths {
            title: f32::NAN,
            artist: 0.0,
            album: 0.0,
        };
        assert_eq!(broken.normalized(), ColumnWidths::default().normalized());
    }

    #[test]
    fn an_extreme_saved_share_still_respects_every_minimum() {
        // A hand-edited file can starve two columns completely. The oversized
        // column gives up just enough for both to remain draggable.
        let lopsided = ColumnWidths {
            title: 0.98,
            artist: 0.01,
            album: 0.01,
        }
        .normalized();
        assert!(lopsided.artist >= ColumnWidths::MIN - 1e-6);
        assert!(lopsided.album >= ColumnWidths::MIN - 1e-6);
        let sum = lopsided.title + lopsided.artist + lopsided.album;
        assert!((sum - 1.0).abs() < 1e-6, "sum was {sum}");
    }

    fn find_span(cols: &TableColumns, column: SongColumn) -> &ColumnSpan {
        cols.spans
            .iter()
            .find(|span| span.column == column)
            .expect("column is in the preset")
    }

    #[test]
    fn row_numbers_leave_a_gap_before_the_cover() {
        for count in [209_usize, 1_000, 100_000] {
            let cols = TableColumns::new(
                760.0,
                &ColumnPreset::default(),
                RowDensity::Comfortable,
                COL_RATING_W,
                count,
            );
            assert!(cols.number_right() - count.to_string().len() as f32 * 9.0 >= 30.0);
            assert!(cols.title_x - cols.number_right() >= 8.0);
        }
    }

    #[test]
    fn table_columns_use_the_preset_order_and_shares() {
        let preset = ColumnPreset {
            name: "Wide title".to_string(),
            columns: vec![SongColumn::Title, SongColumn::Artist, SongColumn::Album],
            weights: vec![0.70, 0.15, 0.15],
        }
        .normalized();
        let cols = TableColumns::new(1200.0, &preset, RowDensity::Comfortable, COL_RATING_W, 209);
        let artist = find_span(&cols, SongColumn::Artist);
        let album = find_span(&cols, SongColumn::Album);
        assert!(cols.title_text_w > artist.w);
        assert!(artist.x > cols.title_x);
        assert!(album.x > artist.x);
    }

    #[test]
    fn compact_rows_give_the_title_the_space_the_smaller_artwork_frees() {
        let preset = ColumnPreset::default();
        let comfortable =
            TableColumns::new(1200.0, &preset, RowDensity::Comfortable, COL_RATING_W, 209);
        let compact = TableColumns::new(1200.0, &preset, RowDensity::Compact, COL_RATING_W, 209);
        assert!(compact.title_text_w > comfortable.title_text_w);
        assert!(compact.title_text_x < comfortable.title_text_x);
    }

    #[test]
    fn the_rating_column_is_fixed_width_and_sits_before_the_heart() {
        let preset = ColumnPreset::default();
        let cols = TableColumns::new(1200.0, &preset, RowDensity::Comfortable, 82.0, 209);
        assert_eq!(cols.rating_w, 82.0);
        assert!((cols.rating_x + cols.rating_w - cols.favorite_x).abs() < 0.01);
        assert!((cols.duration_x + COL_TIME_W - cols.rating_x).abs() < 0.01);
        // A corrupt saved width falls back to the default instead of
        // collapsing the column or pushing it off the row.
        let nan = TableColumns::new(1200.0, &preset, RowDensity::Comfortable, f32::NAN, 209);
        assert_eq!(nan.rating_w, COL_RATING_W);
        let huge = TableColumns::new(1200.0, &preset, RowDensity::Comfortable, 10_000.0, 209);
        assert_eq!(huge.rating_w, COL_RATING_W_MAX);
    }

    #[test]
    fn a_preset_keeps_its_column_order_and_puts_title_first() {
        let preset = ColumnPreset {
            name: "  ".to_string(),
            columns: vec![
                SongColumn::Codec,
                SongColumn::Artist,
                SongColumn::Title,
                SongColumn::Codec,
            ],
            weights: vec![0.2, 0.2, 0.6, 0.2],
        }
        .normalized();
        assert_eq!(preset.name, "Custom");
        assert_eq!(
            preset.columns,
            vec![SongColumn::Title, SongColumn::Codec, SongColumn::Artist]
        );
        assert!((preset.weights.iter().sum::<f32>() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_audiophile_preset_exposes_quality_columns() {
        let audiophile = ColumnPreset::builtins()
            .into_iter()
            .find(|preset| preset.name == "Audiophile")
            .unwrap();
        assert!(audiophile.columns.contains(&SongColumn::BitDepth));
        assert!(audiophile.columns.contains(&SongColumn::SampleRate));
        assert!(audiophile.columns.contains(&SongColumn::Codec));
        assert_eq!(audiophile.columns.first(), Some(&SongColumn::Title));
    }

    #[test]
    fn dragging_a_boundary_only_moves_the_two_neighbours() {
        let preset = ColumnPreset::default();
        let next = preset.drag(0, 0.10);
        assert!(next.weights[0] > preset.weights[0]);
        assert!(next.weights[1] < preset.weights[1]);
        assert!((next.weights[2] - preset.weights[2]).abs() < 1e-5);
        // Pulling far past the neighbour stops at the minimum.
        let clamped = preset.drag(0, 5.0);
        assert!(clamped.weights[1] >= 0.06 - 1e-6);
        assert!((clamped.weights.iter().sum::<f32>() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn resetting_a_builtin_restores_its_own_factory_columns() {
        let casual = ColumnPreset::factory("Casual").unwrap();
        assert_eq!(casual.columns, vec![SongColumn::Title, SongColumn::Artist]);
        let audiophile = ColumnPreset::factory("audiophile").unwrap();
        assert!(audiophile.columns.contains(&SongColumn::Codec));
        assert!(ColumnPreset::factory("My Layout").is_none());
    }
}
