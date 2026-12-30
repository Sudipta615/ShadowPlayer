// A windowed subsystem binary on Windows: launching the app from the
// Explorer does not flash a console window.
//
// This is a *crate-level* attribute, so it has to be at the top of the crate
// root — putting it on `main` compiles, warns, and does nothing, which is
// worse than not having it. The log still goes to the file in the data
// directory (see `logging::TeeLog`), so a launch with no console loses nothing.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod cli;
#[cfg(target_os = "linux")]
mod desktop_entry;
mod headless;
mod instance;
mod logging;
mod restore;

use std::path::PathBuf;
use std::sync::Arc;

use audio_session::AudioSession;
use cli::{Cli, CliError};
use database::{Database, SettingsRepo};
use eframe::egui::Vec2;
use headless::run_headless;
use instance::{InstanceLock, LockOutcome};
use log::info;
use logging::{log_file_path, rotate_log_if_needed, TeeLog};
use restore::{
    eval_mode_data_dir, open_library_lease, purge_eval_fixture_data, purge_legacy_demo_data,
};
use ui::layout::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};
use ui::ShadowPlayerApp;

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
    let cli = match Cli::parse(std::env::args_os().skip(1)) {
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

    #[cfg(target_os = "linux")]
    if let Some(registration) = cli.registration {
        desktop_entry::register(registration)?;
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    if !cli.headless
        && std::env::var_os("SHADOWPLAYER_EVAL").is_none()
        && std::env::var_os("SHADOWPLAYER_DATA_DIR").is_none()
    {
        if let Err(e) = desktop_entry::register(desktop_entry::Registration::Launch) {
            eprintln!("Could not register ShadowPlayer in Open With: {e}");
        }
    }
    let files = cli
        .play
        .iter()
        .map(std::path::absolute)
        .collect::<std::io::Result<Vec<_>>>()?;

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
        LockOutcome::AlreadyRunning if allow_multiple && files.is_empty() => {
            info!(
                "Multiple instances enabled; running alongside the owner without a control socket"
            );
            None
        }
        LockOutcome::AlreadyRunning => {
            info!("Another instance owns ShadowPlayer; activating it and exiting");
            ui::services::open_in_existing_instance(&data_dir, &files).map_err(|e| {
                std::io::Error::other(format!(
                    "another instance is running but did not accept activation: {e}"
                ))
            })?;
            return Ok(());
        }
    };

    let db_path = data_dir.join("library.db");
    let _library_lease = open_library_lease(&db_path)?;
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
    let repo = SettingsRepo::new(db.clone());
    if let Err(e) = ui::app::apply_pending_profile(&repo) {
        log::warn!("Could not apply settings profile: {e}");
    }
    let saved_settings = repo.load().unwrap_or_default();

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
    // The engine persists its first DSP snapshot as soon as playback starts.
    // Create its separate data directory here, before the audio thread starts.
    if let Some(path) = audio_session::engine::engine::dsp_persistence::default_dsp_state_path() {
        if let Some(parent) = path.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                log::warn!("Could not prepare the DSP settings directory: {e}");
            }
        }
    }
    let session = Arc::new(AudioSession::new()?);

    // Apply the persisted profile
    session.apply_profile(saved_settings.audio_profile);

    if cli.headless {
        return run_headless(session, db, control_service, files);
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
            .with_app_id("shadowplayer")
            .with_inner_size(Vec2::new(start_w, start_h))
            .with_min_inner_size(Vec2::new(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT))
            .with_decorations(!cfg!(target_os = "linux"))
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
            let mut app =
                ShadowPlayerApp::new(cc, session_clone, db_clone, control_service, app_data_dir);
            app.open_files(&cc.egui_ctx, files);
            Ok(Box::new(app))
        }),
    )?;

    Ok(())
}
