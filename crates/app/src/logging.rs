//! Log file location, startup rotation, and the stderr/file tee logger.

use std::path::PathBuf;

use crate::restore::sibling_with_suffix;

/// The log file's path inside the data directory.
pub(super) fn log_file_path(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("shadowplayer.log")
}

/// Rotate the log at startup when it has grown past the cap: the
/// previous file becomes `shadowplayer.log.1` (replacing any older
/// backup) and the new launch starts a fresh log. Without this a
/// weeks-long headless run — append-only across launches — filled the
/// data directory without bound.
pub(super) fn rotate_log_if_needed(log_path: &std::path::Path) {
    const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
    let Ok(meta) = std::fs::metadata(log_path) else {
        return;
    };
    if meta.len() <= MAX_LOG_BYTES {
        return;
    }
    let backup = sibling_with_suffix(log_path, ".1");
    let _ = std::fs::remove_file(&backup);
    let _ = std::fs::rename(log_path, &backup);
}

/// A writer that sends every log line to stderr *and* to the log file.
///
/// The file is the point: on Windows the app is built as a windowed
/// subsystem binary, so a launch from the Explorer has no console attached and
/// stderr goes nowhere. The file is where a user (or a bug report) finds out
/// what happened.
pub(super) struct TeeLog {
    pub(super) stderr: std::io::Stderr,
    pub(super) file: Option<std::fs::File>,
}

impl std::io::Write for TeeLog {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.stderr.write(buf)?;
        if let Some(file) = self.file.as_mut() {
            // A failing log file must never take the app down.
            let _ = file.write_all(buf);
            let _ = file.flush();
        }
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.stderr.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An oversized log rotates to `.1` at startup; a small one is
    /// left untouched for the append.
    #[test]
    fn oversized_logs_rotate_at_startup() {
        let dir = std::env::temp_dir().join(format!("sp_log_rotate_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("shadowplayer.log");

        std::fs::write(&log, b"small").unwrap();
        rotate_log_if_needed(&log);
        assert!(log.exists());
        assert!(!sibling_with_suffix(&log, ".1").exists());

        let big = std::fs::File::create(&log).unwrap();
        big.set_len(5 * 1024 * 1024 + 1).unwrap();
        drop(big);
        rotate_log_if_needed(&log);
        assert!(!log.exists(), "rotated away");
        assert_eq!(
            std::fs::metadata(sibling_with_suffix(&log, ".1"))
                .unwrap()
                .len(),
            5 * 1024 * 1024 + 1
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
