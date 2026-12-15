//! The shipped AutoEQ parametric corpus.
//!
//! The binary is produced by `scripts/generate-autoeq-corpus.py` from AutoEQ
//! data (MIT, see `assets/autoeq/ATTRIBUTION.md`). It is decoded on a worker
//! thread by [`crate::services::AutoEqCatalogService`]; the UI only ever holds
//! an `Arc` of this immutable catalog.
//!
//! The decoder treats the asset as untrusted input. It bounds-checks every
//! length and number, rejects unknown filter ids and truncated data, and never
//! returns a partially populated catalog. A malformed row is a load error, not
//! a silent gap: applying a different curve than the one named would be worse
//! than showing an explicit failure.

use audio_session::engine::config::{EqBandConfig, FilterType, ImportedCurve};

const MAGIC: &[u8; 6] = b"SHAEQ\x01";
const MAX_ENTRIES: u32 = 50_000;
const MAX_TEXT: usize = 1_024;
const MAX_BANDS: usize = 64;

/// The number advertised in Help and the README. A test decodes the shipped
/// asset and fails if the corpus and this number drift apart.
pub const SHIPPED_CURVE_COUNT: usize = 8_850;

/// The MIT notice for the AutoEQ data, shown in the in-app manual. The data is
/// compiled into the binary, so the notice must travel with it.
pub const AUTO_EQ_LICENSE: &str = "\
MIT License

Copyright (c) 2018 Jaakko Pasanen

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the \"Software\"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.";

/// One headphone/IEM correction curve.
#[derive(Debug, Clone, PartialEq)]
pub struct AutoEqEntry {
    /// Manufacturer and model, as AutoEQ names it.
    pub name: String,
    /// The measurement source, e.g. `Crinacle 711 in-ear`.
    pub source: String,
    pub is_iem: bool,
    /// Headroom derived from the peak of the combined filter response.
    pub preamp_db: f32,
    pub bands: Vec<EqBandConfig>,
    /// Lowercase name + source, precomputed once so typing in the search box
    /// does not allocate a string per entry per frame.
    search_key: String,
    /// Lowercase full name, precomputed for exact device-name matches.
    name_key: String,
    /// Lowercase name tokens, precomputed so a suggestion check never scans
    /// or re-lowercases the corpus. Matching is whole-token: `Zen` must not
    /// satisfy a query for `Zenith`.
    match_tokens: Vec<String>,
}

impl AutoEqEntry {
    /// The same import representation a text curve uses, so applying a corpus
    /// entry and importing a file take exactly one code path.
    pub fn to_imported_curve(&self) -> ImportedCurve {
        ImportedCurve {
            name: format!("{} ({})", self.name, self.source),
            preamp_db: self.preamp_db,
            bands: self.bands.clone(),
            graphic: Vec::new(),
        }
    }
}

/// Immutable, searchable collection of corpus entries.
#[derive(Debug, Default)]
pub struct AutoEqCatalog {
    entries: Vec<AutoEqEntry>,
    /// Device name → matched entry index. A suggestion scan touches every
    /// corpus entry, so the result is cached and invalidated implicitly: the
    /// catalog is immutable once decoded.
    suggestion_cache: std::sync::Mutex<std::collections::HashMap<String, Option<usize>>>,
}

/// Generic audio endpoint / interface terms that carry no headphone identity.
const SUGGESTION_STOP_WORDS: &[&str] = &[
    "usb",
    "audio",
    "dac",
    "codec",
    "hw",
    "card",
    "dev",
    "bluetooth",
    "headphone",
    "headphones",
    "headset",
    "earphones",
    "wireless",
    "analog",
    "digital",
    "output",
    "speaker",
    "speakers",
    "default",
    "line",
    "front",
    "rear",
    "surround",
    "stereo",
    "sink",
    "source",
    "alsa",
    "pulse",
    "pipewire",
    "wasapi",
    "coreaudio",
    "directsound",
    "interface",
    "device",
    "pro",
    "sound",
    "built-in",
    "pnp",
    "to",
    "the",
    "and",
    "with",
    "for",
    "adapter",
    "converter",
];

/// Tokenize a name for suggestion matching: lowercase, split on
/// non-alphanumerics, drop one-character fragments and generic endpoint
/// terms. `adapter` is dropped because every OS appends it.
fn suggestion_tokens(name: &str) -> Vec<String> {
    let mut tokens: Vec<String> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 2 && !SUGGESTION_STOP_WORDS.contains(t))
        .map(str::to_lowercase)
        .collect();
    tokens.sort_unstable();
    tokens.dedup();
    tokens
}

impl AutoEqCatalog {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[AutoEqEntry] {
        &self.entries
    }

    pub fn get(&self, index: usize) -> Option<&AutoEqEntry> {
        self.entries.get(index)
    }

    /// Indices whose name or measurement source contains `query`, in catalog
    /// order. An empty query returns every entry.
    pub fn search(&self, query: &str) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return (0..self.entries.len()).collect();
        }
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| entry.search_key.contains(&query).then_some(index))
            .collect()
    }

    /// Attempt to find an AutoEQ profile that matches a connected device name.
    ///
    /// The device name is tokenized (generic driver/endpoint terms such as
    /// `usb`, `dac`, `alsa` carry no headphone identity), and a candidate must
    /// contain **every** device token as a whole token — substring matches are
    /// exactly how `Zen` used to match `Audio Zenith PMx2`. One device token
    /// alone is too ambiguous to suggest from (the `Sony` → `Sony DR-Z7` false
    /// positive), so a lone token matches only by full-name equality. The
    /// closest candidate (fewest unmatched tokens, then catalog order) wins,
    /// and results are cached per device name because the corpus is immutable.
    pub fn find_suggestion(&self, device_name: &str) -> Option<&AutoEqEntry> {
        let key = device_name.trim().to_lowercase();
        if key.is_empty() {
            return None;
        }
        let index = {
            // A panic while holding the cache cannot leave it inconsistent
            // (it is a plain map), so a poisoned lock is recovered, not fatal.
            let mut cache = self
                .suggestion_cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match cache.entry(key.clone()) {
                std::collections::hash_map::Entry::Occupied(slot) => *slot.get(),
                std::collections::hash_map::Entry::Vacant(slot) => {
                    let matched = self.compute_suggestion(&key);
                    slot.insert(matched);
                    matched
                }
            }
        };
        index.and_then(|i| self.entries.get(i))
    }

    /// The uncached matcher. Returns the entry index, not the entry, so the
    /// cache stays key → index and the borrow never fights the mutex guard.
    fn compute_suggestion(&self, name_key: &str) -> Option<usize> {
        let tokens = suggestion_tokens(name_key);
        if tokens.is_empty() {
            return None;
        }
        let mut best: Option<(usize, usize)> = None;
        for (index, entry) in self.entries.iter().enumerate() {
            let exact = entry.name_key == name_key;
            if !exact && tokens.len() < 2 {
                // A lone device token ("Sony") cannot disambiguate among
                // every entry that carries the token.
                continue;
            }
            if !exact && !tokens.iter().all(|t| entry.match_tokens.contains(t)) {
                continue;
            }
            if exact {
                return Some(index);
            }
            let extra = entry.match_tokens.len().saturating_sub(tokens.len());
            if best.is_none_or(|(_, best_extra)| extra < best_extra) {
                best = Some((index, extra));
            }
        }
        best.map(|(index, _)| index)
    }

    /// Decode the flat asset format documented in `ATTRIBUTION.md`.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut reader = Reader { bytes, pos: 0 };
        if reader.take(MAGIC.len())? != MAGIC {
            return Err("the AutoEQ corpus has the wrong magic".to_string());
        }
        let count = reader.u32()?;
        if count > MAX_ENTRIES {
            return Err(format!("the AutoEQ corpus claims {count} entries"));
        }

        let mut entries = Vec::with_capacity(count as usize);
        for index in 0..count as usize {
            let name = reader.text()?;
            if name.is_empty() {
                return Err(tr_args!("AutoEQ entry {index} has an empty name", "index" => index));
            }
            let source = reader.text()?;
            let flags = reader.u8()?;
            if flags & !1 != 0 {
                return Err(tr_args!(
                    "AutoEQ entry {index} has unknown flags 0x{flags}",
                    "index" => index,
                    "flags" => format!("{flags:02X}")
                ));
            }
            let preamp_db = reader.f32()?;
            if !preamp_db.is_finite() || !(-60.0..=24.0).contains(&preamp_db) {
                return Err(tr_args!(
                    "AutoEQ entry {index} has an invalid preamp {preamp}",
                    "index" => index,
                    "preamp" => preamp_db
                ));
            }
            let band_count = reader.u8()? as usize;
            if band_count == 0 || band_count > MAX_BANDS {
                return Err(
                    tr_args!("AutoEQ entry {index} has {count} bands", "index" => index, "count" => band_count),
                );
            }

            let mut bands = Vec::with_capacity(band_count);
            for band_index in 0..band_count {
                let kind = reader.u8()?;
                let filter_type = match kind {
                    0 => FilterType::Peaking,
                    1 => FilterType::LowShelf,
                    2 => FilterType::HighShelf,
                    other => {
                        return Err(tr_args!(
                            "AutoEQ entry {index} band {band} has filter kind {kind}",
                            "index" => index,
                            "band" => band_index,
                            "kind" => other
                        ));
                    }
                };
                let frequency = reader.f32()?;
                let gain_db = reader.f32()?;
                let q = reader.f32()?;
                if !frequency.is_finite() || !(1.0..=24_000.0).contains(&frequency) {
                    return Err(tr_args!(
                        "AutoEQ entry {index} band {band} has frequency {frequency}",
                        "index" => index,
                        "band" => band_index,
                        "frequency" => frequency
                    ));
                }
                if !gain_db.is_finite() || !(-30.0..=30.0).contains(&gain_db) {
                    return Err(tr_args!(
                        "AutoEQ entry {index} band {band} has gain {gain}",
                        "index" => index,
                        "band" => band_index,
                        "gain" => gain_db
                    ));
                }
                if !q.is_finite() || !(0.05..=20.0).contains(&q) {
                    return Err(tr_args!(
                        "AutoEQ entry {index} band {band} has Q {q}",
                        "index" => index,
                        "band" => band_index,
                        "q" => q
                    ));
                }
                bands.push(EqBandConfig {
                    enabled: true,
                    filter_type,
                    frequency,
                    gain_db,
                    q,
                });
            }

            entries.push(AutoEqEntry {
                name,
                source,
                is_iem: flags & 1 != 0,
                preamp_db,
                bands,
                search_key: String::new(),
                name_key: String::new(),
                match_tokens: Vec::new(),
            });
        }

        if reader.pos != bytes.len() {
            return Err(format!(
                "the AutoEQ corpus has {} trailing bytes",
                bytes.len() - reader.pos
            ));
        }

        // Build the search keys after decoding so the immutable catalog never
        // re-lowercases 8,850 names per keystroke.
        for entry in &mut entries {
            entry.search_key = format!("{} {}", entry.name, entry.source).to_lowercase();
            entry.name_key = entry.name.trim().to_lowercase();
            entry.match_tokens = suggestion_tokens(&entry.name);
        }
        Ok(Self {
            entries,
            suggestion_cache: std::sync::Mutex::new(std::collections::HashMap::new()),
        })
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(len)
            .filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| "the AutoEQ corpus is truncated".to_string())?;
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, String> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, String> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn f32(&mut self) -> Result<f32, String> {
        let bytes = self.take(4)?;
        Ok(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn text(&mut self) -> Result<String, String> {
        let len = self.u16()? as usize;
        if len > MAX_TEXT {
            return Err(format!("the AutoEQ corpus has a {len}-byte text field"));
        }
        let bytes = self.take(len)?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| "the AutoEQ corpus contains invalid UTF-8".to_string())
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod suggestion_tests;
