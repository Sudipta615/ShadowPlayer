//! The Now Playing card: artwork, track info, progress, and transport controls.
//!
//! Façade: the card struct and the `show()` orchestration live here; each
//! rendered section is an inherent impl in its own submodule.

use crate::theme::Theme;
use eframe::egui::{self, CornerRadius, Stroke, TextureHandle, Ui, Vec2};

mod artwork;
mod controls;
mod header;
mod info;
mod progress;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PlayerSize {
    Compact,
    #[default]
    Standard,
    Expanded,
}

pub struct NowPlayingEvents {
    pub fullscreen: bool,
    pub toggle_play: bool,
    pub next_track: bool,
    pub prev_track: bool,
    pub toggle_shuffle: bool,
    pub toggle_repeat: bool,
    pub toggle_favorite: bool,
    pub seek_secs: Option<f64>,
    pub open_eq_panel: bool,
    pub open_properties: bool,
    pub open_bit_perfect: bool,
    /// Multi-zone audio hub was requested.
    pub open_zones: bool,
    /// The loudness inspector was requested.
    pub open_loudness: bool,
    /// A sleep-timer choice was made.
    pub sleep_timer_request: Option<SleepTimerRequest>,
}

/// Sleep-timer selection made from the Now Playing transport bar.
#[derive(Debug, Clone, Copy)]
pub enum SleepTimerRequest {
    Off,
    AfterSeconds(f64),
    /// Pause after the duration, with a 10-second fade over the tail.
    AfterSecondsFade(f64),
    EndOfTrack,
}

pub struct NowPlayingCard<'a> {
    pub size: PlayerSize,
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub is_playing: bool,
    pub is_favorite: bool,
    /// The current track's 0–5 star rating.
    pub rating: u8,
    pub is_shuffle: bool,
    pub is_repeat: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub spectrum_db: &'a [f32],
    /// Cached waveform peaks for the seek bar, when they have been generated.
    pub waveform: Option<&'a [f32]>,
    pub artwork: Option<&'a TextureHandle>,
    pub format_str: Option<&'a str>,
    pub bit_perfect: bool,
    pub is_eq_open: bool,
    /// Label of the active sleep timer, if any (shown on the timer button).
    pub sleep_timer_label: Option<&'a str>,
    pub theme: &'a Theme,
}

impl<'a> NowPlayingCard<'a> {
    pub fn show(self, ui: &mut Ui) -> NowPlayingEvents {
        let mut events = NowPlayingEvents {
            fullscreen: false,
            toggle_play: false,
            next_track: false,
            prev_track: false,
            toggle_shuffle: false,
            toggle_repeat: false,
            toggle_favorite: false,
            seek_secs: None,
            open_eq_panel: false,
            open_properties: false,
            open_bit_perfect: false,
            open_zones: false,
            open_loudness: false,
            sleep_timer_request: None,
        };

        let compact = ui.available_width() < 620.0;
        let dense = self.size == PlayerSize::Compact || ui.available_height() < 460.0;
        let compact = compact || dense;
        let expanded =
            self.size == PlayerSize::Expanded && !compact && ui.available_height() >= 530.0;
        let card_frame = egui::Frame::NONE
            .fill(self.theme.bg_card)
            .stroke(Stroke::new(1.0_f32, self.theme.border_card))
            .corner_radius(CornerRadius::same(self.theme.radius_xl))
            .shadow(egui::epaint::Shadow {
                offset: [0, 4],
                blur: 16,
                spread: 0,
                color: self.theme.shadow,
            })
            .inner_margin(egui::Margin::symmetric(
                if dense {
                    10
                } else if compact {
                    14
                } else {
                    16
                },
                if dense {
                    10
                } else if compact {
                    12
                } else {
                    16
                },
            ));

        card_frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(
                    if dense {
                        12.0
                    } else if compact {
                        14.0
                    } else {
                        18.0
                    },
                    0.0,
                );

                let art_size = self.render_artwork(ui, &mut events, dense, expanded);

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, if dense { 2.0 } else { 3.0 });
                    // Horizontal rows otherwise inherit the default 36px
                    // interactive minimum, which makes a dense card far taller
                    // than its content. The explicit control sizes below still
                    // set their own hit areas.
                    ui.spacing_mut().interact_size.y = 12.0;
                    self.render_header_row(ui, &mut events, dense);
                    self.render_track_info(ui, compact, dense);
                    self.render_progress(ui, &mut events, compact, dense);
                    self.render_controls(ui, &mut events, art_size, compact, dense);
                });
            });
        });
        events
    }
}

fn control_feedback(
    ui: &eframe::egui::Ui,
    response: &eframe::egui::Response,
    // The accessible hit area can be as tall as the entire row.
    face: egui::Rect,
    theme: &Theme,
) {
    use eframe::egui::{CursorIcon, Stroke, StrokeKind};
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if response.has_focus() || response.hovered() {
        let width = if response.has_focus() { 2.0 } else { 1.0 };
        ui.painter().rect_stroke(
            face,
            CornerRadius::same(theme.radius_sm),
            Stroke::new(width, theme.accent_highlight),
            StrokeKind::Inside,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_hover_stays_on_the_button_face() {
        for theme in [Theme::dark(), Theme::light()] {
            let ctx = egui::Context::default();
            let mut face = egui::Rect::NOTHING;
            let mut draw = |ui: &mut Ui| {
                let (slot, response) =
                    ui.allocate_exact_size(Vec2::new(28., 48.), egui::Sense::click());
                face = egui::Rect::from_center_size(slot.center(), Vec2::splat(26.));
                control_feedback(ui, &response, face, &theme);
                face
            };
            let mut target = egui::Pos2::ZERO;
            ctx.run_ui(Default::default(), |ui| target = draw(ui).center())
                .textures_delta
                .clear();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![egui::Event::PointerMoved(target)],
                    ..Default::default()
                },
                |ui| {
                    draw(ui);
                },
            );
            output.textures_delta.clear();
            assert!(output.shapes.iter().any(|s| matches!(
             &s.shape, egui::Shape::Rect(r)
             if r.rect == face && r.stroke.color == theme.accent_highlight
             && r.stroke_kind == egui::StrokeKind::Inside
            )));
        }
    }
}
