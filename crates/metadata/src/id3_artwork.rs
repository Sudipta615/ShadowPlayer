//! Bounded recovery of attached pictures from otherwise readable ID3v2 tags.
//!
//! Some files contain a malformed earlier frame which makes a strict tag
//! parser stop before a later valid `APIC`. This reader searches only the
//! bounded ID3v2 payload for a complete, unencrypted `APIC`, then returns its
//! image bytes. It never modifies the source file and does not attempt to
//! recover or rewrite any other tags.

use std::fs::File;
use std::io::Read;
use std::path::Path;

const ID3_HEADER_LEN: usize = 10;
const FRAME_HEADER_LEN: usize = 10;
const ATTACHED_PICTURE_ID: &[u8; 4] = b"APIC";
const MAX_ID3_TAG_BYTES: usize = 32 * 1024 * 1024;

/// Recover the first complete attached picture from an ID3v2.3/2.4 MP3 tag.
///
/// `None` is returned for absent, truncated, oversized, encrypted, or invalid
/// picture frames. Image validation remains the artwork cache's responsibility.
pub fn read_id3v2_attached_picture(path: &Path) -> Option<(Vec<u8>, String)> {
    let mut file = File::open(path).ok()?;
    let mut header = [0u8; ID3_HEADER_LEN];
    file.read_exact(&mut header).ok()?;
    if &header[0..3] != b"ID3" || !matches!(header[3], 3 | 4) {
        return None;
    }

    let major = header[3];
    let tag_len = read_synchsafe(&header[6..10])?;
    if tag_len > MAX_ID3_TAG_BYTES {
        return None;
    }

    let mut payload = vec![0u8; tag_len];
    file.read_exact(&mut payload).ok()?;
    find_attached_picture(&payload, major)
}

fn find_attached_picture(payload: &[u8], major: u8) -> Option<(Vec<u8>, String)> {
    if payload.len() < FRAME_HEADER_LEN {
        return None;
    }

    for frame_start in 0..=payload.len() - FRAME_HEADER_LEN {
        if payload[frame_start..frame_start + 4] != *ATTACHED_PICTURE_ID {
            continue;
        }

        let size_start = frame_start + 4;
        let frame_len = if major == 4 {
            let Some(frame_len) = read_synchsafe(&payload[size_start..size_start + 4]) else {
                continue;
            };
            frame_len
        } else {
            let size = &payload[size_start..size_start + 4];
            u32::from_be_bytes([size[0], size[1], size[2], size[3]]) as usize
        };
        let data_start = frame_start + FRAME_HEADER_LEN;
        let Some(data_end) = data_start.checked_add(frame_len) else {
            continue;
        };
        if data_end > payload.len() {
            continue;
        }

        // The recovery targets ordinary pictures. Reject encrypted or
        // compressed frames rather than returning bytes that are not an image.
        let flags = [payload[frame_start + 8], payload[frame_start + 9]];
        if flags != [0, 0] {
            continue;
        }

        if let Some(picture) = parse_attached_picture(&payload[data_start..data_end]) {
            return Some(picture);
        }
    }

    None
}

fn parse_attached_picture(frame: &[u8]) -> Option<(Vec<u8>, String)> {
    let encoding = *frame.first()?;
    let mime_start = 1;
    let mime_rel_end = find_byte(&frame[mime_start..], 0)?;
    let mime_end = mime_start + mime_rel_end;
    let mime_raw = &frame[mime_start..mime_end];
    let mime = if mime_raw.is_empty() {
        "image/jpeg".to_string()
    } else {
        String::from_utf8_lossy(mime_raw).into_owned()
    };

    let mut image_start = mime_end + 1 + 1; // NUL + picture type
    match encoding {
        // ISO-8859-1 or UTF-8 description, terminated by one NUL.
        0 | 3 => {
            let rel = find_byte(frame.get(image_start..)?, 0)?;
            image_start += rel + 1;
        }
        // UTF-16 descriptions (with BOM, or UTF-16BE), terminated by two NULs.
        1 | 2 => {
            let rel = find_double_byte_zero(frame.get(image_start..)?, 0)?;
            image_start += rel + 2;
        }
        _ => return None,
    }

    let image = frame.get(image_start..)?;
    if image.is_empty() {
        return None;
    }
    Some((image.to_vec(), mime))
}

fn find_byte(bytes: &[u8], needle: u8) -> Option<usize> {
    bytes.iter().position(|&byte| byte == needle)
}

fn find_double_byte_zero(bytes: &[u8], start: usize) -> Option<usize> {
    let mut idx = start;
    while idx + 1 < bytes.len() {
        if bytes[idx] == 0 && bytes[idx + 1] == 0 {
            return Some(idx);
        }
        idx += 1;
    }
    None
}

fn read_synchsafe(bytes: &[u8]) -> Option<usize> {
    if bytes.len() != 4 || bytes.iter().any(|byte| byte & 0x80 != 0) {
        return None;
    }
    Some(
        (usize::from(bytes[0]) << 21)
            | (usize::from(bytes[1]) << 14)
            | (usize::from(bytes[2]) << 7)
            | usize::from(bytes[3]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synchsafe(value: usize) -> [u8; 4] {
        [
            ((value >> 21) & 0x7f) as u8,
            ((value >> 14) & 0x7f) as u8,
            ((value >> 7) & 0x7f) as u8,
            (value & 0x7f) as u8,
        ]
    }

    fn frame(id: &[u8; 4], payload: &[u8], major: u8) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(id);
        if major == 4 {
            out.extend_from_slice(&synchsafe(payload.len()));
        } else {
            out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        }
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(payload);
        out
    }

    fn apic_payload(image: &[u8]) -> Vec<u8> {
        let mut payload = vec![0]; // ISO-8859-1
        payload.extend_from_slice(b"image/jpeg");
        payload.push(0); // MIME terminator
        payload.push(3); // front cover
        payload.push(0); // empty description + terminator
        payload.extend_from_slice(image);
        payload
    }

    fn tag(major: u8, frames: &[Vec<u8>]) -> Vec<u8> {
        let payload: Vec<u8> = frames.iter().flatten().copied().collect();
        let mut out = b"ID3".to_vec();
        out.extend_from_slice(&[major, 0, 0]);
        out.extend_from_slice(&synchsafe(payload.len()));
        out.extend_from_slice(&payload);
        out
    }

    #[test]
    fn finds_apic_after_an_earlier_malformed_frame() {
        // The malformed earlier frame claims a huge size; APIC itself is intact.
        let mut malformed = frame(b"WORS", b"http://example.invalid", 3);
        malformed[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
        let picture = frame(b"APIC", &apic_payload(b"image bytes"), 3);
        let bytes = tag(3, &[malformed, picture]);

        // `find_attached_picture` receives the already-bounded ID3 payload;
        // the malformed earlier frame must not hide a later valid APIC.
        let payload_start = ID3_HEADER_LEN;
        let tag_len = read_synchsafe(&bytes[6..10]).unwrap();
        let (recovered, mime) =
            find_attached_picture(&bytes[payload_start..payload_start + tag_len], 3).unwrap();
        assert_eq!(recovered, b"image bytes");
        assert_eq!(mime, "image/jpeg");
    }

    #[test]
    fn rejects_truncated_or_encrypted_pictures() {
        let mut complete = frame(b"APIC", &apic_payload(b"image bytes"), 3);
        let payload_start = FRAME_HEADER_LEN;
        let image_offset = payload_start + 1 + b"image/jpeg".len() + 1 + 1 + 1;
        complete.truncate(image_offset);
        assert!(find_attached_picture(&complete, 3).is_none());

        let mut encrypted = frame(b"APIC", &apic_payload(b"image bytes"), 3);
        encrypted[9] = 0x40;
        assert!(find_attached_picture(&encrypted, 3).is_none());
    }

    #[test]
    fn parses_utf16_description_and_id3v24_sizes() {
        let mut payload = vec![1]; // UTF-16 with BOM
        payload.extend_from_slice(b"image/png");
        payload.push(0);
        payload.push(0); // picture type
                         // Empty UTF-16 description: BOM + terminator.
        payload.extend_from_slice(&[0xff, 0xfe, 0x00, 0x00]);
        payload.extend_from_slice(b"image");
        let picture = frame(b"APIC", &payload, 4);
        let (recovered, mime) = find_attached_picture(&picture, 4).unwrap();
        assert_eq!(recovered, b"image");
        assert_eq!(mime, "image/png");
    }
}
