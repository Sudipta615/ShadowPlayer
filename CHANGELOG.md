# Changelog

All notable changes to **ShadowPlayer** are documented in this file.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.54.1] - 2027-01-01

*Released with audio-engine 1.18.10.*

### Security
- Update `zbus` to 5.19.3 and 6.12.0 and `zvariant` to 5.15.3. These versions address D-Bus issues that could disconnect desktop controls, cause hangs or crashes, or consume excessive memory (RUSTSEC-2026-0724, RUSTSEC-2026-0740, RUSTSEC-2026-0741 and RUSTSEC-2026-0752).

### Fixed
- Limit how long Linux packaging waits for system dependencies so stalled downloads can retry. Rolling builds now require the supply-chain and Opus conformance checks to pass.

## [0.54.0] - 2026-12-31

*Released with audio-engine 1.18.9.*

### Added
- Choose a lyrics file in the Lyrics tab. ShadowPlayer remembers the selection for each track. Use **Reload** to read edits or **Use auto** to return to automatic detection.

### Changed
- Speed up searches in large libraries while preserving Unicode matches, field filters and result ordering.
- Reduce Opus decoding time and keep audio device scans off the playback thread.

### Fixed
- Prevent a crash when pressing Esc to close the equalizer. Handle keyboard shortcuts and dropped files after releasing the UI input lock.
- Find matching `.lrc`, `.txt` and `_private` lyrics files beside a track, fall back to embedded lyrics when files are blank, and follow synced lines after seeking or switching tracks.
- Correct CELT energy decoding and unwanted noise in transient frames. The Opus decoder now passes all 12 RFC 8251 test vectors. Include short silence packets when calculating duration and trimming playback.
- Account for decoding time when scheduling playback and let ALSA recover buffer underruns without unnecessary stream restarts.
- Validate backups before replacing the library and defer restoration while another instance is using it. Preserve native file paths at startup.
- Keep smart playlist selections stable across refreshes and remove deleted tracks from saved snapshots.
- Reject invalid remote commands and apply rapid volume adjustments in order.

## [0.53.1] - 2026-12-28

*Released with audio-engine 1.18.8.*

### Fixed
- On Linux, Open With now tries the most recently launched copy of ShadowPlayer first and falls back to another installed copy if needed. The AppImage, Debian package and tarball share one entry.
- Playing a search result with Enter or a double-click now uses the displayed results. Playback no longer returns to a preloaded song from the previous queue while showing the wrong artwork.
- Removing an upcoming song cancels its prepared transition, even during a crossfade. Library removals also update the saved queue and shuffle order. Playlist edits update the queue started from that playlist.
- Tracks removed from the library stay out after restart and automatic folder scans. Add a file again or manually rescan its folder to restore it.

## [0.53.0] - 2026-12-23

*Released with audio-engine 1.18.7.*

### Added
- Open a selection of local music files in the desktop player, including an existing window. The first track plays and the rest enter the queue.
- Register the Linux AppImage in Open With on launch and provide themed title bars on Wayland and X11.

### Fixed
- Keep Now Playing and listening progress intact after Clear Queue. Cancel prepared transitions and stop at the end of the current track.
- Restore library scroll after searching and schedule a save whenever the sort field or direction changes.
- Separate track numbers from artwork, remove the overlapping playback bars, and simplify the empty queue.
- Use host Wayland libraries in the AppImage to stay compatible with the installed graphics stack.

## [0.52.3] - 2026-12-23

*Released with audio-engine 1.18.6.*

### Fixed
- Prevent crashes when typing on Linux X11 by using matching system keyboard libraries in the AppImage.
- Keep song title searches on UTF-8 character boundaries for multilingual queries.
- Include the PipeWire playback fix from the 0.52.2 draft and exclude the checksum manifest from its own file list.

## [0.52.2] - 2026-12-23

*Released with audio-engine 1.18.6.*

### Fixed
- Use the host ALSA library in the Linux AppImage so newer PipeWire plugins can open the playback device.

## [0.52.1] - 2026-12-21

*Released with audio-engine 1.18.6.*

### Changed
- Small Bass Shelf boosts add more deep bass and kick punch. Dynamic Bass limiting now makes room for the kick earlier on loud tracks.
- With a positive Bass Shelf setting, Master Preamp adjusts bass slightly more than the rest of the mix in both directions.

## [0.52.0] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Added
- Include named EQ library curves in portable profiles and merge them atomically without duplicating identical entries.

## [0.51.9] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Apply imported profiles before initializing window dimensions and the startup audio profile.

## [0.51.8] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Create the audio engine settings folder before the first DSP snapshot on fresh installations.

## [0.51.7] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Clarify the required conversion destination and space the settings toolbar controls.

## [0.51.6] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Fit the smart playlist rule list to its contents and avoid showing errors on a fresh draft.

## [0.51.5] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Handle a missing settings review without panicking when applying a profile.

## [0.51.4] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Show a pending settings import until restart, allow cancellation and verify one-time activation after autosave.

## [0.51.3] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Keep an executable recovery copy when replacing portable Linux and AppImage installations.

## [0.51.2] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Cache remaining queue duration across repaints and cursor changes and invalidate the cache when tracks change.

## [0.51.1] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Keep separate undo and redo history for each graphic EQ comparison and treat one drag as one edit.

## [0.51.0] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Added
- Share portable player profiles with theme, DSP, EQ, presets and interface preferences, import review and restore on restart.

## [0.50.0] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Added
- Show individual files in a virtualized conversion queue, support removal, flag overwrite and require a destination.

## [0.49.0] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Added
- Split EQ Filters into focused crossfeed, correction and speaker sections with quick mix levels and compact file controls.

## [0.48.0] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Added
- Add filename parsing, field cleanup, change previews, reset and numeric validation to the song editor.

## [0.47.0] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Added
- Show live audio buffer, timing, underrun and peak diagnostics with troubleshooting and report copying.

## [0.46.0] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Added
- Verify duplicate candidates byte for byte in the background and let listeners protect a preferred copy.

## [0.45.0] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Added
- Start smart playlists from editable rule templates and duplicate saved playlists without changing the original.

## [0.44.3] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Remove track waveform decoding and worker polling while keeping the artificial waveform and seeking.

## [0.44.2] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Center Help headings and tab labels, keep search and topics visible, simplify the overview and link directly to feedback on GitHub.

## [0.44.1] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Fit genre tiles to the available space, provide full names on hover and group tracks with missing genre tags under Untagged.

## [0.44.0] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Added
- Add explicit Download and Install alongside verified downloads, with package-aware Linux installation and native installer handoff on Windows and macOS.

## [0.43.5] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Give lane gain and pan distinct responsive rows and reserve room for values so the mixer and following cards stay inside Settings.

## [0.43.4] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Keep theme selection in Themes and Appearance and remove the duplicate Library card.

## [0.43.3] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Remove the duplicate track details dropdown from the queue while keeping properties accessible from Now Playing.

## [0.43.2] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Restore the decorative Now Playing waveform while idle or waiting for real track peaks and disable seeking until duration is known.

## [0.43.1] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Fixed
- Fit hover and focus outlines to visible player buttons while preserving their larger click targets and themed play button shape.

## [0.43.0] - 2026-12-21

*Released with audio-engine 1.18.5.*

### Added
- Show actual negotiated output and source details in the signal path, distinguish unverified processing and suppress inactive diagnostics when idle.

## [0.42.0] - 2026-12-20

*Released with audio-engine 1.18.5.*

### Added
- Show the stereo spread on the room radar, support click and keyboard positioning and isolate canvas arrow keys from playback shortcuts.

## [0.41.0] - 2026-12-20

*Released with audio-engine 1.18.5.*

### Added
- Compare graphic EQ gain curves with A/B controls, connect slider gains visually and keep curve undo scoped to the current layout.

## [0.40.0] - 2026-12-20

*Released with audio-engine 1.18.5.*

### Added
- Open every settings category directly from navigation or search and improve compact navigation and section label contrast.

## [0.39.0] - 2026-12-20

*Released with audio-engine 1.18.5.*

### Added
- Resize the queue and lyrics drawer, search from an empty queue, inspect track details and listening history, and exclude the current song from Up Next.

## [0.38.0] - 2026-12-20

*Released with audio-engine 1.18.5.*

### Added
- Add responsive Compact, Standard and Expanded player sizes under Appearance and open full-screen playback from the artwork.

## [0.37.16] - 2026-12-20

*Released with audio-engine 1.18.5.*

### Fixed
- Show listening guidance while idle and hide unavailable track actions, seek controls and placeholder waveform data.

## [0.37.15] - 2026-12-20

*Released with audio-engine 1.18.5.*

### Fixed
- Improve contrast for song headers and playback metadata, widen long timestamps and show hover and keyboard focus on player controls.

## [0.37.14] - 2026-12-20

*Released with audio-engine 1.18.5.*

### Fixed
- Reserve space for standalone volume below the library, settings and narrow queue overlay.

## [0.37.13] - 2026-12-20

*Released with audio-engine 1.18.5.*

### Fixed
- Show the prepared stereo HRTF rate, effective filter length and tier limit, including analytic and dataset-limited rendering.

## [0.37.12] - 2026-12-20

*Released with audio-engine 1.18.4.*

### Fixed
- Restore all five creative effects in named DSP chains and expose individual effect overrides per track.

## [0.37.11] - 2026-12-20

*Released with audio-engine 1.18.4.*

### Fixed
- Validate HRTF switches before applying them, report failures and display the active head model.

## [0.37.10] - 2026-12-20

*Released with audio-engine 1.18.3.*

### Fixed
- Respect correction bypass on restore, unload stale filters on replacement failure and keep draft paths separate.

## [0.37.9] - 2026-12-20

*Released with audio-engine 1.18.2.*

### Fixed
- Report the analytic spherical head model used by default and initialize it at the session sample rate.

## [0.37.8] - 2026-12-20

*Released with audio-engine 1.18.1.*

### Fixed
- Save settings in one background transaction, retry failed writes and flush the latest edits on exit.

## [0.37.7] - 2026-12-20

*Released with audio-engine 1.18.1.*

### Fixed
- Confirm bypass before disabling software volume, avoid forcing hardware gain to maximum and preserve the listening profile across restarts.

## [0.37.6] - 2026-12-20

*Released with audio-engine 1.18.1.*

### Fixed
- Report bit-perfect playback only after output verification and distinguish requested bypass in Settings.

## [0.37.5] - 2026-12-20

*Released with audio-engine 1.18.0.*

### Fixed
- Restore the DSP chain when toggling Pure Direct off on unverified output.

## [0.37.4] - 2026-12-16

*Released with audio-engine 1.18.0. The player and the engine are versioned
separately and released together; the startup log prints both.*

### Fixed
- **macOS release runners.** Moved the `aarch64-apple-darwin` leg in
  `.github/workflows/dist.yml` onto `macos-15-intel` alongside
  `x86_64-apple-darwin` (two parallel single-target legs) so releases no longer
  stall waiting for capacity-exhausted macOS arm64 runners.
- **Engine underrun test race.** Polled for starvation events and stopped
  `NullOutput` before checking counter reset in
  `crates/engine/tests/underrun_declick.rs`
  (`a_starved_output_produces_silence_and_a_counter`).

## [0.37.3] - 2026-12-16

*Released with audio-engine 1.18.0. The player and the engine are versioned
separately and released together; the startup log prints both.*

### Fixed
- **macOS runner pool split & CI speed.** Split macOS distributable builds
  in `.github/workflows/dist.yml` across `macos-15` (`aarch64-apple-darwin`)
  and `macos-15-intel` (`x86_64-apple-darwin`), and checked `aarch64` + tests
  via `cargo check` in `desktop-targets` so `macOS compile` no longer blocks
  downstream jobs past the runner acquisition timeout.

## [0.37.2] - 2026-12-16

*Released with audio-engine 1.18.0. The player and the engine are versioned
separately and released together; the startup log prints both.*

### Fixed
- **CI & release workflows.** Switched macOS builds and cross-platform engine
  tests in `.github/workflows/ci.yml` and `.github/workflows/dist.yml` to
  `macos-15-intel`, restricted branch push triggers to `main` with PR
  concurrency cancellation, aligned `taiki-e/install-action` SHAs, retried
  `apt-get` installs, and ran `cargo llvm-cov` single-threaded.
- **Windows Inno Setup packaging.** Passed `MSYS_NO_PATHCONV=1` to `iscc` in
  `scripts/package-windows.sh` so `/D` macro flags are not rewritten as POSIX
  paths by Git Bash.

## [0.37.1] - 2026-12-16

*Released with audio-engine 1.18.0. The player and the engine are versioned
separately and released together; the startup log prints both.*

### Fixed
- **Release & CI workflows.** Resolved the workspace version from
  `[workspace.package]` in `.github/workflows/release.yml`, ensured pinned
  Rust toolchain targets and `llvm-tools-preview` are installed explicitly in
  `ci.yml` and `dist.yml`, and specified the `tool` input for
  `taiki-e/install-action` in `ci.yml`.
- **Engine DSP doc links.** Replaced private intra-doc links (`MonoBass`,
  `EqBand::extra_filters`) with inline code references in
  `crates/engine/src/dsp/` so documentation builds cleanly.

### Changed
- **README known limitations.** Updated the known-limitations section in
  `README.md` to reflect per-channel multichannel DSP coverage and opt-in
  talkback howl suppression (`feedback_suppression`).

## [0.37.0] - 2026-12-15

*Released with audio-engine 1.18.0. The player and the engine are versioned
separately and released together; the startup log prints both.*

### Changed
- **Multichannel DSP coverage (engine).** The EQ (including dynamic EQ),
  multiband compressor, convolution, bass enhancer, creative FX,
  time-stretch, mixer, and aux bus now carry per-channel state and run on
  every channel of a >2-channel stream in both the reference pipeline and
  the Graph 2.0 runtime (bit-identical between them, pinned by a new
  multichannel fidelity test). Balance, crossfeed, stereo enhancement,
  and the output resampler remain front-pair stages and are reported as
  such (`StageChannelSupport::StereoOnly`); the capability table, node
  metadata, and the engine README's known limitations now say exactly
  that — the previous claim that the whole filter chain was front-pair
  only no longer holds.
- **Talkback feedback suppression (engine).** `TalkbackConfig` gains an
  opt-in `feedback_suppression` flag (off by default): a Goertzel-bank
  detector watches the microphone signal for a sustained narrowband howl
  and the monitor notches that frequency and ducks its gain (up to
  −12 dB) until it clears, reported via
  `EngineSettings::talkback_suppression_active`. It is a howl suppressor,
  not an echo canceller — push-to-talk remains the intended control.
- **Matrix-FIR worker affinity (engine).** `ChannelRoutingConfig` gains
  `fir_workers_pinned`: when set, the matrix-FIR helpers are pinned to
  distinct cores if the OS allows it (a refused pin leaves them unpinned).
  This moves one boundary out of the engine's known limitations; GPU
  convolution and user-selectable block sizing remain unimplemented.
- **Accessibility hardening.** Anonymous interactive nodes were fixed (the
  right-panel Queue/Lyrics tabs, the EQ value editors, the theme editor's
  swatches and token labels), and glyph-only buttons (`×`, `↑`, `↓`) now go
  through one helper that pairs the glyph with its translated sentence.
  `docs/ACCESSIBILITY.md` records the policy, the tested guarantees and the
  known gaps.
- **Application façade decomposition (Phase 2).** `ShadowPlayerApp` no longer
  owns fourteen repository handles or seventeen service handles as individual
  fields; they live in `app::repos::Repos` and `app::services::Services`, and
  the filesystem-watching runtime is `app::watcher_hub::LibraryWatcherHub`.
  `AppState` is no longer a flat forty-five-field bag: shell, library-view,
  modal and transport state each have their own owner.
- **FFI safety audit.** Every `unsafe` block in `media-tools` (31 across CD
  ripping, transcoding and dynamic loading) now carries a `SAFETY`
  justification, and the libsndfile writer rejects a zero-channel output
  instead of dividing by it later.
- **Panic policy.** `unwrap`/`expect` are linted (`unwrap_used`,
  `expect_used`) in shipped code, with tests exempt through `clippy.toml`.
  The 29 production sites were audited and fixed, and background workers
  spawn through one documented helper instead of per-service `expect`s.
- **Workspace consolidation (Phase 0).** The player workspace now inherits
  `version`, `edition`, `license` and `rust-version` from `[workspace.package]`,
  shares internal crates and cross-crate dependencies through
  `[workspace.dependencies]`, and applies one `[workspace.lints]` policy to
  every member (`unsafe_op_in_unsafe_fn`, `dbg_macro`, `todo`,
  `unimplemented`). The repository pins Rust 1.98.1 in `rust-toolchain.toml`:
  the floor the engine workspace already declares.

## [0.36.2] - 2026-12-14

*Released with audio-engine 1.17.2. The player and the engine are versioned
separately and released together; the startup log prints both.*

### Changed
- **Background playback and foreground UI CPU optimization.**
  - Updated `audio-engine` (`1.17.2`):
    - Unrolled `TruePeakMeter`'s 4× polyphase FIR inner loop across four independent
      accumulators (AVX2/FMA and scalar) and hoisted prototype/SIMD capability lookup
      to block level via `TruePeakKernel`.
    - Added a fast stereo block limiter path (covering `Transparent`, `Safety`,
      `Mastering`, `ClipperLimiter`, and `BassSafe`) in `LookaheadLimiter::process_block`
      / `process_block_f64`.
    - Exposed block-level `GenericResampler::feed_block_f32` / `read_block_f32`,
      increased `decode_single_stream`'s `BATCH_FRAMES` to 512, routed resampled output
      through `process_final_limiter_block`, and gated `clock.advance_source` +
      `playback_info.rcu` updates behind `processed_frames > 0`.
    - Added a fast SIMD-friendly `is_finite()` pre-scan in `contain_non_finite_planes`
      and skipped redundant post-node scans on inactive `Graph2` stages.
    - Short-circuited `BiquadState::process_stereo_block` on zeroed identity bands.
    - Adapted `AudioEngine::recommended_tick_wait()` during active playback up to 25 ms
      based on ring headroom (~40 ticks/s instead of ~180–200 ticks/s), adjusted the
      tick watchdog deadline to include the deliberate `wait_budget`, and gated
      `SpatialPersistence::maybe_save` to ticks with commands or generation changes.
  - Added zero-clone `bit_perfect()`, `bit_perfect_cause()`, and `speed()` telemetry
    accessors on `EngineHandle` / `AudioSession`, and increased `shadow-engine-events`
    forwarder idle wakeup interval to 500 ms.
  - Stored cached lyrics behind `Arc<[SyncedLyricLine]>` / `Option<Arc<str>>`
    (`LyricsService::get_lyrics_shared`), switched `handle_mpris` to `session.speed()`,
    and tuned `UNFOCUSED_FRAME` (1000 ms), `ACTIVE_FRAME` (150 ms), and
    `VisualizerWidget` shimmer repaints (66 ms / ~15 fps).

## [0.36.1] - 2026-12-14

*Released with audio-engine 1.17.1. The player and the engine are versioned
separately and released together; the startup log prints both.*

### Changed
- **Foreground, background, and idle CPU optimization.**
  - Cached Zone Manager and Help (`This Build`) output device lists instead of
    probing ALSA/PipeWire/WirePlumber devices on every UI frame.
  - Stopped `ShadowPlayerApp` from running full widget layout while minimized,
    throttled unfocused playback repaints to 250 ms and minimized playback to
    1000 ms, and gated `VisualizerWidget` and `MiniPlayer` repaint requests on
    viewport visibility/focus.
  - Removed unused per-frame `meters_snapshot()` polling, gated
    `refresh_clap_summary()` to active Settings/CLAP views, deduplicated
    `MprisSnapshot` publishing and artwork URI checks, cached
    `SHADOWPLAYER_EVAL_INFO_NAME`, avoided unnecessary Settings `settings_dirty`
    writes on idle frames, and added an O(1) tail check in
    `ArtworkService::touch()`.
  - Switched the Linux `mpris-bridge` D-Bus worker from a 200 ms polling clone
    loop to `Condvar`-woken updates.
  - Updated `audio-engine` (`1.17.1`) to skip `PlaybackInfo` cloning in
    `update_endpoint_telemetry()` when no extra endpoints are configured and
    increased `DeviceMonitor` hotplug polling intervals from 1.5 s to 10 s
    (playing) / 30 s (paused/stopped).

### Fixed
- **Paused 90% CPU busy-repaint loop.** Removed the redundant `ensure_loaded()`
  + unconditional `request_repaint()` in `render_player_card` (which fired on
  every frame whenever cached track artwork was present) and skipped redundant
  same-frame repaints in `songs_table::art_for` when artwork finished decoding
  within budget.

## [0.36.0] - 2026-12-13

*Released with audio-engine 1.17.0. The player and the engine are versioned
separately and released together; the startup log prints both.*

### Added
- **Queue cursor persistence.** `PlaybackCoordinator` and `QueueRepo` now
  persist and restore the active queue index and track ID across restarts
  instead of always snapping back to slot `0`.
- **Queue context menu.** Tracks in the Queue drawer can be removed via
  right-click → **Remove**, freeing full row width for titles and artists.

### Changed
- **Thump-focused Bass Shelf & clean limiting.** Reworked the Tone Bass Shelf
  into a progressive contour centered in the 85 Hz punch zone (with 48 Hz
  sub-weight, a 330 Hz low-mid clarity scoop, and a 25 Hz subsonic guard) so
  small moves are immediately tactile and high settings hit with clean punch on
  hot-mastered tracks. `LookaheadLimiter::BassSafe` adds a 20 ms peak-hold
  envelope and smoothly slewed upper-band ceiling yield when heavy Bass Shelf
  boosts are active, keeping vocals unmuddied and distortion/IMD free.
- **Equalizer & Tone ergonomics.** Set the EQ window default width to 700 px
  and compacted the Tone tab slider cards with reduced padding and inline
  readouts. Graphic EQ now places band selection and preset/save/import/export
  controls into two side-by-side cards on one row, simplifies knob tooltips to
  the dB value only, insets the 32 Hz bar clear of the left dB labels, removes
  the floating response line, and caps vertical bar expansion with clean
  scrolling. Fixed the duplicate hover tooltip on the EQ close button.
- **Fullscreen layout & fixed-height Now Playing card.** Widened the right
  Queue/Lyrics drawer and top search bar on wider/fullscreen windows and removed
  hard height caps so Queue and Lyrics fill the available drawer height. Made
  Title, Artist, and Album on the Now Playing card strictly single-line with a
  smooth trailing-edge fade so the card height stays fixed across tracks.
- **Recently Played ordering.** Excluded `Recently Played` from global Songs
  table sorting so the most recently played track always appears at the top,
  with `play_history` tie-breaking and live refresh when plays register.
- **Tone controls that respond to small moves.** The Treble Shelf carries a
  presence fill (≈4.5 kHz) tracking its corner frequency; a flat tone stage
  remains a true pass-through. Boosted low Graphic/Parametric bands arm the
  subsonic guard, and Auto Headroom / Match Output Level keep peak protection
  honest.
- **Cleaner equalizer.** Info popups show a compact summary and wrapped
  recommendation; gain controls are hidden for filter types that ignore gain.
  EQ bypass disables every setting except the master switch.
- **Simpler queue.** Removed per-row up/down buttons in favor of
  drag-to-rearrange.
- Correct misleading EQ help, shelf copy, reset defaults, release metadata
  and dither copy. Legacy saved fields are accepted and dropped.

### Removed
- Psychoacoustic Bass Enhancer controls, persistence, session dispatch and
  saved-state restoration. Older saved Bass Enhancer settings cannot
  invisibly reactivate the removed stage.
- Rendered-but-ineffective Mid/Side card and its player/chain-preset fields.
- **Bass Punch** one-click preset.
- Separate **Tone Controls** gate; Tone shelves are available whenever EQ is on.
- **Quick Tune / Studio Pro** dual view mode; all EQ settings are available
  in the single Studio view.
- **A/B** audition slots and snapshots.
- Rendered-but-ineffective no-op controls.

## [0.35.0] - 2026-12-10

*Released with audio-engine 1.16.0. The player and the engine are versioned
separately and released together; the startup log prints both.*

### Added
- **Match Output Level for Auto Headroom.** An opt-in EQ Advanced control
  reapplies the boost reserved by Static Auto Headroom as smooth output gain,
  so a boosted curve no longer makes the whole mix quieter. Curve shape and
  user post-gain are unchanged; output protection still controls peaks.
  Requires Static Auto Headroom. The setting is exposed through Graph 2.0,
  the reference pipeline, `EngineCommand::SetEqMatchOutputLevel`,
  `AudioSession::set_eq_match_output_level`, persistence, chain presets and
  A/B restoration. Existing saved states default it off.
- **One-click Bass Punch.** The Tone tab header carries a *Bass Punch*
  button that applies the tuned 100 Hz / Q 1.10 shelf at +6 dB **and**
  enables the limiter in Dynamic Bass (`BassSafe`) mode in a single action —
  the shelf supplies the punch, the split-band limiter keeps the boost off
  the mids. It deliberately leaves the Graphic/Parametric curve and its mode
  untouched, so punch can sit on top of an existing AutoEQ curve, and the
  button only renders selected while that exact shelf + limiter state holds.
- **Bass Enhancer.** The engine's psychoacoustic *missing fundamental*
  stage is now wired into the live chain. Sub-bass is split with a
  Linkwitz-Riley 4th-order crossover, rumble below the subsonic cut is
  removed, aligned 2nd/3rd harmonics are generated and bandpassed into
  80–140 Hz, and original sub passthrough, harmonic level, drive,
  crossover and subsonic cut are adjustable. It sits after Stereo and
  before Creative FX / timestretch, matching the reference pipeline
  (bit-exact Graph 2.0 ↔ pipeline), reports an active stage, releases
  bit-perfect while on, and is **off by default**. EQ panel (Tone tab)
  exposes a toggle plus five sliders; settings persist
  (`eq_settings` schema v3, v0/v1/v2 migrate with the enhancer disabled
  and factory values); the complete configuration is restored at startup
  and re-pushed with chain restores. Engine command `SetBassEnhancer`,
  `AudioSession::set_bass_enhancer`, Graph 2.0 `set_bass_enhancer`.
  Non-finite inputs are rejected; values are clamped to the ranges the
  DSP enforces. In low-power mode the stage starts disabled.

### Changed
- **The bass tone shelf boosts punch instead of mud.** Its factory corner
  moved **80 → 100 Hz** and its slope **0.85 → 1.10** (Q), in the engine
  defaults, `ToneConfig`, the panel state, chain presets, the reset action and
  the slider labels. At a +12 dB setting the shelf now delivers **+10 dB at
  80 Hz and +6 dB at 100 Hz** (previously +6.0 and +3.1), returns to **0 dB by
  150 Hz** instead of still carrying +1.3 dB at 120 Hz and trailing to 250 Hz,
  and dips ≈1 dB around 200 Hz — the low shelf's controlled overshoot, which
  is the part that reads as thump rather than thickness. Gain stays 0 dB by
  default: the stage ships flat, so no track is coloured and the chain is not
  forced out of bit-perfect until the user moves the control. A drift test
  (`config_default_matches_the_bass_tone_stage`) keeps `ToneConfig` and the
  DSP stage in step, since the player pushes the config at startup.

### Fixed
- **BassSafe reserves clean headroom before its last-resort output knee.**
  The split-band low-frequency budget is reduced 10 % so ordinary hot bass
  corrections are handled by smooth envelope gain reduction rather than
  nonlinear output shaping. On the measured hot 50 Hz / +12 dB bass-shelf
  case, BassSafe THD improves **−38.3 dB → −74.1 dB**; peak protection,
  mid/high preservation, boost delivery and monotonic preamp behaviour are
  unchanged. Guarded by
  `bass_safe_hot_bass_does_not_use_output_distortion_to_make_room`.
- **Bass boost arrives clean instead of distorted and muddier.** The default
  "Dynamic Bass" limiter mode shaped its low band with a `tanh` waveshaper:
  on a +12 dB bass boost over a hot master it measured **THD −25 dB at 45 Hz**
  (5 %), with the dominant product a −33 dBFS third harmonic at 135 Hz —
  squarely in the low-mid the ear reads as boxy/muddy, and the loudest thing
  in the output other than the fundamental itself. The low band is now limited
  by a 4 ms **peak envelope** against a budget the high band never pays for,
  so the applied gain is piecewise constant across a bass cycle and creates no
  harmonics at all. Same signal, same settings: **THD −25 dB → −62 dB**, the
  160 Hz region **−2.3 dB → −1.3 dB**, and at any level with headroom the boost
  arrives whole and measurably clean (+11.4 dB at 45 Hz with THD −92 dB).
  Above the ceiling the bass is turned *down* rather than distorted, and the
  budget has a floor, so raising the preamp can no longer take bass away.
- **A limiter slider no longer silently replaces the selected mode.** The
  player sends the whole limiter bundle (lookahead, attack, release, ceiling,
  and the legacy `soft_clip` flag) on every slider move, and the engine
  forwarded `soft_clip` straight to `set_soft_clip`, whose `false` arm forces
  `Transparent`. Dragging the ceiling therefore dropped the split-band
  protection while the UI still showed "Dynamic Bass" selected. Both the
  Graph 2.0 apply path and the reference pipeline now treat the flag as the
  legacy alias it is: `true` still upgrades to Saturate, its absence leaves
  the selected mode alone. Guarded by
  `limiter_slider_updates_leave_the_selected_mode_alone`.
- **The reference pipeline honours the configured limiter mode and peak
  detector.** `DspPipeline::apply_config` read `soft_clip` *instead of*
  `config.limiter.mode`, so the mode selector was a dead control on the oracle
  path, and it never replayed `config.limiter.true_peak`, so the oracle always
  ran the 4× FIR detector while the graph ran whatever was configured. The two
  paths now agree.
- **EQ response and output protection.** Preamp, headroom and post-gain
  moves now use a 10 ms time constant at every sample rate instead of a
  fixed per-sample coefficient — a 1000-sample constant, ~23 ms at
  44.1 kHz but ~5 ms at 192 kHz — so a slider move settled in about 100 ms
  at the common rates and changed duration with the device. All three
  stages now apply 99 % of a move within 46 ms at every rate. With the
  limiter off, the final output stage now ends in a soft peak guard that
  is bit-exact below −0.18 dBFS and cannot exceed full scale, so a boosted
  EQ or tone control no longer hard-clips at the DAC; an enabled limiter's
  negotiated ceiling is delivered unchanged. Existing `eq_settings` are
  migrated once to re-arm the output limiter and true-peak detection,
  which earlier builds defaulted off.

## [0.34.0] - 2026-12-07

*Released with audio-engine 1.15.1. The player and the engine are versioned
separately and released together; the startup log prints both. This release
merges the long-running `experiment` branch: a full correctness,
performance, localization, and UX pass over the player.*

### Added
- **Library backup & restore** (Settings → Library): validated,
  WAL-consistent backup files via SQLite's online backup API; restores
  are staged and swapped in at the next launch, keeping the previous
  database as `library.db.pre-restore-<timestamp>`.
- **Internet radio streams**: paste any stream URL and it joins the
  library as a track, played through the engine's stream source with
  gapless preload.
- **Fuller localization**: the auto-tag modal, room-correction wizard,
  zones modal, theme editor/gallery/preview, media-tools tabs, output
  diagnostics rows, and settings-search/palette titles are now
  translated in all seven locales (catalogue at 1,688 keys in parity).
  Settings search and the command palette match in either language.
- **Parallel library scanning**: metadata extraction runs on a bounded
  worker pool behind a streaming walk; identity resolution and batched
  writes stay serialized, so relink semantics are unchanged.
- **Dead-engine notice**: if the audio engine's command channel ever
  closes, the player says so once instead of silently dropping every
  further playback command.
- **Keyboard navigation** in the track list: a plain click now selects
  (double-click plays), and while a row holds focus the arrow keys,
  Home/End/PgUp/PgDn move the selection (Shift extends), Enter plays,
  Delete parks a guarded removal, and Ctrl+A selects the visible list.
  Ctrl+K also opens the command palette.
- **Queue powers**: filter field, shuffle-upcoming, remove-played, and
  save-queue-as-playlist.
- **Lyrics**: click a synced line to seek to it, plus a per-track
  ±0.5 s sync offset.
- **Selection-aware context menu** (acts on the whole selection when
  invoked on a selected track, with a create-playlist entry) and
  **modal focus parking** (keyboard focus lands in the first text
  field on open).
- **Main menu bar** (File / View / Playback / Help) above the search
  row, mirroring the command palette.
- **Sortable columns**: Year, Genre, Plays, BPM, Bit Depth, and Sample
  Rate now sort in the menu and by column header.
- **Search**: diacritic folding (`beyonce` finds Beyoncé), `field:value`
  terms (`artist:`, `album:`, `genre:`, `folder:`, `year:`), and ranked
  results (title prefix > title > artist > album > genre).
- **Destructive-action confirmations** for library removal, playlist
  deletes, and clearing the queue; failures of user actions surface as
  error toasts instead of log-only silence.
- **Drop feedback**: hover overlay for dropped files, toasts for
  ignored/failed imports; toasts are dismissable, hover-paused, and
  their text is selectable.

### Changed
- Artists/Genres grids are virtualized like Albums; row text is no
  longer cloned per visible row (`Cow` column values, borrowed galleys).
- Transcode streams decode → downmix → resample → encode in chunks
  (bounded memory) and installs outputs atomically without clobbering;
  CD rips use unique intermediates and `create_new` semantics.
- The playlist editor searches through the shared library index.
- Track context menu acts on the whole selection when invoked on a
  selected track, and always offers "Create new playlist…".
- Engine: the output-status vocabulary (`OutputSampleFormat`,
  `BitPerfectReport`, `VolumePath`, …) moved from `dsp::pipeline::format`
  to its canonical home at `dsp::status`, with compatibility re-exports;
  no behaviour change (audio-engine 1.15.1).

### Fixed
- Playback accounting no longer registers phantom plays (zero-duration
  files) or phantom skips (Next at queue end, Previous-restart).
- Gapless preload now resolves CUE sheets and starts at the track's
  offset instead of failing on the virtual path.
- Zone-switch rules: unparseable or unknown values no longer match
  (a "BitDepth = 16" zone captured every MP3); rules validate on save.
- Organize: a slash inside a tag (`AC/DC`) sanitizes to `AC_DC`
  instead of creating a folder level.
- Metadata no longer invents 44.1 kHz/stereo for unprobeable files
  (0 = unknown everywhere, rendered honestly in UI and stats).
- CUE sheets: `FILE` paths cannot escape the sheet's folder, and
  multi-file sheets resolve each track against its own file.
  Virtual paths escape `#`/`%` so real file names round-trip.
- Playlist link resolution is linear on diamond graphs (each playlist
  contributes once, first visit); playlist renumbering and queue
  persistence are diff-based range updates instead of full rewrites.
- Fingerprint relinks require duration/tag corroboration before a
  moved file inherits another row's history.
- Corrupt settings payloads are preserved under a timestamped key
  before defaults are used; oversized logs rotate at startup; the
  evaluation-fixture purge is one-shot and fixture-shaped only.
- Shift-JIS/GB18030 sidecars decode correctly; the UTF-8 BOM branch
  falls back instead of lossy-replacing.
- Update downloads are host-allowlisted (HTTPS GitHub only) and
  size-bounded (text cap, asset-size-aware download abort).
- Most database reads now run on the WAL reader connection instead of
  serializing against the writer; the scanner indexes lyric sidecars
  per folder (no more O(tracks²) directory walks) and bounds artwork
  reads by file size before reading.
- Linux artefacts actually start on older distributions: they are now
  built against the Ubuntu 22.04 glibc baseline (2.35) instead of
  `ubuntu-latest`, the `.deb` declares the X11/Wayland/xkbcommon/EGL/
  DBus libraries the player loads at runtime, and the AppImage bundles
  them. Each Linux format (`.deb`, AppImage, tarball) ships in its own
  zip per architecture.
- Windows packaging no longer depends on `zip` being on PATH in Git
  Bash (7-Zip location and PowerShell fallbacks), ARM64 Windows builds
  run natively on an ARM64 runner, and a library test that used a Unix
  symlink unguarded compiles on Windows again.

## [0.33.0] - 2026-11-26

*Released with audio-engine 1.15.0. The player and the engine are versioned separately and released
together; the startup log prints both.*

### Added
- **Optional summation-headroom law for the N-input mix bus.** Up to eight
  unity-gain inputs could sum to `+18 dB` before the limiter with nothing in
  the UI saying so. The Mix Bus panel now offers `Off` (the default, and the
  historical unity-per-input sum), `1/√N` (equal-power) and `1/N` (−6 dB per
  doubling). The law weights each input by its own applied gain, so trimming a
  lane returns headroom to the rest of the bus instead of changing its share.
  `Off` is bit-exact with the previous behaviour.
- **DoP from PCM synthesis.** With “DoP from PCM” enabled, a source that cannot
  open a native DSD endpoint is framed as DSD over PCM (`dsd_rate / 16` at 24
  bit) instead of falling back to plain PCM. It requires a stereo source and an
  exclusive 24-bit PCM stream; when either is unavailable the engine still
  reports the PCM fallback and its reason, and the negotiated state now carries
  a `dop` flag so the UI can say which transport is actually running.
- **Mix-bus lanes persist their source and their trim.** Each lane records the
  file it plays alongside its gain, pan, mute and active state, so a relaunch
  re-opens every lane into its own slot and reapplies the trim that belonged to
  it. The engine gained `AddTrackAt`, which places a stream in a requested slot
  and rejects an occupied or out-of-range one rather than silently remapping —
  a saved trim can no longer follow a different stream.
- **Lane gain reads in dB.** The channel strip shows the trim next to the gain
  multiplier (`0.0 dB`, `−∞ dB` at silence), so a lane reads like a mixer strip
  rather than a bare factor.

### Changed
- **Channel-management DSP runs on stereo when it is configured.** The routing
  head (per-channel trim, channel matrix, bass management, sparse matrix FIR)
  used to be reachable only on the `>2`-channel path. It is now selected for a
  stereo block whenever its configuration is active, which makes sparse
  matrix-FIR routing usable on a stereo rig; a default configuration keeps the
  bit-exact stereo plan. The stage's advertised position is now “pre-mix (when
  channel routing is active)” in both the capabilities table and the pipeline
  docs.
- The lane gain slider and the Help page agree with the engine's `[0, 1]` lane
  gain bound; the Help text had advertised a `2.0x` ceiling the engine clamped.

### Fixed
- **A removed or replaced lane no longer keeps a stale trim or source.** Lane
  state is keyed by slot, so removing a lane clears the slot instead of leaving
  values behind for the next stream that lands there.

## [0.32.0] - 2026-11-25

*Released with audio-engine 1.14.0. The player and the engine are versioned separately and released
together; the startup log prints both.*

### Added
- **Installable builds on every green `main` push.** CI now calls the same packaging
  matrix as the release workflow (`.github/workflows/dist.yml`), so a
  successful push to `main` uploads one artifact per supported target:
  Linux x86-64/arm64 (`.deb`, portable tarball, AppDir for the AppImage),
  Windows x86-64/arm64 (portable `.zip`), and macOS x86-64/arm64 (`.dmg`,
  `.zip`). The artifacts are test builds kept for 14 days, not releases; a
  version tag still produces the reviewed draft release through
  `release.yml`.
- **Quick-tune now offers the Jan Meier crossfeed profile.** The quick-tune
  crossfeed strip listed only Bauer, Chu Moy and Custom, so `Jmeier` — the
  Meier design foobar2000 ships and the full crossfeed panel already offers —
  was unreachable from quick-tune. It is now a fourth pill, labelled `Jmeier`
  to match the panel and the locale catalogue.

### Fixed
- **EQ bands now do what their labels say, and a boost is audible.** Three
  defects combined into "enabling the EQ slightly suppresses the sound and the
  sliders do nothing":
  - **Shelves used the peaking bandwidth as their slope.** The first and last
    graphic bands and the parametric tone shelves compiled to `LowShelf` /
    `HighShelf` with the layout's peaking Q (`1.414` for a 1-octave ladder,
    `4.31` for 1/3-octave, `8.65` for 1/6-octave). A shelf's Q is a slope, not
    a bandwidth: at `Q 1.414` a `+12 dB` low shelf measured `+14.2 dB` at
    20 Hz and cut `−2.2 dB` above its corner, so the slider and the audible
    curve disagreed. Every shelf is now designed at `SHELF_Q = 1/√2` (the
    maximally flat `S = 1`, the convention AutoEQ writes as `Q 0.70`), while
    interior peaking bands keep their bandwidth Q.
  - **The default parametric bank used a two-octave Q at octave spacing.** Its
    ten bands sat an octave apart but carried `Q 0.707`, so neighbours
    overlapped by more than half their height: three `+6 dB` moves summed to
    `+13.7 dB` instead of the `+6 dB` curve the panel draws. The ladder now
    uses `Q 1.4` on octave centres and ends in shelves, matching the standard
    graphic ladder. Stored per-band Q values are untouched — a user may have
    chosen them — but changing a band's shape now starts it from that shape's
    own Q.
  - **Stale auto-headroom default.** `PersistentEqState` now carries a
    `schema_version` (v1). A v0 snapshot was written while `auto_headroom`
    defaulted to on, and that default reserves the curve's peak boost as
    attenuation of the *whole* mix: a `+6 dB` bass slider played back at 0 dB
    against a `−6 dB` mix, which reads as "the EQ does nothing and the sound
    got smaller". The migration clears `auto_headroom` once for v0 blobs and
    leaves a deliberate v1 choice alone. A missing version field is a serde
    trap — the container default would report the *current* version — so the
    field carries its own default and a JSON-level test pins it.
- **The applied EQ headroom is shown, not hidden.** When auto-headroom is on,
  the preamp card reads `Auto headroom −X dB → net −X dB` and the Advanced
  badge reads `−X dB applied` (`On · nothing to reserve` on a flat curve);
  both read the new `EngineHandle::eq_headroom_db` scalar out of the lock-free
  settings snapshot, so they report what the engine is actually doing rather
  than repeating the request.

## [0.31.0] - 2026-11-11

*Released with audio-engine 1.14.0. The player and the engine are versioned separately and released
together; the startup log prints both.*

### Added
- **Unified Player Card Across Library Views.** Extracted `render_player_card` into a dedicated UI subsystem, ensuring the now playing card and playback controls are seamlessly visible across Albums, Artists, Genres, Folders, and playlist views without duplication (while omitted from Settings and Help).
- **Independent Volume Slider.** Decoupled the volume control into a dedicated `VolumeSlider` component positioned at the bottom-right corner below the right sidebar, remaining continuously accessible whether the queue/lyrics sidebar is toggled on or off.

### Removed
- **Pruned Legacy Collections, Podcasts, and Radio Subsystems.** Removed dead podcast feed/episode models, repositories, and UI services; pruned local radio generation in favor of the active local recommendation engine; and removed legacy VU and LUFS meter widgets.

## [0.30.0] - 2026-11-07

*Released with audio-engine 1.14.0. The player and the engine are versioned separately and released
together; the startup log prints both.*

### Added
- **Multi-Platform Packaging & Distribution Pipeline.** Added production packaging scripts under `scripts/` supporting Linux portable tarballs (`scripts/package-tarball.sh` with `install.sh`/`uninstall.sh`), Debian packages (`scripts/package-deb.sh`), AppImage bundles (`scripts/package-appimage.sh`), macOS `.dmg` and `.zip` bundles (`scripts/package-macos.sh`), Windows portable `.zip` and Inno Setup installer (`scripts/package-windows.sh`, `scripts/shadowplayer.iss`), and a unified packaging CLI (`scripts/package.sh`). Bundled Freedesktop desktop entry (`crates/app/assets/shadowplayer.desktop`) and AppStream metadata (`crates/app/assets/io.github.shadowplayer.metainfo.xml`), and upgraded `.github/workflows/release.yml` with cross-platform packaging jobs and automated checksum generation.
- **100% Secondary Localisation & Hindi (`hi`).** Complete 100% coverage across all 1027 catalogue keys in German (`de`), French (`fr`), Spanish (`es`), Japanese (`ja`), and Simplified Chinese (`zh`). Added full Hindi translation catalogue (`crates/ui/locales/hi.json`), registered `Locale::Hindi` (`"hi"` / `"हिन्दी (Hindi)"`) in `crates/ui/src/i18n/mod.rs`, and extended compile-time catalogue validation in `crates/ui/build.rs`.
- **Streamlined `.stm` Theme Format.** Migrated theme file format from `.shadowtheme` to `.stm` (short form of ShadowTheme) across all 34 bundled themes, theme engine, schema, custom theme manager, color wheel editor, and file pickers, while preserving full backward-compatibility for importing legacy `.shadowtheme` and `.json` theme files.

### Fixed
- **Disk work no longer runs on the frame thread.** Tag write-back, duplicate
  deletion, applying a batch organizer plan (and relinking the moved rows),
  playlist and listening-history export, and saving a measurement WAV now run
  on a typed worker (`ui::services::file_task_service`). `AGENTS.md` §2.4 puts
  file I/O on a worker; a slow drive or a library-sized batch could previously
  hold a frame for seconds.
- **The idle-repaint decision is a tested function.** The frame-wake policy is
  `ui::app::repaint_policy::wake_after`, with unit tests for the idle,
  minimized, playback, scan, timer, toast and pending-read cases. "0% CPU when
  idle" is now checked rather than maintained by review.
- **`ui` no longer depends on `audio-engine` directly.** Engine types are read
  through `audio_session::engine`, keeping `audio-session` the single bridge to
  the engine workspace (`AGENTS.md` §1).
- **Opus conformance claim corrected.** The decoder passes 11 of 12 RFC 8251
  vectors, not 12: `testvector08` mismatches both reference decodes RFC 8251
  permits. The crate README reports the measured result, the harness gained a
  real vector-fetch script (`crates/engine/scripts/fetch-opus-vectors.sh`), and
  CI decodes the eleven passing vectors so a regression cannot hide behind the
  `#[ignore]` attributes.

### Changed
- `ui/src/components/settings_tab/mod.rs`, `ui/src/components/eq_panel/controls.rs`
  and `ui/src/theme/manager.rs` were split into façades with focused
  submodules. Public paths and behaviour are unchanged.
- `docs/ENHANCEMENT_PROGRESS.md` is now a feature study with stated provenance,
  not a reverse-engineering handoff document.

---

## [0.29.0] - 2026-11-06

*Released with audio-engine 1.14.0. The player and the engine are versioned separately and released
together; the startup log prints both.*

### Added (UI & Design)
- **Settings modes.** Settings has a `Standard` and a `Pro Studio` view. Standard
  shows playback, output device, library indexing and appearance; Pro Studio
  adds the mix bus, crossovers, spatial radar, format converter and diagnostic
  tools. A toggle switches between them.
- **Settings navigation.** Categories are grouped into `PLAYBACK & HARDWARE`,
  `STUDIO LAB & DSP`, `UTILITIES & MEDIA` and `SYSTEM & INTERFACE`, with group
  headings, an active-row indicator and `PRO` badges.
- **Compact settings navigation.** Below 640 px the category rail becomes a
  dropdown plus an inline `Std`/`Pro` toggle.
- **Settings search results.** Results carry a category icon and a
  `Category › Location` breadcrumb, and jump to the row.
- **Equalizer quick-tune profiles.** Five macro presets (Vocal Clarity, Bass
  Punch, Warm Tube, Air / Sparkle, Acoustic Live), a tabbed layout, an active
  stage indicator, a compact pre-amp slider and a biquad filter inspector.
- **Colour wheel theme editor.** An HSV wheel and saturation/value canvas,
  with `#HEX`, `rgb(...)` and `hsl(...)` input and validation.
- **Transport bar layout.** Fixed button spacing in the MiniPlayer and Now
  Playing transports, and aligned the card headers.

### Engine & DSP (audio-engine 1.14.0)
- **Non-uniform partitioned convolution (NUPC).** The head partition runs as a
  direct FIR filter and the tail partitions as frequency-domain overlap-add, so
  the stream has no input latency and the audio thread still allocates nothing.
- **Neural inference (`dsp::neural`).** A lock-free real-time inference path
  with linear projections, ReLU/LeakyReLU/Tanh/GELU/Sigmoid activations,
  residual skips and declipping models.
- **FFT sweep deconvolution.** `EssSweep::deconvolve_into` is `O(N log N)` via
  `rustfft`, replacing the time-domain correlation.
- **Delaunay HRTF interpolation.** Replaced the brute-force triangulation in
  `spatial::hrtf::interpolate` with incremental 3D convex-hull Delaunay
  triangulation.
- **SVF corrections.** Fixed the damping term, the mixer tap mapping and
  shelving frequency prewarping in `equalizer/svf.rs`.
- **FIR crossover buffers.** Power-of-two circular buffers with a bitmask
  replace the inner-loop modulo in `FirCrossover`.
- **Multiband compressor phase.** Second-order allpass compensation on the Low
  band removes the 3-way crossover recombination notch.
- **Limiter saturation.** First-order ADAA tanh soft-knee saturation in
  `limiter.rs`.
- **EQ math.** Setters convert dB to linear with `exp2`; the RBJ golden
  vectors, Vicanek notch null and headroom lobes are covered by tests.

### Release & Infrastructure
- **Security & Distribution Hardening.** Updated `SECURITY.md` supported versions, deduplicated Linux ARM64 build matrix in `release.yml`, corrected repository links in `README.md`, and updated `THEMING.md` with Smoked Glass and theme starter specifications.

---

## [0.28.0] - 2026-11-06

*Released with audio-engine 1.13.0. The player and the engine are versioned separately and released
together; the startup log prints both.*

### Added & Integrated
- **ZoneSwitch Metadata Routing.** Wired `ZoneCoordinator::evaluate_zone_switch` into track playback and natural queue advancement, allowing rule-based automatic redirection of playback to dedicated audio zones and output devices (e.g. surround, DSD, lossless).
- **Persistent Speaker Setup & Acoustic Alignment.** `SpeakerSetupModalState` is now serialized to durable settings storage across sessions, preserving calibrated speaker distances, arrival delay compensation, level trims, and subwoofer Linkwitz-Riley crossovers.

### Fixed & Optimized (Engine & DSP)
- **Decramped Orfanidis Shelf Filters.** Implemented true high-shelf bilinear prewarping ($\omega_g = \omega_0 / g^{0.25}$) and numerator mapping in `biquad.rs` and `filter_design.rs`, eliminating low-shelf inversion on treble shelf boosts/cuts.
- **Dynamic EQ Boost Ballistics.** Corrected attack/release envelope selection for positive dynamic gains in `DynamicEqBand::process_stereo_block`, applying attack dynamics on transient peaks.
- **Zero-Allocation 3-Way Crossover.** Preallocated scratch buffers in `Crossover3Way` eliminating audio-thread heap allocations, and added delay alignment compensation to the High band to match Mid/Low filter latency.
- **Dynamics Detector Lookahead Delay.** Corrected power-of-two lookahead buffer capacity sizing and bitmask indexing in `DynamicsDetector`, preventing delay collapse to 0 samples on exact powers of two.

### Fixed & Optimized (UI & State)
- **Contiguous KeyTable 100k Sort.** Slashed heap fragmentation and allocations during large library sorts using a two-allocation `KeyTable` (offsets + byte storage), verified by the `library_budget` performance suite.
- **Subordinate Natural Sort Order.** Maintained chronological album release and track number ordering when sorting by artist or album in descending order.
- **Favorite Synchronization.** Synchronized in-memory `Track.is_favorite` across `all_tracks` and `displayed_tracks` on favorite toggle and addition.
- **Settings & Help Layout Overhaul.** Category rail navigation, tabbed EQ studio with active stage indicators, modal backdrop dismissal, and contrast-guaranteed text styling on accent fills.
- **Frosted glass surfaces** and the artwork backdrop/blur pipeline removed in favor of opaque theme surfaces.

---

## [0.27.1] - 2026-10-31

*Released with audio-engine 1.12.1. The player and the engine are versioned separately and released
together; the startup log prints both.*

### Changed & Refactored
- **Single Canonical Sweep & Inverse-Filter Engine.** Consolidated exponential sine sweep (ESS) generation and Farina deconvolution under `crates/engine/src/dsp/correction/sweep.rs` (`EssSweep`), sharing an exact implementation between spatial acoustic metrics and room correction capture.
- **Engine Module Reorganization.** Disambiguated module names across audio engine subsystems: `output` (`backend.rs`), `spatial` (`acoustic_metrics` vs `room_model`), `simd/peak.rs`, and graph2 control structures (`control_handle.rs`, `control_mutators.rs`).
- **UI Architecture & Screen Standardization.** Renamed and refactored UI components (`albums_panel`, `artists_panel`, `folders_panel`, `genres_panel`) adhering to the canonical four-layer UI contract (`views/` for screen policy, `components/` for widgets and panels).
- **Subsystem Ownership & Architecture Contracts.** Formally codified canonical subsystem ownership, state hierarchy, and screen implementation rules in `AGENTS.md` and `crates/engine/AGENTS.md`.
- **Documentation Parity.** Updated `README.md` known limitations covering all 15 engine-level boundaries verified by `ui_docs_truth`.
- **Asset Optimization & Lockfile Management.** Recompressed help images reducing repository asset footprint, added build asset documentation, and centralized authoritative dependency locking at workspace root.

---

## [0.27.0] - 2026-10-31

*Released with audio-engine 1.12.0. The player and the engine are versioned separately and released
together; the startup log prints both.*

### Added
- **AutoEQ Headphone Auto-Detection & Quick Calibration.** Automatic matching of active audio output device display names (resolving WASAPI endpoint IDs and CoreAudio UIDs) against 8,850+ acoustic target measurement profiles with stop-word tokenization. Shows an interactive suggestion banner in the AutoEQ modal with one-click "Apply Match".
- **Polyphase Resampler Cutoff Tuning.** User-configurable anti-aliasing low-pass cutoff ratio ($0.85 \dots 0.999 \times \text{Nyquist}$, default 0.95) for Kaiser, Blackman-Harris, minimum-phase, apodizing, and Sinc-M resamplers, triggering dynamic filter rebuilds on change.
- **Allowed Sample Rates Whitelist.** User-definable whitelist for output sample rates across 44.1 kHz and 48 kHz families up to 768 kHz, filtering device negotiation to avoid jitter, PLL unlock, or hardware-specific filter degradation at unsupported rates.
- **DAC Warmup on Start.** Configurable zero-frame burst ($0 \dots 500\text{ ms}$) delivered on stream initialization to allow external DAC clock PLLs to achieve lock without startup pops or clicks.
- **Native DSD Bypass for SDM.** Dedicated `dsd_bypass` toggle ensuring native DSF/DFF bitstreams bypass delta-sigma re-modulation and play bit-perfect to the DAC while SDM modulation remains active for PCM streams, coordinated through a unified `DsdTransportPlan`.
- **Expanded Settings Index & Localization.** Added 4 new settings entries to the searchable settings index (119 total) with complete German (`de.json`) and English (`en.json`) localizations.

---

## [0.26.0] - 2026-10-29

*Released with audio-engine 1.11.0. The player and the engine are versioned separately and released
together; the startup log prints both.*

### Added
- **On-device For You recommendations.** A new dependency-free `shadow-recommender` crate (audio-feature extraction, taste profile, ranking, and a stateful rolling session) is integrated as an optional feed beside the Lossless/Hi-Res chips. The first batch holds 12 tracks; plays, completions, skips, likes, ratings, and playlist adds re-rank the pending list and refill it without duplicates. Settings gain a Recommendation Engine card with enable/disable, batch size, analysis quality, library-wide background analysis with progress and cancellation, and a clear-history action.
- **Recommendation persistence.** Database migration V17 adds `track_features` and `recommendation_feedback`, with a `RecommendationRepo` that caches feature vectors per schema version and replays signed feedback. Analysis decodes through `media-tools` on a worker thread, so playback and the UI thread are never blocked.

### Fixed
- **Artist column sort is case-insensitive for lists built outside the repository.** `sort_tracks` now populates the pre-folded collation keys before comparing, so imported or freshly built lists no longer sort uppercase names before lowercase ones.

---

## [0.25.0] - 2026-10-28

*Released with audio-engine 1.11.0. The player and the engine are versioned separately and released
together; the startup log prints both.*

### Added
- **Multi-Zone Audio Playback & ZoneSwitch Routing (Phase 5).** Independent audio zones (`ZoneConfig`, `ZoneId`, `audio_zones`) with isolated queues, volume levels, mute controls, output device selection, and master-slave multi-room pairing.
- **Sub-Millisecond Clock Drift Compensation.** Realtime drift tracking with quartz-oscillator phase micro-adjustments ($R = 1.0 + \frac{\text{drift\_pct}}{100.0}$) clamped to $\pm 0.05\%$ ($\pm 500\text{ ppm}$) to maintain continuous phase lock without pitch warble.
- **Multi-Room Delay Alignment.** Configurable relative timing offsets ($-50.0\text{ ms} \dots +50.0\text{ ms}$) between linked zones to eliminate acoustic comb filtering across rooms.
- **Dynamic ZoneSwitch Routing Rules.** Priority-ordered rule engine (`zone_switch_rules`) that automatically routes tracks based on sample rate, bit depth, channel count, format, or genre.
- **Audio Zones & Multi-Room Hub UI.** Dedicated management modal with zone status cards, output selectors, volume sliders, delay alignment, clock drift readouts, and rule configuration. Accessible via NowPlaying transport card, center top bar status pill (`[🔊 Main Zone]`), and Command Palette (`PaletteAction::OpenZones`).
- **High-Scale 100k Library Management & In-Memory Index (Phase 4).** Added `AlbumAnalyzer` for pre-aggregated $O(1)$ album metadata and cover art resolution; zero-allocation pre-folded UTF-8 collation keys (`sort_artist_folded`, `sort_title_folded`, `sort_album_folded`); database migration `V15` adding composite indexes on `tracks`.
- **Audio Path 2.0 & Studio DSP Suite (Phases 1-3).** Enhanced parametric EQ, speaker acoustic alignment, calibrated crossfeed (Meier & Bauer), and listening environment simulation.

### Performance & Hardening
- **Optimized 100k Track Sorting.** Switched table sorting to pdqsort (`sort_unstable_by`) over pre-folded byte slice keys, reducing 100,000-track sort time from 195 ms to 39 ms and library rebuild time from 320 ms to 155 ms.

---

## [0.24.0] - 2026-10-28

*Released with audio-engine 1.11.0. The player and the engine are versioned separately and released
together; the startup log prints both.*

### Added
- **DSD transport and decimation controls.** PCM conversion, DSD over PCM, and native DSD transport selection; Standard/Low/High-Order/Brickwall and slow linear/minimum-phase decimation filters. Changes apply on the next DSD stream and the negotiated fallback is reported.
- **Output ultrasonic filtering.** Live off/20/30/40/50 kHz and rate-relative 2x/4x/8x low-pass selections, with an explicit bypass and an inactive report when a rate-relative corner cannot exist.
- **Polyphase resampler families and high-order noise shaping.** FFT, Kaiser, Blackman-Harris, minimum-phase, apodizing, and Sinc-M families; TPDF, Shibata, NS5, NS9, and LNS15 shapers. Active resamplers rebuild on the control path; a new shaper applies when the output stream opens.
- **Native DSD modulation (PCM→SDM).** Fifth- and seventh-order f64 modulators, Auto or fixed DSD64/128/256/512 rate requests, and device-negotiated reporting.
- **Sparse matrix FIR routing with a worker pool.** Up to 16 multichannel routes, per-route gain/delay/IR, partition latency reporting, and bit-identical parallel summation above four routes.
- **Apodizing guidance.** Read-only near-Nyquist burst counting and a per-track recommendation, surfaced in the output settings without silently switching filters.
- **Device/rate DAC correction.** A separate FIR bank keyed by output device and session rate, with a desktop profile editor, live reload, and distinct reporting from room correction.

---

## [0.23.0] - 2026-10-27

*Released with audio-engine 1.10.0. The player and the engine are versioned separately and released
together; the startup log prints both.*

### Added
- **Universal Frosted Glass Surfaces.** Optional optical translucent frosted glass styling toggleable across any active theme in Settings > Themes & Appearance. Includes ~70% translucent card fills, 1px specular micro-bevel highlight edges (`border_card`), layered shadow depth, and ambient artwork bloom behind cards during playback.
- **Curated Smoked Glass Theme.** Bundled `.shadowtheme` featuring obsidian-smoked translucent cards, vibrant sky-blue accents (`#38BDF8`), and full WCAG AA contrast compliance.
- **Changelog Archiving.** Preserved historical release notes (`v0.1.0` through `v0.15.0`) into `docs/CHANGELOG-archive.md` to keep repository metadata streamlined and sustainable.

---

## Earlier Releases

Historical release notes for versions `0.1.0` through `0.22.0` are preserved in the [Changelog Archive](docs/CHANGELOG-archive.md).
