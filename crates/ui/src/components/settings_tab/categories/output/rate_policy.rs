//! Sample-rate policy, resampling precision, and DSD transport.

use crate::components::settings_tab::widgets::{
    card_header, segment_picker, setting_card, setting_item, setting_item_with_info, toggle_switch,
};
use crate::components::settings_tab::{SettingsExtraContext, SettingsTabActions, SettingsTabState};
use crate::theme::Theme;
use audio_session::engine::config::{
    DsdNoiseFilter, DsdOutput, PrecisionMode, ResamplerQuality, SampleRatePolicy, UltrasonicFilter,
    VolumeMode,
};
use eframe::egui::{self};

/// The concrete output rates offered in the allowed-rates whitelist. Matching
/// the engine's policy: the 44.1 kHz family and the 48 kHz family.
const ALLOWED_SAMPLE_RATE_CHOICES: [u32; 10] = [
    44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000, 705_600, 768_000,
];

pub(super) fn render_rate_policy_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    _extra: &SettingsExtraContext<'_>,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_equalizer_sliders,
            &tr!("Sample Rate Policies & Resampling Precision"),
            &tr!("Lock output sample rate or dynamically match input track sample rate"),
            None,
            theme,
        );

        setting_item_with_info(
            ui,
            &tr!("Sample Rate Target"),
            &tr!("Follow Track switches your DAC rate on song change; Fixed resamples everything"),
            Some(&crate::components::info_box::INFO_SAMPLE_RATE_POLICY),
            theme,
            |ui| {
                let options = [
                    (SampleRatePolicy::FollowTrack, "Follow Track (Bit-Exact)"),
                    (SampleRatePolicy::DeviceDefault, "Device Native"),
                    (SampleRatePolicy::Fixed(44100), "44.1 kHz (CD)"),
                    (SampleRatePolicy::Fixed(48000), "48 kHz"),
                    (SampleRatePolicy::Fixed(96000), "96 kHz (Hi-Res)"),
                    (SampleRatePolicy::Fixed(192000), "192 kHz"),
                ];
                if segment_picker(ui, &mut state.sample_rate_policy, &options, theme) {
                    actions.sample_rate_policy_changed = Some(state.sample_rate_policy.clone());
                }
            },
        );

        setting_item_with_info(
            ui,
            &tr!("Allowed Sample Rates"),
            &tr!(
                "Restricts which DAC rates the engine may negotiate. Disabled chips leave every hardware-supported rate available"
            ),
            None,
            theme,
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = theme.space_sm;
                    for rate in ALLOWED_SAMPLE_RATE_CHOICES {
                        let mut on = state.allowed_sample_rates.contains(&rate);
                        let label = if rate % 1000 == 0 {
                            format!("{} kHz", rate / 1000)
                        } else {
                            format!("{:.1} kHz", rate as f32 / 1000.0)
                        };
                        if ui.toggle_value(&mut on, label).changed() {
                            if on {
                                state.allowed_sample_rates.push(rate);
                                state.allowed_sample_rates.sort_unstable();
                                state.allowed_sample_rates.dedup();
                            } else {
                                state
                                    .allowed_sample_rates
                                    .retain(|&r| r != rate);
                            }
                            actions.allowed_sample_rates_changed =
                                Some(state.allowed_sample_rates.clone());
                        }
                    }
                });
            },
        );

        setting_item_with_info(
            ui,
            &tr!("Resampler Engine"),
            &tr!("Polyphase FIR filter quality used when rate conversion is required"),
            Some(&crate::components::info_box::INFO_RESAMPLER_QUALITY),
            theme,
            |ui| {
                let options = [
                    (ResamplerQuality::Fast, "Fast (Low CPU)"),
                    (ResamplerQuality::Balanced, "Balanced"),
                    (ResamplerQuality::HighQuality, "High Quality (Linear Phase)"),
                    (ResamplerQuality::Ultra, "Ultra (Audiophile Sinc)"),
                ];
                if segment_picker(ui, &mut state.resampler_quality, &options, theme) {
                    actions.resampler_quality_changed = Some(state.resampler_quality);
                }
            },
        );

        setting_item(
            ui,
            &tr!("DSP Precision Mode"),
            &tr!("Internal processing precision. Quality routes the mix chain through the f64 core for extra headroom at a small CPU cost."),
            theme,
            |ui| {
                let mut mode = state.precision_mode.unwrap_or_default();
                let options = [
                    (PrecisionMode::Performance, "Performance (f32)"),
                    (PrecisionMode::Quality, "Quality (f64 core)"),
                ];
                if segment_picker(ui, &mut mode, &options, theme) {
                    state.precision_mode = Some(mode);
                    actions.precision_mode_changed = Some(mode);
                }
            },
        );

        setting_item_with_info(
            ui,
            &tr!("Volume Attenuation Mode"),
            &tr!(
                "Software Controlled vs Hardware Synchronized (DVC Mode): keeps digital DSP and EQ at full 0 dBFS float scale with maximum dynamic range, delegating attenuation to the DAC hardware"
            ),
            Some(&crate::components::info_box::INFO_VOLUME_MODE),
            theme,
            |ui| {
                let options = [
                    (VolumeMode::SoftwareOnly, "Software Controlled"),
                    (VolumeMode::HardwarePreferred, "Hardware Synchronized (DVC Mode)"),
                ];
                if segment_picker(ui, &mut state.volume_mode, &options, theme) {
                    actions.volume_mode_changed = Some(state.volume_mode);
                }
            },
        );

        setting_item_with_info(
            ui,
            &tr!("TPDF Dither"),
            &tr!("Triangular PDF dithering eliminates quantization distortion when converting bit depth"),
            Some(&crate::components::info_box::INFO_DITHER),
            theme,
            |ui| {
                let mut d = state.dither_enabled;
                if toggle_switch(ui, &mut d, theme) {
                    state.dither_enabled = d;
                    actions.dither_changed = Some(d);
                }
            },
        );
    });

    // Card 4: DSD transport and decoding filters.
}

pub(super) fn render_dsd_transport_card(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
    _extra: &SettingsExtraContext<'_>,
    actions: &mut SettingsTabActions,
) {
    setting_card(ui, theme, |ui| {
        card_header(
            ui,
            crate::components::icons::draw_disc,
            &tr!("DSD Transport & Decimation"),
            &tr!("How DSD sources are carried to the DAC, and how they are filtered when converted to PCM"),
            None,
            theme,
        );

        setting_item(
            ui,
            &tr!("DSD Transport"),
            &tr!("PCM conversion is the safe default. DoP works over an I32 PCM stream. Native DSD needs a direct hardware endpoint and is negotiated down with a reported reason when unavailable."),
            theme,
            |ui| {
                let options = [
                    (DsdOutput::PcmConvert, "PCM Conversion"),
                    (DsdOutput::DoP, "DSD over PCM (DoP)"),
                    (DsdOutput::NativeDsd, "Native DSD (Direct)"),
                ];
                if segment_picker(ui, &mut state.dsd_output, &options, theme) {
                    actions.dsd_output_changed = Some(state.dsd_output);
                }
            },
        );

        setting_item(
            ui,
            &tr!("DSD Decimation Filter"),
            &tr!("Filter used when a DSD stream is converted to PCM. It trades audio-band flatness against ultrasonic noise rejection; applies to the next DSD track."),
            theme,
            |ui| {
                let options = [
                    (DsdNoiseFilter::Standard, "Standard (63-tap)"),
                    (DsdNoiseFilter::Low, "Low (95-tap)"),
                    (DsdNoiseFilter::HighOrder, "High Order (127-tap)"),
                    (DsdNoiseFilter::Brickwall, "Brickwall (191-tap)"),
                    (DsdNoiseFilter::SlowLp, "Slow Linear Phase"),
                    (DsdNoiseFilter::SlowMp, "Slow Minimum Phase"),
                ];
                if segment_picker(ui, &mut state.dsd_noise_filter, &options, theme) {
                    actions.dsd_noise_filter_changed = Some(state.dsd_noise_filter);
                }
            },
        );

        setting_item(
            ui,
            &tr!("Ultrasonic Filter"),
            &tr!("Output-domain low-pass that removes shaped noise above the audio band. Off is a bit-exact bypass; the 20 kHz setting is the sharp metering filter."),
            theme,
            |ui| {
                let options = [
                    (UltrasonicFilter::Off, "Off (Bypass)"),
                    (UltrasonicFilter::Cut20k, "20 kHz"),
                    (UltrasonicFilter::Cut30k, "30 kHz"),
                    (UltrasonicFilter::Cut40k, "40 kHz"),
                    (UltrasonicFilter::Cut50k, "50 kHz"),
                    (UltrasonicFilter::X2, "2x Rate"),
                    (UltrasonicFilter::X4, "4x Rate"),
                    (UltrasonicFilter::X8, "8x Rate"),
                ];
                if segment_picker(ui, &mut state.ultrasonic_filter, &options, theme) {
                    actions.ultrasonic_filter_changed = Some(state.ultrasonic_filter);
                }
            },
        );
    });

    // Card 5: Resampler family and noise shaping.
}
