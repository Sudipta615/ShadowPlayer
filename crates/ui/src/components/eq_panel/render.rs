//! The floating, resizable equalizer window shell: frame, tab
//! dispatch, and the bypass overlay. Tab bodies live in their own
//! submodules; this file only decides which one is on screen.

use super::advanced::render_advanced_tab;
use super::dynamics::render_dynamics_tab;
use super::filters::render_filters_tab;
use super::graphic::render_graphic_eq_tab;
use super::header::render_header;
use super::quick_tune::render_quick_tune_view;
use super::tone::render_tone_acoustics_tab;
use super::{EqPanelActions, EqPanelState, EqTab, EqViewMode};
use crate::theme::Theme;
use audio_session::engine::config::EqMode;
use eframe::egui::{self, CornerRadius, Margin, Pos2, Rect, Sense, Stroke, Vec2, Window};

// ─────────────────────────────────────────────────────────────────────────────
// Floating Resizable Equalizer Window
// ─────────────────────────────────────────────────────────────────────────────

pub fn show_eq_panel(
    ctx: &egui::Context,
    state: &mut EqPanelState,
    theme: &Theme,
) -> EqPanelActions {
    let mut actions = EqPanelActions::default();

    if !state.is_open {
        state.was_open = false;
        return actions;
    }

    let screen = ctx
        .input(|i| i.raw.screen_rect)
        .unwrap_or(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 830.0)));
    let min_size = crate::dialog::min_dialog_size();
    let max_size = Vec2::new(
        920.0_f32.min((screen.width() - 20.0).max(min_size.x)),
        (screen.height() - 40.0).max(min_size.y),
    );
    let default_w = 800.0_f32.min(max_size.x);
    let default_h = 580.0_f32.min(max_size.y);
    // Restore the size the user last dragged to. Clamp it to the current
    // screen so a monitor change cannot open the panel off-screen.
    let initial_size = state
        .window_size
        .map(|[w, h]| {
            Vec2::new(
                w.clamp(min_size.x, max_size.x),
                h.clamp(min_size.y, max_size.y),
            )
        })
        .unwrap_or(Vec2::new(default_w, default_h));
    let default_x = ((screen.width() - initial_size.x) / 2.0).max(10.0);
    let default_y = ((screen.height() - initial_size.y) / 2.0).max(10.0);
    let initial_pos = state
        .window_pos
        .map(|[x, y]| Pos2::new(x, y))
        .unwrap_or_else(|| Pos2::new(default_x, default_y));

    // Escape key dismisses the floating studio
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.is_open = false;
    }

    // Floating studio panel styled directly with active design system tokens
    let win_response = Window::new("equalizer_floating_studio")
        .resizable(true)
        .movable(true)
        .collapsible(false)
        .title_bar(false)
        .default_pos(initial_pos)
        .default_size(initial_size)
        .min_size(min_size)
        .max_size(max_size)
        .frame(
            egui::Frame::window(&ctx.style_of(ctx.theme()))
                .fill(theme.bg_card)
                .stroke(Stroke::new(1.0_f32, theme.border_card))
                .corner_radius(CornerRadius::same(theme.radius_xl))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 10],
                    blur: 32,
                    spread: 0,
                    color: theme.shadow,
                })
                .inner_margin(Margin::symmetric(
                    theme.space_4xl as i8,
                    theme.space_2xl as i8,
                )),
        )
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_lg);

            // ── 1. Top Header Bar (Always Enabled) ───────────────────────────
            render_header(ui, state, &mut actions, theme);

            let eq_active = state.eq_enabled;
            // Independent Tone, Limiter, Stereo Width, Compressor, Filters and FX
            // remain interactive even when the Graphic/Parametric curve itself is
            // bypassed. Only the Graphic & Parametric curve tabs grey out when off.
            let tab_is_eq_curve = state.view_mode != EqViewMode::QuickTune
                && matches!(state.active_tab, EqTab::Graphic | EqTab::Parametric);
            let content_enabled = eq_active || !tab_is_eq_curve;
            let content_start_y = ui.cursor().top();

            if state.view_mode == EqViewMode::QuickTune {
                egui::ScrollArea::vertical()
                    .id_salt("eq_quick_tune_scroll_area")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        render_quick_tune_view(ui, state, &mut actions, theme);
                    });
            } else {
                // ── 2. Tab Switcher (Signal Flow Pipeline) ───────────────────────
                super::controls::render_tab_navigation(ui, state, &mut actions, theme);

                // ── 3. Enabled UI Wrapper (only EQ curve tabs grey on EQ bypass) ─
                ui.add_enabled_ui(content_enabled, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_lg);

                    egui::ScrollArea::vertical()
                        .id_salt("eq_tabs_scroll_area")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_lg);
                            match state.active_tab {
                                EqTab::Graphic => {
                                    render_graphic_eq_tab(ui, state, &mut actions, theme);
                                }
                                EqTab::Parametric => {
                                    super::parametric::render_parametric_tab(
                                        ui,
                                        state,
                                        &mut actions,
                                        theme,
                                    );
                                }
                                EqTab::Tone => {
                                    render_tone_acoustics_tab(ui, state, &mut actions, theme);
                                }
                                EqTab::Dynamics => {
                                    render_dynamics_tab(ui, state, &mut actions, theme);
                                }
                                EqTab::Filters => {
                                    render_filters_tab(ui, state, &mut actions, theme);
                                }
                                EqTab::Advanced => {
                                    render_advanced_tab(ui, state, &mut actions, theme);
                                }
                                EqTab::Effects => {
                                    actions.fx_changed |=
                                        crate::components::fx_panel::render_fx_tab(
                                            ui,
                                            &mut state.fx,
                                            theme,
                                        );
                                }
                            }
                        });
                });
            }

            // Cover only Graphic/Parametric curve tabs when the EQ bank itself is
            // bypassed; independent Tone, Limiter and Effects remain accessible.
            if !content_enabled {
                let rect = ui.min_rect();
                let overlay_rect = Rect::from_min_max(
                    Pos2::new(rect.left(), content_start_y),
                    Pos2::new(rect.right(), rect.bottom()),
                );
                ui.painter().rect_filled(
                    overlay_rect,
                    CornerRadius::same(theme.radius_xl),
                    theme.overlay_scrim,
                );

                let badge_pos = overlay_rect.center();
                let badge_text = "Equalizer Bypassed · Click to Enable";
                let font = crate::theme::font(13.0);
                let galley = ui.painter().layout_no_wrap(
                    badge_text.to_string(),
                    font.clone(),
                    theme.text_primary,
                );
                let badge_rect =
                    Rect::from_center_size(badge_pos, galley.size() + Vec2::new(32.0, 16.0));

                let badge_resp = ui.interact(
                    badge_rect,
                    ui.make_persistent_id("eq_bypassed_interactive_badge"),
                    Sense::click(),
                );
                badge_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Equalizer"))
                });
                let b_hover_t = ui.ctx().animate_bool_with_time(
                    badge_resp.id.with("badge_hover"),
                    badge_resp.hovered(),
                    theme.motion_time(0.12),
                );

                let bg_color =
                    crate::theme::lerp_color(theme.bg_card, theme.accent, b_hover_t * 0.85);
                let text_color = if b_hover_t > 0.4 {
                    crate::theme::on_fill(theme.accent)
                } else {
                    theme.text_primary
                };
                let stroke_color =
                    crate::theme::lerp_color(theme.border_card, theme.accent_highlight, b_hover_t);

                ui.painter()
                    .rect_filled(badge_rect, CornerRadius::same(theme.radius_lg), bg_color);
                ui.painter().rect_stroke(
                    badge_rect,
                    CornerRadius::same(theme.radius_lg),
                    Stroke::new(1.0 + b_hover_t * 0.5, stroke_color),
                    egui::StrokeKind::Inside,
                );
                let text_galley =
                    ui.painter()
                        .layout_no_wrap(badge_text.to_string(), font, text_color);
                ui.painter().galley(
                    badge_rect.min + Vec2::new(16.0, 8.0),
                    text_galley,
                    text_color,
                );

                let _ = badge_resp
                    .clone()
                    .on_hover_text(tr!("Enable the Equalizer"));
                if badge_resp.clicked() {
                    state.eq_enabled = true;
                    state.graphic_enabled = state.eq_mode == EqMode::Graphic;
                    actions.eq_enabled_changed = Some(true);
                }
            }
        });

    if let Some(inner) = win_response {
        let rect = inner.response.rect;
        if let Some(pos) = state.window_pos {
            if (pos[0] - rect.min.x).abs() > 1.0 || (pos[1] - rect.min.y).abs() > 1.0 {
                state.window_pos = Some([rect.min.x, rect.min.y]);
            }
        } else if (rect.min.x - default_x).abs() > 2.0 || (rect.min.y - default_y).abs() > 2.0 {
            // User moved window away from initial center position
            state.window_pos = Some([rect.min.x, rect.min.y]);
        }

        // Remember a user resize. This is what makes the next launch open at
        // the width the user chose instead of the default 760 px.
        let current_size = rect.size();
        let changed = state
            .window_size
            .map(|[w, h]| (w - current_size.x).abs() > 1.0 || (h - current_size.y).abs() > 1.0)
            .unwrap_or(true);
        if changed {
            state.window_size = Some([current_size.x, current_size.y]);
        }
    }

    actions
}
