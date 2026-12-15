//! libsndfile output: dynamic loading and the streaming writer.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};

use super::OutputFormat;
use crate::dynlib;
use crate::MediaError;

const SFM_WRITE: c_int = 0x20;

#[repr(C)]
struct SfInfo {
    frames: i64,
    samplerate: i32,
    channels: i32,
    format: i32,
    sections: i32,
    seekable: i32,
}

struct SndFile {
    _library: libloading::Library,
    open: unsafe extern "C" fn(*const c_char, c_int, *mut SfInfo) -> *mut c_void,
    writef_float: unsafe extern "C" fn(*mut c_void, *const f32, i64) -> i64,
    close: unsafe extern "C" fn(*mut c_void) -> c_int,
    strerror: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    format_check: unsafe extern "C" fn(*mut SfInfo) -> c_int,
}

impl SndFile {
    fn load() -> Result<Self, MediaError> {
        let names = if cfg!(target_os = "windows") {
            vec!["libsndfile-1.dll".to_string(), "sndfile.dll".to_string()]
        } else if cfg!(target_os = "macos") {
            vec![
                "libsndfile.1.dylib".to_string(),
                "libsndfile.dylib".to_string(),
            ]
        } else {
            dynlib::linux_macos_candidates("sndfile", "1")
        };
        let borrowed: Vec<&str> = names.iter().map(String::as_str).collect();
        let library = dynlib::open("Transcoding", "libsndfile", &borrowed)?;
        // SAFETY: `Library::get` is unsafe because the caller must know the
        // symbol's true signature. Each type below is libsndfile's declared C
        // prototype for that symbol, and `library` is kept alive in
        // `_library` for as long as the function pointers are used.
        unsafe {
            let open = *library
                .get::<unsafe extern "C" fn(*const c_char, c_int, *mut SfInfo) -> *mut c_void>(
                    b"sf_open\0",
                )
                .map_err(|e| symbol_error("sf_open", e))?;
            let writef_float = *library
                .get::<unsafe extern "C" fn(*mut c_void, *const f32, i64) -> i64>(
                    b"sf_writef_float\0",
                )
                .map_err(|e| symbol_error("sf_writef_float", e))?;
            let close = *library
                .get::<unsafe extern "C" fn(*mut c_void) -> c_int>(b"sf_close\0")
                .map_err(|e| symbol_error("sf_close", e))?;
            let strerror = *library
                .get::<unsafe extern "C" fn(*mut c_void) -> *const c_char>(b"sf_strerror\0")
                .map_err(|e| symbol_error("sf_strerror", e))?;
            let format_check = *library
                .get::<unsafe extern "C" fn(*mut SfInfo) -> c_int>(b"sf_format_check\0")
                .map_err(|e| symbol_error("sf_format_check", e))?;
            Ok(Self {
                _library: library,
                open,
                writef_float,
                close,
                strerror,
                format_check,
            })
        }
    }

    fn error_message(&self, handle: *mut c_void) -> String {
        // SAFETY: `handle` is null or a live handle owned by the caller;
        // sf_strerror accepts null and returns a NUL-terminated string owned
        // by libsndfile, which is only read while the library is loaded.
        unsafe {
            let pointer = (self.strerror)(handle);
            if pointer.is_null() {
                "unknown libsndfile error".to_string()
            } else {
                CStr::from_ptr(pointer).to_string_lossy().into_owned()
            }
        }
    }
}

fn symbol_error(name: &str, error: libloading::Error) -> MediaError {
    MediaError::LibraryMissing {
        what: "Transcoding",
        library: "libsndfile",
        detail: format!("symbol {name}: {error}"),
    }
}

/// Streaming libsndfile writer: open once, write frame chunks as the
/// decoder produces them, close at the end. Replaces the old
/// whole-buffer `encode_sndfile`, which forced the entire track into
/// memory before a single byte was written.
pub(super) struct SndFileWriter {
    api: SndFile,
    handle: *mut c_void,
    channels: usize,
    path: PathBuf,
}

impl SndFileWriter {
    pub(super) fn open(
        path: &Path,
        channels: usize,
        sample_rate: u32,
        format: OutputFormat,
    ) -> Result<Self, MediaError> {
        if channels == 0 {
            return Err(MediaError::InvalidInput(
                "an output file needs at least one channel".to_string(),
            ));
        }
        let api = SndFile::load()?;
        let format_code = format.libsndfile_format()?;
        let path_text = path.to_string_lossy().into_owned();
        let c_path = CString::new(path_text.as_bytes()).map_err(|_| {
            MediaError::InvalidInput("the output path contains an interior NUL byte".to_string())
        })?;
        let mut info = SfInfo {
            frames: 0,
            samplerate: sample_rate as i32,
            channels: channels as i32,
            format: format_code,
            sections: 0,
            seekable: 0,
        };
        // SAFETY: `info` is an initialised stack value matching SfInfo's C
        // layout; sf_format_check only reads it.
        let supported = unsafe { (api.format_check)(&mut info) };
        if supported == 0 {
            return Err(MediaError::Encode {
                path: path.to_path_buf(),
                message: format!(
                    "the installed libsndfile cannot write {} at {} Hz with {} channel(s)",
                    format.label(),
                    sample_rate,
                    channels
                ),
            });
        }
        // SAFETY: `c_path` is NUL-terminated and alive across the call, `info`
        // is initialised, and the returned handle is checked for null before
        // it is stored.
        let handle = unsafe { (api.open)(c_path.as_ptr(), SFM_WRITE, &mut info) };
        if handle.is_null() {
            return Err(MediaError::Encode {
                path: path.to_path_buf(),
                message: api.error_message(handle),
            });
        }
        Ok(Self {
            api,
            handle,
            channels,
            path: path.to_path_buf(),
        })
    }

    /// Write interleaved frames; returns frames accepted.
    pub(super) fn write_frames(&mut self, samples: &[f32]) -> Result<u64, MediaError> {
        let mut written = 0usize;
        let mut frames_out = 0u64;
        while written < samples.len() {
            let frames = ((samples.len() - written) / self.channels).min(16_384);
            if frames == 0 {
                break;
            }
            // SAFETY: `handle` is live until close, and the slice holds at
            // least `frames * channels` interleaved samples.
            let wrote = unsafe {
                (self.api.writef_float)(self.handle, samples[written..].as_ptr(), frames as i64)
            };
            if wrote < 0 {
                return Err(MediaError::Encode {
                    path: self.path.clone(),
                    message: self.api.error_message(self.handle),
                });
            }
            if wrote == 0 {
                return Err(MediaError::Encode {
                    path: self.path.clone(),
                    message: "the encoder accepted no samples".to_string(),
                });
            }
            written += wrote as usize * self.channels;
            frames_out += wrote as u64;
        }
        Ok(frames_out)
    }

    pub(super) fn finish(mut self) -> Result<(), MediaError> {
        // SAFETY: `handle` is live and non-null here; close consumes it and the
        // field is nulled immediately after so `Drop` cannot close it twice.
        let close_result = unsafe { (self.api.close)(self.handle) };
        self.handle = std::ptr::null_mut();
        if close_result != 0 {
            return Err(MediaError::Encode {
                path: self.path.clone(),
                message: format!("libsndfile could not finalize the file (code {close_result})"),
            });
        }
        Ok(())
    }
}

impl Drop for SndFileWriter {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `handle` is non-null (checked) and owned by this writer;
            // close consumes it, and it is nulled so it cannot be closed twice.
            unsafe {
                (self.api.close)(self.handle);
            }
            self.handle = std::ptr::null_mut();
        }
    }
}

/// Install the finished temporary file at `output`.
///
/// With `overwrite`, a rename (same filesystem by construction — the
/// temp is a sibling). Without, a hard link: it fails with
/// `AlreadyExists` instead of clobbering a file that appeared after the
/// caller's existence check, which is exactly the race a plain rename
/// loses on Unix. Falls back to a `create_new` copy if linking is
/// refused for another reason. On success the temp name is gone; on
/// failure the caller removes it.
pub(super) fn install_temp(temp: &Path, output: &Path, overwrite: bool) -> Result<(), MediaError> {
    if overwrite {
        return std::fs::rename(temp, output).map_err(MediaError::Io);
    }
    match std::fs::hard_link(temp, output) {
        Ok(()) => {
            let _ = std::fs::remove_file(temp);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(MediaError::InvalidInput(
            format!("{} already exists; not overwritten", output.display()),
        )),
        Err(_) => {
            use std::io::Write;
            let mut source = std::fs::File::open(temp)?;
            let mut dest = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(output)?;
            let copied = std::io::copy(&mut source, &mut dest).and_then(|_| dest.flush());
            drop(dest);
            match copied {
                Ok(_) => {
                    let _ = std::fs::remove_file(temp);
                    Ok(())
                }
                Err(e) => {
                    let _ = std::fs::remove_file(output);
                    Err(MediaError::Io(e))
                }
            }
        }
    }
}
