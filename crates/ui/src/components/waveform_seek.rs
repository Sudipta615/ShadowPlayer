//! Lightweight playback position and seek control.
use crate::theme::Theme;
use eframe::egui::{self, CornerRadius, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

pub struct WaveformSeek<'a> {
    pub position_secs: f64,
    pub duration_secs: f64,
    pub height: f32,
    /// Fixed width. `None` fills the remaining row.
    pub width: Option<f32>,
    pub theme: &'a Theme,
}

impl<'a> WaveformSeek<'a> {
    /// Show the bar. The returned fraction is `Some` only on the frame the
    /// user clicked or dragged it.
    pub fn show(self, ui: &mut Ui) -> (Response, Option<f32>) {
        let width = self.width.unwrap_or_else(|| ui.available_width()).max(40.0);
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, self.height), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        let mid = rect.center().y;

        let fraction = if self.duration_secs > 0.0 {
            (self.position_secs / self.duration_secs).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        response.widget_info(|| {
            egui::WidgetInfo::slider(true, f64::from(fraction), "Playback position")
        });

        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(rect.min.x, mid - 1.0),
                Pos2::new(rect.max.x, mid + 1.0),
            ),
            CornerRadius::same(self.theme.radius_xs),
            self.theme.slider_track,
        );

        {
            let progress_x = rect.min.x + rect.width() * fraction;
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(rect.min.x, mid - 2.0),
                    Pos2::new(progress_x, mid + 2.0),
                ),
                CornerRadius::same(self.theme.radius_xs),
                self.theme.accent_highlight,
            );
        }

        if response.hovered() || response.dragged() {
            let thumb_x = rect.min.x + rect.width() * fraction;
            painter.circle_filled(Pos2::new(thumb_x, mid), 5.0, self.theme.text_primary);
            painter.circle_stroke(
                Pos2::new(thumb_x, mid),
                5.0,
                Stroke::new(1.5_f32, self.theme.bg_card),
            );
        }

        let seek = if response.dragged() || response.clicked() {
            response
                .interact_pointer_pos()
                .map(|pointer| ((pointer.x - rect.min.x) / rect.width().max(1.0)).clamp(0.0, 1.0))
        } else {
            None
        };
        response
            .widget_info(|| egui::WidgetInfo::slider(true, fraction as f64, "Playback position"));
        (response, seek)
    }
}
