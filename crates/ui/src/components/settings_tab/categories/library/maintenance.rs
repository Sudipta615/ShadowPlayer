//! Library backup, file organisation, instances, and about.

use crate::components::settings_tab::widgets::{
    card_header, pill_btn, setting_card, setting_item, toggle_switch,
};
use crate::components::settings_tab::{SettingsExtraContext, SettingsTabActions, SettingsTabState};
use crate::theme::Theme;
use eframe::egui::{self, CornerRadius, Sense, Vec2};

pub(super) fn render_maintenance_cards(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    _extra: &SettingsExtraContext<'_>,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_logo,
            tr!("Library backup"),
            tr!("One portable file holding the whole library, and a restore that takes effect on the next launch"),
            None,
            theme,
        );

        setting_item(
            ui,
            tr!("Back up library"),
            tr!("Copy tracks, playlists, ratings, history and settings into one portable file."),
            theme,
            |ui| {
                if ui
                    .add(pill_btn(tr!("Back up library"), false, theme))
                    .clicked()
                {
                    actions.backup_library = true;
                }
            },
        );

        setting_item(
            ui,
            tr!("Restore library"),
            tr!("Restart to apply a backup; the current library is kept as a pre-restore copy."),
            theme,
            |ui| {
                if ui
                    .add(pill_btn(tr!("Restore library"), false, theme))
                    .clicked()
                {
                    actions.restore_library = true;
                }
            },
        );
    });

    // Card 5: Organize Files

    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_list_icon,
            tr!("Organize Files"),
            tr!("Rename and re-sort files on disk to a naming scheme, with a full preview before anything moves"),
            None,
            theme,
        );

        setting_item(
            ui,
            tr!("Batch Rename & Sort"),
            tr!("Build names from tags — e.g. {artist}/{album}/{track} - {title}. Existing files are never overwritten."),
            theme,
            |ui| {
                if ui.add(pill_btn(tr!(Msg::S8E7A2EB1BB92D5DF), false, theme)).clicked() {
                    state.request_organize = true;
                }
            },
        );
    });

    // Card 6: Application Instances

    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_puzzle,
            tr!("Application Instances"),
            tr!("How a second launch behaves while this window is open"),
            None,
            theme,
        );

        setting_item(
            ui,
            tr!("Allow multiple instances"),
            tr!("Off (default): a second launch brings this window forward and exits. On: it opens another window; the SQLite library is WAL-mode, so concurrent windows are safe. Takes effect next launch."),
            theme,
            |ui| {
                toggle_switch(ui, &mut state.allow_multiple_instances, theme);
            },
        );
    });

    // Card 7: About ShadowPlayer

    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_logo,
            tr!("About ShadowPlayer"),
            tr!("Audiophile Local Desktop Music Player"),
            Some((
                concat!("v", env!("CARGO_PKG_VERSION")),
                theme.bg_pill,
                theme.accent,
            )),
            theme,
        );

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(theme.space_3xl, 0.0);
            let (logo_rect, _) = ui.allocate_exact_size(Vec2::new(48.0, 48.0), Sense::hover());
            ui.painter_at(logo_rect).rect_filled(
                logo_rect,
                CornerRadius::same(theme.radius_lg),
                theme.bg_pill,
            );
            crate::components::icons::draw_logo(
                ui,
                logo_rect.shrink2(Vec2::splat(6.0)),
                theme.accent_warm,
            );

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_xs);
                ui.label(
                    egui::RichText::new(tr!("ShadowPlayer"))
                        .font(crate::theme::font(15.0))
                        .strong()
                        .color(theme.text_primary),
                );
                ui.label(
                    egui::RichText::new(tr!(
                        "Music for a better you - Audiophile Local Desktop Music Player"
                    ))
                    .font(crate::theme::font(12.0))
                    .color(theme.text_secondary),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Engine: {} v{} | Framework: egui v0.37.0 / eframe | SQLite FTS5",
                        audio_session::engine::NAME,
                        audio_session::engine::VERSION
                    ))
                    .font(crate::theme::font(11.0))
                    .color(theme.text_muted),
                );
            });
        });
    });
}
