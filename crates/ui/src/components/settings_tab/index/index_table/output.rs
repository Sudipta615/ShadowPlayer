//! Hardware & DAC output rows.

use super::super::{SettingsCategory, SettingsEntry};

pub(super) static ENTRIES: &[SettingsEntry] = &[
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Audio Driver Backend & Hardware Device",
        label: "Driver Architecture",
        description: "Exclusive ALSA, WASAPI Exclusive, or cross-platform automatic detection",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Audio Driver Backend & Hardware Device",
        label: "Processing Profile",
        description: "Engine preset: resampler quality, dither, EQ, crossfeed and buffer sizes move together. Consumer keeps the lightest chain, Fidelity the strictest, Low Power the cheapest",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Audio Driver Backend & Hardware Device",
        label: "Output Endpoint",
        description: "Leave blank for system default, or enter specific ALSA/WASAPI endpoint string",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Audio Driver Backend & Hardware Device",
        label: "DAC Warmup on Start",
        description: "Sends a short burst of zero frames upon stream start to allow external DAC clock PLLs to stabilize",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Audio Driver Backend & Hardware Device",
        label: "Fallback Policy",
        description: "Action to take if exclusive mode device acquisition is rejected by the OS",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Audio Driver Backend & Hardware Device",
        label: "Hardware Actions",
        description: "Open external driver control panels and reset device configuration profiles",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Sample Rate Policies & Resampling Precision",
        label: "Sample Rate Target",
        description: "Follow Track switches your DAC rate on song change; Fixed resamples everything",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Sample Rate Policies & Resampling Precision",
        label: "Resampler Engine",
        description: "Polyphase FIR filter quality used when rate conversion is required",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Sample Rate Policies & Resampling Precision",
        label: "DSP Precision Mode",
        description: "Internal processing precision. Quality routes the mix chain through the f64 core for extra headroom at a small CPU cost.",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Sample Rate Policies & Resampling Precision",
        label: "Volume Attenuation Mode",
        description: "Software volume scaling vs Fixed 100% line-out for external preamp/headphone amp",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Sample Rate Policies & Resampling Precision",
        label: "TPDF Dither",
        description: "Triangular PDF dithering eliminates quantization distortion when converting bit depth",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "DSD Transport & Decimation",
        label: "DSD Transport",
        description: "PCM conversion, DSD over PCM (DoP), or native DSD; the negotiated fallback is always reported",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "DSD Transport & Decimation",
        label: "DSD Decimation Filter",
        description: "Filter used when DSD is converted to PCM; trades audio-band flatness against ultrasonic noise rejection",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "DSD Transport & Decimation",
        label: "Ultrasonic Filter",
        description: "Output-domain low-pass that removes shaped noise above the audio band",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Resampling Filter & Noise Shaping",
        label: "Resampler Filter Family",
        description: "FFT, Kaiser, Blackman-Harris, minimum-phase, apodizing, or reference Sinc-M rate conversion",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Resampling Filter & Noise Shaping",
        label: "Resampler Cutoff Ratio",
        description: "Anti-aliasing low-pass filter cutoff ratio relative to Nyquist (85% to 99.9%)",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Sample Rate Policies & Resampling Precision",
        label: "Allowed Sample Rates",
        description: "Restricts which DAC rates the engine may negotiate; an empty selection leaves every hardware-supported rate available",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Resampling Filter & Noise Shaping",
        label: "Noise Shaper",
        description: "TPDF, Shibata, NS5, NS9, or LNS15 error feedback for integer output quantization",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Native DSD Modulation & Apodizing",
        label: "SDM Conversion",
        description: "Convert PCM to a one-bit SDM bitstream for native DSD output",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Native DSD Modulation & Apodizing",
        label: "Bypass for Native DSD",
        description: "When SDM conversion is enabled, native DSD tracks (DSF/DFF) bypass delta-sigma re-modulation and play bit-perfect directly to the DAC",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Native DSD Modulation & Apodizing",
        label: "DoP from PCM",
        description: "Frame the PCM→SDM bitstream as DoP when native DSD is unavailable",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Native DSD Modulation & Apodizing",
        label: "SDM Modulator",
        description: "Fifth- or seventh-order one-bit modulator design",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Native DSD Modulation & Apodizing",
        label: "SDM Rate",
        description: "Auto or a fixed DSD64/128/256/512 multiple, subject to device negotiation",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "Native DSD Modulation & Apodizing",
        label: "Apodizing Guidance",
        description: "Read-only near-Nyquist burst measurement and apodizing recommendation for the current stream",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "DAC Correction Profiles",
        label: "DAC Correction",
        description: "Enable the device/rate-keyed DAC correction bank, separate from room correction",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "DAC Correction Profiles",
        label: "DAC Correction Profiles",
        description: "Per-device, per-rate FIR profile table with latency and wet/dry depth",
    },
    SettingsEntry {
        category: SettingsCategory::Output,
        card: "DAC Correction Profiles",
        label: "Add DAC Profile",
        description: "Add another device/rate correction profile",
    },
];
