//! Library & app rows.

use super::super::{SettingsCategory, SettingsEntry};

pub(super) static ENTRIES: &[SettingsEntry] = &[
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Music Library Storage & Directories",
        label: "Cataloged Tracks",
        description: "Indexed audio files in local SQLite library database",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Music Library Storage & Directories",
        label: "Import Music",
        description: "Use the system file picker to add songs or whole folders to the library",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Music Library Storage & Directories",
        label: "Find Duplicate Tracks",
        description: "Group tracks with identical audio content (matched by fingerprint, not tags) and remove the extra copies",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Music Library Storage & Directories",
        label: "Or Type a Directory",
        description: "Advanced: index a folder by typing its absolute path",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Music Library Storage & Directories",
        label: "Add a stream URL",
        description: "Play an internet radio or stream URL directly, without importing a file",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Library backup",
        label: "Back up library",
        description: "Copy tracks, playlists, ratings, history and settings into one portable file",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Library backup",
        label: "Restore library",
        description: "Restart to apply a backup; the current library is kept as a pre-restore copy",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Application Instances",
        label: "Allow multiple instances",
        description: "Off: a second launch activates this window. On: open concurrent windows (SQLite WAL); takes effect next launch",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Organize Files",
        label: "Batch Rename & Sort",
        description: "Build names from tags — e.g. {artist}/{album}/{track} - {title}. Existing files are never overwritten.",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Interface & Language",
        label: "Language",
        description: "Follow the system locale, or choose a language explicitly",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Smart Playlists",
        label: "Smart Playlist Refresh",
        description: "Re-evaluate the saved queries after every scan, on a timer, or only on request",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Smart Playlists",
        label: "Refresh Interval",
        description: "How many minutes pass between two refreshes under the timer policy",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Recommendation Engine",
        label: "Enable For You",
        description: "Show the For You chip and learn from playback. Everything stays on this device",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Recommendation Engine",
        label: "Batch Size",
        description: "How many new tracks each refill adds after playback and feedback",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Recommendation Engine",
        label: "Analysis Quality",
        description: "How much of each file the background analyser samples",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Recommendation Engine",
        label: "Library Analysis",
        description: "Decode every track missing audio features in the background; playback keeps running",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Recommendation Engine",
        label: "Clear Listening History",
        description: "Delete the stored likes, skips and ratings that tune the feed. Audio features stay cached",
    },
    SettingsEntry {
        category: SettingsCategory::Library,
        card: "Interface & Language",
        label: "Reduce Motion",
        description: "Disable hover and transition animations across the interface",
    },
];
