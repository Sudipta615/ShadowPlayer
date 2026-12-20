//! Command processing and dispatch for the audio engine.
//!
//! The central `handle_command` method dispatches to handler methods defined
//! in the sibling files. Handlers are organized by concern:
//!
//! - [`playback`] — play/pause/stop/seek/speed/pitch/shutdown
//! - [`eq`] — EQ, graphic EQ, bass/treble shelves, preamp, mid-side
//! - [`dsp`] — stereo width, balance, dither, crossfeed, compressor, limiter,
//!   bit-perfect, precision, crossfade, resampler quality
//! - [`output`] — backend, device, sample rate policy, volume mode, fallback,
//!   output profiles, hardware/software volume, ASIO control panel
//! - [`multichannel`] — channel mix, policy, trim, routing, channel EQ,
//!   LFE, bass management
//! - [`lifecycle`] — Open, PrepareNext, RecoverStream, AutoRecoverStream,
//!   LoudnessScanComplete; also profile/device helpers

mod capture;
mod correction;
mod dsp;
mod eq;
mod lanes;
pub(crate) mod lifecycle;
mod multichannel;
mod output;
mod playback;
mod playlist;
mod talkback;

pub(crate) use correction::PendingMeasurement;

use crossbeam::channel::TryRecvError;
use log::warn;

use super::AudioEngine;
use crate::buffer::EngineCommand;

/// Merge a background loudness scan into tag-derived metadata. Tag values
/// always win; the scan only fills fields the tags left empty.
fn merge_scan_result(
    meta: &mut crate::dsp::LoudnessMetadata,
    result: Option<crate::decode::LoudnessScanResult>,
) {
    if let Some(r) = result {
        if meta.ebu_r128_loudness.is_none() {
            meta.ebu_r128_loudness = r.ebu_r128_loudness;
        }
        if meta.ebu_r128_peak.is_none() {
            meta.ebu_r128_peak = r.ebu_r128_peak_dbtp;
        }
        if meta.replaygain_track_db.is_none() {
            meta.replaygain_track_db = r.replaygain_track_db.or_else(|| {
                r.ebu_r128_loudness
                    .map(crate::standards::replaygain_2_track_db)
            });
        }
        if meta.replaygain_track_peak.is_none() {
            meta.replaygain_track_peak = r
                .replaygain_track_peak
                .or_else(|| r.ebu_r128_peak_dbtp.map(|dbtp| 10.0_f32.powf(dbtp / 20.0)));
        }
    }
}

impl AudioEngine {
    pub(super) fn process_commands(&mut self, initial_cmd: Option<EngineCommand>) -> usize {
        const MAX_COMMANDS_PER_TICK: usize = 64;
        let mut processed = 0usize;
        if let Some(cmd) = initial_cmd {
            self.handle_command(cmd);
            processed += 1;
        }
        loop {
            if processed >= MAX_COMMANDS_PER_TICK {
                log::debug!(
                    "process_commands: hit per-tick cap of {} commands; \
                     remaining commands will be processed next tick",
                    MAX_COMMANDS_PER_TICK
                );
                break;
            }
            match self.cmd_rx.try_recv() {
                Ok(cmd) => {
                    self.handle_command(cmd);
                    processed += 1;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    warn!("Command channel disconnected");
                    break;
                }
            }
        }
        processed
    }

    // ── Shared profile and device helpers ──────────────────────────────────
    // These are needed by mod.rs (start) and recovery.rs, so they must be
    // pub(super) from *this* module (where super = engine).

    /// The active output profile's backend preference, if any.
    pub(super) fn profile_backend(&self) -> Option<config::AudioBackend> {
        self.output_profile
            .as_ref()
            .and_then(|p| p.backend_preference)
    }

    /// (Re)select the output profile for the current device and apply it.
    pub(super) fn refresh_output_profile(&mut self) {
        let Some(device_name) = self.audio_output.as_ref().map(|o| o.device_name()) else {
            return;
        };
        let device_id = self.audio_output.as_ref().and_then(|o| o.device_id());
        let profile = self.output_profile.clone().or_else(|| {
            crate::output::OutputProfileLibrary::new()
                .select_for_device_with_id(&device_name, device_id.as_deref())
                .cloned()
        });
        match profile {
            Some(profile) => self.apply_output_profile(&profile),
            None => self.write_playback_info(|pb| pb.active_output_profile = None),
        }
    }

    /// Apply an output profile to the active stream and configuration.
    pub(super) fn apply_output_profile(&mut self, profile: &crate::output::OutputProfile) {
        use log::{info, warn};

        self.write_playback_info(|pb| pb.active_output_profile = Some(profile.id.clone()));
        let dsp = &profile.dsp;

        let preset = config::EqPreset {
            name: format!("profile:{}", profile.id),
            output_device_pattern: None,
            preamp_db: dsp.preamp_db,
            bands: dsp
                .eq_bands
                .iter()
                .map(|b| config::EqBandConfig {
                    enabled: b.enabled,
                    filter_type: config::FilterType::Peaking,
                    frequency: b.frequency,
                    gain_db: b.gain_db,
                    q: b.q,
                })
                .collect(),
        };
        if dsp.eq_enabled {
            let sr = self.output_sample_rate as f32;
            self.graph.with_graph(|g| {
                g.eq_mut().eq = crate::dsp::equalizer::ParametricEq::from_preset(sr, &preset)
            });
        } else {
            self.graph.set_eq_enabled(false);
        }
        self.graph.set_crossfeed_enabled(dsp.crossfeed_enabled);
        self.graph.set_stereo_width(dsp.stereo_width);
        self.graph
            .set_limiter_params(5.0, 0.5, 100.0, dsp.limiter_ceiling_db, false);
        self.graph.set_limiter_true_peak(dsp.true_peak_limiter);
        self.graph.set_limiter_enabled(true);

        if let Some(mode) = profile.volume_mode {
            if mode != self.config.volume_mode {
                self.config.volume_mode = mode;
                let has_hw = self
                    .audio_output
                    .as_ref()
                    .is_some_and(|o| o.supports_hardware_volume());
                match mode {
                    config::VolumeMode::HardwarePreferred if has_hw => {
                        self.graph.set_volume(1.0);
                    }
                    config::VolumeMode::HardwarePreferred => {
                        let message = "HardwarePreferred: endpoint volume unavailable for the active output; using software gain"
                            .to_string();
                        warn!("{message}");
                        self.write_playback_info(|pb| pb.volume_error = Some(message.clone()));
                    }
                    config::VolumeMode::HardwareOnly if has_hw => {
                        self.graph.set_volume(1.0);
                    }
                    config::VolumeMode::HardwareOnly => {
                        let message = "HardwareOnly: endpoint volume unavailable for the active output; software volume NOT applied"
                            .to_string();
                        warn!("{message}");
                        self.graph.set_volume(1.0);
                        self.write_playback_info(|pb| {
                            pb.volume_error = Some(message.clone());
                            pb.volume_path = None;
                        });
                    }
                    config::VolumeMode::SoftwareOnly | config::VolumeMode::SoftwareAllowed => {
                        let vol = self.playback_info.load().volume;
                        self.graph.set_volume(vol);
                    }
                }
            }
        }

        if let Some(rate) = profile.sample_rate_preference {
            if self.config.sample_rate_policy != config::SampleRatePolicy::Fixed(rate) {
                self.config.sample_rate_policy = config::SampleRatePolicy::Fixed(rate);
                if let Some(ref mut output) = self.audio_output {
                    let caps = output.capabilities();
                    let target = caps.best_rate_for_with_allowed(
                        self.clock.source_sample_rate,
                        &config::SampleRatePolicy::Fixed(rate),
                        &self.config.allowed_sample_rates,
                    );
                    if let Ok(actual) = output.reconfigure_sample_rate(target) {
                        self.output_sample_rate = actual;
                        self.graph.update_sample_rate(actual as f32);
                        // The monitor follows the PCM output clock.
                        self.sync_talkback();
                    }
                }
            }
        }

        if let Some(policy) = profile.dsd_policy {
            self.config.dsd_output = policy;
        }

        if let Some(quality) = profile.resampler_policy {
            if self.config.resampler_quality != quality {
                self.config.resampler_quality = quality;
                #[cfg(feature = "resample")]
                self.resampler_set_quality_all(quality);
            }
        }

        if let Some(policy) = profile.dither_policy {
            let desired = match policy {
                config::DitherPolicy::FollowGlobal => self.config.dither_enabled,
                config::DitherPolicy::ForceOn => true,
                config::DitherPolicy::ForceOff => false,
            };
            if self.config.dither_enabled != desired {
                self.config.dither_enabled = desired;
                if let Some(ref output) = self.audio_output {
                    output.set_dither_enabled(desired && !self.dsd.dop_active);
                }
            }
        }

        if let Some(ceiling) = profile.safety_ceiling_dbtp {
            self.graph
                .set_limiter_params(5.0, 0.5, 100.0, ceiling, false);
        }

        if let Some(ref routing) = profile.channel_routing {
            let routing = routing.clone();
            self.graph
                .with_graph(|g| g.routing_mut().trimmer.set_routing(&routing));
        }

        let device = self
            .audio_output
            .as_ref()
            .map(|o| o.device_name())
            .unwrap_or_default();
        info!(
            "Output profile '{}' applied (device '{}', EQ {}, crossfeed {}, limiter ceiling {:.1} dB)",
            profile.id,
            device,
            if dsp.eq_enabled { "on" } else { "off" },
            if dsp.crossfeed_enabled { "on" } else { "off" },
            dsp.limiter_ceiling_db
        );
    }

    /// Compile the graphic EQ model into the pipeline's parametric stage.
    ///
    /// The stage is resized in place through `set_band_layout`, which keeps the
    /// tone shelves, preamp, headroom and post-gain intact and recomputes the
    /// auto-headroom exactly once. Replacing the whole `ParametricEq` here used
    /// to drop those settings and, when shrinking the layout, left the tail of
    /// the previous layout running with stale frequencies.
    pub(super) fn sync_graphic_eq(&mut self) {
        self.config.graphic_eq.layout = self.graphic_eq.layout().clone();
        self.config.graphic_eq.gains_db = self.graphic_eq.gains().to_vec();
        self.config.graphic_eq.preamp_db = self.graphic_eq.preamp_db();
        self.config.graphic_eq.enabled = self.graphic_eq.enabled();
        if self.config.eq.mode != config::EqMode::Graphic {
            return;
        }
        // Drain any queued EQ NodeCmds (and swap in any pending generation)
        // before syncing GraphicEq directly so a previously queued SetEqEnabled
        // or SetEqAutoHeadroom cannot overwrite the graphic curve on next tick.
        self.graph.drain_queued_control();
        self.graph
            .with_graph(|g| self.graphic_eq.sync_into(&mut g.eq_mut().eq));
    }

    #[cfg(feature = "resample")]
    fn resampler_set_quality_all(&mut self, quality: config::ResamplerQuality) {
        use crate::engine::PlaybackStream;
        match &mut self.stream {
            Some(PlaybackStream::Single {
                resampler: Some(ref mut r),
                ..
            }) => r.set_quality(quality),
            Some(PlaybackStream::Transitioning {
                outgoing_resampler,
                incoming_resampler,
                ..
            }) => {
                if let Some(r) = outgoing_resampler {
                    r.set_quality(quality);
                }
                if let Some(r) = incoming_resampler {
                    r.set_quality(quality);
                }
            }
            _ => {}
        }
    }

    /// Republish the CLAP rack view from the live graph.
    ///
    /// Runs on the engine thread — which is the plugin's host main thread, the
    /// only place CLAP allows `params.get_info`, `params.get_value` and
    /// `state.save` to be called. The audio thread never touches this.
    fn publish_clap_view(&mut self, error: Option<String>) {
        #[cfg(feature = "clap-host")]
        let mut report = self
            .graph
            .with_graph(|g| g.plugin_mut().clap_node().map(|c| c.rack_report()))
            .unwrap_or_default();
        #[cfg(not(feature = "clap-host"))]
        let mut report = crate::dsp::clap_rack::ClapRackReport::default();

        // A command that failed brings its own message, which replaces anything
        // the node reported. A command that succeeded passes `None` and must
        // not wipe the node's own runtime error (a failed `process`) that
        // `rack_report` just published.
        if error.is_some() {
            report.error = error;
        }

        // A probe result describes a library file, not the loaded plugin, so it
        // outlives any change to what is loaded.
        let library = self.clap_view.load().library.clone();
        self.clap_view
            .store(std::sync::Arc::new(crate::dsp::clap_rack::ClapRackView {
                rack: report,
                library,
            }));
    }

    /// Reflect a parameter the host just set, without asking the plugin for the
    /// value.
    ///
    /// The change reaches the plugin only when the audio thread applies the
    /// parameter event at the next block boundary, so re-reading the *value* now
    /// would publish the previous one and make the control snap back under the
    /// user's cursor.
    ///
    /// The *text* is a different matter: it is the plugin's own rendering of a
    /// number the host has already decided on, so asking for it here is both
    /// safe and necessary — an enumerated parameter would otherwise keep showing
    /// the label of the value it used to have.
    fn note_clap_param(&mut self, id: u32, value: f64) {
        #[cfg(feature = "clap-host")]
        let text = self
            .graph
            .with_graph(|g| {
                g.plugin_mut()
                    .clap_node()
                    .and_then(|c| c.param_text(id, value))
            })
            .unwrap_or_default();
        #[cfg(not(feature = "clap-host"))]
        let text = String::new();

        let mut view = (**self.clap_view.load()).clone();
        if let Some(param) = view.rack.params.iter_mut().find(|p| p.id == id) {
            param.value = value;
            if !text.is_empty() {
                param.value_text = text;
            }
            view.rack.error = None;
            self.clap_view.store(std::sync::Arc::new(view));
        }
    }

    /// Dispatch a single engine command to the appropriate handler.
    fn handle_command(&mut self, cmd: EngineCommand) {
        match cmd {
            // ── Whole-engine reconfiguration ──
            EngineCommand::Reconfigure(config) => {
                self.handle_reconfigure(config);
            }
            EngineCommand::LoadPreset(preset) => {
                self.handle_load_preset(preset);
            }

            // ── Playback ──
            EngineCommand::Play => self.handle_play(),
            EngineCommand::Pause => self.handle_pause(),
            EngineCommand::Stop => self.handle_stop(),
            EngineCommand::Seek(pos) => self.handle_seek(pos),
            EngineCommand::SetSpeed(speed) => self.handle_set_speed(speed),
            EngineCommand::SetPitch(semitones) => self.handle_set_pitch(semitones),
            EngineCommand::Shutdown => self.handle_shutdown(),

            // ── Multi-track lanes ──
            EngineCommand::AddTrack(source) => self.handle_add_track(source),
            EngineCommand::RemoveTrack(slot) => self.handle_remove_track(slot),
            EngineCommand::AddTrackAt { slot, source } => self.handle_add_track_at(slot, source),
            EngineCommand::SetTrackGain { slot, gain } => self.handle_set_track_gain(slot, gain),
            EngineCommand::SetTrackPan { slot, pan } => self.handle_set_track_pan(slot, pan),
            EngineCommand::SetTrackMasterGain { slot, gain } => {
                self.handle_set_track_master_gain(slot, gain)
            }
            EngineCommand::SetTrackSend { slot, gain } => self.handle_set_track_send(slot, gain),
            EngineCommand::DuckTracks {
                source_slot,
                targets,
                threshold_db,
                depth_db,
                attack_ms,
                release_ms,
            } => self.handle_duck_tracks(
                source_slot,
                targets,
                threshold_db,
                depth_db,
                attack_ms,
                release_ms,
            ),

            // ── Volume ──
            EngineCommand::SetVolume(vol) => self.set_volume(vol),
            EngineCommand::SetVolumeDb(db) => self.set_volume_db(db),

            // ── EQ ──
            EngineCommand::SetEqEnabled(enabled) => self.handle_set_eq_enabled(enabled),
            EngineCommand::SetEqMode(mode) => self.handle_set_eq_mode(mode),
            EngineCommand::SetEqAutoHeadroom(enabled) => self.handle_set_eq_auto_headroom(enabled),
            EngineCommand::SetEqMatchOutputLevel(enabled) => {
                self.handle_set_eq_match_output_level(enabled);
            }
            EngineCommand::SetDynamicEqEnabled(enabled) => {
                self.handle_set_dynamic_eq_enabled(enabled);
            }
            EngineCommand::SetDynamicEqBand { index, params } => {
                self.handle_set_dynamic_eq_band(index, params);
            }
            EngineCommand::SetEqBand {
                index,
                frequency,
                gain_db,
                q,
                enabled,
            } => self.handle_set_eq_band(index, frequency, gain_db, q, enabled),
            EngineCommand::SetEqBandParams {
                index,
                frequency,
                gain_db,
                q,
                filter_type,
                enabled,
            } => self.handle_set_eq_band_params(index, frequency, gain_db, q, filter_type, enabled),
            EngineCommand::SetEqBands(bands) => self.handle_set_eq_bands(bands),
            EngineCommand::SetEqPreset(preset) => self.handle_set_eq_preset(preset),
            EngineCommand::SetGraphicEqLayout(layout) => self.handle_set_graphic_eq_layout(layout),
            EngineCommand::SetGraphicEqSlider { band, gain_db } => {
                self.handle_set_graphic_eq_slider(band, gain_db)
            }
            EngineCommand::SetGraphicEqPreamp(db) => self.handle_set_graphic_eq_preamp(db),
            EngineCommand::SetGraphicEqState {
                layout,
                gains_db,
                preamp_db,
                enabled,
                auto_headroom,
            } => self.handle_set_graphic_eq_state(
                layout,
                gains_db,
                preamp_db,
                enabled,
                auto_headroom,
            ),
            EngineCommand::SetGraphicEqEnabled(enabled) => {
                self.handle_set_graphic_eq_enabled(enabled)
            }
            EngineCommand::SetBassShelf(db) => self.handle_set_bass_shelf(db),
            EngineCommand::SetTrebleShelf(db) => self.handle_set_treble_shelf(db),
            EngineCommand::SetToneConfig(tone) => self.handle_set_tone_config(tone),
            EngineCommand::SetPreamp(db) => self.handle_set_preamp(db),
            EngineCommand::SetMidsideEq(enabled) => self.handle_set_midside_eq(enabled),

            // ── DSP ──
            EngineCommand::SetStereoWidth(width) => self.handle_set_stereo_width(width),
            EngineCommand::SetBassEnhancer(config) => self.handle_set_bass_enhancer(config),
            EngineCommand::SetBalance(balance) => self.handle_set_balance(balance),
            EngineCommand::SetDitherEnabled(enabled) => self.handle_set_dither_enabled(enabled),
            EngineCommand::SetCrossfeedEnabled(enabled) => {
                self.handle_set_crossfeed_enabled(enabled)
            }
            EngineCommand::SetCrossfeedProfile(profile) => {
                self.handle_set_crossfeed_profile(profile)
            }
            EngineCommand::SetCrossfeedCustomParams {
                frequency_hz,
                q,
                delay_ms,
            } => self.handle_set_crossfeed_custom_params(frequency_hz, q, delay_ms),
            EngineCommand::SetFxConfig(config) => self.handle_set_fx_config(config),
            EngineCommand::SetCompressorEnabled(enabled) => {
                self.handle_set_compressor_enabled(enabled)
            }
            EngineCommand::SetCompressorBandParams {
                band,
                threshold_db,
                ratio,
                attack_ms,
                release_ms,
                makeup_gain_db,
            } => self.handle_set_compressor_band_params(
                band,
                threshold_db,
                ratio,
                attack_ms,
                release_ms,
                makeup_gain_db,
            ),
            EngineCommand::SetPrecisionMode(mode) => self.handle_set_precision_mode(mode),
            EngineCommand::SetDsdOutput(output) => self.handle_set_dsd_output(output),
            EngineCommand::SetDsdNoiseFilter(filter) => self.handle_set_dsd_noise_filter(filter),
            EngineCommand::SetUltrasonicFilter(filter) => self.handle_set_ultrasonic_filter(filter),
            EngineCommand::SetResamplerFilter(filter) => self.handle_set_resampler_filter(filter),
            EngineCommand::SetResamplerCutoffRatio(ratio) => {
                self.handle_set_resampler_cutoff_ratio(ratio)
            }
            EngineCommand::SetAllowedSampleRates(rates) => {
                self.handle_set_allowed_sample_rates(rates)
            }
            EngineCommand::SetDacWarmupMs(ms) => self.handle_set_dac_warmup_ms(ms),
            EngineCommand::SetNoiseShaper(shaper) => self.handle_set_noise_shaper(shaper),
            EngineCommand::SetSdmConfig(cfg) => self.handle_set_sdm_config(cfg),
            EngineCommand::SetDacCorrection(cfg) => self.handle_set_dac_correction(cfg),
            EngineCommand::SetBitPerfect(enabled) => self.handle_set_bit_perfect(enabled),
            EngineCommand::SetLimiterMode(mode) => self.handle_set_limiter_mode(mode),
            EngineCommand::SetLimiterTruePeak(enabled) => {
                self.handle_set_limiter_true_peak(enabled)
            }
            EngineCommand::SetResamplerQuality(quality) => {
                self.handle_set_resampler_quality(quality)
            }
            EngineCommand::SetCrossfadeConfig(cfg) => self.handle_set_crossfade_config(cfg),
            EngineCommand::SetCrossfadeCurve(curve) => self.handle_set_crossfade_curve(curve),
            EngineCommand::SetTransitionMode(mode) => self.handle_set_transition_mode(mode),
            EngineCommand::SetSpeedMode(mode) => self.handle_set_speed_mode(mode),

            // ── Output ──
            EngineCommand::SetOutputBackend(backend) => self.handle_set_output_backend(backend),
            EngineCommand::SetOutputDevice(device) => self.handle_set_output_device(device),
            #[cfg(feature = "audio-output")]
            EngineCommand::SetEndpoints(configs) => self.handle_set_endpoints(configs),
            #[cfg(feature = "audio-output")]
            EngineCommand::UpsertEndpoint(endpoint) => self.handle_upsert_endpoint(endpoint),
            #[cfg(feature = "audio-output")]
            EngineCommand::RemoveEndpoint(id) => self.handle_remove_endpoint(id),
            EngineCommand::SetAuxInsert { enabled, wet_mix } => {
                self.graph.set_aux_insert(enabled, wet_mix);
            }
            EngineCommand::SetConvolutionWetMix(mix) => {
                self.handle_set_convolution_wet_mix(mix);
            }

            // ── Plugin host ──
            EngineCommand::SetPluginEnabled(enabled) => {
                self.graph.set_plugin_enabled(enabled);
            }
            EngineCommand::SetPluginParams(pairs) => {
                let mut batch = plugin_abi::PluginParams::empty();
                for &(index, value) in pairs.iter() {
                    batch.push(index, value);
                }
                self.graph.set_plugin_params(batch);
            }
            EngineCommand::SetClapPluginEnabled(enabled) => {
                self.graph.set_clap_plugin_enabled(enabled);
                if let Some(slot) = self
                    .config
                    .plugins
                    .slots
                    .iter_mut()
                    .find(|s| s.source.starts_with("clap:"))
                {
                    slot.enabled = enabled;
                }
                {
                    let mut view = (**self.clap_view.load()).clone();
                    view.rack.bypassed = !enabled;
                    self.clap_view.store(std::sync::Arc::new(view));
                }
            }
            EngineCommand::SetClapPluginParam { id, value } => {
                self.graph.set_clap_plugin_param(id, value);
                if let Some(slot) = self
                    .config
                    .plugins
                    .slots
                    .iter_mut()
                    .find(|s| s.source.starts_with("clap:"))
                {
                    if let Some(p) = slot.params.iter_mut().find(|(pid, _)| *pid == id) {
                        p.1 = value as f32;
                    } else {
                        slot.params.push((id, value as f32));
                    }
                }
                self.note_clap_param(id, value);
            }
            EngineCommand::LoadClapPlugin { path, plugin_id } => {
                #[cfg(feature = "clap-host")]
                let error = {
                    let p = std::path::Path::new(&path);
                    if !p.is_file() {
                        Some(format!("No such CLAP library: {path}"))
                    } else {
                        let rate = self.output_sample_rate as f32;
                        let mut clap_node = crate::dsp::graph2::prod::ClapPluginHostNode::new(rate);
                        match clap_node.load_plugin(p, plugin_id.as_deref()) {
                            Ok(()) => {
                                self.graph.with_graph(|g| {
                                    g.plugin_mut().attach_clap(clap_node);
                                });
                                let src = if let Some(ref id) = plugin_id {
                                    format!("clap:{}#{}", path, id)
                                } else {
                                    format!("clap:{}", path)
                                };
                                if let Some(slot) = self
                                    .config
                                    .plugins
                                    .slots
                                    .iter_mut()
                                    .find(|s| s.source.starts_with("clap:"))
                                {
                                    slot.source = src;
                                    slot.enabled = true;
                                } else {
                                    self.config.plugins.slots.push(config::PluginSlotConfig {
                                        source: src,
                                        enabled: true,
                                        params: Vec::new(),
                                        state: None,
                                    });
                                }
                                None
                            }
                            Err(e) => {
                                warn!("CLAP load failed for {path}: {e}");
                                Some(format!("{path}: {e}"))
                            }
                        }
                    }
                };

                #[cfg(not(feature = "clap-host"))]
                let error = {
                    let _ = (&path, &plugin_id);
                    Some("This build was compiled without CLAP host support".to_string())
                };

                self.publish_clap_view(error);
            }
            EngineCommand::UnloadClapPlugin => {
                #[cfg(feature = "clap-host")]
                {
                    self.graph.with_graph(|g| {
                        g.plugin_mut().detach_clap();
                    });
                    self.config
                        .plugins
                        .slots
                        .retain(|s| !s.source.starts_with("clap:"));
                }
                self.publish_clap_view(None);
            }
            EngineCommand::RefreshClapPlugin => {
                self.publish_clap_view(None);
            }
            EngineCommand::ProbeClapLibrary { path } => {
                #[cfg(feature = "clap-host")]
                {
                    // Loading a library runs its static initialisers, and a
                    // plugin is free to be slow about it. Nothing here is on
                    // the audio path, so probe on a scratch thread rather than
                    // stalling the engine thread that also drives playback.
                    let view = std::sync::Arc::clone(&self.clap_view);
                    std::thread::spawn(move || {
                        let probe = match crate::dsp::graph2::prod::ClapPluginHostNode::discover(
                            std::path::Path::new(&path),
                        ) {
                            Ok(plugins) => crate::dsp::clap_rack::ClapLibraryProbe {
                                path,
                                plugins,
                                error: None,
                            },
                            Err(e) => {
                                warn!("CLAP probe failed for {path}: {e}");
                                crate::dsp::clap_rack::ClapLibraryProbe {
                                    path,
                                    plugins: Vec::new(),
                                    error: Some(e),
                                }
                            }
                        };
                        let mut next = (**view.load()).clone();
                        next.library = Some(probe);
                        view.store(std::sync::Arc::new(next));
                    });
                }
                #[cfg(not(feature = "clap-host"))]
                {
                    let _ = path;
                }
            }
            EngineCommand::SaveClapState => {
                #[cfg(feature = "clap-host")]
                {
                    let captured = self
                        .graph
                        .with_graph(|g| g.plugin_mut().clap_node().map(|c| c.save_state()));
                    match captured {
                        Some(Ok(bytes)) => {
                            if let Ok(mut slot) = self.clap_state.lock() {
                                *slot = Some(bytes);
                            }
                        }
                        Some(Err(e)) => {
                            warn!("CLAP state save failed: {e}");
                            self.publish_clap_view(Some(e));
                        }
                        None => {
                            self.publish_clap_view(Some("No CLAP plugin is loaded".to_string()));
                        }
                    }
                }
            }
            EngineCommand::LoadClapState { bytes } => {
                #[cfg(feature = "clap-host")]
                {
                    let restored = self.graph.with_graph(|g| {
                        g.plugin_mut().clap_node_mut().map(|c| c.load_state(&bytes))
                    });
                    let error = match restored {
                        Some(Ok(())) => None,
                        Some(Err(e)) => {
                            warn!("CLAP state restore failed: {e}");
                            Some(e)
                        }
                        None => Some("No CLAP plugin is loaded".to_string()),
                    };
                    if error.is_none() {
                        // Keep the session restoring what the user hears:
                        // graph construction replays `state` on startup.
                        if let Some(slot) = self
                            .config
                            .plugins
                            .slots
                            .iter_mut()
                            .find(|s| s.source.starts_with("clap:"))
                        {
                            slot.state = Some(bytes);
                        }
                    }
                    // The plugin is the authority on its parameters again.
                    self.publish_clap_view(error);
                }
                #[cfg(not(feature = "clap-host"))]
                {
                    let _ = bytes;
                }
            }
            EngineCommand::OpenClapGui => {
                #[cfg(feature = "clap-host")]
                {
                    let opened = self
                        .graph
                        .with_graph(|g| g.plugin_mut().clap_node_mut().map(|c| c.open_gui()));
                    match opened {
                        Some(Ok(())) => {}
                        Some(Err(e)) => warn!("CLAP editor: {e}"),
                        None => warn!("CLAP editor: no plugin is loaded"),
                    }
                    // The reason lives in `rack.gui.error`, not in the load
                    // failure slot; publish the node's report unchanged.
                    self.publish_clap_view(None);
                }
            }
            EngineCommand::CloseClapGui => {
                #[cfg(feature = "clap-host")]
                {
                    self.graph.with_graph(|g| {
                        if let Some(node) = g.plugin_mut().clap_node_mut() {
                            node.close_gui();
                        }
                    });
                    self.publish_clap_view(None);
                }
            }
            EngineCommand::ResizeClapGui { width, height } => {
                #[cfg(feature = "clap-host")]
                {
                    let resized = self.graph.with_graph(|g| {
                        g.plugin_mut()
                            .clap_node_mut()
                            .map(|c| c.resize_gui(width, height))
                    });
                    match resized {
                        Some(Ok(())) => {}
                        Some(Err(e)) => warn!("CLAP editor resize: {e}"),
                        None => warn!("CLAP editor resize: no plugin is loaded"),
                    }
                    self.publish_clap_view(None);
                }
                #[cfg(not(feature = "clap-host"))]
                {
                    let _ = (width, height);
                }
            }

            // ── Spatial master ──
            EngineCommand::SetSpatialQuality(q) => {
                use crate::spatial::SpatialQuality as Sq;
                let q = match q {
                    config::SpatialQuality::Low => Sq::Low,
                    config::SpatialQuality::Medium => Sq::Medium,
                    config::SpatialQuality::High => Sq::High,
                    config::SpatialQuality::Ultra => Sq::Ultra,
                };
                self.config.spatial.quality = match q {
                    Sq::Low => config::SpatialQuality::Low,
                    Sq::Medium => config::SpatialQuality::Medium,
                    Sq::High => config::SpatialQuality::High,
                    Sq::Ultra => config::SpatialQuality::Ultra,
                };
                self.graph.with_graph(|g| g.spatial_mut().set_quality(q));
            }
            EngineCommand::SetSpatialVoice {
                enabled,
                capacity,
                full_quality_capacity,
                policy,
            } => {
                use crate::spatial::VoicePriority as Vp;
                {
                    let v = &mut self.config.spatial.voice;
                    v.enabled = enabled;
                    v.capacity = capacity;
                    v.full_quality_capacity = full_quality_capacity;
                    v.policy = policy;
                }
                let policy = match policy {
                    config::VoicePriority::Fixed => Vp::Fixed,
                    config::VoicePriority::DistanceWeighted => Vp::DistanceWeighted,
                    config::VoicePriority::GainWeighted => Vp::GainWeighted,
                    config::VoicePriority::UserDefined => Vp::UserDefined,
                    config::VoicePriority::AdaptiveAudibility => Vp::AdaptiveAudibility,
                };
                self.graph.with_graph(|g| {
                    g.spatial_mut()
                        .set_voice(enabled, capacity, full_quality_capacity, policy)
                });
            }
            EngineCommand::SetSpatialAutomation {
                object,
                kind,
                curve,
                time_secs,
            } => {
                let obj = object as usize;
                self.graph.with_graph(|g| {
                    let n = g.spatial_mut();
                    n.set_program_automation(obj, kind, curve.clone());
                    n.set_automation_time(time_secs);
                });
            }
            EngineCommand::SetSpatialAutomationTime(seconds) => {
                self.graph
                    .with_graph(|g| g.spatial_mut().set_automation_time(seconds));
            }
            // Listener motion: target pose + glide policy ride
            // the graph's queued control surface (block-boundary SPSC).
            EngineCommand::SetSpatialListenerPose {
                orientation,
                position,
            } => {
                self.graph.set_spatial_listener_pose(orientation, position);
            }
            EngineCommand::SetSpatialListenerTracking {
                smoothing_ms,
                max_angular_rate_deg_s,
            } => {
                self.graph
                    .set_spatial_listener_tracking(smoothing_ms, max_angular_rate_deg_s);
            }
            // ── Scene animation cues ──
            EngineCommand::SetSpatialCues(cues) => {
                self.graph.set_spatial_cues(&cues);
            }
            EngineCommand::TriggerSpatialCue(name) => {
                self.graph.trigger_spatial_cue(&name);
            }
            EngineCommand::StopSpatialCue(target) => {
                self.graph.stop_spatial_cue(target);
            }
            EngineCommand::StopAllSpatialCues => {
                self.graph.stop_all_spatial_cues();
            }

            // ── Correction ──
            EngineCommand::SetCorrectionEnabled(enabled) => {
                self.handle_set_correction_enabled(enabled)
            }
            EngineCommand::SetCorrectionDepth(depth) => self.handle_set_correction_depth(depth),
            EngineCommand::RestoreCorrection { path, enabled } => {
                self.restore_correction(path, enabled)
            }
            EngineCommand::LoadCorrectionIr(path) => self.handle_load_correction_ir(path),
            EngineCommand::MeasureRoom {
                seconds,
                pre_emphasis,
                input_device,
            } => self.handle_measure_room(seconds, pre_emphasis, input_device),
            EngineCommand::CancelRoomMeasurement => self.handle_cancel_room_measurement(),
            EngineCommand::SetSampleRatePolicy(policy) => {
                self.handle_set_sample_rate_policy(policy)
            }
            EngineCommand::SetVolumeMode(mode) => self.handle_set_volume_mode(mode),
            EngineCommand::SetFallbackPolicy(policy) => self.handle_set_fallback_policy(policy),
            EngineCommand::SetOutputProfile(profile) => self.handle_set_output_profile(profile),
            EngineCommand::ClearOutputProfile => self.handle_clear_output_profile(),
            EngineCommand::OpenAsioControlPanel => self.handle_open_asio_control_panel(),

            // ── Multichannel ──
            EngineCommand::SetChannelMix(cfg) => self.handle_set_channel_mix(cfg),
            EngineCommand::SetChannelPolicy(policy) => self.handle_set_channel_policy(policy),
            EngineCommand::SetChannelTrim(cfg) => self.handle_set_channel_trim(cfg),
            EngineCommand::SetChannelRouting(cfg) => self.handle_set_channel_routing(cfg),
            EngineCommand::SetChannelEq(cfg) => self.handle_set_channel_eq(cfg),
            EngineCommand::SetLfeConfig(cfg) => self.handle_set_lfe_config(cfg),
            EngineCommand::SetBassManagement(cfg) => self.handle_set_bass_management(cfg),

            // ── Lifecycle ──
            EngineCommand::Open(source) => self.handle_open(source),
            EngineCommand::PrepareNext(source) => self.handle_prepare_next(source),
            EngineCommand::RecoverStream => self.handle_recover_stream(),
            EngineCommand::AutoRecoverStream => self.handle_auto_recover_stream(),
            EngineCommand::LoudnessScanComplete { path, result } => {
                self.handle_loudness_scan_complete(path, result)
            }
            EngineCommand::WriteLoudnessTags(path) => self.handle_write_loudness_tags(path),

            // ── Playlist ──
            EngineCommand::Enqueue(source) => self.handle_enqueue(source),
            EngineCommand::Dequeue => self.handle_dequeue(),
            EngineCommand::RemoveFromPlaylist(index) => self.handle_remove_from_playlist(index),
            EngineCommand::ClearPlaylist => self.handle_clear_playlist(),
            EngineCommand::PlayIndex(index) => self.handle_play_index(index),
            EngineCommand::Next => self.handle_next(),
            EngineCommand::Previous => self.handle_previous(),
            EngineCommand::SetRepeatMode(mode) => self.handle_set_repeat_mode(mode),
            EngineCommand::SetShuffle(enabled) => self.handle_set_shuffle(enabled),
            EngineCommand::EnqueueCueSheet { path, pregap } => {
                self.handle_enqueue_cue_sheet(path, pregap)
            }
            EngineCommand::LoadPlaylistFile(path) => self.handle_load_playlist_file(path),
            EngineCommand::SavePlaylistFile(path) => self.handle_save_playlist_file(path),

            // ── Capture ──
            EngineCommand::CaptureStart { path, device } => self.handle_capture_start(path, device),
            EngineCommand::CaptureStartInput { path, device } => {
                self.handle_capture_start_input(path, device)
            }
            EngineCommand::EnumerateInputDevices => self.handle_enumerate_inputs(),
            EngineCommand::CaptureStop => self.handle_capture_stop(),

            // ── Talkback / duplex monitor ──
            EngineCommand::SetTalkback(config) => self.handle_set_talkback(config),
            EngineCommand::SetTalkbackEnabled(enabled) => self.handle_set_talkback_enabled(enabled),

            // ── Runtime DSP & Mix Controls (Punch List P1 Items 20 & 21) ──
            EngineCommand::SetSpatialEnabled(enabled) => {
                self.config.spatial.enabled = enabled;
                self.graph.set_spatial_enabled(enabled);
            }
            EngineCommand::SetSpatialScreen {
                center_azimuth_deg,
                half_width_deg,
                elevation_deg,
                gain,
            } => {
                self.config.spatial.center_azimuth_deg = center_azimuth_deg;
                self.config.spatial.half_width_deg = half_width_deg;
                self.config.spatial.elevation_deg = elevation_deg;
                self.config.spatial.gain = gain;
                self.graph.set_spatial_screen(
                    center_azimuth_deg,
                    half_width_deg,
                    elevation_deg,
                    gain,
                );
            }
            EngineCommand::SetSpatialRoom {
                enabled,
                width,
                depth,
                height,
                absorption,
                reflection_order,
                rt60_ms,
                late_mix,
                late_distance,
                wet,
            } => {
                {
                    let r = &mut self.config.spatial.room;
                    r.enabled = enabled;
                    r.width = width;
                    r.depth = depth;
                    r.height = height;
                    r.absorption = absorption;
                    r.reflection_order = reflection_order;
                    r.rt60_ms = rt60_ms;
                    r.late_mix = late_mix;
                    r.late_distance = late_distance;
                    r.wet = wet;
                }
                self.graph.set_spatial_room(
                    enabled,
                    width,
                    depth,
                    height,
                    absorption,
                    reflection_order,
                    rt60_ms,
                    late_mix,
                    late_distance,
                    wet,
                );
            }
            EngineCommand::SetSpatialAir(air) => {
                self.graph.set_spatial_air(air);
            }
            EngineCommand::SetSpatialListener {
                yaw_deg,
                pitch_deg,
                roll_deg,
            } => {
                self.config.spatial.listener_yaw_deg = yaw_deg;
                self.config.spatial.listener_pitch_deg = pitch_deg;
                self.config.spatial.listener_roll_deg = roll_deg;
                self.graph
                    .set_spatial_listener(yaw_deg, pitch_deg, roll_deg);
            }
            EngineCommand::SetHrtfProfile(id) => {
                let applied = self
                    .graph
                    .with_graph(|g| g.spatial_mut().set_hrtf_profile(&id));
                if !applied {
                    // A profile the manager does not have must not be a silent
                    // no-op: the settings field would keep the typed name while
                    // the renderer kept the previous head model.
                    log::warn!("HRTF profile '{id}' is not available; keeping the active one");
                }
            }
            EngineCommand::SetLimiterEnabled(enabled) => {
                self.handle_set_limiter_enabled(enabled);
            }
            EngineCommand::SetLimiterParams {
                lookahead_ms,
                attack_ms,
                release_ms,
                ceiling_db,
                soft_clip,
            } => {
                self.handle_set_limiter_params(
                    lookahead_ms,
                    attack_ms,
                    release_ms,
                    ceiling_db,
                    soft_clip,
                );
            }
            EngineCommand::SetCompressorBandFeatures {
                band,
                knee_db,
                detector,
                stereo_link,
            } => {
                if let Some(b) = self.multiband_band_mut(band) {
                    b.knee_db = knee_db;
                    b.stereo_link = stereo_link;
                }
                self.graph
                    .set_compressor_band_features(band, knee_db, detector, stereo_link);
            }
            EngineCommand::SetStereoEnhancerEnabled(enabled) => {
                self.handle_set_stereo_enhancer_enabled(enabled);
            }
            EngineCommand::SetLoudnessMode(mode) => {
                let dsp_mode = match mode {
                    config::LoudnessMode::Off => crate::dsp::LoudnessMode::Off,
                    config::LoudnessMode::TrackReplayGain => {
                        crate::dsp::LoudnessMode::TrackReplayGain
                    }
                    config::LoudnessMode::AlbumReplayGain => {
                        crate::dsp::LoudnessMode::AlbumReplayGain
                    }
                    config::LoudnessMode::EbuR128 => crate::dsp::LoudnessMode::EbuR128,
                };
                self.graph.set_loudness_mode(dsp_mode);
            }
            EngineCommand::SetSlotTrim {
                slot,
                channel,
                gain_db,
                invert_polarity,
            } => {
                self.graph
                    .set_slot_trim(slot, channel, gain_db, invert_polarity);
            }
            EngineCommand::SetAux {
                enabled,
                return_gain,
            } => {
                self.graph.set_aux(enabled, return_gain);
            }
            EngineCommand::SetInputMute { slot, muted } => {
                self.graph.set_input_mute(slot, muted);
            }
            EngineCommand::SetInputActive { slot, active } => {
                self.graph.set_input_active(slot, active);
            }
            EngineCommand::SetBusSummation(law) => {
                self.config.bus_summation = law;
                // The scale lives in the mix node, so the new law becomes
                // audible on the next prepared generation. A generation swap
                // is glitch-free by construction and this is a rare, deliberate
                // policy change, not a per-block control.
                self.graph.reconfigure(&self.config);
                self.sync_graphic_eq();
                log::info!("Mix-bus summation headroom: {}", law.as_str());
            }
            EngineCommand::SetSlotAutomation {
                slot,
                kind,
                curve,
                time_secs,
            } => {
                let target = match kind {
                    0 => crate::dsp::graph2::prod::AutomationTarget::Gain,
                    1 => crate::dsp::graph2::prod::AutomationTarget::Pan,
                    _ => crate::dsp::graph2::prod::AutomationTarget::Send,
                };
                if let Some(c) = curve {
                    let sr = (self.output_sample_rate as f32).max(1.0);
                    let initial_frame = (time_secs.max(0.0) * sr) as usize;
                    let points: Vec<crate::dsp::graph2::prod::AutomationPoint> = c
                        .keyframes()
                        .iter()
                        .take(crate::dsp::graph2::prod::MAX_AUTOMATION_POINTS)
                        .map(|&(t, v)| crate::dsp::graph2::prod::AutomationPoint {
                            frame: (t.max(0.0) * sr) as usize,
                            value: v,
                        })
                        .collect();
                    self.graph
                        .set_slot_automation_at_frame(slot, target, &points, initial_frame);
                } else {
                    self.graph.clear_slot_automation(slot);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::buffer::EngineCommand;
    use crate::engine::AudioEngine;
    use config::{CrossfeedProfile, LimiterMode};

    /// A runtime DSP command must land in `self.config` as well as the graph.
    ///
    /// A generation rebuild (track change, rate change, layout change,
    /// `Reconfigure`) replays `apply_config` from `self.config`, so a value that
    /// only reached the graph is silently discarded on the next rebuild. The
    /// player writes its spatial screen, room and limiter from the studio, and
    /// every one of those used to revert — a widened screen snapped back to 30°,
    /// a room's wet went back to the config file's value — the moment the
    /// engine changed generation.
    ///
    /// One test, not several: the DSP graph is process-global in this build, so
    /// two engine tests running in parallel would write each other's state.
    #[test]
    fn runtime_dsp_commands_survive_a_config_replay() {
        // `ManuallyDrop`: `AudioEngine::drop` writes the live spatial scene and
        // DSP state to the user's data directory — by design, so a session
        // restores what the user tuned. In a test that would leak these values
        // into every later engine in this process (and into the developer's own
        // player), and would still do it on a panic. The engine is never
        // started, so there is no thread to leak with the value.
        let mut engine = std::mem::ManuallyDrop::new(AudioEngine::new_default().unwrap());

        engine.handle_command(EngineCommand::SetSpatialScreen {
            center_azimuth_deg: 12.0,
            half_width_deg: 45.0,
            elevation_deg: 6.0,
            gain: 0.8,
        });
        engine.handle_command(EngineCommand::SetSpatialRoom {
            enabled: true,
            width: 6.0,
            depth: 5.0,
            height: 2.6,
            absorption: 0.5,
            reflection_order: 2,
            rt60_ms: 420.0,
            late_mix: 0.6,
            late_distance: true,
            wet: 0.35,
        });
        engine.handle_command(EngineCommand::SetSpatialListener {
            yaw_deg: 15.0,
            pitch_deg: 2.0,
            roll_deg: -1.0,
        });
        engine.handle_command(EngineCommand::SetLimiterParams {
            lookahead_ms: 7.0,
            attack_ms: 1.5,
            release_ms: 250.0,
            ceiling_db: -2.0,
            soft_clip: true,
        });
        engine.handle_command(EngineCommand::SetCrossfeedProfile(CrossfeedProfile::Jmeier));

        // Controls and configs are queued for the next block boundary; the
        // engine's single-threaded tick drains them immediately after dispatch.
        engine.graph.drain_queued_control();

        // What the engine does when it rebuilds its graph.
        let persisted = engine.config.clone();
        engine.set_config(persisted);
        engine.graph.drain_queued_control();

        let (center, half_width, elevation, gain) =
            engine.graph.with_graph(|g| g.spatial_mut().screen());
        assert_eq!(
            (center, half_width, elevation, gain),
            (12.0, 45.0, 6.0, 0.8)
        );
        let room = engine.graph.with_graph(|g| g.spatial_mut().room());
        assert!(room.0, "room enable reverted");
        assert_eq!(room.5, 2, "reflection order reverted");
        assert!((room.6 - 420.0).abs() < 1e-3, "rt60 reverted: {}", room.6);
        assert!(
            (room.9 - 0.35).abs() < 1e-3,
            "room wet reverted: {}",
            room.9
        );
        let (yaw, pitch, roll) = engine.graph.with_graph(|g| g.spatial_mut().listener());
        // The listener angle round-trips through radians, so compare with a
        // tolerance rather than bit equality.
        assert!((yaw - 15.0).abs() < 1e-3, "yaw {yaw}");
        assert!((pitch - 2.0).abs() < 1e-3, "pitch {pitch}");
        assert!((roll + 1.0).abs() < 1e-3, "roll {roll}");

        assert!(
            (engine.config.limiter.ceiling_db + 2.0).abs() < 1e-6,
            "limiter params were not mirrored into the config"
        );

        // The limiter's character is a persisted setting, not live-only state:
        // a `Safety` / `Mastering` / `ClipperLimiter` choice used to revert to
        // `Transparent` on the next generation rebuild, and true-peak detection
        // was never restored at all (its 4× FIR also changes the limiter's
        // latency, so the drift moved the stream in time).
        engine.handle_command(EngineCommand::SetLimiterMode(LimiterMode::Mastering));
        engine.handle_command(EngineCommand::SetLimiterTruePeak(false));
        engine.graph.drain_queued_control();
        let persisted = engine.config.clone();
        engine.set_config(persisted);
        engine.graph.drain_queued_control();
        let (mode, true_peak) = engine.graph.with_graph(|g| {
            (
                g.limiter().limiter.mode(),
                g.limiter().limiter.true_peak_enabled(),
            )
        });
        assert_eq!(
            mode,
            LimiterMode::Mastering,
            "limiter mode reverted on rebuild"
        );
        assert!(!true_peak, "true-peak detection reverted on rebuild");
        assert_eq!(
            engine
                .graph
                .with_graph(|g| g.crossfeed().crossfeed.profile()),
            CrossfeedProfile::Jmeier,
            "crossfeed profile reverted on rebuild"
        );

        // An HRTF profile the manager does not know is a no-op that keeps the
        // active model (and logs), never a silent switch to something else.
        let before = engine
            .graph
            .with_graph(|g| g.spatial_mut().active_hrtf_profile().map(|p| p.id.clone()));
        engine.handle_command(EngineCommand::SetHrtfProfile("not_a_profile".into()));
        let after = engine
            .graph
            .with_graph(|g| g.spatial_mut().active_hrtf_profile().map(|p| p.id.clone()));
        assert_eq!(before, after);
    }
}
