//! The CUE "virtual path" convention.
//!
//! A standalone `.cue` sheet splits one album image into several logical
//! tracks, so the library stores each of them under a synthetic path:
//!
//! ```text
//! /music/album/image.flac#cue:3#/music/album/album.cue
//!  └──── audio file ────┘ └track┘ └───── sheet ─────┘
//! ```
//!
//! Both the indexer (`metadata`) and the player (`playback`) need to agree on
//! this shape, so it lives here rather than in either of them. The sheet
//! component is optional: rows written before it was recorded only carry
//! `#cue:<n>`, and callers must keep working for them.

use std::path::{Path, PathBuf};

/// The marker separating the audio file from the CUE track number.
pub const CUE_MARKER: &str = "#cue:";

/// A decomposed CUE virtual path. Components are owned because
/// [`parse_cue_virtual_path`] percent-decodes `#` and `%` in file names
/// (see [`escape_component`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueVirtualPath {
    /// The album image the sheet indexes.
    pub audio: String,
    /// 1-based track number within the sheet.
    pub track_number: u32,
    /// The `.cue` sheet, when the row recorded it.
    pub sheet: Option<String>,
}

impl CueVirtualPath {
    /// The album image as a path.
    pub fn audio_path(&self) -> PathBuf {
        PathBuf::from(&self.audio)
    }

    /// The sheet as a path, when recorded.
    pub fn sheet_path(&self) -> Option<PathBuf> {
        self.sheet.as_ref().map(PathBuf::from)
    }
}

/// Escape one path component for the virtual-path encoding. Only `#`
/// (the separator) and `%` (the escape introducer) are encoded; every
/// other byte — slashes, spaces, non-ASCII — stays readable, so paths
/// without `#`/`%` format byte-identically to the legacy form and
/// existing library rows keep parsing. (A legacy row whose *real* file
/// name literally contains `%23`/`%25` would now decode differently;
/// such rows were already ambiguous, and the escape removes the much
/// more common failure: real `#` characters in album/track names.)
fn escape_component(component: &str) -> String {
    component.replace('%', "%25").replace('#', "%23")
}

fn unescape_component(component: &str) -> String {
    if !component.contains('%') {
        return component.to_string();
    }
    let bytes = component.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let decoded = if bytes[i] == b'%' && i + 2 < bytes.len() {
            std::str::from_utf8(&bytes[i + 1..=i + 2])
                .ok()
                .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        } else {
            None
        };
        match decoded {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Build the virtual path for one track of a CUE sheet.
pub fn format_cue_virtual_path(audio: &Path, track_number: u32, sheet: &Path) -> String {
    format!(
        "{}#cue:{}#{}",
        escape_component(&audio.display().to_string()),
        track_number,
        escape_component(&sheet.display().to_string())
    )
}

/// Split a path into its CUE components, or `None` when it is a real file.
pub fn parse_cue_virtual_path(path: &str) -> Option<CueVirtualPath> {
    let (audio, rest) = path.split_once(CUE_MARKER)?;
    let (number, sheet) = match rest.split_once('#') {
        Some((number, sheet)) if !sheet.is_empty() => (number, Some(sheet)),
        Some((number, _)) => (number, None),
        None => (rest, None),
    };
    let track_number: u32 = number.parse().ok()?;
    if audio.is_empty() || track_number == 0 {
        return None;
    }
    Some(CueVirtualPath {
        audio: unescape_component(audio),
        track_number,
        sheet: sheet.map(unescape_component),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn round_trips_a_virtual_path() {
        let text = format_cue_virtual_path(
            Path::new("/music/album/image.flac"),
            3,
            Path::new("/music/album/album.cue"),
        );
        assert_eq!(text, "/music/album/image.flac#cue:3#/music/album/album.cue");
        let parsed = parse_cue_virtual_path(&text).expect("parses");
        assert_eq!(parsed.audio, "/music/album/image.flac");
        assert_eq!(parsed.track_number, 3);
        assert_eq!(parsed.sheet.as_deref(), Some("/music/album/album.cue"));
    }

    #[test]
    fn legacy_rows_without_a_sheet_still_parse() {
        let parsed = parse_cue_virtual_path("/music/image.flac#cue:12").expect("parses");
        assert_eq!(parsed.audio, "/music/image.flac");
        assert_eq!(parsed.track_number, 12);
        assert_eq!(parsed.sheet, None);
    }

    /// Real file names containing `#`, `%`, even the `#cue:` marker
    /// itself, round-trip through the escaping.
    #[test]
    fn special_characters_in_names_round_trip() {
        let text = format_cue_virtual_path(
            Path::new("/music/weird #cue:live/image #9.flac"),
            9,
            Path::new("/music/weird #cue:live/100% #1 hits.cue"),
        );
        let parsed = parse_cue_virtual_path(&text).expect("parses");
        assert_eq!(parsed.audio, "/music/weird #cue:live/image #9.flac");
        assert_eq!(parsed.track_number, 9);
        assert_eq!(
            parsed.sheet.as_deref(),
            Some("/music/weird #cue:live/100% #1 hits.cue")
        );
    }

    #[test]
    fn track_number_zero_is_not_a_virtual_path() {
        assert!(parse_cue_virtual_path("/music/image.flac#cue:0#x.cue").is_none());
    }

    #[test]
    fn ordinary_paths_are_not_cue_paths() {
        assert!(parse_cue_virtual_path("/music/track.flac").is_none());
        assert!(parse_cue_virtual_path("/music/#cue:.flac").is_none());
        assert!(parse_cue_virtual_path("/music/a.flac#cue:notanumber").is_none());
    }
}
