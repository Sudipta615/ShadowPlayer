//! Tools rows (capture, CD, export, updates).

use super::super::{SettingsCategory, SettingsEntry};

pub(super) static ENTRIES: &[SettingsEntry] = &[
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "High-Resolution Stream Capture",
        label: "Output Recording Path",
        description: "Destination WAV file on local storage",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "High-Resolution Stream Capture",
        label: "Input / Loopback Device",
        description: "Capture endpoint (leave blank for loopback master monitor)",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "High-Resolution Stream Capture",
        label: "Recording Controls",
        description: "Start or finalize audio recording file",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "ReplayGain & Loudness Tagging Tool",
        label: "Target File Path",
        description: "Path to audio file to measure integrated LUFS and inject tags",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "ReplayGain & Loudness Tagging Tool",
        label: "Library ReplayGain Scan",
        description: "Analyse every track that has no loudness data (EBU R128 + ReplayGain 2.0). Results are cached for playback.",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "ReplayGain & Loudness Tagging Tool",
        label: "Write Tags Into Files",
        description: "Also save the measured ReplayGain / EBU R128 values into each file's tags (FLAC, MP3, M4A, WAV …). Off by default — this is the only setting that modifies your audio files; DSD and raw PCM are skipped.",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "Audio Engine Stream Recovery",
        label: "Stream Recovery",
        description: "Force re-initializes output pipeline without restarting ShadowPlayer",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "Runtime Diagnostics",
        label: "Requested backend",
        description: "The backend selected in Settings. Auto asks the engine to choose the best available path.",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "Runtime Diagnostics",
        label: "Negotiated backend",
        description: "The backend that actually opened the device. A difference from the request means a fallback.",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "Runtime Diagnostics",
        label: "Access mode",
        description: "Shared streams pass through the OS mixer. Direct hardware and exclusive streams bypass it.",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "Runtime Diagnostics",
        label: "Verification",
        description: "Whether direct hardware access was independently verified by the driver, and why not when it was not.",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "Runtime Diagnostics",
        label: "Output device",
        description: "The operating system device identity the engine opened, including the ALSA hw: or plughw: node.",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "Runtime Diagnostics",
        label: "Negotiated rate / container",
        description: "The sample rate and sample container agreed with the driver, including dither when it modifies an integer stream.",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "Runtime Diagnostics",
        label: "Period / buffer",
        description: "ALSA's settled period and buffer sizes, the callback buffer on other backends, and round-trip latency.",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "Runtime Diagnostics",
        label: "DSP Graph Rebuilds",
        description: "Mean cost of rebuilding the processing graph (codec, sample-rate or routing change)",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "Room Correction Measurement",
        label: "Measurement Wizard",
        description: "Choose the input device and sweep length, watch each stage, and cancel without keeping a partial recording",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "CD Ripper",
        label: "Disc Extraction",
        description: "Probe the drive, fetch CDDB metadata when available, pick tracks, and write new files without overwriting",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "Transcode Export",
        label: "Format Export",
        description: "Batch export selected files to one output folder; existing files are never replaced unless you allow it",
    },
    SettingsEntry {
        category: SettingsCategory::Tools,
        card: "Automatic Updates",
        label: "Update Check",
        description: "Off by default. When enabled, Check contacts GitHub, compares versions, and offers a verified download for this platform",
    },
];
