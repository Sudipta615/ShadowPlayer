//! Byte-to-text decoding for the sidecar files a music library is full of.
//!
//! Lyrics, `.cue` sheets and `.m3u` playlists are text files written by other
//! programs — Winamp, foobar2000, a phone, a Japanese tag editor — and plenty of
//! them are not UTF-8. Reading them with `fs::read_to_string` fails on any
//! non-UTF-8 byte and the file simply vanishes from the library with no
//! explanation. This decodes the encodings that actually turn up, in order of
//! confidence, and never fails.

/// Accepted sidecar stems, in order. Some mobile players append
/// `_private` to the audio stem when exporting plain or timed lyrics.
pub fn lyric_stems(stem: &str) -> [String; 2] {
    let key = stem.to_lowercase();
    let private = format!("{key}_private");
    [key, private]
}

/// Decode bytes that are known to be text.
///
/// Tried in order: a UTF-8 BOM, a UTF-16 BOM, strict UTF-8, then a scored
/// choice between Shift-JIS, GB18030, and Windows-1252 (which is a
/// superset of Latin-1 in the printable range and the encoding Windows
/// tools write). Japanese and Chinese sidecars from foobar2000-era tools
/// are routinely Shift-JIS/GBK; decoding those as CP1252 produced
/// mojibake, so the legacy candidates compete on a simple script score
/// (kana/CJK presence rewards, replacement-char and halfwidth-kana
/// penalties) with CP1252 winning ties. The return value is
/// `(text, guessed)` where `guessed` is `true` when the bytes were not
/// valid UTF-8 and a fallback was used, so a caller can log it.
pub fn decode_text_bytes(bytes: &[u8]) -> (String, bool) {
    // UTF-8 with BOM. A BOM followed by non-UTF-8 bytes still goes
    // through the fallback chain instead of lossy replacement.
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return match std::str::from_utf8(rest) {
            Ok(text) => (text.to_string(), false),
            Err(_) => (decode_legacy(rest), true),
        };
    }

    // UTF-16, which is what Windows tools write when they "save as Unicode".
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return (decode_utf16(rest, true), true);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return (decode_utf16(rest, false), true);
    }

    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_string(), false),
        Err(_) => (decode_legacy(bytes), true),
    }
}

/// Pick the most plausible legacy encoding for non-UTF-8 bytes.
fn decode_legacy(bytes: &[u8]) -> String {
    let cp1252 = decode_cp1252(bytes);
    let mut best = (cjk_score(&cp1252), cp1252);
    for candidate in [
        encoding_rs::SHIFT_JIS.decode(bytes).0.into_owned(),
        encoding_rs::GB18030.decode(bytes).0.into_owned(),
    ] {
        let score = cjk_score(&candidate);
        // Require real evidence (several kana/CJK characters) to
        // override CP1252: a lone CJK character is what a Latin-1
        // apostrophe byte pair (0x92 + ASCII) decodes to under GB18030,
        // and Western lyrics are full of those pairs.
        if score > best.0 && score >= 4 {
            best = (score, candidate);
        }
    }
    best.1
}

/// How plausible a decoded candidate is, rewarding the scripts only the
/// CJK decodings can produce and penalising their failure modes:
/// replacement characters (undecodable sequences) and halfwidth kana
/// (the classic artefact of reading Latin-1 bytes as Shift-JIS).
fn cjk_score(text: &str) -> i32 {
    let mut score = 0i32;
    for ch in text.chars() {
        match ch {
            '\u{FFFD}' => score -= 10,
            '\u{FF61}'..='\u{FF9F}' => score -= 4,
            '\u{3040}'..='\u{30FF}' => score += 3,
            '\u{4E00}'..='\u{9FFF}' => score += 1,
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => score -= 5,
            _ => {}
        }
    }
    score
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

/// Decode as Windows-1252: Latin-1, except that 0x80..=0x9F carry the
/// typographic punctuation Windows editors put in lyrics (curly quotes, em
/// dashes, ellipses) instead of control codes.
fn decode_cp1252(bytes: &[u8]) -> String {
    const HIGH: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}',
        '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    ];

    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9F => HIGH[(b - 0x80) as usize],
            _ => b as char,
        })
        .collect()
}

/// Compute a pre-folded collation key for case-insensitive ordering.
///
/// The key is returned as an owned `Vec<u8>` so a sort routine can build one
/// temporary key per track and borrow it for the duration of each comparison
/// without per-comparison allocation. Sorting no longer stores these keys on
/// `Track` (they were never persisted and were rebuilt from the string fields
/// on every read), which keeps `Vec<Track>::clone` cheap.
pub fn fold_collation_key(s: &str) -> Vec<u8> {
    s.to_lowercase().into_bytes()
}

/// Fold a string for search matching: lower-case, then reduce accented
/// Latin letters to their base letters (`é`→`e`, `ö`→`o`, `æ`→`ae`,
/// `ß`→`ss`) and drop combining diacritical marks.
///
/// This is what makes `beyonce` find Beyoncé and `björk` find Björk:
/// without it the index keys were only lower-cased, so any query typed
/// without the accent missed the accented name entirely. Matching is
/// done folded on *both* sides (index keys and query tokens), so an
/// accented query finds unaccented names too. Scripts outside Latin
/// (Cyrillic, Greek, CJK, …) pass through lower-cased but otherwise
/// untouched — searching them in their own script keeps working, and
/// no transliteration is invented for them.
pub fn fold_search_key(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.to_lowercase().chars() {
        // Combining diacritical marks (from decomposed text): the base
        // letter was already emitted, the mark adds nothing searchable.
        if ('\u{0300}'..='\u{036f}').contains(&ch) {
            continue;
        }
        match ch {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ȁ' | 'ȃ' | 'ạ' | 'ả'
            | 'ấ' | 'ầ' | 'ẩ' | 'ẫ' | 'ậ' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' => {
                out.push('a')
            }
            'æ' => out.push_str("ae"),
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => out.push('c'),
            'ď' | 'đ' | 'ð' => out.push('d'),
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ȅ' | 'ȇ' | 'ẹ' | 'ẻ' | 'ẽ'
            | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ' => out.push('e'),
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => out.push('g'),
            'ĥ' | 'ħ' => out.push('h'),
            'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ǐ' | 'ȉ' | 'ȋ' | 'ị' | 'ỉ' => {
                out.push('i')
            }
            'ĳ' => out.push_str("ij"),
            'ĵ' => out.push('j'),
            'ķ' => out.push('k'),
            'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => out.push('l'),
            'ñ' | 'ń' | 'ņ' | 'ň' | 'ŋ' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ǒ' | 'ȍ' | 'ȏ' | 'ọ' | 'ỏ'
            | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ' | 'ớ' | 'ờ' | 'ở' | 'ỡ' | 'ợ' => {
                out.push('o')
            }
            'œ' => out.push_str("oe"),
            'ŕ' | 'ŗ' | 'ř' => out.push('r'),
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => out.push('s'),
            'ß' => out.push_str("ss"),
            'ţ' | 'ť' | 'ŧ' | 'ț' => out.push('t'),
            'þ' => out.push_str("th"),
            'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ǔ' | 'ȕ' | 'ȗ' | 'ụ'
            | 'ủ' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' => out.push('u'),
            'ý' | 'ÿ' | 'ŷ' => out.push('y'),
            'ž' | 'ź' | 'ż' => out.push('z'),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_passes_through_untouched() {
        let (text, guessed) = decode_text_bytes("café — naïve".as_bytes());
        assert_eq!(text, "café — naïve");
        assert!(!guessed);
    }

    #[test]
    fn a_utf8_bom_is_stripped() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("hello".as_bytes());
        assert_eq!(decode_text_bytes(&bytes), ("hello".to_string(), false));
    }

    #[test]
    fn utf16_with_a_bom_is_decoded() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "スピッツ".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let (text, guessed) = decode_text_bytes(&bytes);
        assert_eq!(text, "スピッツ");
        assert!(guessed);
    }

    /// The bytes Windows editors write for curly quotes and em dashes.
    #[test]
    fn latin1_cp1252_lyrics_still_read() {
        // "Don't Stop – 0x92 (right single quote), 0x96 (en dash)"
        let bytes = [b'D', b'o', b'n', 0x92, b't', b' ', 0x96, b' ', b'x'];
        let (text, guessed) = decode_text_bytes(&bytes);
        assert_eq!(text, "Don\u{2019}t \u{2013} x");
        assert!(guessed);
    }

    #[test]
    fn plain_latin1_accents_decode() {
        let (text, guessed) = decode_text_bytes(&[b'c', b'a', b'f', 0xE9]);
        assert_eq!(text, "café");
        assert!(guessed);
    }

    #[test]
    fn search_folding_strips_latin_diacritics() {
        assert_eq!(fold_search_key("Beyoncé"), "beyonce");
        assert_eq!(fold_search_key("Björk"), "bjork");
        assert_eq!(
            fold_search_key("Æther Œuvre Straße"),
            "aether oeuvre strasse"
        );
        assert_eq!(fold_search_key("Čechomorka"), "cechomorka");
        assert_eq!(fold_search_key("AC/DC"), "ac/dc");
        // Decomposed text: base letter + combining acute.
        assert_eq!(fold_search_key("cafe\u{0301}"), "cafe");
        // Non-Latin scripts pass through (lower-cased only).
        assert_eq!(fold_search_key("スピッツ"), "スピッツ");
        assert_eq!(fold_search_key("Привет"), "привет");
    }

    /// Shift-JIS and GBK sidecars (fixtures encoded with Python's
    /// independent codecs) decode as Japanese/Chinese, while CP1252
    /// fixtures still win for Western text.
    #[test]
    fn legacy_cjk_encodings_are_detected() {
        // こんにちは世界 in Shift-JIS.
        let sjis: &[u8] = &[
            130, 177, 130, 241, 130, 201, 130, 191, 130, 205, 144, 162, 138, 69,
        ];
        let (text, guessed) = decode_text_bytes(sjis);
        assert_eq!(text, "こんにちは世界");
        assert!(guessed);

        // 中国音乐广播 in GBK.
        let gbk: &[u8] = &[214, 208, 185, 250, 210, 244, 192, 214, 185, 227, 178, 165];
        let (text, guessed) = decode_text_bytes(gbk);
        assert_eq!(text, "中国音乐广播");
        assert!(guessed);

        // café — naïve in CP1252 still reads as CP1252.
        let cp1252: &[u8] = &[99, 97, 102, 233, 32, 151, 32, 110, 97, 239, 118, 101];
        let (text, _) = decode_text_bytes(cp1252);
        assert_eq!(text, "café — naïve");
    }

    #[test]
    fn collation_key_is_lowercased_bytes() {
        let key = fold_collation_key("Boards of Canada - Geogaddi");
        assert_eq!(&*key, b"boards of canada - geogaddi");
    }
}
