//! Theme & visual-aesthetics entry points.

use crate::components::settings_tab::widgets::{card_header, setting_card};
use crate::components::settings_tab::{
    SettingsCategory, SettingsExtraContext, SettingsTabActions, SettingsTabState,
};
use crate::theme::Theme;
use eframe::egui::{self, CornerRadius, Vec2};

pub(super) fn render_theme_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    extra: &SettingsExtraContext<'_>,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_moon,
            tr!("Theme & Visual Aesthetics"),
            tr!("Obsidian surfaces, jade highlights, and typography for the player shell"),
            Some((
                if extra.is_dark_theme {
                    "OBSIDIAN"
                } else {
                    "LIGHT MODE"
                },
                theme.bg_pill,
                theme.accent,
            )),
            theme,
        );

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(theme.space_md, 0.0);
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(tr!("Open Themes & Appearance →"))
                            .font(crate::theme::font(12.0))
                            .strong()
                            .color(crate::theme::on_fill(theme.accent)),
                    )
                    .fill(theme.accent)
                    .corner_radius(CornerRadius::same(theme.radius_md))
                    .min_size(Vec2::new(180.0, 30.0)),
                )
                .clicked()
            {
                state.active_category = SettingsCategory::Appearance;
            }

            let lbl = if extra.is_dark_theme {
                "Switch to Light Mode"
            } else {
                "Switch to Dark Mode"
            };
            if ui
                .button(
                    egui::RichText::new(lbl)
                        .font(crate::theme::font(12.0))
                        .color(theme.accent_highlight),
                )
                .clicked()
            {
                actions.toggle_theme = true;
            }
        });
    });

    // Card 4: Music Library & Monitored Directories
}
