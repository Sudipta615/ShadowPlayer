//! `CdRipper`: drive probing, TOC reading, and per-track extraction.

use super::super::*;
use super::backends::{Cdda, Paranoia};
use super::cddb::lookup_metadata;
use super::naming::{track_file_stem, write_cd_tags};
use crate::transcode::{self, TranscodeOptions};
use crate::MediaError;
use std::io::Write;
use std::path::{Path, PathBuf};

impl CdRipper {
    pub fn new(device: impl Into<PathBuf>) -> Self {
        Self {
            device: device.into(),
        }
    }

    /// Linux/BSD conventional drives. macOS and Windows expose no reliable
    /// conventional path, so those callers name the drive themselves.
    pub fn default_device() -> Result<Self, MediaError> {
        for path in ["/dev/cdrom", "/dev/sr0", "/dev/sr1"] {
            if Path::new(path).exists() {
                return Ok(Self::new(path));
            }
        }
        Err(MediaError::Cd(
            "no optical drive was found at /dev/cdrom or /dev/sr0".to_string(),
        ))
    }

    pub fn device(&self) -> &Path {
        &self.device
    }

    pub fn probe(&self, fetch_metadata: bool) -> Result<CdDisc, MediaError> {
        let api = Cdda::load()?;
        let mut warnings = Vec::new();
        let raw = api.raw_open(&self.device)?;
        // SAFETY: `raw` is a live drive handle returned by `raw_open`; the
        // call only reads its state.
        let count = unsafe { (api.tracks)(raw) };
        if count <= 0 {
            // SAFETY: `raw` is live and consumed here; the error path does not
            // use it again.
            unsafe { (api.close)(raw) };
            return Err(MediaError::Cd(
                "the drive reports no audio tracks; is an audio CD inserted?".to_string(),
            ));
        }
        let count = count as u32;
        let mut tracks = Vec::with_capacity(count as usize);
        for number in 1..=count {
            // SAFETY: `raw` is live and `number` is within the track count the
            // drive just reported; both calls only read drive state.
            let first = unsafe { (api.track_first)(raw, number) };
            // SAFETY: same handle and track number as above.
            let last = unsafe { (api.track_last)(raw, number) };
            if last < first {
                // SAFETY: `raw` is live and consumed on this error path.
                unsafe { (api.close)(raw) };
                return Err(MediaError::Cd(format!(
                    "track {number} reports an impossible sector range {first}..{last}"
                )));
            }
            tracks.push(CdTrack {
                number,
                title: format!("Track {number:02}"),
                artist: String::new(),
                first_sector: first,
                last_sector: last,
                duration_secs: (last - first + 1) as f64 / CD_FRAMES_PER_SEC as f64,
            });
        }
        // SAFETY: `raw` is live and no longer used after this point.
        unsafe { (api.close)(raw) };

        let metadata = if fetch_metadata {
            match lookup_metadata(&tracks) {
                Ok((metadata, named)) => {
                    for track in &mut tracks {
                        if let Some(found) = named.iter().find(|t| t.number == track.number) {
                            if !found.title.trim().is_empty() {
                                track.title = found.title.clone();
                            }
                            if !found.artist.trim().is_empty() {
                                track.artist = found.artist.clone();
                            }
                        }
                    }
                    metadata
                }
                Err(error) => {
                    warnings.push(format!("CDDB lookup failed: {error}"));
                    DiscMetadata::default()
                }
            }
        } else {
            DiscMetadata::default()
        };

        if let Some(artist) = metadata.artist.as_deref().filter(|a| !a.trim().is_empty()) {
            for track in &mut tracks {
                if track.artist.trim().is_empty() {
                    track.artist = artist.to_string();
                }
            }
        }

        Ok(CdDisc {
            device: self.device.to_string_lossy().into_owned(),
            tracks,
            metadata,
            warnings,
        })
    }

    pub fn rip(
        &self,
        options: &RipOptions,
        mut progress: impl FnMut(RipProgress) -> bool,
    ) -> Result<RipReport, MediaError> {
        let disc = self.probe(options.fetch_metadata)?;
        if disc.tracks.is_empty() {
            return Err(MediaError::Cd("the disc has no audio tracks".to_string()));
        }
        std::fs::create_dir_all(&options.output_dir)?;
        let mut files = Vec::new();
        let mut warnings = disc.warnings.clone();
        for track in &disc.tracks {
            match self.rip_one(&disc, track, options, &mut progress, &files) {
                Ok(path) => files.push(path),
                Err(MediaError::Cd(skip)) if skip.starts_with("exists:") => {
                    let path = PathBuf::from(&skip["exists:".len()..]);
                    warnings.push(format!("{} already exists; skipped", path.display()));
                    files.push(path);
                }
                Err(error) => return Err(error),
            }
        }
        Ok(RipReport {
            disc,
            files,
            warnings,
        })
    }

    pub fn rip_track(
        &self,
        track_number: u32,
        options: &RipOptions,
        mut progress: impl FnMut(RipProgress) -> bool,
    ) -> Result<RipReport, MediaError> {
        let disc = self.probe(options.fetch_metadata)?;
        let track = disc
            .tracks
            .iter()
            .find(|track| track.number == track_number)
            .cloned()
            .ok_or_else(|| {
                MediaError::Cd(format!(
                    "the disc has no track {track_number} (1..={})",
                    disc.tracks.len()
                ))
            })?;
        std::fs::create_dir_all(&options.output_dir)?;
        let files = Vec::new();
        let path = self.rip_one(&disc, &track, options, &mut progress, &files)?;
        Ok(RipReport {
            disc,
            files: vec![path],
            warnings: Vec::new(),
        })
    }

    fn rip_one(
        &self,
        disc: &CdDisc,
        track: &CdTrack,
        options: &RipOptions,
        progress: &mut impl FnMut(RipProgress) -> bool,
        completed: &[PathBuf],
    ) -> Result<PathBuf, MediaError> {
        let base = track_file_stem(disc, track);
        let final_path = options
            .output_dir
            .join(format!("{base}.{}", options.format.extension()));
        if final_path.exists() && !options.overwrite {
            return Err(MediaError::Cd(format!("exists:{}", final_path.display())));
        }
        if let Some(parent) = final_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let wav_is_final = options.format == RipFormat::Wav;
        let wav_path = if wav_is_final {
            final_path.clone()
        } else {
            rip_temp_wav_path(&final_path)
        };
        if let Some(parent) = wav_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let api = Cdda::load()?;
        let paranoia = Paranoia::load()?;
        let raw = api.raw_open(&self.device)?;
        // SAFETY: `raw` is a live, opened drive handle; init either returns a
        // live paranoia handle or null, checked below.
        let handle = unsafe { (paranoia.init)(raw) };
        if handle.is_null() {
            // SAFETY: paranoia failed to initialise, so the drive handle is
            // still ours alone to close.
            unsafe { (api.close)(raw) };
            return Err(MediaError::Cd(
                "libcdio-paranoia could not initialise this drive".to_string(),
            ));
        }
        let outcome = (|| {
            // SAFETY: `handle` is a live paranoia handle; seeking with SEEK_SET
            // to a sector offset is its documented interface.
            let seek = unsafe { (paranoia.seek)(handle, track.first_sector, SEEK_SET) };
            if seek < 0 {
                return Err(MediaError::Cd(format!(
                    "could not seek the drive to sector {}",
                    track.first_sector
                )));
            }
            let total = track.last_sector.saturating_sub(track.first_sector) + 1;
            // Stream sectors straight to disk instead of buffering the whole
            // track in RAM: write the WAV header up front (the sector count is
            // known) and append each sector as it is read.
            let data_len = total as usize * CD_SAMPLES_PER_SECTOR * 2;
            // Buffered: a compact disc is 176,400 bytes of audio per second,
            // and an unbuffered `File` would turn that into one syscall per
            // two-byte sample.
            let mut file = std::io::BufWriter::with_capacity(
                64 * 1024,
                open_rip_wav(&wav_path, wav_is_final && options.overwrite)?,
            );
            file.write_all(b"RIFF")?;
            file.write_all(&((36 + data_len) as u32).to_le_bytes())?;
            file.write_all(b"WAVEfmt ")?;
            file.write_all(&16u32.to_le_bytes())?;
            file.write_all(&1u16.to_le_bytes())?;
            file.write_all(&2u16.to_le_bytes())?;
            file.write_all(&44_100u32.to_le_bytes())?;
            file.write_all(&(44_100u32 * 2 * 2).to_le_bytes())?;
            file.write_all(&4u16.to_le_bytes())?;
            file.write_all(&16u16.to_le_bytes())?;
            file.write_all(b"data")?;
            file.write_all(&(data_len as u32).to_le_bytes())?;
            let mut sector_bytes = Vec::with_capacity(CD_SAMPLES_PER_SECTOR * 2);
            for sector in 0..total {
                // SAFETY: `handle` is live; a null second argument selects the
                // library's default callback, as documented.
                let pointer = unsafe { (paranoia.read)(handle, std::ptr::null_mut()) };
                if pointer.is_null() {
                    return Err(MediaError::Cd(format!(
                        "track {}: read failed at sector {}",
                        track.number,
                        track.first_sector + sector
                    )));
                }
                // SAFETY: a successful paranoia read returns a non-null (checked
                // above) pointer to one full raw sector, i.e. exactly
                // CD_SAMPLES_PER_SECTOR i16 samples, valid until the next read;
                // the slice is consumed before that.
                let samples = unsafe { std::slice::from_raw_parts(pointer, CD_SAMPLES_PER_SECTOR) };
                sector_bytes.clear();
                for sample in samples {
                    sector_bytes.extend_from_slice(&sample.to_le_bytes());
                }
                file.write_all(&sector_bytes)?;
                if !progress(RipProgress {
                    track_number: track.number,
                    track_count: disc.tracks.len() as u32,
                    sector,
                    total_sectors: total,
                    track_title: track.title.clone(),
                    completed: completed.to_vec(),
                }) {
                    return Err(MediaError::Cancelled);
                }
            }
            file.flush()?;
            Ok(())
        })();
        // SAFETY: both handles are live and owned here: the paranoia handle is
        // freed first (it borrows the drive), then the drive handle is closed.
        // Neither is used afterwards.
        unsafe {
            (paranoia.free)(handle);
            (api.close)(raw);
        }
        if let Err(error) = outcome {
            let _ = std::fs::remove_file(&wav_path);
            return Err(error);
        }

        if let Some(format) = options.format.export_format() {
            let encode_options = TranscodeOptions {
                format,
                sample_rate: None,
                channels: None,
                copy_tags: false,
                overwrite: options.overwrite,
            };
            if let Err(error) = transcode::transcode(&wav_path, &final_path, &encode_options) {
                let _ = std::fs::remove_file(&wav_path);
                return Err(error);
            }
            let _ = std::fs::remove_file(&wav_path);
            write_cd_tags(&final_path, disc, track)?;
        }
        Ok(final_path)
    }
}

/// Unique intermediate WAV path for a rip that will be transcoded.
///
/// The previous fixed `.{base}.rip.wav` name in the output folder was
/// predictable: a concurrent rip (or another user of a shared output
/// folder) truncated the same file mid-rip. Pid + nanosecond stamp in
/// the destination's own folder keeps the later encode on one
/// filesystem while making collisions practically impossible.
fn rip_temp_wav_path(final_path: &Path) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let stem = final_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("rip");
    let parent = final_path.parent().unwrap_or(Path::new("."));
    parent.join(format!(".{stem}.rip-{}-{stamp}.wav", std::process::id()))
}

/// Open the rip WAV without clobbering: `create_new` unless this file
/// *is* the destination and the user explicitly allowed overwriting it.
/// The exists-check at the top of `rip_one` alone lost the race against
/// a file appearing (or a second rip starting) during the seek.
fn open_rip_wav(path: &Path, allow_truncate: bool) -> Result<std::fs::File, MediaError> {
    if allow_truncate {
        return Ok(std::fs::File::create(path)?);
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(file) => Ok(file),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(MediaError::Cd(format!("exists:{}", path.display())))
        }
        Err(e) => Err(MediaError::Io(e)),
    }
}
