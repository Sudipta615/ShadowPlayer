#![no_main]

//! Fuzz the playlist readers: M3U text and format sniffing.
//!
//! Playlists are files the user imports from other players, so both the text
//! and the path-resolution shapes are untrusted. `base_dir` is exercised both
//! ways because resolution is the format's main correctness property.

use libfuzzer_sys::fuzz_target;
use std::path::Path;

fuzz_target!(|data: &[u8]| {
    let _ = library::playlist_format::sniff_format(data, None);
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let _ = library::m3u::parse_m3u(text, Some(Path::new("/music/library")));
    let _ = library::m3u::parse_m3u(text, None);
});
