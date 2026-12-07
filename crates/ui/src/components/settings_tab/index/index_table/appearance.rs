//! Themes & appearance rows.

use super::super::{SettingsCategory, SettingsEntry};

pub(super) static ENTRIES: &[SettingsEntry] = &[SettingsEntry {
    category: SettingsCategory::Appearance,
    card: "Interface",
    label: "Interface Scale",
    description: "Scales text and controls from 80% to 150%. Ctrl +/− and Ctrl+scroll also work.",
}];
