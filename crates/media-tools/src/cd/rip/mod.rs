//! CD ripping: drive probing, TOC reading and per-track extraction.
//! Wraps the native CD backend and reports progress through channels;
//! never runs on the UI thread.
//!   - `ripper` — the `CdRipper` driver and per-track extraction loop
//!   - `backends` — runtime-loaded `libcdio` / paranoia FFI
//!   - `cddb` — best-effort `libcddb` metadata lookup
//!   - `naming` — output file naming, WAV writing, and tag writing

mod backends;
mod cddb;
mod naming;
mod ripper;

pub use naming::{sanitise_filename, track_file_stem, write_wav_i16};
