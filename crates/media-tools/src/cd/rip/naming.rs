//! Output naming, WAV writing, and tag writing for ripped tracks.

use super::super::*;
use crate::MediaError;
use std::path::Path;

pub fn track_file_stem(disc: &CdDisc, track: &CdTrack) -> String {
    let album = disc.metadata.title.as_deref().unwrap_or("CD");
    let title = if track.title.trim().is_empty() {
        format!("Track {:02}", track.number)
    } else {
        track.title.clone()
    };
    format!(
        "{}/{:02} - {}",
        sanitise_filename(album),
        track.number,
        sanitise_filename(&title)
    )
}

/// Remove characters illegal in a filename on at least one platform. A CDDB
/// title is untrusted text and must never be interpreted as a path.
pub fn sanitise_filename(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            out.push('_');
        } else if ch.is_whitespace() {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    let trimmed = out.trim().trim_end_matches('.').trim();
    let mut result = if trimmed.is_empty() {
        "Untitled".to_string()
    } else {
        trimmed.to_string()
    };
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED
        .iter()
        .any(|reserved| result.eq_ignore_ascii_case(reserved))
    {
        result.push('_');
    }
    result
}

pub(super) fn write_cd_tags(path: &Path, disc: &CdDisc, track: &CdTrack) -> Result<(), MediaError> {
    let artist = if track.artist.trim().is_empty() {
        disc.metadata.artist.clone()
    } else {
        Some(track.artist.clone())
    };
    let tags = audio_session::engine::decode::EditorialTags {
        title: Some(track.title.clone()).filter(|title| !title.trim().is_empty()),
        artist: artist.filter(|artist| !artist.trim().is_empty()),
        album: disc.metadata.title.clone(),
        genre: disc.metadata.genre.clone(),
        year: disc.metadata.year,
        track_number: Some(track.number),
        disc_number: None,
    };
    audio_session::engine::decode::write_editorial_tags(path, &tags).map_err(|error| {
        MediaError::Encode {
            path: path.to_path_buf(),
            message: format!("the audio was written but tagging failed: {error}"),
        }
    })
}

pub fn write_wav_i16(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    samples: &[i16],
) -> Result<(), MediaError> {
    let data_len = samples.len() * 2;
    let mut bytes = Vec::with_capacity(44 + data_len);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len as u32).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * channels as u32 * 2).to_le_bytes());
    bytes.extend_from_slice(&(channels * 2).to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(data_len as u32).to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::write(path, bytes)?;
    Ok(())
}
