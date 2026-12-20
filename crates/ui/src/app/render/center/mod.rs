//! Dispatch for the central panel: main views, right drawer and modal overlay.
//!
//! Façade: panel geometry and the drawer/volume sections live here; the
//! menu/search row (`topbar`) and the per-view dispatch (`views`) are
//! inherent impls in submodules.
//!
//! Converts widget callbacks into app state changes; holds no state of its own.

use super::super::*;
use super::PlaybackView;

mod topbar;
mod views;

impl ShadowPlayerApp {
    pub(super) fn render_center_panel(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        window_w: f32,
        playback: &PlaybackView<'_>,
    ) {
        // 9. Render Central Panel (Main Views + Right Drawer)
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(self.theme.content_panel_fill())
                    .inner_margin(Margin {
                        left: 10,
                        right: 18,
                        top: 14,
                        bottom: 14,
                    }),
            )
            .show(ui, |root_ui| {
                let full_rect = root_ui.available_rect_before_wrap();
                let avail_w = full_rect.width();
                let avail_h = full_rect.height();
                let is_help_view = self.app_state.shell.active_nav == NavItem::Help;
                let show_right_panel = !is_help_view
                    && self.app_state.shell.active_nav != NavItem::Settings
                    && window_w >= crate::layout::RIGHT_PANEL_BREAKPOINT
                    && self.app_state.shell.right_panel_visible;
                let right_w = if show_right_panel {
                    if window_w >= 1440.0 {
                        (window_w * 0.20).clamp(316.0, 380.0)
                    } else if window_w >= 1280.0 {
                        300.0
                    } else {
                        272.0
                    }
                } else {
                    0.0
                };
                let spacing = if show_right_panel { 16.0 } else { 0.0 };
                let max_width = (avail_w - spacing - 560.0).clamp(272.0, 460.0);
                let width = &mut self.dsp_state.settings_tab.drawer_width;
                let right_w = if show_right_panel {
                    width.unwrap_or(right_w).clamp(272.0, max_width)
                } else {
                    0.0
                };
                if show_right_panel {
                    let x = full_rect.right() - right_w - spacing * 0.5;
                    let grip = Rect::from_center_size(
                        egui::pos2(x, full_rect.center().y),
                        Vec2::new(12., avail_h),
                    );
                    let resp = root_ui
                        .interact(
                            grip,
                            root_ui.scope_id().with("queue_resize"),
                            egui::Sense::click_and_drag(),
                        )
                        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
                        .on_hover_text(tr!("Drag to resize · Double-click to reset"));
                    if resp.double_clicked() {
                        *width = None;
                        self.settings_dirty = true;
                    } else if resp.dragged() {
                        *width = Some((right_w - resp.drag_delta().x).clamp(272., max_width));
                        self.settings_dirty = true;
                    }
                    let color = if resp.hovered() || resp.dragged() {
                        self.theme.accent_highlight
                    } else {
                        self.theme.border_card
                    };
                    root_ui.painter().vline(
                        x,
                        grip.center().y - 22.0..=grip.center().y + 22.0,
                        egui::Stroke::new(2., color),
                    );
                }
                let center_w = (avail_w - right_w - spacing).max(0.0);

                let vol_h = 36.0;
                let vol_w = if show_right_panel {
                    right_w
                } else {
                    260.0_f32.min(avail_w)
                };
                let vol_rect = Rect::from_min_size(
                    Pos2::new(full_rect.max.x - vol_w, full_rect.max.y - vol_h),
                    Vec2::new(vol_w, vol_h),
                );

                let right_h = if show_right_panel {
                    (avail_h - vol_h - 10.0).max(100.0)
                } else {
                    avail_h
                };
                // Standalone volume occupies its own space, including in Settings
                // and below the narrow queue overlay.
                let content_bottom = if show_right_panel {
                    full_rect.bottom()
                } else {
                    vol_rect.top() - 8.0
                };
                let content = Rect::from_min_max(
                    full_rect.min,
                    Pos2::new(full_rect.right(), content_bottom.max(full_rect.top())),
                );
                let center_rect =
                    Rect::from_min_size(full_rect.min, Vec2::new(center_w, content.height()));
                let right_rect = Rect::from_min_size(
                    Pos2::new(full_rect.max.x - right_w, full_rect.min.y),
                    Vec2::new(right_w, right_h),
                );

                // A. Center View Column
                let mut center_ui = root_ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(center_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                center_ui.set_clip_rect(center_rect);
                center_ui.set_width(center_w);
                center_ui.set_max_width(center_w);
                let ui = &mut center_ui;
                ui.spacing_mut().item_spacing = Vec2::new(0.0, self.theme.space_lg);

                self.render_topbar_row(ui, ctx, window_w, playback, is_help_view, show_right_panel);

                // Player Card: visible across Albums, Artists, Genres, Folders, and standard views (not in Settings or Help)
                if !is_help_view && self.app_state.shell.active_nav != NavItem::Settings {
                    self.render_player_card(ui, playback);
                    ui.add_space(8.0);
                }

                self.render_view_switcher(ui, ctx, playback);

                // B. Right Column Drawer
                self.render_drawer(
                    root_ui,
                    ctx,
                    window_w,
                    super::drawer::DrawerLayout {
                        full_rect: content,
                        avail_w,
                        avail_h,
                        show_right_panel,
                        right_w,
                        right_rect,
                    },
                    playback,
                );

                // C. Dedicated Volume Slider (sits below right sidebar and remains visible whether sidebar is toggled on or off)
                self.render_volume_slider(root_ui, vol_rect, !show_right_panel);

                root_ui.allocate_rect(full_rect, Sense::hover());
            });
    }
}
