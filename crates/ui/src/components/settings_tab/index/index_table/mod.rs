//! The static settings index: every searchable row, generated from the
//! settings categories. Data only; the scoring lives in `mod.rs`.
//!
//! Entries live in per-category files; `settings_index()` concatenates
//! them in `SettingsCategory::ALL` order on first use.

mod appearance;
mod converter;
mod library;
mod mixbus;
mod output;
mod playback;
mod spatial;
mod tools;

use super::SettingsEntry;

/// Every searchable settings row, in category order.
pub fn settings_index() -> &'static [SettingsEntry] {
    static INDEX: std::sync::OnceLock<Vec<SettingsEntry>> = std::sync::OnceLock::new();
    INDEX.get_or_init(|| {
        [
            playback::ENTRIES,
            output::ENTRIES,
            spatial::ENTRIES,
            mixbus::ENTRIES,
            tools::ENTRIES,
            converter::ENTRIES,
            library::ENTRIES,
            appearance::ENTRIES,
        ]
        .concat()
    })
}
