//! Title, artist, album, and star-rating rendering.

use super::NowPlayingCard;
use eframe::egui::{self, Color32, FontId, Pos2, Sense, Ui, Vec2};

impl<'a> NowPlayingCard<'a> {
    pub(super) fn render_track_info(&self, ui: &mut Ui, compact: bool, dense: bool) {
        let title_size = if dense {
            16.0
        } else if compact {
            19.0
        } else {
            23.0
        };
        let artist_size = if dense {
            11.5
        } else if compact {
            13.0
        } else {
            14.5
        };

        // Title, Artist, and Album each occupy a single fixed-height line
        // with a smooth right-edge fade when truncated, so changing track title
        // length never causes the player card height to jump.
        paint_faded_singleline(
            ui,
            self.title,
            crate::theme::font(title_size),
            self.theme.text_primary,
            self.theme.bg_card,
        );
        paint_faded_singleline(
            ui,
            self.artist,
            crate::theme::font(artist_size),
            self.theme.text_secondary,
            self.theme.bg_card,
        );
        if !compact && !self.album.is_empty() {
            paint_faded_singleline(
                ui,
                self.album,
                crate::theme::font(12.5),
                self.theme.text_secondary,
                self.theme.bg_card,
            );
        }

        // The listener's own rating, drawn from vectors because
        // the bundled fonts have no star glyph. An unrated track
        // shows five faint outlines rather than a blank gap.
        if !dense && self.format_str.is_some() {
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

/// Paint one single-line label at a fixed line height, fading smoothly into
/// `bg_color` at the trailing edge whenever the text exceeds `available_width`.
fn paint_faded_singleline(
    ui: &mut Ui,
    text: &str,
    font: FontId,
    color: Color32,
    bg_color: Color32,
) {
    let avail_w = ui.available_width().max(0.0);
    let line_h = (font.size * 1.30).ceil();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, line_h), Sense::hover());
    if text.is_empty() || avail_w <= 1.0 {
        return;
    }

    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let overflows = galley.size().x > avail_w + 0.5;

    let clipped = ui.painter_at(rect);
    let text_y = rect.center().y - galley.size().y * 0.5;
    clipped.galley(Pos2::new(rect.left(), text_y), galley, color);

    if overflows {
        let fade_w = 34.0_f32.min(avail_w * 0.35);
        let fade_left = (rect.right() - fade_w).max(rect.left());
        let mut mesh = egui::Mesh::default();
        let transparent = Color32::TRANSPARENT;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(fade_left, rect.top()),
            uv: egui::epaint::WHITE_UV,
            color: transparent,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(rect.right(), rect.top()),
            uv: egui::epaint::WHITE_UV,
            color: bg_color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(rect.right(), rect.bottom()),
            uv: egui::epaint::WHITE_UV,
            color: bg_color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(fade_left, rect.bottom()),
            uv: egui::epaint::WHITE_UV,
            color: transparent,
        });
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        clipped.add(egui::Shape::mesh(mesh));
        resp.on_hover_text(text);
    }
}
