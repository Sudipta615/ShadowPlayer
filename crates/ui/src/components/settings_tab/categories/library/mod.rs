//! The Library & App category: storage, scan roots, imports, duplicates,
//! language, smart playlists, instances, and file organisation.
//! Façade: each card is its own submodule (`language`, `smart`,
//! `recommendation`, `theme`, `storage`, `maintenance`).

mod language;
mod maintenance;
mod recommendation;
mod smart;
mod storage;
mod theme;

use crate::components::settings_tab::{SettingsExtraContext, SettingsTabActions, SettingsTabState};
use crate::theme::Theme;
use eframe::egui;

pub(in crate::components::settings_tab) fn render_library_category(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    extra: &SettingsExtraContext<'_>,
    actions: &mut SettingsTabActions,
) {
    language::render_language_card(ui, state, theme, extra, actions);
    smart::render_smart_playlists_card(ui, state, theme, extra, actions);
    recommendation::render_recommendation_card(ui, state, theme, extra, actions);
    theme::render_theme_card(ui, state, theme, extra, actions);
    storage::render_storage_card(ui, state, theme, extra, actions);
    maintenance::render_maintenance_cards(ui, state, theme, extra, actions);
}
