//! Resampling filter, noise shaping, and apodizing / SDM modulation.

use crate::components::settings_tab::widgets::{
    card_header, segment_picker, setting_card, setting_item, setting_item_toggle,
};
use crate::components::settings_tab::{SettingsExtraContext, SettingsTabActions, SettingsTabState};
use crate::theme::Theme;
use audio_session::engine::config::{NoiseShaper, ResamplerFilter, SdmModulator, SdmRate};
use eframe::egui::{self};

pub(super) fn render_filter_shaping_card(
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
            &tr!("Resampling Filter & Noise Shaping"),
            &tr!(
                "Choose the rate-conversion filter family and the final quantization noise shaper"
            ),
            None,
            theme,
        );

        setting_item(
            ui,
            &tr!("Resampler Filter Family"),
            &tr!("FFT is the historical rubato engine. The polyphase designs trade length and latency: Kaiser and Blackman-Harris are linear phase, Minimum Phase removes pre-ringing, Apodizing rejects images just above the source Nyquist, and Sinc-M is the reference-length converter."),
            theme,
            |ui| {
                let options = [
                    (ResamplerFilter::Fft, "FFT (Rubato)"),
                    (ResamplerFilter::Kaiser, "Kaiser Polyphase"),
                    (ResamplerFilter::BlackmanHarris, "Blackman-Harris"),
                    (ResamplerFilter::MinimumPhase, "Minimum Phase"),
                    (ResamplerFilter::Apodizing, "Apodizing"),
                    (ResamplerFilter::SincM, "Sinc-M (Reference)"),
                ];
                if segment_picker(ui, &mut state.resampler_filter, &options, theme) {
                    actions.resampler_filter_changed = Some(state.resampler_filter);
                }
            },
        );

        setting_item(
            ui,
            &tr!("Resampler Cutoff Ratio"),
            &tr!("Cutoff frequency ratio for anti-aliasing low-pass filter (85% to 99.9%, default 95% of Nyquist). Higher preserves more ultrasonic bandwidth; lower reduces filter ringing."),
            theme,
            |ui| {
                let mut ratio = state.resampler_cutoff_ratio * 100.0;
                if ui
                    .add(
                        egui::Slider::new(&mut ratio, 85.0..=99.9)
                            .suffix("%")
                            .step_by(0.5),
                    )
                    .changed()
                {
                    state.resampler_cutoff_ratio = (ratio / 100.0).clamp(0.85, 0.999);
                    actions.resampler_cutoff_ratio_changed = Some(state.resampler_cutoff_ratio);
                }
            },
        );

        setting_item(
            ui,
            &tr!("Noise Shaper"),
            &tr!("Error-feedback design applied when the output is quantized to an integer format. TPDF is unshaped; Shibata and the NS/LNS designs move noise out of the audible band. Applies to the next stream open."),
            theme,
            |ui| {
                let options = [
                    (NoiseShaper::Tpdf, "TPDF (Unshaped)"),
                    (NoiseShaper::Shibata, "Shibata"),
                    (NoiseShaper::Ns5, "NS5"),
                    (NoiseShaper::Ns9, "NS9"),
                    (NoiseShaper::Lns15, "LNS15"),
                ];
                if segment_picker(ui, &mut state.noise_shaper, &options, theme) {
                    actions.noise_shaper_changed = Some(state.noise_shaper);
                }
            },
        );
    });

    // Card 6: Native DSD modulation and apodizing guidance.
}

pub(super) fn render_apodizing_card(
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
            &tr!("Native DSD Modulation & Apodizing"),
            &tr!("PCM to one-bit SDM conversion, and the per-track apodizing recommendation"),
            None,
            theme,
        );

        let sdm_changed = setting_item_toggle(
            ui,
            &tr!("SDM Conversion"),
            &tr!("Convert PCM sources to a one-bit SDM bitstream for native DSD output. Requires a transport the DAC accepts; otherwise the engine reports the negotiated fallback."),
            theme,
            &mut state.sdm.enabled,
        );
        if sdm_changed {
            actions.sdm_config_changed = Some(state.sdm.clone());
        }

        let dop_changed = setting_item_toggle(
            ui,
            &tr!("DoP from PCM"),
            &tr!(
                "Frame the PCM→SDM bitstream as DoP when native DSD is unavailable. Requires a stereo source and an exclusive 24-bit PCM stream at dsd_rate/16; otherwise the engine reports the PCM fallback."
            ),
            theme,
            &mut state.sdm.dop,
        );
        if dop_changed {
            actions.sdm_config_changed = Some(state.sdm.clone());
        }

        let dsd_bypass_changed = setting_item_toggle(
            ui,
            &tr!("Bypass for Native DSD"),
            &tr!("When SDM conversion is enabled, native DSD tracks (DSF/DFF) bypass delta-sigma re-modulation and play bit-perfect directly to the DAC."),
            theme,
            &mut state.sdm.dsd_bypass,
        );
        if dsd_bypass_changed {
            actions.sdm_config_changed = Some(state.sdm.clone());
        }

        setting_item(
            ui,
            &tr!("SDM Modulator"),
            &tr!("Fifth order suits converters with a simple analog reconstruction filter. Seventh order shapes more in-band noise but needs an analog stage that tolerates more out-of-band energy."),
            theme,
            |ui| {
                let options = [
                    (SdmModulator::FifthOrder, "5th Order"),
                    (SdmModulator::SeventhOrder, "7th Order"),
                ];
                if segment_picker(ui, &mut state.sdm.modulator, &options, theme) {
                    actions.sdm_config_changed = Some(state.sdm.clone());
                }
            },
        );

        setting_item(
            ui,
            &tr!("SDM Rate"),
            &tr!("Auto asks the device for the highest multiple it reports. A fixed selection is only used when the device accepts it; the negotiated rate is reported by the engine."),
            theme,
            |ui| {
                let options = [
                    (SdmRate::Auto, "Auto"),
                    (SdmRate::Dsd64, "DSD64"),
                    (SdmRate::Dsd128, "DSD128"),
                    (SdmRate::Dsd256, "DSD256"),
                    (SdmRate::Dsd512, "DSD512"),
                ];
                if segment_picker(ui, &mut state.sdm.rate, &options, theme) {
                    actions.sdm_config_changed = Some(state.sdm.clone());
                }
            },
        );

        setting_item(
            ui,
            &tr!("Apodizing Guidance"),
            &tr!("Read-only measurement from the decoded source. A high near-Nyquist burst count suggests an apodizing resampler; it is guidance, never a silent filter switch."),
            theme,
            |ui| {
                let Some(report) = extra.apodizing else {
                    ui.label(
                        egui::RichText::new(tr!("No stream analysed yet"))
                            .font(crate::theme::font(11.0))
                            .color(theme.text_dim),
                    );
                    return;
                };
                let recommendation = match report.recommendation {
                    audio_session::engine::dsp::apodizing::ApodizingRecommendation::InsufficientData => {
                        tr!("Insufficient data")
                    }
                    audio_session::engine::dsp::apodizing::ApodizingRecommendation::NotNeeded => {
                        tr!("Not needed")
                    }
                    audio_session::engine::dsp::apodizing::ApodizingRecommendation::Recommended => {
                        tr!("Apodizing recommended")
                    }
                };
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(recommendation)
                            .font(crate::theme::font(11.5))
                            .color(theme.text_primary),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "{:.1} incidents/min · {} · {:.0} s analysed · threshold {}",
                            report.incidents_per_minute,
                            if report.sample_rate > 0 {
                                format!("{} Hz", report.sample_rate)
                            } else {
                                tr!("unknown rate").to_string()
                            },
                            report.analyzed_seconds,
                            report.threshold
                        ))
                        .font(crate::theme::font(10.5))
                        .color(theme.text_muted),
                    );
                });
            },
        );
    });

    // Card 7: DAC correction (device/rate-specific, distinct from room correction).
}
