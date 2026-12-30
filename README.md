<div align="center">

# ShadowPlayer

**Audiophile playback for the music you already own.**

A local-first desktop music player built in Rust: bit-perfect output, a
studio-grade DSP chain, a 100,000-track library that stays fast, and no
accounts, cloud, or telemetry.

[![Version](https://img.shields.io/badge/version-0.53.1-blue?style=flat-square)](CHANGELOG.md)
[![License](https://img.shields.io/badge/license-Apache--2.0-green?style=flat-square)](LICENSE)
[![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%20%7C%20macOS-lightgrey?style=flat-square)](#platform-support)
[![CI](https://github.com/Sudipta615/ShadowPlayer/actions/workflows/ci.yml/badge.svg)](https://github.com/Sudipta615/ShadowPlayer/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/rust-stable-orange?style=flat-square)](https://www.rust-lang.org/)

[Why ShadowPlayer](#why-shadowplayer) ·
[Features](#feature-tour) ·
[Install](#installing) ·
[Build](#building-from-source) ·
[Shortcuts](#keyboard-shortcuts) ·
[Limitations](#known-limitations)

</div>

> **Bit-perfect is a verified state, not a marketing checkbox.** ShadowPlayer
> shows the backend, sample rate, bit depth, and access mode the engine actually
> negotiated. If exclusive output is refused, it says so and falls back to
> shared mode instead of keeping the claim.

---

## Why ShadowPlayer

Most players ask you to choose between convenience and fidelity. ShadowPlayer
is built on the belief that you should not have to.

| | |
| :--- | :--- |
| **Honest audio** | Every output claim comes from the live engine. Pure Direct bypasses the entire DSP chain, and the app names the stages it skipped. |
| **Local by default** | Your library, play history, ratings, playlists, and settings live in one SQLite database on your machine. Network features are explicit, opt-in actions. |
| **Built for real libraries** | The songs table is virtualized. A 100,000-track library draws in roughly **0.23 ms per frame**, and sorting re-orders the visible list instead of rebuilding the library. |
| **A serious DSP studio** | Parametric and graphic EQ, room correction, crossfeed, spatial audio, creative effects, CLAP plugins, and named chain presets — with a one-click path back to untouched audio. |

ShadowPlayer is the desktop player in this repository. The audio engine
(`crates/engine`) is a separate, independently versioned Rust workspace with
its own README, test matrix, and C ABI.

---

## Feature tour

### Library

- **Scans that follow the disk.** Recursive folder roots, per-root filesystem
  watchers, explicit re-scans, single-file import, and deletion reconciliation.
- **Identity that survives a move.** A renamed or relocated file keeps its play
  count, favorites, ratings, playlist membership, and lyrics.
- **Views for the way you listen.** Songs, Albums, Artists, Genres, and
  Folders; sortable and re-orderable columns; saved column presets; quick-filter
  chips; multi-select and bulk actions.
- **Metadata you approve.** AcoustID + MusicBrainz auto-tagging with a
  field-by-field review before anything is written, and bulk cover-art lookup
  from the Cover Art Archive with a local cache.
- **Detail pages that get out of the way.** Opening an album, artist, genre or
  folder shows every song in it, with its own remembered list/grid switch.
- **Playlists that fit the job.** Standard playlists; smart rule-based
  playlists with a stated refresh policy; duplicate finding; a batch organizer
  with a reviewable rename plan; M3U import and export.
- **Findable everything.** A File / View / Playback / Help menu bar above
  the search row (import, backup, navigation, transport, DSP switches),
  mirrored by the Ctrl+Space / Ctrl+K command palette — every action is
  reachable without hunting through pages.
- **Internet radio streams.** Paste any stream URL in Settings and it
  joins the library like a track — played through the engine's stream
  source, with gapless preload when a stream follows a file.
- **An on-device For You mix.** A local recommendation engine ranks your own
  library from audio features and the plays, skips, likes, and ratings you
  already produce. It starts with a small batch, refills as you listen, and
  never sends listening data anywhere. Optional, with its own settings card and
  a background library analyser.
- **Lyrics.** The Lyrics tab checks for matching `.lrc` and `.txt` files
  (including `Song_private.lrc`) beside the track, then reads embedded lyrics
  including ID3v2 USLT and SYLT. **Choose file…** remembers a separate file
  for this track. **Use auto** clears the link. **Reload** checks for changes.
  Editing and saving writes a `.lrc` beside the audio file.

### Playback

- **Gapless, crossfade, fade, and hard-stop transitions.** Shuffle and repeat
  work with a queue that survives a restart.
- **Pure Direct.** Lower your hardware volume before confirming bypass.
  Software attenuation is disabled. Toggle again or restart the player to
  restore the previous DSP chain. The Output settings switch is persistent.
- **Stereo spatial rendering.** The spherical model uses analytic cues.
  Synthetic KEMAR uses a 64-tap filter at every quality tier. Spatial settings
  show the prepared profile, sample rate and actual filter length. A higher
  tier only extends the filter when the dataset contains more taps.
- **Format coverage from the engine.** FLAC, ALAC, WAV, AIFF, MP3, AAC, Ogg
  Vorbis, Opus, WavPack, DSD, CUE sheets, and the rest of the engine's decoders.
- **ReplayGain and EBU R128.** Read from tags, from the on-disk loudness cache,
  or from a library-wide scan.
- **Decorative waveform.** Seek by clicking or dragging the synthetic bars. No extra audio decode is required.
- **Audition before commit.** A crossfade can be rendered locally and heard
  against the current queue without changing it.

### DSP studio

- Parametric / AutoEQ and graphic EQ (10–64 bands) with one explicit mode
  selector, one shared preamp, complete preset curves, dynamics, filters,
  crossfeed, stereo enhancement, spatial and screen audio, room correction,
  and creative effects including chorus, flanger, phaser, delay, and
  saturation. The true-peak limiter is on by default; static auto-headroom is
  opt-in and clearly labelled as fixed attenuation rather than a compressor.
- Text-curve import and export for AutoEQ, Equalizer APO, and REW files, plus
  a durable preset library that can bind a curve to an output device or a
  track.
- 8,850 AutoEQ parametric corrections with their measurement source, a
  derived preamp, and search. AutoEQ is MIT-licensed; the notice ships in
  Help and in `crates/ui/assets/autoeq/ATTRIBUTION.md`.
- A CLAP plugin rack with host bypass, parameter access, and native editor
  windows for plugins that implement `clap.gui`.
- Named chain presets, per-track DSP profiles, and a global chain that can be
  restored in one action.
- A room-correction measurement wizard that records a sweep from the input you
  choose, shows each engine stage, auditions the result, and cancels cleanly.

### Tools

- **CD ripper.** Probe a drive, fetch CDDB metadata when available, select
  tracks, and extract to WAV, FLAC 16/24-bit, or Opus.
- **Transcode export.** Batch-copy local files to FLAC or 48 kHz Opus, carrying
  tags where the source and target formats allow.
- **Opt-in update check.** Contacts GitHub only when asked, selects the right
  asset, requires a published SHA-256 checksum, and offers a download or an explicit installation.
  On Linux, restart after updating a writable portable player or AppImage.
  Debian installs use the system authentication prompt. Windows opens the
  setup program and macOS opens the disk image for installation. Releases
  without a compatible installer still offer download and verification.
- **Album liner notes.** User-written Markdown kept one document per album and
  rendered by the bundled dependency-free reader.
- **Loudness inspector, scrobble log, listening history, and library
  statistics** for the questions a music collection inevitably raises.

### Desktop integration

- MPRIS2 on Linux, System Media Transport Controls on Windows, and Now Playing
  on macOS, including artwork and media-key transport.
- Native file and folder pickers, including the XDG portal under Wayland.
- Seven complete interface catalogues: English, German, French, Spanish,
  Japanese, Chinese, and Hindi, with 100% string coverage across all user-facing
  labels, settings, and DSP controls.
- Headless mode for servers and scripted listening sessions.
- Light, dark, and OLED themes, plus custom `.stm` (`.shadowtheme`) files with a live
  editor and WCAG AA contrast validation.

---

## The signal path

```text
  your files
      │
      ▼
  scanner / library ──────► SQLite (tracks, playlists, history, settings)
      │
      ▼
  queue + playback policy
      │
      ▼
  audio-session ──► engine ──► DSP chain ──► exclusive output ──► DAC
                       │            │
                       │            └── Pure Direct bypasses this
                       └── verified backend, rate, depth, and access mode
```

The important part is the feedback loop: the UI never guesses what the engine
did. It reads the negotiated output state and renders that, including the reason
when a request could not be honoured.

### Engineering promises

- **0% CPU when idle.** Repaints are event-driven; playback and animation ask
  for frames, an idle app does not.
- **No I/O on the UI thread.** Scans, tag reads and writes, artwork,
   network requests, and CD extraction run on workers.
- **Virtualized lists.** The drawing cost is proportional to visible rows, not
  library size.
- **A tested performance budget.** CI keeps a 100,000-track library inside the
  numbers published in [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

---

## Installing

Releases are published as GitHub artefacts and native packages. The release
workflow builds six targets and attaches the installers to a draft GitHub
Release.

| Platform | What you get |
| :--- | :--- |
| Linux x86-64 / arm64 | `.deb`, `AppImage`, and a portable `.tar.gz` |
| Windows x86-64 / arm64 | Inno Setup `.exe` and a portable `.zip` |
| macOS x86-64 / arm64 | `.dmg` and a `.zip` |

Download the artefact for your platform from the
[releases page](https://github.com/Sudipta615/ShadowPlayer/releases) and run it.
Nothing is installed outside your user account except by the `.deb` and the
Windows Inno Setup installer, which install the binary and the icon.

On Linux, the AppImage, Debian package and tarball share one **Open With**
entry. Launch the copy you want to use. The next time you open music,
ShadowPlayer tries that copy first, then earlier available copies and the
standard installation directories. Installing the tarball with `./install.sh`
also makes it available as a fallback. Close a running window before switching
if you want the new binary to take over playback immediately.

After moving an AppImage, launch it once from its new location. If you delete
the last copy, the launcher removes its entry on the next attempt to open it.
Your existing default player stays selected. To change it in Cinnamon,
right-click a music file and choose **Properties → Open With → ShadowPlayer →
Set as default**. Repeat for each file type you want.

Opening music files starts the first song and replaces the queue with the
selection in the order supplied by the file manager. New tracks are added
to the library. If the player is running, it receives the files in its
existing window. From a terminal, use `shadowplayer -- "First song.flac" "Second song.mp3"`.

The Linux AppImage uses your system's ALSA runtime (libasound.so.2) and
its audio plugins. Wayland sessions use your system Wayland libraries. On PipeWire desktops, install the ALSA compatibility
plugin supplied by your distribution. Keyboard input uses the system
libxkbcommon library and its matching X11 companion on X11 desktops.

**From source**

```bash
git clone https://github.com/Sudipta615/ShadowPlayer.git && cd ShadowPlayer
cargo build --release
cargo run --release -p shadowplayer
```

### First run

1. Open **Folders & library manager** and add the folders that hold your music.
2. Open **Settings → Output** and choose the device you want. The diagnostics
   card shows the backend and access mode that were actually negotiated.
3. Press **Space** and listen. If you want the shortest possible path to the
   DAC, enable **Pure Direct** with `Ctrl + B`.

Nothing is written next to your music unless you explicitly organize files,
write ReplayGain tags, rip a CD, or run a transcode export. Each of those
actions shows its destination and refuses to overwrite an existing file
silently.

---

## Platform support

What works where. The table below is generated from
`crates/ui/src/features.rs`, and the "This Build" section of the in-app manual
renders the same matrix. A test fails if either drifts from the platform-`cfg`
gates in the code.

<!-- platform-features:start -->
| Capability | Linux | Windows | macOS | Notes |
| :--- | :---: | :---: | :---: | :--- |
| Bit-perfect exclusive output | Yes | Yes | Yes | ALSA hw: on Linux; WASAPI Exclusive and ASIO on Windows; CoreAudio hog mode on macOS. |
| System media integration | Yes | Yes | Yes | MPRIS2, System Media Transport Controls, and macOS Now Playing respectively. |
| MPRIS2 and playerctl | Yes | - | - | org.mpris.MediaPlayer2.shadowplayer on the session bus, including play/pause and metadata. |
| SMTC artwork | - | Yes | - | Track artwork and metadata in the Windows media flyout and hardware media keys. |
| macOS Now Playing | - | - | Yes | souvlaki publishes metadata and artwork; the app bundle remains a normal foreground app (LSUIElement = false). |
| Native file and folder picker | Yes | Yes | Yes | rfd with the XDG desktop portal on Linux, and the native dialogs on Windows and macOS. |
| Wayland portal picker | Yes | - | - | The XDG portal backend is used under Wayland; the picker does not depend on an X11 display. |
| Windows application icon | - | Yes | - | The executable and window carry the committed multi-resolution .ico. |
| macOS app bundle | - | - | Yes | The committed package-app.sh wraps the binary in a foreground .app with the icon and the microphone usage description. |
| Room-correction microphone capture | Yes | Yes | Yes | Records the measurement sweep from a chosen input; the macOS bundle declares NSMicrophoneUsageDescription. |
| CD ripping | Yes | Yes | Yes | Audio CDs through dynamically loaded libcdio/libcdio-paranoia; CDDB metadata is optional through libcddb. |
| FLAC and Opus export | Yes | Yes | Yes | 16/24-bit FLAC and 48 kHz Ogg-Opus through dynamically loaded libsndfile. |
| CLAP plugin editor windows | Yes | Yes | Yes | A plugin that implements clap.gui opens its own floating native editor from the plugin rack. |
| Headless mode | Yes | Yes | Yes | --headless runs the engine and the loopback control socket without opening a window. |
| Opt-in update check | Yes | Yes | Yes | Checks GitHub on request. Choose a SHA-256 verified download or installation when available. |
| Null output backend | Yes | Yes | Yes | A platform-independent output used by the bit-identical Pure Direct test. |
<!-- platform-features:end -->

**Bit-perfect means what it says, and the app tells you when it cannot.**
Exclusive output requires the operating system's permission: on Linux the
device must be openable directly (being in the `audio` group usually is
enough), on Windows the endpoint must not be held by another application, and
on macOS the app must be able to claim the device. When it cannot, the app
says which backend it asked for, which one it got, and whether the access was
*verified* — it never keeps the claim it could not keep. The Settings
diagnostics card and the Bit-Perfect Signal Path Inspector both show it.

---

## Keyboard shortcuts

| Key | Action |
| :--- | :--- |
| Space / K | Play / pause the active track |
| J | Skip to the previous track in the queue |
| L | Skip to the next track in the queue |
| M | Toggle mute / unmute on the master output |
| S | Toggle random shuffle |
| R | Cycle repeat mode (off → all → one) |
| Left Arrow | Seek backward by 5 seconds |
| Right Arrow | Seek forward by 5 seconds |
| Up Arrow | Raise the master volume by 5 % (move the list selection up when a track row is focused) |
| Down Arrow | Lower the master volume by 5 % (move the list selection down when a track row is focused) |
| / | Jump to the search box |
| Ctrl + F | Jump to the search box |
| Ctrl + Space | Open the command palette |
| Ctrl + K | Open the command palette (alias of Ctrl + Space) |
| F | Full-screen Now Playing |
| Ctrl + B | Toggle bit-perfect Pure Direct mode |
| Ctrl + P | Open Settings & DSP studio |
| Ctrl + N | Open the playlist editor (create or manage playlists) |
| Ctrl + O | Open Folders & library manager |
| Ctrl + E | Toggle the equalizer & DSP panel |
| Ctrl + 1 to 5 | Rate the selected tracks or the playing track 1–5 stars |
| Ctrl + 0 | Clear the rating on the selection or the playing track |
| Ctrl + Alt + Up / Down | Step the selection's rating up or down |
| Ctrl + A | Select all tracks in the current list |
| Enter | Play the selected track (when a track row is focused; double-click works too) |
| Home / End / PgUp / PgDn | Move the list selection (with Shift: extend it) |
| Delete | Remove the selected tracks from the library (asks first) |
| Escape | Close the open dialog (one layer per press), or clear the search |

Every shortcut is registered in `crates/ui/src/shortcuts.rs`; the in-app Help
view and this table are checked against that file.

---

## Remote control

`shadowplayer-remote` drives the running window over its loopback socket. It
never opens the library or the audio device, and the socket listens only on
`127.0.0.1` with a random per-launch token in `<data_dir>/instance.json`:

```bash
shadowplayer-remote play
shadowplayer-remote seek -10        # relative seconds
shadowplayer-remote seek-to 120     # absolute seconds
shadowplayer-remote volume +5       # percentage-point delta
shadowplayer-remote state
shadowplayer-remote quit
```

The same socket makes a second launch activate the first window. There is no
option to bind a LAN address, so this does not add a network service.

---

## Headless mode

For a server, a minimal desktop, or a scripted listening session, `--headless`
runs the audio engine and the same loopback control service without creating a
window:

```bash
shadowplayer --headless --play /music/album/01.flac --play /music/album/02.flac
shadowplayer-remote state
shadowplayer-remote play
shadowplayer-remote quit
```

The process queues every file passed with `--play`, opens the output device,
and accepts transport, seek, volume, and quit commands. It publishes the same
media metadata as the windowed build, so desktop media integration keeps
working. Without `--play` it idles until a command arrives.

---

## Building from source

```bash
git clone https://github.com/Sudipta615/ShadowPlayer.git && cd ShadowPlayer

cargo build --release          # the player and its path dependencies
cargo run --release -p shadowplayer
```

The engine is a path dependency outside the player workspace, so it builds with
the player in one command — no extra step.

**Toolchain.** Current stable Rust. The engine declares `rust-version = "1.98"`
and one of its subcrates uses edition 2024; an older toolchain fails with a
clear version error from the engine, not from the app.

**Linux system packages** (Debian/Ubuntu names):

```bash
sudo apt install build-essential pkg-config libasound2-dev \
                 libxkbcommon-dev libwayland-dev libx11-dev
```

ALSA exclusive mode needs access to the device: being in the `audio` group is
usually enough, and the Settings diagnostics card reports the backend that was
actually negotiated when it is not.

The CD ripper and the FLAC/Opus exporter load their native libraries at runtime,
so no development headers are needed to build. On Debian/Ubuntu the optional
runtime packages are `libcdio-cdda2`, `libcdio-paranoia2`, `libcddb2`, and
`libsndfile1`; a machine without them still builds, plays, and updates, and the
Tools card names the missing library when you try to use that tool.

**Windows / macOS.** `cargo build --release` works out of the box. The Windows
build compiles the engine's native exclusive backends (`wasapi-native` and
`asio-native`) in, so it negotiates a real exclusive stream rather than the OS
mixer; the macOS build uses CoreAudio hog mode. If the native path is
unavailable, the app falls back to shared mode **and says so**. See
`crates/engine/README.md` for the backend details.

### Where your data lives

| Platform | Database |
| :--- | :--- |
| Linux | `~/.local/share/shadowplayer/library.db` |
| macOS | `~/Library/Application Support/shadowplayer/library.db` |
| Windows | `%LOCALAPPDATA%\shadowplayer\library.db` |

### Share a player setup

In **Settings**, choose **Export settings** to save a JSON profile. It includes
the current theme, language, layout, EQ, DSP chain and presets, speaker
calibration, and converter preferences. Review preset names and notes before
sharing. Profiles do not include your library or history.

On the receiving computer choose **Import settings**, review the profile and
choose **Apply on restart**. Playback volume and mute stay local unless you
select the volume checkbox. You can cancel the pending import before quitting.
After restarting, **Restore previous settings** stages the previous setup for
the following launch. Named EQ curves are merged into your preset library.
Restoring settings keeps these additional presets.

Device names, library folders, lane sources, impulse response files and
plug-in paths remain local. Install any matching plug-ins and fonts separately.
The profile carries plug-in parameters but omits opaque plug-in state.
Different hardware and external files can change the audible result.

### Library backup

The database is an ordinary SQLite file. **Settings → Library → Library backup**
writes a validated, portable copy of the whole library (tracks, playlists,
ratings, history, settings) anywhere you like, and **Restore library** stages a
backup to take effect on the next launch — the current database is kept as
`library.db.pre-restore-<timestamp>` beside it, so a bad restore is itself
recoverable. Scans never delete audio files, only rows whose file is gone.

---

## Performance

The numbers below are measured on production code paths with a **100,000-track**
library in a **release** build. They are budgets, not anecdotes: CI asserts them.

| Operation | Cost | Budget |
| :--- | ---: | ---: |
| Frame with a 100,000-track library | 0.23 ms (worst 0.29 ms) | 16 ms |
| Rebuild of the visible list | 131 ms | 250 ms |
| Sort of 100,000 tracks by title | 73 ms | 250 ms |
| Copy of 100,000 tracks | 64 ms | 250 ms |
| A view that did not change | 0 ms | — |

A 60 fps frame is 16.7 ms. The frame itself stays well under a millisecond
regardless of library size because the songs table only builds the rows on
screen. Rebuilds happen when the view changes — a tab, filter, or search — not
every frame. See [docs/PERFORMANCE.md](docs/PERFORMANCE.md) for the methodology
and the alternatives that were measured and rejected.

---

## Tests

```bash
# Player workspace (engine excluded: it has its own workspace and suite)
cargo test -p domain -p database -p metadata -p lyrics -p library \
           -p playback -p search -p audio-session -p media-tools \
           -p shadow-recommender -p ui --lib \
           -- --test-threads=1

# The version bump is guarded by a test, not by remembering to do it.
cargo test -p shadowplayer --test version_lockstep

# The library budget: a 100,000-track library inside the published budgets.
cargo test --release -p ui --test library_budget -- --nocapture

# The library benchmark behind those numbers.
cargo bench -p ui --bench library_100k

# Engine (its own workspace)
cd crates/engine && cargo test

# The engine's benchmark suite
cd crates/engine && cargo bench
```

CI runs `cargo fmt --check`, `clippy -D warnings`, the player suite, the
engine's suite on Linux, Windows, and macOS, the benchmark compile, the library
budget, and the documentation-truth checks on every push. See
`.github/workflows/ci.yml` for the exact commands.

### Development-only automation

`cargo run -p shadowplayer --features eval-tools` compiles the
`SHADOWPLAYER_EVAL*` hooks: they drive the UI to a chosen state, take a
screenshot, and exit. The feature is off by default, so those hooks — and the
`process::exit` they can reach from an environment variable — are not part of a
normal build, and neither are the CLAP eval script or the scaffolding behind
them.

### Releasing

The player and the engine are versioned separately — the engine carries its own
version because it is a standalone library with its own workspace and tests —
but they are released together. To cut a release:

1. Bump `version` in `crates/*/Cargo.toml` (the player workspace) and, when the
   engine changed, `crates/engine/Cargo.toml` and its subcrates too.
2. Move the `[Unreleased]` section of `CHANGELOG.md` under the new version and
   date, and check the version badges in `README.md` and
   `crates/engine/README.md`.
3. Run the app once: startup prints both versions from `engine::VERSION` and
   `engine::NAME`, which is the source of truth if a build ever reports the
   wrong pair.
4. Tag the commit `v<version>` and push the tag. The release workflow checks
   that the tag matches the workspace version, builds the artefacts, and opens
   a **draft** release.

Step 1 is guarded by `crates/app/tests/version_lockstep.rs`, which fails if the
player crates disagree, if the engine's subcrates disagree, if the CHANGELOG
names a different version than the manifests, or if the engine README quotes a
version that is no longer true.

---

## Known limitations

These are boundaries we cannot honestly remove with a documentation edit.
Deliberate product choices live in
[What ShadowPlayer is not](#what-shadowplayer-is-not).

- **Accessibility is broad, not certified.** AccessKit is enabled, icon-only
  controls carry accessible names, and the main editing surfaces work from the
  keyboard. The app has not had a professional screen-reader audit, so the
  keyboard remains the most thoroughly exercised path. The policy, the tested
  guarantees and the known gaps are in
  [docs/ACCESSIBILITY.md](docs/ACCESSIBILITY.md).
- **The manual is translated, the settings descriptions are display-only.**
  Seven interface catalogues ship — English, German, French, Spanish,
  Japanese, Chinese, and Hindi — and all seven carry a complete set of
  the English source keys, including the long-form Help manual. Settings
  search matches against the English index text as well as translated
  labels; descriptions are translated for display. See
  [docs/LOCALIZATION.md](docs/LOCALIZATION.md).
- **CD ripping and export depend on optional native libraries.** CD ripping
  and FLAC/Opus export load `libcdio`/`libcdio-paranoia`, optionally
  `libcddb`, and `libsndfile` at runtime; the build succeeds without them and
  the Tools card names anything missing.
- **Engine-level boundaries are inherited in full.** The engine owns the
  precise contracts; these are the player-facing summaries. See the
  [engine limitations](crates/engine/README.md#-known-limitations) for each one
  in full.
  - **No Musepack or TAK decoding, and no plan to add it.** Neither format has
    a validated pure-Rust decoder, so both fail with a named error rather than
    being mis-parsed.
  - **No test opens a physical DAC.** CI exercises the whole output path
    through a hardware-free null sink, so real driver negotiation and real
    hardware clocks remain environment-dependent.
  - **A few stereo-defined stages run on the front L/R pair only in a
    `>2`-channel stream.** Balance, crossfeed, stereo enhancement, and the
    output resampler leave the centre, surrounds, and LFE untouched (the mixer,
    aux bus, EQ, multiband compressor, convolution, bass enhancement, creative
    FX, and time-stretch carry per-channel state across every channel); the
    engine reports exactly which active stages are front-pair-only.
  - **Talkback is a primary-output, PCM-only monitor mix; feedback suppression
    is an opt-in howl suppressor, not AEC.** The microphone is downmixed to
    mono and summed into the front L/R pair after the program limiter while
    talkback is enabled; native DSD and DoP transports bypass it, and opt-in
    howl suppression (`feedback_suppression`) is not room echo cancellation.
  - **Sparse matrix FIR runs through the routing head, on stereo as well as
    multichannel.** A FIR route and a direct scalar route for the same
    source/destination sum, and the FIR partition latency is not compensated
    against the direct path, so a FIR-only profile must leave that matrix entry
    at zero.
  - **DAC correction is a device profile, not room correction.** Profiles are
    matched by device name and output rate; the engine neither measures nor
    derives them.
  - **Matrix-FIR multicore is CPU-only.** There is no worker-affinity pinning,
    no user-selectable block sizing, and no GPU convolution backend.
  - **The engine is bounded to 16 channels.** A configuration naming a channel
    above 15 is rejected and logged rather than silently folded.
  - **The apodizing counter is guidance, not a converter measurement.** It
    counts near-Nyquist energy incidents and recommends a filter; it does not
    measure a converter.
  - **The output ultrasonic `2x`/`4x`/`8x` selections are relative to the
    output clock family.** At ordinary PCM rates the stage reports itself
    inactive instead of installing a filter that cannot exist; the
    `20/30/40/50 kHz` selections are the ones that act at normal rates.
  - **Noise-shaper selection is captured per stream, not live.**
    `EngineConfig.noise_shaper` is read when each output stream is constructed
    and that converter keeps its own copy; a change applies at the next stream
    open, and one endpoint cannot reshape another.
  - **PCM→SDM prefers native DSD and can fall back to DoP.** With `sdm.dop`
    enabled, a stereo source whose native request fails is instead framed as
    DoP into an exclusive 24-bit PCM stream at `dsd_rate/16`;
    without it, or when that stream cannot be negotiated, the engine reports
    the PCM fallback rather than claiming DSD. DSD256 is still not real-time on
    a low-power dual-core.
  - **Summation headroom is an opt-in bus law, off by default.**
    `bus_summation` on the N-input mix bus defaults to `Off`, so eight
    unity-gain slots reach +18 dB coherent before the limiter;
    `InverseSqrt`/`InverseN` scale the bus by
    `1/√N`/`1/N`, weighted by each lane's applied gain, so a trimmed lane gives
    headroom back to the rest of the bus.
  - **`plugin-dylib` is not sandboxed.** Plugins run in-process behind only a
    `catch_unwind` boundary, so only load plugins you trust.

---

## Versioning and hardware realities

These are not limitations of the product, but they shape what you can expect.

- **Pre-1.0 formats can change.** Database schemas and settings formats may
  migrate between releases. Migrations run automatically and are one-way.
- **Exclusive output can be refused by the operating system.** ALSA, WASAPI
  Exclusive, ASIO, and CoreAudio hog mode all depend on device access that
  another application, a driver, or a permission prompt can deny. ShadowPlayer
  falls back to shared mode and reports the backend it actually got — this is
  true of every player, not a ShadowPlayer-specific gap.
- **Musepack (`.mpc`) and TAK (`.tak`) are not supported.** Neither format
  has a validated pure-Rust decoder in this tree, so both fail with a named
  error rather than being mis-parsed. This is a deliberate omission, not a
  missing feature.

---

## What ShadowPlayer is not

These are deliberate omissions, not missing features. They keep the app small,
predictable, and focused on the music you own.

- **Not a streaming client, account system, or telemetry product.** No cloud
  library, no cloud recommendation feed, no usage reporting. The on-device For
  You mix is computed locally and never uploaded. Auto-tagging, cover-art
  lookup, and the update check contact the network only
  when you invoke them.
- **Not a video player.** Audio is the product.
- **Not a Musepack or TAK player.** Neither format has a validated pure-Rust
  decoder in this tree, so both fail with a named error rather than being
  mis-parsed.
- **Not a background updater.** The update check is opt-in, downloads are
  SHA-256 verified, and installing is a deliberate act you perform.
- **Not a LAN remote-control server.** The control socket binds only to
  `127.0.0.1` and uses a fresh per-launch token.
- **Not a multi-window free-for-all.** A second launch activates the running
  window by default. Concurrent transports are an explicit Settings opt-in;
  the first window owns the remote-control socket.
- **Not a GUI-less library manager.** Headless mode deliberately exposes
  transport, seek, volume, metadata, and quit over the loopback socket. Library
  management, CD ripping, and the DSP studio are windowed features.
- **Not an installer for your operating system.** It produces native packages
  and verified downloads; applying them is your decision.

---

## Contributing

ShadowPlayer is two Rust workspaces — the player at the repository root and the
realtime engine under `crates/engine`. Start with
[`CONTRIBUTING.md`](CONTRIBUTING.md) for prerequisites, the commands CI runs,
and the test-a-claim rule. The engine's own contract
([`crates/engine/AGENTS.md`](crates/engine/AGENTS.md)) is mandatory reading
before touching DSP, the audio thread, or the C ABI.

- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — crate ownership, the signal
  path, and the realtime invariants.
- [`docs/LOCALIZATION.md`](docs/LOCALIZATION.md) — catalogue coverage, the
  English fallback, and how to add a string or a locale.
- [`SECURITY.md`](SECURITY.md) — how to report a vulnerability privately.
- [`CHANGELOG.md`](CHANGELOG.md) — what changed between releases.

---

## License

Apache-2.0 — see [`LICENSE`](LICENSE). The engine (`crates/engine`) is licensed
the same way and ships its own copy at `crates/engine/LICENSE-APACHE`.

### Recovering a portable Linux installation

When the built-in updater replaces a portable Linux executable or AppImage, it
keeps the last executable alongside it with `.previous` appended. If the new
version fails to launch, close ShadowPlayer, rename the new file out of the way
and rename the previous file to the original name. This restores the executable
only. For a Debian installation, use the package manager to change versions.
