//! The Mix Bus category: multitrack lanes, ducking, aux returns, bass
//! management, LFE, up/down mixing, and the CLAP insert.
//!
//! Façade: chain presets + CLAP insert placement live here; each card
//! group is its own submodule (`lanes`, `bass`, `mixing`, `clap`).

use super::super::cards::render_chain_presets_card;
use crate::components::settings_tab::{SettingsTabActions, SettingsTabState};
use crate::theme::Theme;
use eframe::egui::{self};

mod bass;
mod clap;
mod lanes;
mod mixing;

pub(in crate::components::settings_tab) fn render_mixbus_category(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    actions: &mut SettingsTabActions,
) {
    // Card 0: Whole-chain presets (spans the EQ panel and the cards below).
    render_chain_presets_card(ui, state, theme, actions);

    // CLAP plugin insert, placed above the mixer strips: whether a plugin is in
    // the chain changes the chain, while the strips below are details of it. The
    // rack window owns every control, so this card only reports and routes.
    clap::render_clap_plugin_card(ui, state, theme, actions);

    lanes::render_lane_mixer_card(ui, state, theme, actions);
    lanes::render_sidechain_card(ui, state, theme, actions);
    bass::render_aux_card(ui, state, theme, actions);
    bass::render_bass_management_card(ui, state, theme, actions);
    mixing::render_lfe_card(ui, state, theme, actions);
    mixing::render_updown_card(ui, state, theme, actions);
}
