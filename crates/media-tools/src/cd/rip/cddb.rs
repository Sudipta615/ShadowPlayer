//! Best-effort CDDB (`libcddb`) disc-metadata lookup.

use super::super::*;
use crate::dynlib;
use crate::MediaError;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr};

pub(super) fn lookup_metadata(
    tracks: &[CdTrack],
) -> Result<(DiscMetadata, Vec<CdTrack>), MediaError> {
    let cddb = Cddb::load()?;
    cddb.lookup(tracks)
}

struct Cddb {
    _library: libloading::Library,
    conn_new: unsafe extern "C" fn() -> *mut c_void,
    connect: unsafe extern "C" fn(*mut c_void) -> c_int,
    destroy: unsafe extern "C" fn(*mut c_void),
    disc_new: unsafe extern "C" fn() -> *mut c_void,
    disc_destroy: unsafe extern "C" fn(*mut c_void),
    track_new: unsafe extern "C" fn() -> *mut c_void,
    disc_add_track: unsafe extern "C" fn(*mut c_void, *mut c_void),
    track_set_offset: unsafe extern "C" fn(*mut c_void, c_uint),
    disc_set_length: unsafe extern "C" fn(*mut c_void, c_uint),
    query: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void,
    read: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void,
    disc_title: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    disc_artist: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    disc_year: unsafe extern "C" fn(*mut c_void) -> c_int,
    disc_genre: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    disc_track_count: unsafe extern "C" fn(*mut c_void) -> c_int,
    disc_track: unsafe extern "C" fn(*mut c_void, c_int) -> *mut c_void,
    track_title: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    track_artist: unsafe extern "C" fn(*mut c_void) -> *const c_char,
}

struct CddbDisc {
    handle: *mut c_void,
    destroy: unsafe extern "C" fn(*mut c_void),
}

impl Drop for CddbDisc {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `handle` is non-null and owned by this guard; destroy
            // consumes it exactly once because `Drop` runs once.
            unsafe { (self.destroy)(self.handle) };
        }
    }
}

impl Cddb {
    fn load() -> Result<Self, MediaError> {
        let names = if cfg!(target_os = "macos") {
            vec!["libcddb.2.dylib", "libcddb.dylib"]
        } else if cfg!(target_os = "windows") {
            vec!["libcddb-2.dll", "cddb.dll"]
        } else {
            vec!["libcddb.so.2", "libcddb.so"]
        };
        let library = dynlib::open("CDDB lookup", "libcddb", &names)?;
        // SAFETY: `Library::get` is unsafe because the caller must know each
        // symbol's true signature. The types passed to `sym!` are libcddb's
        // declared C prototypes, and `library` is kept in the returned struct.
        unsafe {
            macro_rules! sym {
                ($name:literal, $ty:ty) => {
                    *library
                        .get::<$ty>(concat!($name, "\0").as_bytes())
                        .map_err(|e| MediaError::LibraryMissing {
                            what: "CDDB lookup",
                            library: "libcddb",
                            detail: format!("symbol {}: {e}", $name),
                        })?
                };
            }
            Ok(Self {
                conn_new: sym!("cddb_new", unsafe extern "C" fn() -> *mut c_void),
                connect: sym!("cddb_connect", unsafe extern "C" fn(*mut c_void) -> c_int),
                destroy: sym!("cddb_destroy", unsafe extern "C" fn(*mut c_void)),
                disc_new: sym!("cddb_disc_new", unsafe extern "C" fn() -> *mut c_void),
                disc_destroy: sym!("cddb_disc_destroy", unsafe extern "C" fn(*mut c_void)),
                track_new: sym!("cddb_track_new", unsafe extern "C" fn() -> *mut c_void),
                disc_add_track: sym!(
                    "cddb_disc_add_track",
                    unsafe extern "C" fn(*mut c_void, *mut c_void)
                ),
                track_set_offset: sym!(
                    "cddb_track_set_frame_offset",
                    unsafe extern "C" fn(*mut c_void, c_uint)
                ),
                disc_set_length: sym!(
                    "cddb_disc_set_length",
                    unsafe extern "C" fn(*mut c_void, c_uint)
                ),
                query: sym!(
                    "cddb_query",
                    unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void
                ),
                read: sym!(
                    "cddb_read",
                    unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void
                ),
                disc_title: sym!(
                    "cddb_disc_get_title",
                    unsafe extern "C" fn(*mut c_void) -> *const c_char
                ),
                disc_artist: sym!(
                    "cddb_disc_get_artist",
                    unsafe extern "C" fn(*mut c_void) -> *const c_char
                ),
                disc_year: sym!(
                    "cddb_disc_get_year",
                    unsafe extern "C" fn(*mut c_void) -> c_int
                ),
                disc_genre: sym!(
                    "cddb_disc_get_genre",
                    unsafe extern "C" fn(*mut c_void) -> *const c_char
                ),
                disc_track_count: sym!(
                    "cddb_disc_get_track_count",
                    unsafe extern "C" fn(*mut c_void) -> c_int
                ),
                disc_track: sym!(
                    "cddb_disc_get_track",
                    unsafe extern "C" fn(*mut c_void, c_int) -> *mut c_void
                ),
                track_title: sym!(
                    "cddb_track_get_title",
                    unsafe extern "C" fn(*mut c_void) -> *const c_char
                ),
                track_artist: sym!(
                    "cddb_track_get_artist",
                    unsafe extern "C" fn(*mut c_void) -> *const c_char
                ),
                _library: library,
            })
        }
    }

    fn lookup(&self, tracks: &[CdTrack]) -> Result<(DiscMetadata, Vec<CdTrack>), MediaError> {
        // SAFETY: every pointer below comes from a libcddb constructor and is
        // checked for null before use; `conn` is destroyed at the end of this
        // block, and the CddbDisc guards own (and destroy) the disc handles.
        unsafe {
            let conn = (self.conn_new)();
            if conn.is_null() {
                return Err(MediaError::Cd(
                    "CDDB connection could not be created".to_string(),
                ));
            }
            let result = (|| {
                if (self.connect)(conn) < 0 {
                    return Err(MediaError::Cd(
                        "CDDB server could not be reached".to_string(),
                    ));
                }
                let query = (self.disc_new)();
                if query.is_null() {
                    return Err(MediaError::Cd("CDDB disc could not be created".to_string()));
                }
                let query = CddbDisc {
                    handle: query,
                    destroy: self.disc_destroy,
                };
                for track in tracks {
                    let item = (self.track_new)();
                    if item.is_null() {
                        continue;
                    }
                    (self.track_set_offset)(item, track.first_sector);
                    (self.disc_add_track)(query.handle, item);
                }
                let length = tracks
                    .last()
                    .map(|track| track.last_sector.saturating_sub(track.first_sector) + 1)
                    .unwrap_or(0);
                (self.disc_set_length)(query.handle, length);

                let found = (self.query)(conn, query.handle);
                if found.is_null() {
                    return Ok((DiscMetadata::default(), Vec::new()));
                }
                let read = (self.read)(conn, found);
                let owned = CddbDisc {
                    handle: if read.is_null() { found } else { read },
                    destroy: self.disc_destroy,
                };
                if owned.handle.is_null() {
                    return Ok((DiscMetadata::default(), Vec::new()));
                }
                let metadata = DiscMetadata {
                    title: cstr_opt((self.disc_title)(owned.handle)),
                    artist: cstr_opt((self.disc_artist)(owned.handle)),
                    year: {
                        let year = (self.disc_year)(owned.handle);
                        (year > 0).then_some(year as u32)
                    },
                    genre: cstr_opt((self.disc_genre)(owned.handle)),
                };
                let count = (self.disc_track_count)(owned.handle).max(0);
                let mut named = Vec::new();
                for index in 0..count {
                    let item = (self.disc_track)(owned.handle, index);
                    if item.is_null() {
                        continue;
                    }
                    named.push(CdTrack {
                        number: (index + 1) as u32,
                        title: cstr_opt((self.track_title)(item)).unwrap_or_default(),
                        artist: cstr_opt((self.track_artist)(item)).unwrap_or_default(),
                        first_sector: 0,
                        last_sector: 0,
                        duration_secs: 0.0,
                    });
                }
                Ok((metadata, named))
            })();
            (self.destroy)(conn);
            result
        }
    }
}

fn cstr_opt(pointer: *const c_char) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: `pointer` is non-null (checked above) and is a NUL-terminated
    // string owned by the libcddb object it came from; it is only read here,
    // never freed.
    let value = unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .trim()
        .to_string();
    (!value.is_empty()).then_some(value)
}
