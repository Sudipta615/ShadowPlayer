// A windowed subsystem binary on Windows: launching the app from the
// Explorer does not flash a console window.
//
// This is a *crate-level* attribute, so it has to be at the top of the crate
// root — putting it on `main` compiles, warns, and does nothing, which is
// worse than not having it. The log still goes to the file in the data
// directory (see `TeeLog`), so a launch with no console loses nothing.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod instance;

use std::path::PathBuf;
use std::sync::Arc;

use instance::{InstanceLock, LockOutcome};

use audio_session::AudioSession;
use database::{Database, QueueRepo, ScrobbleRepo, SettingsRepo, TrackRepo};
use eframe::egui::Vec2;
use log::info;
use ui::layout::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};
use ui::services::{ControlService, MprisSnapshot};
use ui::ShadowPlayerApp;

/// One-time removal of the development demo library that older builds seeded
/// into the database and data directory. Only tracks living under the demo
/// folder are touched, so real imported music is never affected.
/// Apply a staged library restore, if one is waiting.
///
/// Settings → Library → Restore stages the chosen backup next to the
/// live database (see `database::stage_restore`); the swap can only
/// happen here, before any connection opens the library, because
/// replacing a live WAL database under a running app would corrupt
/// both sides. The previous database is kept as
/// `library.db.pre-restore-<ts>` (with its WAL), so a bad restore is
/// itself recoverable by renaming it back. A staged file that fails
/// validation is quarantined, never swapped in.
fn apply_pending_restore(db_path: &std::path::Path) {
    let pending = database::pending_restore_path(db_path);
    if !pending.exists() {
        return;
    }
    if let Err(e) = database::validate_backup_file(&pending) {
        let ts = unix_now_secs();
        let quarantine = sibling_with_suffix(&pending, &format!(".invalid-{ts}"));
        rename_best_effort(&pending, &quarantine);
        log::warn!(
            "Staged restore {} rejected ({e}); quarantined as {}",
            pending.display(),
            quarantine.display()
        );
        return;
    }

    let ts = unix_now_secs();
    let mut kept: Option<PathBuf> = None;
    if db_path.exists() {
        let keep = sibling_with_suffix(db_path, &format!(".pre-restore-{ts}"));
        if let Err(e) = std::fs::rename(db_path, &keep) {
            log::warn!(
                "Could not set aside the current library ({e}); \
                 leaving the staged restore for the next launch"
            );
            return;
        }
        // The WAL/SHM belong to the database just set aside. Leaving them
        // in place would replay the old database's frames into the
        // restored one, so they move (or, for SHM, go) with it.
        for suffix in ["-wal", "-shm"] {
            let side = sibling_with_suffix(db_path, suffix);
            if side.exists() {
                let dest = sibling_with_suffix(&keep, suffix);
                if std::fs::rename(&side, &dest).is_err() {
                    let _ = std::fs::remove_file(&side);
                }
            }
        }
        kept = Some(keep);
    }

    match std::fs::rename(&pending, db_path) {
        Ok(()) => {
            let kept_msg = kept
                .as_ref()
                .map(|p| format!(" previous database kept as {}", p.display()))
                .unwrap_or_default();
            info!("Restored the library database from the staged backup;{kept_msg}");
        }
        Err(e) => {
            log::warn!("Could not install the staged restore ({e})");
            if let Some(keep) = &kept {
                let _ = std::fs::rename(keep, db_path);
            }
        }
    }
}

fn sibling_with_suffix(path: &std::path::Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn rename_best_effort(from: &std::path::Path, to: &std::path::Path) {
    if let Err(e) = std::fs::rename(from, to) {
        log::warn!("Could not quarantine {}: {e}", from.display());
    }
}

fn unix_now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn purge_legacy_demo_data(db: &Database, data_dir: &std::path::Path) {
    const KEY: &str = "legacy_demo_data_purged_v1";

    let settings = SettingsRepo::new(db.clone());
    if matches!(settings.get_value(KEY), Ok(Some(_))) {
        return;
    }

    let demo_dir = data_dir.join("demo_sample_music");

    match TrackRepo::new(db.clone()).delete_by_path_prefix(&demo_dir) {
        Ok(n) if n > 0 => info!("Removed {} legacy demo track(s)", n),
        Err(e) => log::warn!("Could not purge legacy demo tracks: {}", e),
        _ => {}
    }
    if let Err(e) = QueueRepo::new(db.clone()).purge_path_prefix(&demo_dir) {
        log::warn!("Could not purge legacy demo queue entries: {e}");
    }

    if demo_dir.exists() {
        match std::fs::remove_dir_all(&demo_dir) {
            Ok(()) => info!("Removed legacy demo media directory"),
            Err(e) => log::warn!("Could not remove demo media directory: {}", e),
        }
    }

    // Record that the purge ran, so later launches do not repeat it. Failing
    // to record it only means trying again next time.
    if let Err(e) = settings.set_value(KEY, "1") {
        log::warn!("Could not record the legacy demo purge: {e}");
    }
}

/// Remove synthetic rows written by the screenshot/evaluation fixtures.
///
/// These rows describe `/eval/track_*.flac` and `/eval/scrobble_*.flac`
/// files that never existed. They were written straight through
/// `TrackRepo` by older eval builds, so a screenshot run against the
/// real profile left unplayable songs in the library. The purge runs
/// once (recorded like the demo purge): running it on every launch
/// would keep deleting rows under `/eval` — including a real library a
/// user mounted there. The prefixes stay narrowed to the exact fixture
/// shapes the eval hooks write, never the whole `/eval` tree.
fn purge_eval_fixture_data(db: &Database) {
    const KEY: &str = "eval_fixture_data_purged_v1";

    let settings = SettingsRepo::new(db.clone());
    if matches!(settings.get_value(KEY), Ok(Some(_))) {
        return;
    }

    // Select by fixture file shape, not by raw path prefix: the LIKE
    // prefix helper appends a separator (directory semantics), which
    // cannot express "track_*" file names, and a blanket /eval purge
    // would also take a real library mounted there.
    let tracks = TrackRepo::new(db.clone());
    let fixture_ids: Vec<domain::ids::TrackId> =
        match tracks.list_paths_under_prefix(std::path::Path::new("/eval")) {
            Ok(pairs) => pairs
                .into_iter()
                .filter(|(_, p)| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("track_") || n.starts_with("scrobble_"))
                })
                .map(|(id, _)| id)
                .collect(),
            Err(e) => {
                log::warn!("Could not list evaluation fixture tracks: {e}");
                Vec::new()
            }
        };

    if !fixture_ids.is_empty() {
        // Queue entries first (mirroring the old order), then scrobbles,
        // then the tracks themselves.
        let queue = QueueRepo::new(db.clone());
        match queue.load_queue() {
            Ok(loaded) => {
                let keep: Vec<domain::ids::TrackId> = loaded
                    .iter()
                    .map(|t| t.id)
                    .filter(|id| !fixture_ids.contains(id))
                    .collect();
                if keep.len() != loaded.len() {
                    if let Err(e) = queue.save_queue(&keep) {
                        log::warn!("Could not purge evaluation queue entries: {e}");
                    }
                }
            }
            Err(e) => log::warn!("Could not read the queue to purge fixtures: {e}"),
        }

        let scrobbles = ScrobbleRepo::new(db.clone());
        for id in &fixture_ids {
            if let Err(e) = scrobbles.delete_by_track_id(id) {
                log::warn!("Could not purge evaluation scrobbles: {e}");
            }
        }

        let mut removed = 0usize;
        for id in &fixture_ids {
            match tracks.delete(id) {
                Ok(()) => removed += 1,
                Err(e) => log::warn!("Could not purge evaluation fixture track: {e}"),
            }
        }
        if removed > 0 {
            info!("Removed {removed} evaluation fixture track(s)");
        }
    }

    if let Err(e) = settings.set_value(KEY, "1") {
        log::warn!("Could not record the evaluation fixture purge: {e}");
    }
}

/// A data directory for the development evaluation hooks.
///
/// Screenshot runs seed synthetic tracks and scrobbles. If they use the real
/// profile, those rows survive the process and appear in the user's library as
/// songs whose files do not exist. When `SHADOWPLAYER_EVAL` is set, redirect
/// the whole run to a temporary profile; the real database is never opened.
#[cfg(feature = "eval-tools")]
fn eval_mode_data_dir() -> Option<PathBuf> {
    std::env::var_os("SHADOWPLAYER_EVAL")?;
    Some(std::env::temp_dir().join("shadowplayer-eval"))
}

#[cfg(not(feature = "eval-tools"))]
fn eval_mode_data_dir() -> Option<PathBuf> {
    None
}

// The window floor lives in `ui::layout` next to the breakpoints it has to
// agree with: the old local 1080 px floor made the 720 px sidebar rail
// unreachable. The mini player has its own smaller floor.

/// The application's own icon, in the form the window manager asks for.
///
/// The PNG is committed next to `icon.svg` and generated from it by
/// `assets/make-icons.sh`. Decoding it here — rather than relying on a
/// framework helper — keeps the icon identical on every platform, including
/// the ones whose shells read the icon from the executable's resources
/// instead of the window.
fn window_icon() -> Option<eframe::egui::IconData> {
    const ICON_PNG: &[u8] = include_bytes!("../assets/icon-256.png");
    let decoded = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png).ok()?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(eframe::egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}

/// The log file's path inside the data directory.
fn log_file_path(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("shadowplayer.log")
}

/// Rotate the log at startup when it has grown past the cap: the
/// previous file becomes `shadowplayer.log.1` (replacing any older
/// backup) and the new launch starts a fresh log. Without this a
/// weeks-long headless run — append-only across launches — filled the
/// data directory without bound.
fn rotate_log_if_needed(log_path: &std::path::Path) {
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

/// Command-line options that do not need a window.
#[derive(Debug, Default, PartialEq, Eq)]
struct Cli {
    /// Run the transport and control socket with no window.
    headless: bool,
    /// Files to open, in order. The first starts playing; the rest are queued.
    play: Vec<PathBuf>,
}

/// Why parsing the command line did not produce a runnable configuration.
#[derive(Debug)]
enum CliError {
    /// `--help` was asked for; this is not an error in the invocation.
    Help(String),
    /// The arguments were not understood.
    Invalid(String),
}

impl Cli {
    fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, CliError> {
        let mut cli = Self::default();
        let mut args = args.into_iter().peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--headless" => cli.headless = true,
                "--play" => {
                    let path = args
                        .next()
                        .ok_or_else(|| CliError::Invalid("--play needs a file path".to_string()))?;
                    cli.play.push(PathBuf::from(path));
                }
                "--help" | "-h" => {
                    return Err(CliError::Help(
                        "Usage: shadowplayer [--headless] [--play PATH]…\n\
                         \n\
                         --headless   run the audio engine and loopback control socket without a window\n\
                         --play PATH  open PATH; repeat to queue more files\n"
                            .to_string(),
                    ));
                }
                other if other.starts_with("--play=") => {
                    let path = &other["--play=".len()..];
                    if path.is_empty() {
                        return Err(CliError::Invalid("--play needs a file path".to_string()));
                    }
                    cli.play.push(PathBuf::from(path));
                }
                other => {
                    return Err(CliError::Invalid(format!("unknown argument: {other}")));
                }
            }
        }
        Ok(cli)
    }
}

/// Run the transport without creating a window.
///
/// The loopback control service, when this process owns it, keeps accepting
/// `state`, transport, seek and volume commands. `--play` seeds the engine
/// queue; with no paths the process still runs as a server until a remote
/// `quit` (or the process is stopped).
fn run_headless(
    session: Arc<AudioSession>,
    db: Database,
    control_service: Option<ControlService>,
    play: Vec<PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    info!("Headless mode: no window will be created");
    if let Some(first) = play.first() {
        info!("Opening {}", first.display());
        session.open_file(first);
        for path in &play[1..] {
            info!("Queueing {}", path.display());
            session.enqueue_file(path);
        }
    }

    let tracks = TrackRepo::new(db);
    let mut last_track: Option<domain::models::Track> = None;

    loop {
        let mut quit = false;
        if let Some(control) = &control_service {
            while let Some(command) = control.try_recv() {
                let outcome = ui::services::transport::apply_mpris_command(
                    command,
                    &mut ui::services::transport::TransportHost {
                        session: session.as_ref(),
                        coordinator: None,
                    },
                );
                if outcome.quit {
                    info!("Headless mode: quit requested");
                    quit = true;
                }
            }

            // The session exposes the current file path without leaking
            // `engine::AudioSource` into this binary.
            let current_path = session.current_file_path();
            if let Some(path) = current_path.as_ref() {
                if last_track.as_ref().map(|track| &track.path) != Some(path) {
                    last_track = tracks.get_by_path(path).ok().flatten();
                }
            } else {
                last_track = None;
            }

            let snapshot = MprisSnapshot {
                loaded: current_path.is_some(),
                playing: session.is_playing(),
                title: last_track
                    .as_ref()
                    .map(|track| track.title.clone())
                    .or_else(|| {
                        current_path
                            .as_ref()
                            .and_then(|path| path.file_stem())
                            .map(|stem| stem.to_string_lossy().into_owned())
                    })
                    .unwrap_or_default(),
                artist: last_track
                    .as_ref()
                    .map(|track| track.artist.clone())
                    .unwrap_or_default(),
                album: last_track
                    .as_ref()
                    .map(|track| track.album.clone())
                    .unwrap_or_default(),
                length_secs: if session.duration_secs() > 0.0 {
                    session.duration_secs() as f64
                } else {
                    last_track
                        .as_ref()
                        .map(|track| track.duration_secs as f64)
                        .unwrap_or(0.0)
                },
                position_secs: session.position_secs_compensated() as f64,
                volume: session.volume(),
                loop_status: "None".to_string(),
                shuffle: false,
                rate: session.playback_info().speed as f64,
                art_url: None,
            };
            control.publish(snapshot);
        }
        if quit {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Ok(())
}

/// A writer that sends every log line to stderr *and* to the log file.
///
/// The file is the point: on Windows the app is built as a windowed
/// subsystem binary, so a launch from the Explorer has no console attached and
/// stderr goes nowhere. The file is where a user (or a bug report) finds out
/// what happened.
struct TeeLog {
    stderr: std::io::Stderr,
    file: Option<std::fs::File>,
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

/// The entry point.
///
/// On Windows this is a *windowed* subsystem binary (see the crate-level
/// attribute at the top of this file), so launching it from the Explorer does
/// not flash a console window. The trade-off is that a launch failure has
/// nowhere to print to, which is why the error is written to the log file in
/// the data directory and, on Windows, shown in a message box.
fn main() {
    if let Err(e) = run() {
        let message = format!("ShadowPlayer failed to start:\n\n{e}");
        log::error!("{message}");
        eprintln!("{message}");
        show_fatal_error(&message);
        std::process::exit(1);
    }
}

/// Tell the user, in the platform's own way, that the app could not start.
///
/// On Windows the log file is invisible to a user who has never opened it, so
/// a message box is the difference between "it did nothing" and an actionable
/// sentence. Everywhere else, stderr is enough.
fn show_fatal_error(message: &str) {
    #[cfg(windows)]
    {
        // `MessageBoxW` via the shell's own API, so no extra dependency is
        // needed for a dialog that is shown exactly once.
        unsafe {
            #[link(name = "user32")]
            extern "system" {
                fn MessageBoxW(
                    hwnd: isize,
                    text: *const u16,
                    caption: *const u16,
                    kind: u32,
                ) -> i32;
            }
            let wide =
                |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
            let text = wide(message);
            let caption = wide("ShadowPlayer");
            MessageBoxW(0, text.as_ptr(), caption.as_ptr(), 0x10);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = message;
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = match Cli::parse(std::env::args().skip(1)) {
        Ok(cli) => cli,
        Err(CliError::Help(message)) => {
            println!("{message}");
            return Ok(());
        }
        Err(CliError::Invalid(message)) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };

    // Resolve persistent app data directory. Evaluation mode wins over every
    // other source so a screenshot run cannot write fixtures into a real
    // library. The environment override then keeps tests and portable runs
    // off the real user profile; both the app and `shadowplayer-remote`
    // honour it.
    let data_dir = eval_mode_data_dir()
        .or_else(|| std::env::var_os("SHADOWPLAYER_DATA_DIR").map(PathBuf::from))
        .or_else(|| dirs::data_local_dir().map(|d| d.join("shadowplayer")))
        .unwrap_or_else(|| PathBuf::from("."));

    // Initialize logging: stderr plus a file in the data directory.
    {
        std::fs::create_dir_all(&data_dir).ok();
        rotate_log_if_needed(&log_file_path(&data_dir));
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_file_path(&data_dir))
            .ok();
        let tee = Box::new(TeeLog {
            stderr: std::io::stderr(),
            file,
        });
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
            .target(env_logger::Target::Pipe(tee))
            .init();
    }

    info!("Starting ShadowPlayer - Audiophile Local Desktop Music Player");
    if eval_mode_data_dir().is_some() {
        info!(
            "Evaluation mode: using isolated data directory {}",
            data_dir.display()
        );
    }

    // The data directory was resolved above, before the logger was built, so
    // the log file could live inside it.
    std::fs::create_dir_all(&data_dir)?;

    // Decide ownership before opening the database or the audio device. The
    // opt-in is a marker file precisely so this decision does not require the
    // settings database, which a second launch must not touch yet.
    let allow_multiple = ui::services::multi_instance_enabled(&data_dir);
    // Take the lock even when multiple instances are allowed. The first
    // window then owns the control socket, and a later window that starts
    // after the opt-in is turned off still sees the lock and activates that
    // owner instead of racing it as a second transport.
    let instance_lock = match InstanceLock::acquire(&data_dir)? {
        LockOutcome::Acquired(lock) => {
            info!("Single-instance lock held at {}", lock.path().display());
            Some(lock)
        }
        LockOutcome::AlreadyRunning if allow_multiple => {
            info!(
                "Multiple instances enabled; running alongside the owner without a control socket"
            );
            None
        }
        LockOutcome::AlreadyRunning => {
            info!("Another instance owns ShadowPlayer; activating it and exiting");
            ui::services::activate_existing_instance(&data_dir).map_err(|e| {
                std::io::Error::other(format!(
                    "another instance is running but did not accept activation: {e}"
                ))
            })?;
            return Ok(());
        }
    };

    let db_path = data_dir.join("library.db");
    apply_pending_restore(&db_path);
    info!("Opening database at {:?}", db_path);
    let db = Database::open(&db_path)?;

    // Strip any demo data left behind by earlier development builds, and any
    // synthetic eval fixtures that an older screenshot run wrote here.
    purge_legacy_demo_data(&db, &data_dir);
    purge_eval_fixture_data(&db);

    // The user's own settings decide the engine profile and the window size.
    // This used to force `Fidelity` on every launch — silently overriding the
    // choice saved in Settings, and quietly changing a working setup for anyone
    // whose machine cannot afford the strict preset.
    let saved_settings = SettingsRepo::new(db.clone()).load().unwrap_or_default();

    // Keep the pre-database marker in step with the persisted preference. A
    // change takes effect on the next launch, which is the only time it can be
    // honoured before the database is opened.
    if saved_settings.allow_multiple_instances != allow_multiple {
        if let Err(e) = ui::services::set_multi_instance_enabled(
            &data_dir,
            saved_settings.allow_multiple_instances,
        ) {
            log::warn!("Could not update the multi-instance marker: {e}");
        }
    }

    // The owner advertises a loopback-only control socket. A multi-instance
    // process deliberately starts none: there is one transport owner, and
    // `shadowplayer-remote` must not race two advertised endpoints.
    let control_service = if instance_lock.is_some() {
        match ui::services::ControlService::start(&data_dir) {
            Ok(service) => Some(service),
            Err(e) => {
                log::warn!("Loopback control unavailable: {e}");
                None
            }
        }
    } else {
        None
    };

    // Initialize authoritative Audio Engine session
    //
    // Both versions are printed: the player and the engine are versioned
    // separately, so the log is where you check which pair a build actually
    // carries.
    info!(
        "Version: ShadowPlayer v{} · {} v{}",
        env!("CARGO_PKG_VERSION"),
        engine::NAME,
        engine::VERSION
    );
    info!(
        "Initializing {} v{} session...",
        engine::NAME,
        engine::VERSION
    );
    let session = Arc::new(AudioSession::new()?);

    // Apply the persisted profile
    session.apply_profile(saved_settings.audio_profile);

    if cli.headless {
        return run_headless(session, db, control_service, cli.play);
    }

    // Native window options. Development screenshot runs can choose a size
    // with `SHADOWPLAYER_EVAL_SIZE=640x360`.
    let (start_w, start_h) = {
        #[cfg(feature = "eval-tools")]
        {
            std::env::var("SHADOWPLAYER_EVAL_SIZE")
                .ok()
                .and_then(|raw| {
                    let (w, h) = raw.split_once('x')?;
                    Some((w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?))
                })
                .unwrap_or((
                    saved_settings.window_width.max(MIN_WINDOW_WIDTH),
                    saved_settings.window_height.max(MIN_WINDOW_HEIGHT),
                ))
        }
        #[cfg(not(feature = "eval-tools"))]
        {
            (
                saved_settings.window_width.max(MIN_WINDOW_WIDTH),
                saved_settings.window_height.max(MIN_WINDOW_HEIGHT),
            )
        }
    };
    let native_options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("ShadowPlayer")
            .with_inner_size(Vec2::new(start_w, start_h))
            .with_min_inner_size(Vec2::new(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT))
            .with_decorations(true)
            .with_transparent(false)
            // The app's own mark, on the taskbar, in the title bar and in the
            // window manager's switcher.
            .with_icon(window_icon().unwrap_or_default()),
        ..Default::default()
    };

    let session_clone = session.clone();
    let db_clone = db.clone();
    let app_data_dir = data_dir.clone();

    eframe::run_native(
        "ShadowPlayer",
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(ShadowPlayerApp::new(
                cc,
                session_clone,
                db_clone,
                control_service,
                app_data_dir,
            )))
        }),
    )?;

    Ok(())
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

    /// A staged restore swaps in at startup, keeps the previous
    /// database beside it, and a staged invalid file is quarantined
    /// rather than swapped over a working library.
    #[test]
    fn staged_restore_swaps_in_and_invalid_is_quarantined() {
        let dir = std::env::temp_dir().join(format!("sp_restore_swap_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("library.db");

        // Live library with marker A; backup source with marker B.
        let live = Database::open(&db_path).unwrap();
        SettingsRepo::new(live.clone())
            .set_value("marker", "live")
            .unwrap();
        drop(live);
        let src_path = dir.join("backup.db");
        let src = Database::open(&src_path).unwrap();
        SettingsRepo::new(src.clone())
            .set_value("marker", "backup")
            .unwrap();
        src.backup_to(src_path.with_extension("copy.db")).unwrap();
        drop(src);
        let backup_copy = src_path.with_extension("copy.db");

        database::stage_restore(&db_path, &backup_copy).unwrap();
        apply_pending_restore(&db_path);

        let restored = Database::open(&db_path).unwrap();
        assert_eq!(
            SettingsRepo::new(restored.clone())
                .get_value("marker")
                .unwrap(),
            Some("backup".to_string())
        );
        drop(restored);
        let kept: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".pre-restore-") && !n.contains("-wal") && !n.contains("-shm"))
            .collect();
        assert_eq!(kept.len(), 1, "previous database kept: {kept:?}");

        // An invalid staged file must not replace the working library.
        let pending = database::pending_restore_path(&db_path);
        std::fs::write(&pending, b"not a database").unwrap();
        apply_pending_restore(&db_path);
        let still = Database::open(&db_path).unwrap();
        assert_eq!(
            SettingsRepo::new(still).get_value("marker").unwrap(),
            Some("backup".to_string())
        );
        assert!(!pending.exists(), "invalid staged file quarantined");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_cli_understands_headless_and_repeated_play() {
        let cli = Cli::parse(
            [
                "--headless",
                "--play",
                "/music/a.flac",
                "--play=/music/b.flac",
            ]
            .into_iter()
            .map(String::from),
        )
        .unwrap();
        assert!(cli.headless);
        assert_eq!(
            cli.play,
            vec![
                PathBuf::from("/music/a.flac"),
                PathBuf::from("/music/b.flac")
            ]
        );
    }

    #[test]
    fn the_cli_refuses_a_play_without_a_path() {
        assert!(Cli::parse(["--play"].into_iter().map(String::from)).is_err());
    }

    #[test]
    fn the_cli_refuses_unknown_arguments() {
        assert!(Cli::parse(["--windowed"].into_iter().map(String::from)).is_err());
    }

    fn sample_track(id: domain::ids::TrackId, path: &std::path::Path) -> domain::models::Track {
        domain::models::Track {
            id,
            path: path.to_path_buf(),
            title: "Song".to_string(),
            artist: "Artist".to_string(),
            album: "Album".to_string(),
            genre: None,
            year: None,
            track_number: None,
            disc_number: None,
            duration_secs: 60.0,
            bpm: None,
            sample_rate: 44_100,
            channels: 2,
            format: "FLAC".to_string(),
            bitrate_kbps: None,
            bit_depth: None,
            is_lossless: true,
            replaygain_track_db: None,
            replaygain_track_peak: None,
            replaygain_album_db: None,
            replaygain_album_peak: None,
            r128_loudness_lufs: None,
            file_size_bytes: 1_000,
            mtime_unix_secs: 1_700_000_000,
            mtime_nanos: 0,
            content_hash: None,
            file_id: None,
            is_favorite: false,
            rating: 0,
            has_lyrics: false,
            play_count: 0,
            skip_count: 0,
            last_played_at: None,
            added_at: 1_700_000_000,
        }
    }

    /// The purge removes what it claims to remove and nothing else: only rows
    /// under the demo directory, and it runs once.
    #[test]
    fn the_legacy_demo_purge_removes_only_the_demo_library() {
        let data_dir = std::env::temp_dir().join(format!(
            "sp_app_purge_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let demo_dir = data_dir.join("demo_sample_music");
        std::fs::create_dir_all(&demo_dir).unwrap();
        std::fs::write(demo_dir.join("demo.flac"), b"demo").unwrap();

        let db = Database::in_memory().unwrap();
        let tracks = TrackRepo::new(db.clone());
        let demo_id = domain::ids::TrackId::new();
        tracks
            .upsert(&sample_track(demo_id, &demo_dir.join("demo.flac")))
            .unwrap();
        let real_id = domain::ids::TrackId::new();
        let real_path = data_dir.join("my music").join("real.flac");
        std::fs::create_dir_all(real_path.parent().unwrap()).unwrap();
        tracks.upsert(&sample_track(real_id, &real_path)).unwrap();

        purge_legacy_demo_data(&db, &data_dir);

        assert!(
            tracks.get_by_id(&demo_id).unwrap().is_none(),
            "demo row gone"
        );
        assert!(
            tracks.get_by_id(&real_id).unwrap().is_some(),
            "real row kept"
        );
        assert!(!demo_dir.exists(), "demo directory removed");

        // A second run is a no-op rather than a second attempt.
        purge_legacy_demo_data(&db, &data_dir);
        assert!(tracks.get_by_id(&real_id).unwrap().is_some());

        let _ = std::fs::remove_dir_all(&data_dir);
    }

    /// The eval purge removes the unplayable fixture rows and everything that
    /// pointed at them, while leaving real imports and their history alone.
    #[test]
    fn the_eval_purge_removes_fixture_tracks_queue_and_scrobbles_only() {
        let db = Database::in_memory().unwrap();
        let tracks = TrackRepo::new(db.clone());
        let queue = QueueRepo::new(db.clone());
        let scrobbles = ScrobbleRepo::new(db.clone());

        let eval_id = domain::ids::TrackId::new();
        let eval = sample_track(eval_id, std::path::Path::new("/eval/track_0.flac"));
        let real_id = domain::ids::TrackId::new();
        let real = sample_track(real_id, std::path::Path::new("/music/real.flac"));
        for track in [&eval, &real] {
            tracks.upsert(track).unwrap();
            scrobbles.record_at(track, 1_700_000_000, 90.0).unwrap();
        }
        queue.save_queue(&[eval_id, real_id]).unwrap();

        purge_eval_fixture_data(&db);

        assert!(
            tracks.get_by_id(&eval_id).unwrap().is_none(),
            "fixture row removed"
        );
        assert!(
            tracks.get_by_id(&real_id).unwrap().is_some(),
            "real row kept"
        );
        let queued: Vec<_> = queue
            .load_queue()
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(queued, vec![real_id], "only the real queue entry survives");

        let history = scrobbles.list_all().unwrap();
        assert_eq!(history.len(), 1, "only the real scrobble survives");
        assert_eq!(history[0].track_id, Some(real_id));

        // The purge is safe to repeat; the second pass finds nothing.
        purge_eval_fixture_data(&db);
        assert!(tracks.get_by_id(&real_id).unwrap().is_some());
    }
}
