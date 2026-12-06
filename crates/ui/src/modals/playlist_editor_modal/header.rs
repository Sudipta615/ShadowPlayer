//! Branded header and the create-playlist hero card.

use super::{PlaylistEditorActions, PlaylistEditorState};
use crate::theme::Theme;
use eframe::egui::{self, Color32, CornerRadius, Key, Margin, Sense, Stroke, Ui, Vec2};

pub(super) fn render_header(ui: &mut Ui, theme: &Theme) {
    // ── 1. Top Branded Header ──────────────────────────────────────────
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(theme.space_lg, 0.0);
        let (icon_rect, _) = ui.allocate_exact_size(Vec2::new(28.0, 28.0), Sense::hover());
        ui.painter()
            .rect_filled(icon_rect, CornerRadius::same(theme.radius_md), theme.accent);
        crate::components::icons::draw_list_icon(
            ui,
            icon_rect.shrink2(Vec2::splat(5.0)),
            Color32::WHITE,
        );

        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_xxs);
            ui.label(
                egui::RichText::new(tr!("Playlist Studio"))
                    .font(crate::theme::font(16.0))
                    .strong()
                    .color(theme.text_primary),
            );
            ui.label(
                egui::RichText::new(tr!(
                    "Create custom playlists and curate tracks from your library"
                ))
                .font(crate::theme::font(11.5))
                .color(theme.text_muted),
            );
        });
    });
}

pub(super) fn render_create_card(
    ui: &mut Ui,
    state: &mut PlaylistEditorState,
    theme: &Theme,
    actions: &mut PlaylistEditorActions,
    new_name_field_id: egui::Id,
) {
    // ── 2. Create Playlist Hero Card ──────────────────────────────────
    let create_card = egui::Frame::NONE
        .fill(theme.bg_card)
        .stroke(Stroke::new(1.0, theme.border_card))
        .corner_radius(CornerRadius::same(theme.radius_lg))
        .inner_margin(Margin::symmetric(
            theme.space_2xl as i8,
            theme.space_xl as i8,
        ));

    create_card.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(theme.space_md, 0.0);

            let (plus_rect, _) = ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::hover());
            crate::components::icons::draw_plus_circle(ui, plus_rect, theme.accent_highlight);

            let edit = egui::TextEdit::singleline(&mut state.new_name)
                .id(new_name_field_id)
                .hint_text(tr!(Msg::S7C540AFDFC449122))
                .desired_width(ui.available_width() - 130.0)
                .font(crate::theme::font(13.0));
            let edit_resp = ui.add(edit);

            let enter_pressed = edit_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));

            let btn = egui::Button::new(
                egui::RichText::new(tr!("+ Create Playlist"))
                    .font(crate::theme::font(12.5))
                    .strong()
                    .color(Color32::WHITE),
            )
            .fill(theme.accent)
            .corner_radius(CornerRadius::same(theme.radius_md))
            .min_size(Vec2::new(115.0, 30.0));

            if (ui.add(btn).clicked() || enter_pressed) && !state.new_name.trim().is_empty() {
                actions.create = Some(state.new_name.trim().to_string());
                state.new_name.clear();
            }
        });
    });

    ui.add_space(2.0);
}
