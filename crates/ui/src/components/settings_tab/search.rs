//! The settings search box and its search-as-jump result list.

use super::index::{scored_setting_cards, scored_settings, SettingsCategory, SettingsEntry};
use super::jump::request_settings_jump;
use super::state::SettingsTabState;
use crate::theme::Theme;
use eframe::egui::{self, CornerRadius, Sense, Stroke, Vec2};

// ─────────────────────────────────────────────────────────────────────────────
// Search
// ─────────────────────────────────────────────────────────────────────────────

/// The Settings search field. The shared widget keeps it at the same height,
/// width and centred alignment as the library search.
pub(super) fn render_settings_search(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
) {
    crate::components::search_field::search_field_with_width(
        ui,
        &mut state.search_query,
        tr!("Search settings — try “subwoofer” or “latency”"),
        theme,
        f32::INFINITY,
    );
}

#[derive(Clone, Copy)]
enum SearchHit {
    Row(&'static SettingsEntry),
    Section {
        category: SettingsCategory,
        title: &'static str,
    },
}

impl SearchHit {
    fn label(self) -> &'static str {
        match self {
            Self::Row(entry) => entry.label,
            Self::Section { title, .. } => title,
        }
    }
}

/// Search-as-jump: the results are a route to the real row, not a filtered
/// copy of the page. A row's controls only make sense where they live, and a
/// card heading takes the user to the section itself.
/// Localized settings-index description. The index stores English source
/// strings; descriptions already mirrored by a `tr!` at their render site
/// resolve through the catalogue, the rest through these arms.
fn localized_description(description: &'static str) -> String {
    match description {
        "Leave blank for system default, or enter specific ALSA/WASAPI endpoint string" => tr!("Leave blank for system default, or enter specific ALSA/WASAPI endpoint string"),
        "Sends a short burst of zero frames upon stream start to allow external DAC clock PLLs to stabilize" => tr!("Sends a short burst of zero frames upon stream start to allow external DAC clock PLLs to stabilize"),
        "Software volume scaling vs Fixed 100% line-out for external preamp/headphone amp" => tr!("Software volume scaling vs Fixed 100% line-out for external preamp/headphone amp"),
        "PCM conversion, DSD over PCM (DoP), or native DSD; the negotiated fallback is always reported" => tr!("PCM conversion, DSD over PCM (DoP), or native DSD; the negotiated fallback is always reported"),
        "Filter used when DSD is converted to PCM; trades audio-band flatness against ultrasonic noise rejection" => tr!("Filter used when DSD is converted to PCM; trades audio-band flatness against ultrasonic noise rejection"),
        "Output-domain low-pass that removes shaped noise above the audio band" => tr!("Output-domain low-pass that removes shaped noise above the audio band"),
        "FFT, Kaiser, Blackman-Harris, minimum-phase, apodizing, or reference Sinc-M rate conversion" => tr!("FFT, Kaiser, Blackman-Harris, minimum-phase, apodizing, or reference Sinc-M rate conversion"),
        "Anti-aliasing low-pass filter cutoff ratio relative to Nyquist (85% to 99.9%)" => tr!("Anti-aliasing low-pass filter cutoff ratio relative to Nyquist (85% to 99.9%)"),
        "Restricts which DAC rates the engine may negotiate; an empty selection leaves every hardware-supported rate available" => tr!("Restricts which DAC rates the engine may negotiate; an empty selection leaves every hardware-supported rate available"),
        "TPDF, Shibata, NS5, NS9, or LNS15 error feedback for integer output quantization" => tr!("TPDF, Shibata, NS5, NS9, or LNS15 error feedback for integer output quantization"),
        "Convert PCM to a one-bit SDM bitstream for native DSD output" => tr!("Convert PCM to a one-bit SDM bitstream for native DSD output"),
        "When SDM conversion is enabled, native DSD tracks (DSF/DFF) bypass delta-sigma re-modulation and play bit-perfect directly to the DAC" => tr!("When SDM conversion is enabled, native DSD tracks (DSF/DFF) bypass delta-sigma re-modulation and play bit-perfect directly to the DAC"),
        "Frame the PCM→SDM bitstream as DoP when native DSD is unavailable" => tr!("Frame the PCM→SDM bitstream as DoP when native DSD is unavailable"),
        "Fifth- or seventh-order one-bit modulator design" => tr!("Fifth- or seventh-order one-bit modulator design"),
        "Auto or a fixed DSD64/128/256/512 multiple, subject to device negotiation" => tr!("Auto or a fixed DSD64/128/256/512 multiple, subject to device negotiation"),
        "Read-only near-Nyquist burst measurement and apodizing recommendation for the current stream" => tr!("Read-only near-Nyquist burst measurement and apodizing recommendation for the current stream"),
        "Enable the device/rate-keyed DAC correction bank, separate from room correction" => tr!("Enable the device/rate-keyed DAC correction bank, separate from room correction"),
        "Per-device, per-rate FIR profile table with latency and wet/dry depth" => tr!("Per-device, per-rate FIR profile table with latency and wet/dry depth"),
        "Add another device/rate correction profile" => tr!("Add another device/rate correction profile"),
        "SOFA dataset profile identifier (e.g. KEMAR_diffuse, IRC_1002)" => tr!("SOFA dataset profile identifier (e.g. KEMAR_diffuse, IRC_1002)"),
        "Scale every mix-bus input by 1/√N or 1/N, weighted by each lane's applied gain" => tr!("Scale every mix-bus input by 1/√N or 1/N, weighted by each lane's applied gain"),
        "Enable sparse per-route convolution for multichannel output" => tr!("Enable sparse per-route convolution for multichannel output"),
        "Source/destination, gain, delay, and impulse response for each convolution route" => tr!("Source/destination, gain, delay, and impulse response for each convolution route"),
        "Add another sparse convolution route (maximum 16)" => tr!("Add another sparse convolution route (maximum 16)"),
        "Whether direct hardware access was independently verified by the driver, and why not when it was not." => tr!("Whether direct hardware access was independently verified by the driver, and why not when it was not."),
        "The operating system device identity the engine opened, including the ALSA hw: or plughw: node." => tr!("The operating system device identity the engine opened, including the ALSA hw: or plughw: node."),
        "The sample rate and sample container agreed with the driver, including dither when it modifies an integer stream." => tr!("The sample rate and sample container agreed with the driver, including dither when it modifies an integer stream."),
        "ALSA's settled period and buffer sizes, the callback buffer on other backends, and round-trip latency." => tr!("ALSA's settled period and buffer sizes, the callback buffer on other backends, and round-trip latency."),
        "Choose the input device and sweep length, watch each stage, and cancel without keeping a partial recording" => tr!("Choose the input device and sweep length, watch each stage, and cancel without keeping a partial recording"),
        "Probe the drive, fetch CDDB metadata when available, pick tracks, and write new files without overwriting" => tr!("Probe the drive, fetch CDDB metadata when available, pick tracks, and write new files without overwriting"),
        "Batch export selected files to one output folder; existing files are never replaced unless you allow it" => tr!("Batch export selected files to one output folder; existing files are never replaced unless you allow it"),
        "Off by default. When enabled, Check contacts GitHub, compares versions, and offers a verified download for this platform" => tr!("Off by default. When enabled, Check contacts GitHub, compares versions, and offers a verified download for this platform"),
        "Play an internet radio or stream URL directly, without importing a file" => tr!("Play an internet radio or stream URL directly, without importing a file"),
        "Copy tracks, playlists, ratings, history and settings into one portable file" => tr!("Copy tracks, playlists, ratings, history and settings into one portable file"),
        "Restart to apply a backup; the current library is kept as a pre-restore copy" => tr!("Restart to apply a backup; the current library is kept as a pre-restore copy"),
        "Off: a second launch activates this window. On: open concurrent windows (SQLite WAL); takes effect next launch" => tr!("Off: a second launch activates this window. On: open concurrent windows (SQLite WAL); takes effect next launch"),
        "Show the For You chip and learn from playback. Everything stays on this device" => tr!("Show the For You chip and learn from playback. Everything stays on this device"),
        "Delete the stored likes, skips and ratings that tune the feed. Audio features stay cached" => tr!("Delete the stored likes, skips and ratings that tune the feed. Audio features stay cached"),
        other => crate::i18n::tr_literal_quiet(other),
    }
}

pub(super) fn render_settings_search_results(
    ui: &mut egui::Ui,
    state: &mut SettingsTabState,
    theme: &Theme,
) {
    let query = state.search_query.trim().to_string();
    let mut hits: Vec<(i32, SearchHit)> = scored_settings(&query)
        .into_iter()
        .map(|(score, entry)| (score, SearchHit::Row(entry)))
        .collect();
    hits.extend(
        scored_setting_cards(&query)
            .into_iter()
            .map(|(score, category, title)| (score, SearchHit::Section { category, title })),
    );
    hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.label().cmp(b.1.label())));

    ui.label(
        egui::RichText::new(if hits.is_empty() {
            tr_args!("No settings or sections match “{query}”", "query" => query)
        } else {
            tr_args!(
                "Results for “{query}”: {count}",
                "query" => query,
                "count" => hits.len()
            )
        })
        .font(crate::theme::font(12.5))
        .strong()
        .color(theme.text_secondary),
    );

    if hits.is_empty() {
        ui.label(
            egui::RichText::new(
                tr!("Search labels, card titles and descriptions. Settings are reached \n                 where they live rather than edited in a list."),
            )
            .font(crate::theme::font(11.5))
            .color(theme.text_dim),
        );
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt("settings_search_results")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, theme.space_xs);

            for (_, hit) in hits {
                let (label, jump_label, category, location, description) = match hit {
                    SearchHit::Row(entry) => (
                        crate::i18n::tr_literal_quiet(entry.label),
                        entry.label,
                        entry.category,
                        crate::i18n::tr_literal_quiet(entry.card),
                        Some(localized_description(entry.description)),
                    ),
                    SearchHit::Section { category, title } => (
                        crate::i18n::tr_literal_quiet(title),
                        title,
                        category,
                        tr!("Jump to this section"),
                        None,
                    ),
                };

                let frame = egui::Frame::NONE
                    .fill(theme.bg_card)
                    .stroke(Stroke::new(1.0, theme.border_subtle))
                    .corner_radius(CornerRadius::same(theme.radius_lg))
                    .inner_margin(egui::Margin::symmetric(
                        theme.space_xl as i8,
                        theme.space_md as i8,
                    ))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(theme.space_md, 0.0);

                            // Category icon chip
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                            ui.painter().rect_filled(
                                icon_rect,
                                CornerRadius::same(theme.radius_sm),
                                theme.bg_pill,
                            );
                            category.draw_icon(ui, icon_rect.shrink(5.0), theme.accent_highlight);

                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(0.0, 1.0);

                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(label.clone())
                                            .font(crate::theme::font(13.0))
                                            .strong()
                                            .color(theme.text_primary),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                egui::RichText::new(tr!("Jump →"))
                                                    .font(crate::theme::font(10.5))
                                                    .color(theme.accent),
                                            );
                                        },
                                    );
                                });

                                // Context Breadcrumb: Category > Card Section
                                let breadcrumb = if category.is_pro() {
                                    format!("{}  ›  {}  [PRO]", category.title(), location)
                                } else {
                                    format!("{}  ›  {}", category.title(), location)
                                };
                                ui.label(
                                    egui::RichText::new(breadcrumb)
                                        .font(crate::theme::font(10.8))
                                        .color(theme.text_secondary),
                                );

                                if let Some(description) = description {
                                    if !description.is_empty() {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(description)
                                                    .font(crate::theme::font(10.5))
                                                    .color(theme.text_dim),
                                            )
                                            .truncate(),
                                        );
                                    }
                                }
                            });
                        });
                    });

                let response = frame.response.interact(Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, label.as_str())
                });
                if response.hovered() {
                    ui.painter().rect_stroke(
                        frame.response.rect,
                        CornerRadius::same(theme.radius_md),
                        Stroke::new(1.0, theme.accent),
                        egui::StrokeKind::Inside,
                    );
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if response.clicked() {
                    if category.is_pro() && state.view_mode == super::SettingsViewMode::Standard {
                        state.view_mode = super::SettingsViewMode::ProStudio;
                    }
                    state.active_category = category;
                    request_settings_jump(jump_label);
                    state.search_query.clear();
                    ui.ctx().request_repaint();
                }
            }
        });
}
