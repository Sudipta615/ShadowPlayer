//! Headless mode: transport and control socket with no window.

use std::path::PathBuf;
use std::sync::Arc;

use audio_session::AudioSession;
use database::{Database, TrackRepo};
use log::info;
use ui::services::{ControlService, MprisSnapshot};

/// Run the transport without creating a window.
///
/// The loopback control service, when this process owns it, keeps accepting
/// `state`, transport, seek and volume commands. `--play` seeds the engine
/// queue; with no paths the process still runs as a server until a remote
/// `quit` (or the process is stopped).
pub(super) fn run_headless(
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

    let mut volume = session.volume();
    loop {
        let mut quit = false;
        if let Some(control) = &control_service {
            while let Some(command) = control.try_recv() {
                let outcome = ui::services::transport::apply_mpris_command(
                    command,
                    &mut ui::services::transport::TransportHost {
                        session: session.as_ref(),
                        volume,
                        coordinator: None,
                    },
                );
                if let Some(target) = outcome.volume {
                    volume = target;
                }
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
