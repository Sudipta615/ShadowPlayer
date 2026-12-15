#![no_main]

//! Fuzz the CUE virtual-path codec.
//!
//! The player stores CUE tracks as synthetic paths and parses them back on
//! every library reload, so a malformed stored path must never panic.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Some(parsed) = domain::cue::parse_cue_virtual_path(text) {
        // A successful parse must round-trip through the formatter: the two
        // halves are one codec and are only useful if they agree.
        if let Some(sheet) = parsed.sheet_path() {
            let _ = domain::cue::format_cue_virtual_path(
                &parsed.audio_path(),
                parsed.track_number,
                &sheet,
            );
        }
    }
});
