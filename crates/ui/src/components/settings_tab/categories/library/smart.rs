//! Smart-playlist defaults.

use crate::components::settings_tab::widgets::{card_header, setting_card, setting_item};
use crate::components::settings_tab::{SettingsExtraContext, SettingsTabActions, SettingsTabState};
use crate::theme::Theme;
use eframe::egui::{self};

pub(super) fn render_smart_playlists_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    _extra: &SettingsExtraContext<'_>,
    _actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_list_icon,
            tr!("Smart Playlists"),
            tr!("When the saved queries over your library are run again"),
            None,
            theme,
        );

        setting_item(
            ui,
            tr!("Smart Playlist Refresh"),
            tr!("Re-evaluate the saved queries after every scan, on a timer, or only on request"),
            theme,
            |ui| {
                let policy = state.smart_refresh.policy;
                egui::ComboBox::from_id_salt("settings_smart_refresh")
                    .selected_text(crate::modals::smart_playlist_modal::smart_policy_label(
                        policy,
                    ))
                    .show_ui(ui, |ui| {
                        for option in domain::smart::SmartRefreshPolicy::ALL {
                            if ui
                                .selectable_label(
                                    policy == option,
                                    crate::modals::smart_playlist_modal::smart_policy_label(option),
                                )
                                .on_hover_text(
                                    crate::modals::smart_playlist_modal::smart_policy_description(
                                        option,
                                    ),
                                )
                                .clicked()
                            {
                                state.smart_refresh.policy = option;
                            }
                        }
                    });
            },
        );

        setting_item(
            ui,
            tr!("Refresh Interval"),
            tr!("How many minutes pass between two refreshes under the timer policy"),
            theme,
            |ui| {
                let mut minutes = state.smart_refresh.interval_minutes as f32;
                let enabled =
                    state.smart_refresh.policy == domain::smart::SmartRefreshPolicy::Interval;
                let response = ui.add_enabled(
                    enabled,
                    egui::Slider::new(&mut minutes, 1.0..=120.0)
                        .suffix(" min")
                        .step_by(1.0),
                );
                if enabled && response.changed() {
                    state.smart_refresh.interval_minutes = minutes.round() as u32;
                }
            },
        );
    });

    // Card 3: Recommendation Engine
}
