use crate::theme::Theme;
use eframe::egui::{self, Pos2, Rect, Stroke, Vec2};

/// Interactive 2D/3D Soundstage and Spatial Radar Canvas
pub struct SpatialRadarWidget<'a> {
    /// Azimuth of the virtual centre, in degrees. Dragging the source node
    /// writes this: it is the only spatial placement the engine exposes.
    pub center_azimuth_deg: &'a mut f32,
    /// Where the listener's head is facing, in degrees. Independent of the
    /// centre.
    pub listener_yaw_deg: f32,
    pub room_width_m: f32,
    pub room_depth_m: f32,
    pub theme: &'a Theme,
    pub size: Vec2,
    pub half_width: f32,
}

pub struct SpatialRadarResponse {
    pub changed: bool,
}

impl<'a> SpatialRadarWidget<'a> {
    pub fn new(center_azimuth_deg: &'a mut f32, listener_yaw_deg: f32, theme: &'a Theme) -> Self {
        Self {
            center_azimuth_deg,
            listener_yaw_deg,
            room_width_m: 6.0,
            room_depth_m: 8.0,
            theme,
            half_width: 30.,
            size: Vec2::new(320.0, 260.0),
        }
    }

    pub fn half_width(mut self, width: f32) -> Self {
        self.half_width = width.clamp(0., 90.);
        self
    }
    pub fn room_dimensions(mut self, w: f32, d: f32) -> Self {
        self.room_width_m = w;
        self.room_depth_m = d;
        self
    }

    pub fn size(mut self, s: Vec2) -> Self {
        self.size = s;
        self
    }

    pub fn show(self, ui: &mut egui::Ui) -> SpatialRadarResponse {
        let (rect, response) = ui.allocate_exact_size(self.size, egui::Sense::click_and_drag());
        crate::widgets::canvas_keys(&response);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Slider,
                true,
                "Spatial audio position — drag to move the source",
            )
        });
        let painter = ui.painter_at(rect);
        let center = rect.center();
        let previous = *self.center_azimuth_deg;

        // Background radar card
        painter.rect_filled(rect, 12.0, self.theme.meter_bg);
        painter.rect_stroke(
            rect,
            12.0,
            Stroke::new(
                1.5,
                if response.has_focus() {
                    self.theme.accent_highlight
                } else {
                    self.theme.border_subtle
                },
            ),
            egui::StrokeKind::Inside,
        );

        // Max distance represented by radar edge (e.g. 5 meters)
        let max_dist = 5.0_f32;
        let radar_radius = (rect.width().min(rect.height()) / 2.0) - 20.0;
        let scale = radar_radius / max_dist;

        // 1. Draw Virtual Room Outline
        let room_w_px = (self.room_width_m * scale).min(rect.width() - 20.0);
        let room_d_px = (self.room_depth_m * scale).min(rect.height() - 20.0);
        let room_rect = Rect::from_center_size(center, Vec2::new(room_w_px, room_d_px));
        painter.rect_stroke(
            room_rect,
            4.0,
            Stroke::new(1.0_f32, self.theme.meter_grid),
            egui::StrokeKind::Inside,
        );
        painter.text(
            Pos2::new(rect.left() + 10., rect.top() + 8.),
            egui::Align2::LEFT_TOP,
            format!("{:.1} m × {:.1} m", self.room_width_m, self.room_depth_m),
            crate::theme::font(12.0),
            self.theme.text_secondary,
        );

        // 2. Draw Distance Concentric Rings
        let grid_stroke = Stroke::new(1.0_f32, self.theme.meter_grid);
        for &dist in &[1.0, 2.0, 3.0, 4.0] {
            let r = dist * scale;
            if r <= radar_radius {
                painter.circle_stroke(center, r, grid_stroke);
            }
        }

        // 3. Draw Crosshair / Angle Lines (Ahead, Left, Right, Behind)
        painter.line_segment(
            [
                Pos2::new(center.x, rect.top() + 15.0),
                Pos2::new(center.x, rect.bottom() - 15.0),
            ],
            grid_stroke,
        );
        painter.line_segment(
            [
                Pos2::new(rect.left() + 15.0, center.y),
                Pos2::new(rect.right() - 15.0, center.y),
            ],
            grid_stroke,
        );

        // 4. Draw Listener Head (Center)
        // Listener body circle
        painter.circle_filled(center, 9.0, self.theme.text_dim);
        painter.circle_stroke(center, 9.0, Stroke::new(1.5_f32, self.theme.accent));

        // Listener nose / direction pointer
        let yaw_rad = (self.listener_yaw_deg - 90.0).to_radians();
        let nose_tip = Pos2::new(
            center.x + 14.0 * yaw_rad.cos(),
            center.y + 14.0 * yaw_rad.sin(),
        );
        painter.line_segment([center, nose_tip], Stroke::new(2.5_f32, self.theme.accent));

        if response.double_clicked() {
            *self.center_azimuth_deg = 0.;
        } else if let Some(pos) = response
            .interact_pointer_pos()
            .filter(|_| response.dragged() || response.clicked())
        {
            let delta = pos - center;
            if delta.length() > 4. {
                *self.center_azimuth_deg = delta.x.atan2(-delta.y).to_degrees();
            }
        }
        if response.has_focus() && response.enabled() {
            ui.input(|i| {
                use egui::Key;
                let step = if i.modifiers.shift { 1. } else { 5. };
                if i.key_pressed(Key::Home) {
                    *self.center_azimuth_deg = 0.;
                } else if i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowDown) {
                    *self.center_azimuth_deg = (*self.center_azimuth_deg - step).max(-180.);
                } else if i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowUp) {
                    *self.center_azimuth_deg = (*self.center_azimuth_deg + step).min(180.);
                }
            });
        }
        let changed = previous != *self.center_azimuth_deg;
        // Depict the same angular extent as the left and right screen sources.
        for side in [-1., 1.] {
            let angle = (*self.center_azimuth_deg + side * self.half_width - 90.).to_radians();
            let endpoint = center + Vec2::angled(angle) * 3. * scale;
            painter.line_segment([center, endpoint], Stroke::new(1., self.theme.accent));
            painter.circle_stroke(endpoint, 4., Stroke::new(1.5, self.theme.accent_highlight));
        }
        // 6. Draw the Virtual Centre Node
        let src_az_rad = (*self.center_azimuth_deg - 90.0).to_radians();
        let src_dist_px = 3.0 * scale;
        let source_pos = Pos2::new(
            center.x + src_dist_px * src_az_rad.cos(),
            center.y + src_dist_px * src_az_rad.sin(),
        );

        // Ray line from listener to source
        painter.line_segment(
            [center, source_pos],
            Stroke::new(
                1.0_f32,
                crate::theme::with_alpha(self.theme.accent_highlight, 80),
            ),
        );

        // Pulsing glow around sound source
        painter.circle_filled(
            source_pos,
            12.0,
            crate::theme::with_alpha(self.theme.accent_highlight, 40),
        );
        painter.circle_filled(source_pos, 7.0, self.theme.accent_highlight);
        painter.circle_stroke(
            source_pos,
            7.0,
            Stroke::new(1.5_f32, self.theme.text_primary),
        );

        // Source Label & Telemetry
        let source_info =
            tr_args!("Centre {degrees}°", "degrees" => format!("{:+.0}", *self.center_azimuth_deg));
        painter.text(
            rect.right_bottom() - Vec2::splat(10.),
            egui::Align2::RIGHT_BOTTOM,
            source_info,
            crate::theme::font(12.0),
            self.theme.text_primary,
        );

        SpatialRadarResponse { changed }
    }
}
