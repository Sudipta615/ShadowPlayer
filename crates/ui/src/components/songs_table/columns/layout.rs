//! Column geometry: fixed widths and the shared header/row layout model.

use super::super::prefs::{RowDensity, COL_RATING_W, COL_RATING_W_MAX, COL_RATING_W_MIN};
use super::preset::ColumnPreset;
use super::SongColumn;

/// Selection hit target, followed by enough space for the largest index.
const CHECKBOX_W: f32 = 30.0;
const DIGIT_W: f32 = 9.0;
/// Width of the duration column.
pub(crate) const COL_TIME_W: f32 = 52.0;
/// Width of the favorite-heart column.
pub(crate) const COL_FAV_W: f32 = 32.0;
/// Width of the overflow-menu column.
pub(crate) const COL_MENU_W: f32 = 26.0;
/// Horizontal gap between two columns.
pub(crate) const COL_GAP: f32 = 8.0;
/// The gap between the artwork thumbnail and the title text.
pub(crate) const ART_GAP: f32 = 8.0;

/// The horizontal layout of the songs table.
///
/// The header and the rows share this one model. They used to work out their
/// positions separately and drifted apart: the header spent 8 px on each of
/// its six gaps while the row budgeted 40 px in total, so the columns did not
/// line up and the header overflowed the row by 8 px.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ColumnSpan {
    pub(crate) column: SongColumn,
    pub(crate) x: f32,
    pub(crate) w: f32,
}

pub(crate) struct TableColumns {
    /// Left edge of the row-number column.
    pub(crate) num_x: f32,
    pub(crate) num_w: f32,
    /// Left edge of the title column — where the artwork sits.
    pub(crate) title_x: f32,
    /// Left edge of the title *text*, past the artwork.
    pub(crate) title_text_x: f32,
    /// Width available for the title text.
    pub(crate) title_text_w: f32,
    /// Thumbnail width plus the gap before the title text.
    pub(crate) art_inset: f32,
    /// One span per preset column, in preset order.
    pub(crate) spans: Vec<ColumnSpan>,
    /// Left edge of the duration column.
    pub(crate) duration_x: f32,
    /// Left edge and width of the rating column.
    pub(crate) rating_x: f32,
    pub(crate) rating_w: f32,
    /// Left edge of the favorite-heart column.
    pub(crate) favorite_x: f32,
    /// Left edge of the overflow-menu column.
    pub(crate) menu_x: f32,
    /// The width shared by every preset column.
    pub(crate) flexible_w: f32,
    /// The full content width the layout was computed for.
    pub(crate) width: f32,
}

impl TableColumns {
    pub(crate) fn number_right(&self) -> f32 {
        self.num_x + self.num_w - COL_GAP
    }

    /// Lay the table out for a content area `full_width` wide.
    pub(crate) fn new(
        full_width: f32,
        preset: &ColumnPreset,
        density: RowDensity,
        rating_w: f32,
        track_count: usize,
    ) -> Self {
        let fallback;
        let preset = if preset.columns.is_empty() {
            fallback = ColumnPreset::default();
            &fallback
        } else {
            preset
        };
        let rating_w = if rating_w.is_finite() {
            rating_w.clamp(COL_RATING_W_MIN, COL_RATING_W_MAX)
        } else {
            COL_RATING_W
        };
        let digits = track_count.max(100).ilog10() + 1;
        let num_w = CHECKBOX_W + DIGIT_W * digits as f32 + COL_GAP;
        let right_block = COL_TIME_W + rating_w + COL_FAV_W + COL_MENU_W;
        let column_count = preset.columns.len().max(1);
        let fixed = num_w + right_block + COL_GAP * column_count as f32;
        let flexible = (full_width - fixed).max(180.0);

        // The artwork shrinks in compact mode, and the title text follows it
        // rather than keeping a fixed inset that would waste its space.
        let art_inset = density.thumb_size() + ART_GAP;

        let mut spans = Vec::with_capacity(preset.columns.len());
        let mut x = num_w;
        for (idx, column) in preset.columns.iter().enumerate() {
            let weight = preset.weights.get(idx).copied().unwrap_or(0.0);
            let w = flexible * weight;
            spans.push(ColumnSpan {
                column: *column,
                x,
                w,
            });
            x += w + COL_GAP;
        }

        let title = spans
            .iter()
            .find(|span| span.column == SongColumn::Title)
            .copied()
            .unwrap_or(ColumnSpan {
                column: SongColumn::Title,
                x: num_w,
                w: flexible,
            });

        Self {
            num_x: 0.0,
            num_w,
            title_x: title.x,
            title_text_x: title.x + art_inset,
            title_text_w: (title.w - art_inset).max(40.0),
            art_inset,
            spans,
            duration_x: full_width - right_block,
            rating_x: full_width - rating_w - COL_FAV_W - COL_MENU_W,
            rating_w,
            favorite_x: full_width - COL_FAV_W - COL_MENU_W,
            menu_x: full_width - COL_MENU_W,
            flexible_w: flexible,
            width: full_width,
        }
    }
}
