//! Audio driver backend and hardware-device selection.

use crate::components::settings_tab::widgets::{
    card_header, pill_btn, segment_picker, setting_card, setting_item, setting_item_with_info,
};
use crate::components::settings_tab::{SettingsExtraContext, SettingsTabActions, SettingsTabState};
use crate::theme::Theme;
use audio_session::engine::config::FallbackPolicy;
use eframe::egui::{self};

/// The output-device picker.
///
/// The devices come from the *selected* backend, so the device chosen here is
/// the device the engine will open. Typing a device name was the only way to
/// choose one before, which is unusable on Windows: the exclusive WASAPI
/// backend selects an endpoint by its id, not by the name the user can see.
///
/// A free-text field is still offered, because ALSA accepts device strings
/// that no enumeration can guess (`hw:0,1`).
fn render_device_picker(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    extra: &SettingsExtraContext<'_>,
    theme: &Theme,
    actions: &mut SettingsTabActions,
) {
    let devices = extra.output_devices;

    // The label of the current selection, so the combo box shows what is
    // actually in use rather than a raw id.
    let current_label = if state.output_device.is_empty() {
        "System default".to_string()
    } else {
        devices
            .iter()
            .find(|d| d.id == state.output_device)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| state.output_device.clone())
    };

    let mut selected = state.output_device.clone();
    let mut picked = false;
    egui::ComboBox::from_id_salt("output_device_picker")
        .selected_text(current_label)
        .width(280.0)
        .show_ui(ui, |ui| {
            if ui
                .selectable_value(&mut selected, String::new(), "System default")
                .changed()
            {
                picked = true;
            }
            for device in devices {
                let mut label = device.name.clone();
                if device.is_default {
                    label.push_str("  (default)");
                }
                // The id is the stable identifier the backend selects by; the
                // name is only what the user reads.
                if ui
                    .selectable_value(&mut selected, device.id.clone(), label)
                    .changed()
                {
                    picked = true;
                }
            }
        });

    if picked && selected != state.output_device {
        state.output_device = selected.clone();
        actions.device_changed = Some(selected);
    }

    if devices.is_empty() {
        ui.label(
            egui::RichText::new(
                tr!("This backend reported no devices. It may need exclusive access, or the device may be in use by another application."),
            )
            .font(crate::theme::font(11.0))
            .color(theme.text_dim),
        );
    }

    // The advanced field, for a device string the enumeration cannot know.
    let mut custom = state.output_device.clone();
    let edit = egui::TextEdit::singleline(&mut custom)
        .hint_text(tr!(Msg::SA0C32392220AE499))
        .desired_width(280.0)
        .font(crate::theme::font(12.0));
    if ui.add(edit).changed() && custom != state.output_device {
        state.output_device = custom.clone();
        actions.device_changed = Some(custom);
    }
}

pub(super) fn render_device_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    extra: &SettingsExtraContext<'_>,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            |ui, r, c| crate::components::icons::draw_speaker(ui, r, c, false),
            "Audio Driver Backend & Hardware Device",
            "Select hardware driver architecture and specific digital-to-analog converter",
            None,
            theme,
        );

        setting_item_with_info(
            ui,
            &tr!("Driver Architecture"),
            &tr!("Exclusive ALSA, WASAPI Exclusive, or cross-platform automatic detection"),
            Some(&crate::components::info_box::INFO_AUDIO_BACKEND),
            theme,
            |ui| {
                crate::components::backend_options::backend_picker(
                    ui,
                    &mut state.output_backend,
                    theme,
                    &mut actions.backend_changed,
                );
            },
        );

        setting_item(
            ui,
            &tr!("Processing Profile"),
            &tr!("Engine preset: resampler quality, dither, EQ, crossfeed and buffer sizes move together. Consumer keeps the lightest chain, Fidelity the strictest, Low Power the cheapest"),
            theme,
            |ui| {
                let options = [
                    (domain::models::AudioProfileChoice::Normal, "Consumer"),
                    (domain::models::AudioProfileChoice::Fidelity, "Fidelity"),
                    (domain::models::AudioProfileChoice::LegacyLowPower, "Low Power"),
                ];
                if segment_picker(ui, &mut state.audio_profile, &options, theme) {
                    actions.audio_profile_changed = Some(state.audio_profile);
                }
            },
        );

        setting_item(
            ui,
            &tr!("Output Endpoint"),
            &tr!("The device the engine opens. Leave it on the system default unless you are routing to a specific DAC."),
            theme,
            |ui| {
                render_device_picker(ui, state, extra, theme, actions);
            },
        );
        setting_item(
            ui,
            &tr!("DAC Warmup on Start"),
            &tr!("Sends a short burst of zero frames (0–500 ms) upon stream start to allow external DAC clock PLLs to stabilize, eliminating startup pops and clicks."),
            theme,
            |ui| {
                let mut ms = state.dac_warmup_ms;
                if ui
                    .add(egui::Slider::new(&mut ms, 0..=500).suffix(" ms").step_by(10.0))
                    .changed()
                {
                    state.dac_warmup_ms = ms;
                    actions.dac_warmup_ms_changed = Some(ms);
                }
            },
        );
        setting_item(
            ui,
            &tr!("Fallback Policy"),
            &tr!("Action to take if exclusive mode device acquisition is rejected by the OS"),
            theme,
            |ui| {
                let options = [
                    (FallbackPolicy::Allow, "Allow Shared Fallback"),
                    (FallbackPolicy::Strict, "Strict (Halt if Exclusive Fails)"),
                ];
                if segment_picker(ui, &mut state.fallback_policy, &options, theme) {
                    actions.fallback_policy_changed = Some(state.fallback_policy);
                }
            },
        );

        setting_item(
            ui,
            &tr!("Hardware Actions"),
            &tr!("Open external driver control panels and reset device configuration profiles"),
            theme,
            |ui| {
                if ui
                    .add(pill_btn(tr!(Msg::SE39B424FF4863C4D), false, theme))
                    .clicked()
                {
                    actions.open_asio_panel = true;
                }
                if ui
                    .add(pill_btn(tr!(Msg::S575E2028F7A67363), false, theme))
                    .clicked()
                {
                    actions.clear_output_profile = true;
                }
            },
        );
    });

    // Card 3: Sample Rate Policy & Resampling
}
