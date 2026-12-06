//! Interface language and appearance entry points.

use crate::components::settings_tab::widgets::{
    card_header, language_label, setting_card, setting_item, setting_item_toggle,
};
use crate::components::settings_tab::{SettingsExtraContext, SettingsTabActions, SettingsTabState};
use crate::theme::Theme;
use eframe::egui::{self};

pub(super) fn render_language_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    extra: &SettingsExtraContext<'_>,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_logo,
            tr!("Interface & Language"),
            tr!("The language the interface speaks; the system locale decides when unset"),
            None,
            theme,
        );

        setting_item(
            ui,
            tr!("Language"),
            tr!("Follow the system locale, or choose a language explicitly"),
            theme,
            |ui| {
                let current = extra.locale;
                egui::ComboBox::from_id_salt("settings_language")
                    .selected_text(language_label(current))
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(current.is_empty(), tr!("Auto (system)"))
                            .clicked()
                        {
                            actions.locale_changed = Some(String::new());
                        }
                        for locale in crate::i18n::Locale::ALL {
                            let code = locale.code();
                            let label = format!(
                                "{} · {}%",
                                locale.native_name(),
                                crate::i18n::coverage(locale).percent()
                            );
                            if ui.selectable_label(current == code, label).clicked() {
                                actions.locale_changed = Some(code.to_string());
                            }
                        }
                    });
            },
        );

        let active_coverage = crate::i18n::coverage(crate::i18n::locale());
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new(tr_args!(
                "This interface is {percent}% translated; untranslated text falls back to English.",
                "percent" => active_coverage.percent()
            ))
            .small()
            .color(theme.text_muted),
        );

        if setting_item_toggle(
            ui,
            tr!("Reduce Motion"),
            tr!("Disable hover and transition animations across the interface"),
            theme,
            &mut state.reduce_motion,
        ) {
            actions.reduce_motion_changed = Some(state.reduce_motion);
        }
    });

    // Card 2: Smart Playlists
}
