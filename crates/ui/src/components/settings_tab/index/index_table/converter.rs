//! File-converter rows.

use super::super::{SettingsCategory, SettingsEntry};

pub(super) static ENTRIES: &[SettingsEntry] = &[
    SettingsEntry {
        category: SettingsCategory::Converter,
        card: "Converter Format & Quality",
        label: "Target Audio Format",
        description: "Select output format (FLAC, WAV, MP3, Opus, Ogg Vorbis, AIFF, Apple CAF)",
    },
    SettingsEntry {
        category: SettingsCategory::Converter,
        card: "Converter Format & Quality",
        label: "Target Sample Rate",
        description: "Resample using windowed-sinc filter, or keep source rate untouched",
    },
    SettingsEntry {
        category: SettingsCategory::Converter,
        card: "Converter Format & Quality",
        label: "Channel Configuration",
        description: "Downmix surround sound to stereo, fold to mono, or keep source channels",
    },
    SettingsEntry {
        category: SettingsCategory::Converter,
        card: "Destination & Naming",
        label: "Output Folder",
        description: "Directory where converted audio files will be written",
    },
    SettingsEntry {
        category: SettingsCategory::Converter,
        card: "Destination & Naming",
        label: "File Naming Pattern",
        description:
            "Custom naming template with tokens: {artist}, {album}, {track}, {title}, etc.",
    },
    SettingsEntry {
        category: SettingsCategory::Converter,
        card: "Destination & Naming",
        label: "Overwrite Existing Files",
        description: "Off: append index (1) on conflict. On: replace existing destination file.",
    },
    SettingsEntry {
        category: SettingsCategory::Converter,
        card: "Metadata & Tag Preservation",
        label: "Preserve Metadata Tags",
        description:
            "Copy title, artist, album, genre, year, and track numbering to converted files",
    },
    SettingsEntry {
        category: SettingsCategory::Converter,
        card: "Batch File Conversion Queue",
        label: "Queue Source Files",
        description: "Select audio files from disk to batch convert into the destination folder",
    },
    SettingsEntry {
        category: SettingsCategory::Converter,
        card: "Batch File Conversion Queue",
        label: "Batch Conversion Controls",
        description: "Start background multi-threaded conversion worker or abort running job",
    },
];
