//! The native `libcdio` / `libcdio-paranoia` drive backends, loaded at
//! runtime.

use crate::dynlib;
use crate::MediaError;
use std::ffi::{c_char, c_int, c_uint, c_void, CString};
use std::path::Path;

pub(super) struct Cdda {
    pub(super) _cdda: libloading::Library,
    pub(super) _cdio: libloading::Library,
    pub(super) identify:
        unsafe extern "C" fn(*const c_char, c_int, *mut *mut c_char) -> *mut c_void,
    pub(super) open: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub(super) close: unsafe extern "C" fn(*mut c_void),
    pub(super) tracks: unsafe extern "C" fn(*mut c_void) -> c_int,
    pub(super) track_first: unsafe extern "C" fn(*mut c_void, c_uint) -> c_uint,
    pub(super) track_last: unsafe extern "C" fn(*mut c_void, c_uint) -> c_uint,
}

impl Cdda {
    pub(super) fn load() -> Result<Self, MediaError> {
        let (cdda_names, cdio_names) = if cfg!(target_os = "macos") {
            (
                vec!["libcdio_cdda.2.dylib", "libcdio_cdda.dylib"],
                vec!["libcdio.19.dylib", "libcdio.dylib"],
            )
        } else if cfg!(target_os = "windows") {
            (
                vec!["libcdio_cdda-2.dll", "cdio_cdda.dll"],
                vec!["libcdio-19.dll", "cdio.dll"],
            )
        } else {
            (
                vec!["libcdio_cdda.so.2", "libcdio_cdda.so"],
                vec!["libcdio.so.19", "libcdio.so"],
            )
        };
        let cdda = dynlib::open("CD extraction", "libcdio_cdda", &cdda_names)?;
        let cdio = dynlib::open("CD extraction", "libcdio", &cdio_names)?;
        // SAFETY: `Library::get` is unsafe because the caller must know each
        // symbol's true signature. The types passed to `sym!` are
        // libcdio_cdda's declared C prototypes, and both libraries are kept
        // alive in the returned struct.
        unsafe {
            macro_rules! sym {
                ($lib:expr, $name:literal, $ty:ty) => {
                    *$lib
                        .get::<$ty>(concat!($name, "\0").as_bytes())
                        .map_err(|e| MediaError::LibraryMissing {
                            what: "CD extraction",
                            library: "libcdio_cdda",
                            detail: format!("symbol {}: {e}", $name),
                        })?
                };
            }
            Ok(Self {
                identify: sym!(
                    cdda,
                    "cdio_cddap_identify",
                    unsafe extern "C" fn(*const c_char, c_int, *mut *mut c_char) -> *mut c_void
                ),
                open: sym!(
                    cdda,
                    "cdio_cddap_open",
                    unsafe extern "C" fn(*mut c_void) -> *mut c_void
                ),
                close: sym!(cdda, "cdio_cddap_close", unsafe extern "C" fn(*mut c_void)),
                tracks: sym!(
                    cdda,
                    "cdio_cddap_tracks",
                    unsafe extern "C" fn(*mut c_void) -> c_int
                ),
                track_first: sym!(
                    cdda,
                    "cdio_cddap_track_firstsector",
                    unsafe extern "C" fn(*mut c_void, c_uint) -> c_uint
                ),
                track_last: sym!(
                    cdda,
                    "cdio_cddap_track_lastsector",
                    unsafe extern "C" fn(*mut c_void, c_uint) -> c_uint
                ),
                _cdda: cdda,
                _cdio: cdio,
            })
        }
    }

    pub(super) fn raw_open(&self, device: &Path) -> Result<*mut c_void, MediaError> {
        let text = device.to_string_lossy();
        let c_device = CString::new(text.as_bytes()).map_err(|_| {
            MediaError::InvalidInput("the CD device path contains a NUL byte".to_string())
        })?;
        let mut message: *mut c_char = std::ptr::null_mut();
        // SAFETY: `c_device` is NUL-terminated and alive across the call;
        // libcdio owns any `message` it writes, and the out-parameter is the
        // documented way to receive it.
        let raw = unsafe { (self.identify)(c_device.as_ptr(), 0, &mut message) };
        if !message.is_null() {
            // SAFETY: libcdio allocated `message` with the C allocator and
            // documents it as the caller's to free. This assumes the library
            // and the process share one C runtime (true for the system
            // libraries on the supported platforms).
            unsafe {
                unsafe extern "C" {
                    fn free(pointer: *mut c_void);
                }
                free(message.cast());
            }
        }
        if raw.is_null() {
            return Err(MediaError::Cd(format!(
                "cannot identify {} as a CD drive",
                device.display()
            )));
        }
        // SAFETY: `raw` is the non-null drive handle libcdio just identified;
        // open either returns a live handle (checked below) or null.
        let opened = unsafe { (self.open)(raw) };
        if opened.is_null() {
            // SAFETY: `raw` is live and not owned by anything else yet; close
            // consumes it on the failure path.
            unsafe { (self.close)(raw) };
            return Err(MediaError::Cd(format!(
                "cannot open {} for audio extraction",
                device.display()
            )));
        }
        Ok(opened)
    }
}

pub(super) struct Paranoia {
    _library: libloading::Library,
    pub(super) init: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub(super) read: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut i16,
    pub(super) seek: unsafe extern "C" fn(*mut c_void, c_uint, c_int) -> c_int,
    pub(super) free: unsafe extern "C" fn(*mut c_void),
}

impl Paranoia {
    pub(super) fn load() -> Result<Self, MediaError> {
        // Some distributions ship the paranoia symbols in libcdio_paranoia,
        // others in libcdio_cdda. Try both.
        let mut library = None;
        for stem in ["cdio_paranoia", "cdio_cdda"] {
            let names = if cfg!(target_os = "macos") {
                vec![format!("lib{stem}.2.dylib"), format!("lib{stem}.dylib")]
            } else if cfg!(target_os = "windows") {
                vec![format!("lib{stem}-2.dll"), format!("{stem}.dll")]
            } else {
                dynlib::linux_macos_candidates(stem, "2")
            };
            let refs: Vec<&str> = names.iter().map(String::as_str).collect();
            if let Ok(candidate) = dynlib::open("CD extraction", "libcdio_paranoia", &refs) {
                // SAFETY: the symbol is only probed for existence; the type
                // `*mut c_void` is never called through this lookup.
                if unsafe { candidate.get::<*mut c_void>(b"cdio_paranoia_read\0") }.is_ok() {
                    library = Some(candidate);
                    break;
                }
            }
        }
        let library = library.ok_or_else(|| MediaError::LibraryMissing {
            what: "CD extraction",
            library: "libcdio_paranoia",
            detail: "the paranoia API was not exported by any installed CD library".to_string(),
        })?;
        // SAFETY: the `sym!` types are libcdio_paranoia's declared C
        // prototypes, and `library` is moved into the returned struct.
        unsafe {
            macro_rules! sym {
                ($name:literal, $ty:ty) => {
                    *library
                        .get::<$ty>(concat!($name, "\0").as_bytes())
                        .map_err(|e| MediaError::LibraryMissing {
                            what: "CD extraction",
                            library: "libcdio_paranoia",
                            detail: format!("symbol {}: {e}", $name),
                        })?
                };
            }
            Ok(Self {
                init: sym!(
                    "cdio_paranoia_init",
                    unsafe extern "C" fn(*mut c_void) -> *mut c_void
                ),
                read: sym!(
                    "cdio_paranoia_read",
                    unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut i16
                ),
                seek: sym!(
                    "cdio_paranoia_seek",
                    unsafe extern "C" fn(*mut c_void, c_uint, c_int) -> c_int
                ),
                free: sym!("cdio_paranoia_free", unsafe extern "C" fn(*mut c_void)),
                _library: library,
            })
        }
    }
}
