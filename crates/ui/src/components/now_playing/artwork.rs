//! Album artwork rendering for the Now Playing card.

use super::NowPlayingCard;
use eframe::egui::{self, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, Vec2};

impl<'a> NowPlayingCard<'a> {
    pub(super) fn render_artwork(
        &self,
        ui: &mut Ui,
        events: &mut super::NowPlayingEvents,
        dense: bool,
        expanded: bool,
    ) -> Vec2 {
        // 1. Album Artwork (Rounded Square)
        //
        // The artwork scales with the width the card has, instead of
        // jumping between three fixed sizes, so the card keeps its
        // proportions at every window size.
        let limit = if dense {
            96.0
        } else if expanded {
            if self.format_str.is_some() {
                226.0
            } else {
                158.0
            }
        } else if self.format_str.is_some() {
            170.0
        } else {
            120.0
        };
        let art_size = Vec2::splat((ui.available_width() * 0.30).clamp(64.0, limit));
        let (art_rect, response) = ui.allocate_exact_size(art_size, Sense::click());
        let label = tr!("Open full-screen player");
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
        events.fullscreen = response.clicked();
        let response = response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(label);
        let painter = ui.painter_at(art_rect);

        if let Some(texture) = self.artwork {
            // Render loaded artwork texture with rounding & a hairline border.
            painter.rect_filled(
                art_rect,
                CornerRadius::same(self.theme.radius_lg),
                self.theme.bg_pill,
            );
            egui::Image::new(texture)
                .corner_radius(CornerRadius::same(self.theme.radius_lg))
                .fit_to_exact_size(art_size)
                .paint_at(ui, art_rect);
            painter.rect_stroke(
                art_rect,
                CornerRadius::same(self.theme.radius_lg),
                Stroke::new(1.0_f32, self.theme.border_card),
                egui::StrokeKind::Inside,
            );
        } else {
            painter.rect_filled(
                art_rect,
                CornerRadius::same(self.theme.radius_lg),
                self.theme.artwork_placeholder,
            );
            let disc_center = Pos2::new(art_rect.center().x, art_rect.center().y - 8.0);
            painter.circle_filled(
                disc_center,
                art_size.x * 0.20,
                self.theme.accent.gamma_multiply(0.35),
            );
            // The bundled fonts have no "♫" glyph, so the note is
            // drawn from a vector icon instead.
            crate::components::icons::draw_music_note(
                ui,
                Rect::from_center_size(art_rect.center(), Vec2::splat(art_size.x * 0.27)),
                self.theme.accent_highlight,
            );
        }
        if response.hovered() || response.has_focus() {
            painter.rect_stroke(
                art_rect,
                self.theme.radius_lg,
                Stroke::new(2.0, self.theme.accent_highlight),
                egui::StrokeKind::Inside,
            );
        }
        art_size
    }
}
