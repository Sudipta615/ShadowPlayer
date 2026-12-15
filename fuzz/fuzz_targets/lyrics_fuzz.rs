#![no_main]

//! Fuzz both lyric readers: timed LRC and the plain-text interpreter.
//!
//! Lyrics come from tags and sidecars written by other tools, so the input is
//! untrusted text. The parsers do no I/O, which makes the target fast.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let _ = lyrics::parse_lrc(text);
    let _ = lyrics::interpret_lyrics_text(text);
});
