//! The settings search index: one addressable entry per rendered row, plus
//! the category model the tab strip and the jump targets use.

use eframe::egui::{self, Color32, Rect};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SettingsCategory {
    #[default]
    Playback,
    Output,
    Spatial,
    MixBus,
    Tools,
    Converter,
    Library,
    Appearance,
}

/// Logical semantic groups for settings categories in the navigation rail:
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CategoryGroup {
    PlaybackAndHardware,
    AudioLabAndDsp,
    Utilities,
    SystemAndInterface,
}

impl CategoryGroup {
    pub const ALL: [CategoryGroup; 4] = [
        CategoryGroup::PlaybackAndHardware,
        CategoryGroup::AudioLabAndDsp,
        CategoryGroup::Utilities,
        CategoryGroup::SystemAndInterface,
    ];

    pub fn title(&self) -> String {
        match self {
            Self::PlaybackAndHardware => tr!("PLAYBACK & HARDWARE"),
            Self::AudioLabAndDsp => tr!("STUDIO LAB & DSP"),
            Self::Utilities => tr!("UTILITIES & MEDIA"),
            Self::SystemAndInterface => tr!("SYSTEM & INTERFACE"),
        }
    }

    pub fn categories(&self) -> &'static [SettingsCategory] {
        match self {
            Self::PlaybackAndHardware => &[SettingsCategory::Playback, SettingsCategory::Output],
            Self::AudioLabAndDsp => &[SettingsCategory::Spatial, SettingsCategory::MixBus],
            Self::Utilities => &[SettingsCategory::Tools, SettingsCategory::Converter],
            Self::SystemAndInterface => &[SettingsCategory::Library, SettingsCategory::Appearance],
        }
    }
}

impl SettingsCategory {
    pub const ALL: [SettingsCategory; 8] = [
        SettingsCategory::Playback,
        SettingsCategory::Output,
        SettingsCategory::Spatial,
        SettingsCategory::MixBus,
        SettingsCategory::Tools,
        SettingsCategory::Converter,
        SettingsCategory::Library,
        SettingsCategory::Appearance,
    ];

    pub fn title(&self) -> String {
        match self {
            Self::Playback => tr!("Playback"),
            Self::Output => tr!("Hardware & DAC"),
            Self::Spatial => tr!("Spatial 3D"),
            Self::MixBus => tr!("Mix Bus"),
            Self::Tools => tr!("Tools"),
            Self::Converter => tr!("File Converter"),
            Self::Library => tr!("Library & App"),
            Self::Appearance => tr!("Themes & Appearance"),
        }
    }

    pub fn group(&self) -> CategoryGroup {
        match self {
            Self::Playback | Self::Output => CategoryGroup::PlaybackAndHardware,
            Self::Spatial | Self::MixBus => CategoryGroup::AudioLabAndDsp,
            Self::Tools | Self::Converter => CategoryGroup::Utilities,
            Self::Library | Self::Appearance => CategoryGroup::SystemAndInterface,
        }
    }

    pub fn is_pro(&self) -> bool {
        matches!(self, Self::Spatial | Self::MixBus | Self::Converter)
    }

    pub fn subtitle(&self) -> String {
        match self {
            Self::Playback => tr!("Speed, transitions & loudness"),
            Self::Output => tr!("Audio backend, device & DAC"),
            Self::Spatial => tr!("3D soundstage, radar & HRTF"),
            Self::MixBus => tr!("Multitrack, sidechain & routing"),
            Self::Tools => tr!("Capture, recovery & CD ripper"),
            Self::Converter => tr!("Batch encoding & formatting"),
            Self::Library => tr!("Music folders & scan rules"),
            Self::Appearance => tr!("Themes, scale & styling"),
        }
    }

    /// The icon as a plain function, for the shared tab strip.
    pub fn draw_icon_fn(&self) -> fn(&egui::Ui, Rect, Color32) {
        match self {
            Self::Playback => crate::components::icons::draw_disc,
            Self::Output => draw_speaker_tab_icon,
            Self::Spatial => crate::components::icons::draw_bar_chart,
            Self::MixBus => crate::components::icons::draw_equalizer_sliders,
            Self::Tools => crate::components::icons::draw_gear,
            Self::Converter => crate::components::icons::draw_reset,
            Self::Library => crate::components::icons::draw_folder,
            Self::Appearance => crate::components::icons::draw_moon,
        }
    }

    pub fn draw_icon(&self, ui: &egui::Ui, rect: Rect, color: Color32) {
        match self {
            Self::Playback => crate::components::icons::draw_disc(ui, rect, color),
            Self::Output => crate::components::icons::draw_speaker(ui, rect, color, false),
            Self::Spatial => crate::components::icons::draw_bar_chart(ui, rect, color),
            Self::MixBus => crate::components::icons::draw_equalizer_sliders(ui, rect, color),
            Self::Tools => crate::components::icons::draw_gear(ui, rect, color),
            Self::Converter => crate::components::icons::draw_reset(ui, rect, color),
            Self::Library => crate::components::icons::draw_folder(ui, rect, color),
            Self::Appearance => crate::components::icons::draw_moon(ui, rect, color),
        }
    }

    /// Sub-heading cards rendered in this category
    pub fn cards(&self) -> &'static [&'static str] {
        match self {
            Self::Playback => &[
                "Playback Speed & Pitch Transposition",
                "Track Transitions & Crossfading",
                "Loudness Normalization (ReplayGain & EBU R128)",
            ],
            Self::Output => &[
                "Audio Driver Backend & Hardware Device",
                "Sample Rate Policies & Resampling Precision",
                "DSD Transport & Decimation",
                "Resampling Filter & Noise Shaping",
                "Native DSD Modulation & Apodizing",
                "DAC Correction Profiles",
            ],
            Self::Spatial => &[
                "Spatial Audio Master",
                "3D Soundstage & Spatial Radar (Interactive)",
                "Binaural HRTF & Head Tracking",
                "Virtual Room Acoustics Simulation",
                "Chain Presets",
            ],
            Self::MixBus => &[
                "Multitrack Lane Mixer",
                "Sidechain Ducking Compressor",
                "Auxiliary Bus & Psychoacoustic Enhancer",
                "Bass Management & Subwoofer Integration",
                "LFE Channel",
                "Up / Down Mixing",
                "CLAP Plugin Insert",
                "Matrix FIR Routing",
            ],
            Self::Tools => &[
                "High-Resolution Stream Capture",
                "ReplayGain & Loudness Tagging Tool",
                "Audio Engine Stream Recovery",
                "Runtime Diagnostics",
                "Room Correction Measurement",
                "CD Ripper",
                "Transcode Export",
                "Automatic Updates",
            ],
            Self::Converter => &[
                "Converter Format & Quality",
                "Destination & Naming",
                "Metadata & Tag Preservation",
                "Batch File Conversion Queue",
            ],
            Self::Library => &[
                "Interface & Language",
                "Smart Playlists",
                "Recommendation Engine",
                "Music Library Storage & Directories",
                "Organize Files",
                "Application Instances",
                "About ShadowPlayer",
            ],
            Self::Appearance => &["Interface", "Theme Gallery", "Theme Editor"],
        }
    }
}

/// Shorter, clean display names for sub-headings in the vertical sidebar
pub fn card_display_name(card: &str) -> &str {
    match card {
        "Playback Speed & Pitch Transposition" => "Playback Speed & Pitch",
        "Track Transitions & Crossfading" => "Track Transitions",
        "Loudness Normalization (ReplayGain & EBU R128)" => "Loudness Normalization",
        "Audio Driver Backend & Hardware Device" => "Audio Hardware & Driver",
        "Sample Rate Policies & Resampling Precision" => "Sample Rate & Resampling",
        "Spatial Audio Master" => "Spatial Master",
        "3D Soundstage & Spatial Radar (Interactive)" => "3D Soundstage & Radar",
        "Binaural HRTF & Head Tracking" => "Binaural HRTF",
        "Virtual Room Acoustics Simulation" => "Room Acoustics",
        "Chain Presets" => "DSP Chain Presets",
        "Multitrack Lane Mixer" => "Multitrack Mixer",
        "Sidechain Ducking Compressor" => "Sidechain Ducking",
        "Auxiliary Bus & Psychoacoustic Enhancer" => "Aux Bus & Enhancer",
        "Bass Management & Subwoofer Integration" => "Bass Management",
        "LFE Channel" => "LFE Channel",
        "Up / Down Mixing" => "Up / Down Mixing",
        "CLAP Plugin Insert" => "CLAP Plugins",
        "High-Resolution Stream Capture" => "Stream Capture",
        "ReplayGain & Loudness Tagging Tool" => "Loudness Tagging",
        "Audio Engine Stream Recovery" => "Stream Recovery",
        "Runtime Diagnostics" => "Diagnostics",
        "Room Correction Measurement" => "Room Measurement",
        "CD Ripper" => "CD Ripper",
        "Transcode Export" => "Transcode Export",
        "Automatic Updates" => "Automatic Updates",
        "Converter Format & Quality" => "Format & Quality",
        "Destination & Naming" => "Destination & Naming",
        "Metadata & Tag Preservation" => "Tag Preservation",
        "Batch File Conversion Queue" => "Batch Conversion",
        "Interface & Language" => "Interface & Language",
        "Smart Playlists" => "Smart Playlists",
        "Recommendation Engine" => "Recommendations",
        "Music Library Storage & Directories" => "Library Storage",
        "Organize Files" => "Organize Files",
        "Application Instances" => "App Instances",
        "About ShadowPlayer" => "About ShadowPlayer",
        "Interface" => "Interface",
        "Theme Gallery" => "Theme Gallery",
        "Theme Editor" => "Theme Editor",
        other => other,
    }
}

/// The speaker icon, adapted to the tab strip's plain-function signature.
fn draw_speaker_tab_icon(ui: &egui::Ui, rect: Rect, color: Color32) {
    crate::components::icons::draw_speaker(ui, rect, color, false);
}

// ─────────────────────────────────────────────────────────────────────────────
// Search index
// ─────────────────────────────────────────────────────────────────────────────

/// One settings row, as the search fields and the command palette see it.
///
/// This table is deliberately static: it is the contract between the search
/// and the rendering code, and a test parses the source to prove the two
/// still agree. A hand-written index could silently miss a setting; the
/// drift test is what makes that impossible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsEntry {
    pub category: SettingsCategory,
    /// The card the row lives under, e.g. "Bass Management & Subwoofer Integration".
    pub card: &'static str,
    /// The row label, exactly as `setting_item` receives it.
    pub label: &'static str,
    /// The row description, used as a search fallback.
    pub description: &'static str,
}

pub use index_table::settings_index;

mod index_table;

/// The settings that match a query, best first.
///
/// The label is the strongest signal, the card next, and the description is a
/// fallback for the user who remembers what a setting *does* before what it is
/// called. The same scorer as the command palette keeps the two search boxes
/// feeling the same.
pub fn search_settings(query: &str) -> Vec<&'static SettingsEntry> {
    scored_settings(query)
        .into_iter()
        .map(|(_, entry)| entry)
        .collect()
}

/// Settings and their relevance, before the public result list drops scores.
/// Localized settings-index description. The index stores English source
/// strings; descriptions already mirrored by a `tr!` at their render site
/// resolve through the catalogue, the rest through these arms.
pub(crate) fn localized_description(description: &'static str) -> String {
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

pub(crate) fn scored_settings(query: &str) -> Vec<(i32, &'static SettingsEntry)> {
    use crate::components::command_palette::fuzzy_score;

    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(i32, &'static SettingsEntry)> = settings_index()
        .iter()
        .filter_map(|entry| {
            // Score the localized label/card too, so a query in the UI
            // language matches even though the index stores English keys.
            let label = fuzzy_score(entry.label, query).max(fuzzy_score(
                &crate::i18n::tr_literal_quiet(entry.label),
                query,
            ));
            let card = fuzzy_score(entry.card, query)
                .max(fuzzy_score(
                    &crate::i18n::tr_literal_quiet(entry.card),
                    query,
                ))
                .map(|score| score - 8);
            let description = fuzzy_score(entry.description, query)
                .max(fuzzy_score(
                    &localized_description(entry.description),
                    query,
                ))
                .map(|score| score - 24);
            let best = label.max(card).max(description)?;
            Some((best, entry))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.label.cmp(b.1.label)));
    scored
}

/// Card headings are destinations too. Searching for "theme editor" used to
/// find only a single row because only rows lived in the index; the gallery and
/// editor were reachable by scrolling, not by search.
pub(crate) fn scored_setting_cards(query: &str) -> Vec<(i32, SettingsCategory, &'static str)> {
    use crate::components::command_palette::fuzzy_score;

    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    let mut scored = Vec::new();
    for category in SettingsCategory::ALL {
        for &card in category.cards() {
            let score = fuzzy_score(card, query)
                .max(fuzzy_score(&crate::i18n::tr_literal_quiet(card), query));
            if let Some(score) = score {
                // A card is a navigation target, not a setting: prefer a
                // row's label when both match equally well.
                scored.push((score - 4, category, card));
            }
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.cmp(b.2)));
    scored
}
