//! Title, artist, album, and star-rating rendering.

use super::NowPlayingCard;
use eframe::egui::{self, Sense, Ui, Vec2};

impl<'a> NowPlayingCard<'a> {
    pub(super) fn render_track_info(&self, ui: &mut Ui, compact: bool, dense: bool) {
        // Title & Artist & Album
        ui.label(
            egui::RichText::new(self.title)
                .font(crate::theme::font(if dense {
                    16.0
                } else if compact {
                    19.0
                } else {
                    23.0
                }))
                .strong()
                .color(self.theme.text_primary),
        );
        ui.label(
            egui::RichText::new(self.artist)
                .font(crate::theme::font(if dense {
                    11.5
                } else if compact {
                    13.0
                } else {
                    14.5
                }))
                .color(self.theme.text_secondary),
        );
        if !compact {
            ui.label(
                egui::RichText::new(self.album)
                    .font(crate::theme::font(12.5))
                    .color(self.theme.text_muted),
            );
        }

        // The listener's own rating, drawn from vectors because
        // the bundled fonts have no star glyph. An unrated track
        // shows five faint outlines rather than a blank gap.
        if !dense {
            let (rating_rect, rating_resp) =
                ui.allocate_exact_size(Vec2::new(64.0, 13.0), Sense::hover());
            crate::components::songs_table::paint_rating_stars(
                ui.painter(),
                rating_rect.center(),
                rating_rect.width(),
                self.rating,
                None,
                self.theme,
            );
            rating_resp.on_hover_text(if self.rating == 0 {
                tr!("Unrated — use Ctrl+1 to 5 to rate it")
            } else {
                tr_args!("{rating} of 5 stars", "rating" => self.rating)
            });
        }

        ui.add_space(if compact { 2.0 } else { 3.0 });
    }
}
