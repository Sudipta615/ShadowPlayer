use domain::ids::TrackId;
use image::ImageReader;
use std::collections::HashMap;
use std::sync::Mutex;

/// Longest edge of a cached thumbnail, in pixels.
///
/// 160px is plenty for list rows and compact grid cards, and keeps both the
/// on-disk cache and GPU texture memory small.
const THUMBNAIL_MAX_EDGE: u32 = 160;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

/// Decode untrusted image bytes under the bounds the whole app relies on.
///
/// The byte cap stops a download from exhausting memory before decoding even
/// starts; the dimension and allocation limits stop a decompression bomb
/// (a tiny file that claims an enormous pixel grid).
/// Largest image file the library will read into memory. The cap is
/// enforced on the *file size* before reading (see [`read_bounded_image`]),
/// not only on the bytes afterwards, so an oversized `cover.jpg` sitting
/// in a scanned folder cannot exhaust memory before any check runs.
pub const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;

fn decode_bounded(image_bytes: &[u8]) -> Option<image::DynamicImage> {
    if image_bytes.is_empty() || image_bytes.len() > MAX_IMAGE_BYTES {
        return None;
    }

    let mut reader = ImageReader::new(Cursor::new(image_bytes))
        .with_guessed_format()
        .ok()?;

    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);

    reader.decode().ok()
}

/// Validate untrusted image bytes and report the detected container format.
///
/// Byte-for-byte the same validation used before a thumbnail is produced, so
/// network bytes can be checked once and then safely handed to the library.
pub fn validate_image_bytes(image_bytes: &[u8]) -> Option<image::ImageFormat> {
    decode_bounded(image_bytes)?;
    image::guess_format(image_bytes).ok()
}

/// Read an image file under [`MAX_IMAGE_BYTES`], checking the size from
/// metadata before any bytes are read. Returns `None` for a missing,
/// oversized, or unreadable file.
pub fn read_bounded_image(path: &Path) -> Option<Vec<u8>> {
    let len = fs::metadata(path).ok()?.len();
    if len == 0 || len > MAX_IMAGE_BYTES as u64 {
        log::warn!(
            "Skipping artwork {}: {} bytes exceeds the {}-byte limit",
            path.display(),
            len,
            MAX_IMAGE_BYTES
        );
        return None;
    }
    let bytes = fs::read(path).ok()?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return None;
    }
    Some(bytes)
}

/// FNV-1a over the image bytes, folded with the length. Identical covers
/// (every track of a CUE-split album carries the same embedded picture)
/// hash alike, which lets `save_thumbnail` copy the first thumbnail
/// instead of decoding, resizing, and re-encoding it per track.
fn content_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for chunk in bytes.chunks(8192) {
        for &b in chunk {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash ^ (bytes.len() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

pub struct ArtworkManager {
    cache_dir: PathBuf,
    /// Content hash → thumbnail file produced for those bytes this run,
    /// so an identical cover under another track id is a file copy.
    seen_thumbs: Mutex<HashMap<u64, PathBuf>>,
}

impl ArtworkManager {
    pub fn new(cache_dir: impl AsRef<Path>) -> Self {
        let cache_dir = cache_dir.as_ref().to_path_buf();
        let _ = fs::create_dir_all(&cache_dir);
        Self {
            cache_dir,
            seen_thumbs: Mutex::new(HashMap::new()),
        }
    }

    pub fn get_cached_thumbnail_path(&self, track_id: &TrackId) -> PathBuf {
        let jpg = self.cache_dir.join(format!("{}.jpg", track_id));
        if jpg.exists() {
            return jpg;
        }
        let png = self.cache_dir.join(format!("{}.png", track_id));
        if png.exists() {
            return png;
        }
        jpg
    }

    /// Save image bytes as a bounded thumbnail (e.g. 160x160 max).
    ///
    /// Encodes as high-quality JPEG (85%) to achieve an ~85% reduction in disk
    /// storage and faster seek times on mechanical HDDs, while keeping visual
    /// quality identical for table and card views.
    pub fn save_thumbnail(&self, track_id: &TrackId, image_bytes: &[u8]) -> Option<PathBuf> {
        let out_path = self.cache_dir.join(format!("{}.jpg", track_id));

        // Identical bytes already thumbnailed this run (CUE albums carry
        // the same cover on every track): reuse that thumbnail instead of
        // decoding, resizing, and re-encoding it per track. Deliberately
        // in-memory only — a file left from a previous run is not trusted,
        // because a changed file re-scanned under the same id must get a
        // fresh thumbnail, not the stale one.
        let hash = content_hash(image_bytes);
        if let Some(source) = self
            .seen_thumbs
            .lock()
            .ok()
            .and_then(|seen| seen.get(&hash).cloned())
        {
            if source == out_path {
                if source.exists() {
                    return Some(out_path);
                }
            } else if source.exists() && fs::copy(&source, &out_path).is_ok() {
                return Some(out_path);
            }
            // A remembered source may have been evicted or removed. Fall
            // through and recreate this output instead of reporting a
            // thumbnail that is no longer on disk.
        }

        let encoded = render_thumbnail(image_bytes)?;
        if fs::write(&out_path, encoded).is_ok() {
            // If a legacy .png existed, remove it to reclaim disk space
            let legacy_png = self.cache_dir.join(format!("{}.png", track_id));
            if legacy_png.exists() {
                let _ = fs::remove_file(legacy_png);
            }
            if let Ok(mut seen) = self.seen_thumbs.lock() {
                seen.insert(hash, out_path.clone());
            }
            return Some(out_path);
        }

        None
    }

    /// Whether this track's cached JPEG is byte-for-byte what rendering the
    /// directory-wide artwork would produce. Such caches can contain a shared
    /// fallback rendered before per-track artwork was checked, so the scanner
    /// can recheck them. Nonmatching per-track caches are left untouched.
    pub fn cached_thumbnail_matches_folder_artwork(
        &self,
        track_id: &TrackId,
        song_path: &Path,
    ) -> bool {
        let Some(folder_art) = self.find_folder_artwork(song_path) else {
            return false;
        };
        let Some(image_bytes) = read_bounded_image(&folder_art) else {
            return false;
        };
        let Some(expected) = render_thumbnail(&image_bytes) else {
            return false;
        };

        let jpg = self.cache_dir.join(format!("{track_id}.jpg"));
        if let Ok(actual) = fs::read(jpg) {
            return actual == expected;
        }
        let png = self.cache_dir.join(format!("{track_id}.png"));
        png.exists()
    }

    /// Look for folder cover art beside audio file (e.g. cover.jpg, folder.png).
    pub fn find_folder_artwork(&self, song_path: &Path) -> Option<PathBuf> {
        let parent = song_path.parent()?;
        let candidates = [
            "cover.jpg",
            "cover.png",
            "cover.jpeg",
            "folder.jpg",
            "folder.png",
            "front.jpg",
            "front.png",
            "album.jpg",
            "album.png",
        ];

        for name in candidates {
            let p = parent.join(name);
            if p.exists() {
                return Some(p);
            }
        }
        None
    }

    /// Check if cover art exists for a track (cached thumbnail or folder image).
    pub fn has_artwork(&self, track_id: &TrackId, song_path: &Path) -> bool {
        self.get_cached_thumbnail_path(track_id).exists()
            || self.find_folder_artwork(song_path).is_some()
    }
}

fn render_thumbnail(image_bytes: &[u8]) -> Option<Vec<u8>> {
    let img = decode_bounded(image_bytes)?;
    // `thumbnail` is a fast box filter; Lanczos3 would cost far more CPU
    // for no visible gain at this size.
    let thumb = img.thumbnail(THUMBNAIL_MAX_EDGE, THUMBNAIL_MAX_EDGE);
    let rgb = thumb.to_rgb8();
    let mut encoded = Vec::new();
    {
        let mut enc =
            image::codecs::jpeg::JpegEncoder::new_with_quality(Cursor::new(&mut encoded), 85);
        enc.encode_image(&rgb).ok()?;
    }
    Some(encoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sp_artwork_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn png_of(width: u32, height: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 0x80])
        });
        let mut bytes = Vec::new();
        img.write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .expect("encode png");
        bytes
    }

    #[test]
    fn thumbnails_are_bounded_and_keep_their_aspect_ratio() {
        let dir = temp_dir("thumb");
        let manager = ArtworkManager::new(&dir);
        let id = TrackId::new();

        let wide = png_of(400, 100);
        let path = manager
            .save_thumbnail(&id, &wide)
            .expect("a valid PNG produces a thumbnail");
        assert_eq!(path, manager.get_cached_thumbnail_path(&id));

        let thumb = image::open(&path).expect("the thumbnail decodes");
        assert!(thumb.width() <= 160 && thumb.height() <= 160, "bounded");
        assert_eq!(thumb.width(), 160);
        assert_eq!(thumb.height(), 40, "aspect ratio is preserved");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bytes_that_are_not_an_image_are_refused() {
        let dir = temp_dir("garbage");
        let manager = ArtworkManager::new(&dir);
        let id = TrackId::new();

        assert!(manager
            .save_thumbnail(&id, b"this is not a picture")
            .is_none());
        assert!(!manager.get_cached_thumbnail_path(&id).exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_artwork_is_found_beside_the_song() {
        let dir = temp_dir("folder");
        let manager = ArtworkManager::new(dir.join("cache"));
        let album = dir.join("album");
        std::fs::create_dir_all(&album).unwrap();
        let song = album.join("01 song.flac");

        assert!(manager.find_folder_artwork(&song).is_none());
        std::fs::write(album.join("cover.jpg"), b"jpeg-ish").unwrap();
        assert_eq!(
            manager.find_folder_artwork(&song),
            Some(album.join("cover.jpg"))
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn image_validation_reports_the_container_and_refuses_garbage() {
        assert_eq!(
            validate_image_bytes(&png_of(8, 8)),
            Some(image::ImageFormat::Png)
        );
        assert_eq!(validate_image_bytes(b"this is not a picture"), None);
        assert_eq!(validate_image_bytes(&[]), None);
    }

    /// The size cap must bite on metadata, before the bytes are read: a
    /// multi-gigabyte `cover.jpg` in a scanned folder is refused by its
    /// stated length alone.
    #[test]
    fn oversized_image_files_are_refused_before_reading() {
        let dir = temp_dir("oversized");
        let huge = dir.join("cover.jpg");
        let file = std::fs::File::create(&huge).unwrap();
        file.set_len(MAX_IMAGE_BYTES as u64 + 1).unwrap();
        drop(file);

        assert!(read_bounded_image(&huge).is_none());
        assert!(read_bounded_image(&dir.join("missing.jpg")).is_none());

        let small = dir.join("cover.png");
        let bytes = png_of(8, 8);
        std::fs::write(&small, &bytes).unwrap();
        assert_eq!(read_bounded_image(&small), Some(bytes));

        let empty = dir.join("empty.jpg");
        std::fs::write(&empty, b"").unwrap();
        assert!(read_bounded_image(&empty).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Identical cover bytes under two track ids (a CUE album) produce two
    /// thumbnail files from one decode: the second save copies the first.
    #[test]
    fn identical_covers_are_thumbnailed_once_and_copied() {
        let dir = temp_dir("dedupe");
        let manager = ArtworkManager::new(&dir);
        let first = TrackId::new();
        let second = TrackId::new();
        let cover = png_of(300, 300);

        let p1 = manager.save_thumbnail(&first, &cover).expect("first save");
        let p2 = manager
            .save_thumbnail(&second, &cover)
            .expect("second save");
        assert_ne!(p1, p2);
        assert_eq!(
            std::fs::read(&p1).unwrap(),
            std::fs::read(&p2).unwrap(),
            "the copy carries the already-produced thumbnail"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_derived_cached_thumbnails_are_detected_without_touching_track_art() {
        let dir = temp_dir("folder-derived");
        let album = dir.join("album");
        let cache = dir.join("cache");
        std::fs::create_dir_all(&album).unwrap();
        let cover_bytes = png_of(8, 8);
        std::fs::write(album.join("cover.png"), &cover_bytes).unwrap();
        let song = album.join("track.mp3");
        let manager = ArtworkManager::new(&cache);
        let id = TrackId::new();

        manager.save_thumbnail(&id, &cover_bytes).unwrap();
        assert!(manager.cached_thumbnail_matches_folder_artwork(&id, &song));

        manager.save_thumbnail(&id, &png_of(300, 300)).unwrap();
        assert!(!manager.cached_thumbnail_matches_folder_artwork(&id, &song));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_png_thumbnail_is_detected_and_cleared_on_resave() {
        let dir = temp_dir("legacy");
        let manager = ArtworkManager::new(&dir);
        let id = TrackId::new();

        let legacy_png = dir.join(format!("{}.png", id));
        std::fs::write(&legacy_png, png_of(100, 100)).unwrap();
        assert!(manager.has_artwork(&id, &PathBuf::from("/nonexistent")));
        assert_eq!(manager.get_cached_thumbnail_path(&id), legacy_png);

        let wide = png_of(200, 200);
        let new_path = manager.save_thumbnail(&id, &wide).unwrap();
        assert!(new_path.ends_with(format!("{}.jpg", id)));
        assert!(!legacy_png.exists(), "legacy png is replaced");
        assert_eq!(manager.get_cached_thumbnail_path(&id), new_path);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
