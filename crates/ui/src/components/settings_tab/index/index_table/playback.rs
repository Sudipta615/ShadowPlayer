//! Playback settings rows.

use super::super::{SettingsCategory, SettingsEntry};

pub(super) static ENTRIES: &[SettingsEntry] = &[
    SettingsEntry {
        category: SettingsCategory::Playback,
        card: "Playback Speed & Pitch Transposition",
        label: "Playback Speed",
        description: "Tempo multiplier (0.25x slow down to 4.00x speed up)",
    },
    SettingsEntry {
        category: SettingsCategory::Playback,
        card: "Playback Speed & Pitch Transposition",
        label: "Pitch Transposition",
        description: "Shift musical key in semitone increments (-24 to +24 semitones)",
    },
    SettingsEntry {
        category: SettingsCategory::Playback,
        card: "Playback Speed & Pitch Transposition",
        label: "Processing Engine",
        description: "Varispeed (analog tape pitch shift) vs TimeStretch (formant-preserved tempo)",
    },
    SettingsEntry {
        category: SettingsCategory::Playback,
        card: "Track Transitions & Crossfading",
        label: "Transition Mode",
        description: "Gapless mode provides seamless album playback without clicks or silence gaps",
    },
    SettingsEntry {
        category: SettingsCategory::Playback,
        card: "Track Transitions & Crossfading",
        label: "Crossfade Duration",
        description: "Overlap time in seconds between fading out song and fading in next song",
    },
    SettingsEntry {
        category: SettingsCategory::Playback,
        card: "Track Transitions & Crossfading",
        label: "Crossfade Curve",
        description: "Constant Power maintains perceived volume energy; Linear creates gradual dip",
    },
    SettingsEntry {
        category: SettingsCategory::Playback,
        card: "Track Transitions & Crossfading",
        label: "Audition Transition",
        description: "Play a three-second local demo through this output device. It does not touch the current song or the playback queue.",
    },
    SettingsEntry {
        category: SettingsCategory::Playback,
        card: "Loudness Normalization (ReplayGain & EBU R128)",
        label: "Target Standard",
        description: "EBU R128 (-14 LUFS) or legacy ReplayGain 2.0 tags",
    },
];
