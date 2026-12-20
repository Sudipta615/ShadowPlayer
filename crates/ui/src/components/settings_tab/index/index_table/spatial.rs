//! Spatial audio rows.

use super::super::{SettingsCategory, SettingsEntry};

pub(super) static ENTRIES: &[SettingsEntry] = &[
    SettingsEntry {
        category: SettingsCategory::Spatial,
        card: "Spatial Audio Master",
        label: "Enable Spatial Audio",
        description: "Bypass all spatial processing",
    },
    SettingsEntry {
        category: SettingsCategory::Spatial,
        card: "3D Soundstage & Spatial Radar (Interactive)",
        label: "Listener Orientation",
        description: "Rotates the listener's head independently of the virtual centre, so the soundstage can be auditioned from an angle",
    },
    SettingsEntry {
        category: SettingsCategory::Spatial,
        card: "3D Soundstage & Spatial Radar (Interactive)",
        label: "Air Absorption",
        description: "Distance-dependent high-frequency roll-off along each path, as air itself absorbs treble over distance",
    },
    SettingsEntry {
        category: SettingsCategory::Spatial,
        card: "Binaural HRTF & Head Tracking",
        label: "Spatial Synthesis Quality",
        description: "The quality tier sets the maximum stereo HRTF filter length. Shorter datasets keep their original length.",
    },
    SettingsEntry {
        category: SettingsCategory::Spatial,
        card: "Binaural HRTF & Head Tracking",
        label: "HRTF Profile ID",
        description: "Dataset profile ID — built in: kemar_reference (synthetic KEMAR), spherical_model (analytic head)",
    },
    SettingsEntry {
        category: SettingsCategory::Spatial,
        card: "Binaural HRTF & Head Tracking",
        label: "Listener Motion Smoothing",
        description: "Low-pass filter time constant for head motion tracker interpolation",
    },
    SettingsEntry {
        category: SettingsCategory::Spatial,
        card: "Binaural HRTF & Head Tracking",
        label: "Listener Max Angular Velocity",
        description: "Clamps extreme head rotations (0 = uncapped natural tracking)",
    },
    SettingsEntry {
        category: SettingsCategory::Spatial,
        card: "Virtual Room Acoustics Simulation",
        label: "Enable Room Acoustics",
        description: "Apply virtual listening room reverberation model",
    },
    SettingsEntry {
        category: SettingsCategory::Spatial,
        card: "Virtual Room Acoustics Simulation",
        label: "Reverb Wet/Dry Mix",
        description: "Ratio of reverberant room reflection to direct dry audio",
    },
    SettingsEntry {
        category: SettingsCategory::Spatial,
        card: "Virtual Room Acoustics Simulation",
        label: "RT60 Decay Time",
        description: "Time required for acoustic reflections to decay by 60 dB",
    },
    SettingsEntry {
        category: SettingsCategory::Spatial,
        card: "Virtual Room Acoustics Simulation",
        label: "Room Dimensions (W x D x H)",
        description: "Physical space modeling in meters",
    },
    SettingsEntry {
        category: SettingsCategory::Spatial,
        card: "Chain Presets",
        label: "Save Current Chain",
        description: "Stores everything currently engaged. A note is handy for headphone or room profiles.",
    },
];
