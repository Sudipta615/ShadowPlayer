//! Equalizer filter-bank implementation.

use super::headroom;
use super::svf::{SvfFilter, SvfMode};
use super::types::{EqBand, EqBandParams, EqFilterType, MAX_EQ_BANDS, SHELF_Q};
use crate::dsp::biquad::{FilterType, SmoothedBiquad};
use crate::dsp::filter_design::{design, BandwidthMode, FilterDesign};
use crate::{
    buffer::AudioFrame,
    dsp::gain::{db_to_linear, GainProcessor},
};

/// Parametric EQ processor — configurable multi-band equaliser
///
/// # Precision model
///
/// The filter cores are native `f64` biquads ([`SmoothedBiquad<f64>`]), so
/// the **entire cascade runs in f64** regardless of the pipeline precision
/// mode. The f32 (Performance) entry points promote the signal to f64 **once**
/// at the EQ boundary, run every band and the tone shelves in f64, and demote
/// **once** at the exit — there are no per-band f32↔f64 round-trips, which
/// both wastes cycles and loses the benefit of a high-precision cascade.
///
/// # Headroom model
///
/// Headroom is a **static pre-EQ attenuation** (default 0 dB = unity).  It
/// intentionally does *not* behave like a compressor: the gain is fixed at
/// configuration time and applied before the filter chain, so it cannot
/// react to transients and cannot "pump".  The intended use is to reserve
/// headroom for the EQ curve's own boost — e.g. combine `set_headroom_db`
/// with [`ParametricEq::combined_max_gain_db`] so a +6 dB EQ curve still
/// leaves the limiter headroom to work with.
///
/// (Historical note: a *dynamic* headroom stage with a peak detector and
/// attack/release once lived inside this struct.  It made the EQ a second
/// compressor in the chain — duplicating the downstream `LookaheadLimiter`
/// with a non-lookahead detector that reacted after transients had passed —
/// and it was removed.  Overshoot protection is the limiter's job; the EQ
/// only ever applies linear, time-invariant gain.)
/// Largest band gain [`ParametricEq::set_band`] will store, in dB.
///
/// Matches `Biquad::validate_gain_db`'s bound, so the value the read-back
/// reports is always one the biquad can actually realize as finite
/// coefficients. Any tighter bound would make the stored parameter and the
/// audible one disagree.
const MAX_BAND_GAIN_DB: f32 = 48.0;

/// Default corner of the independent bass tone shelf, in Hz.
///
/// 100 Hz is the kick/thump band. The old 80 Hz corner put most of a heavy
/// boost *below* that band — at +12 dB it delivered +6 dB at 80 Hz and only
/// +3 dB at 100 Hz — so the low end got thick and sustained instead of
/// punchy. At 100 Hz the shelf lands its boost on the beat, and with
/// [`DEFAULT_BASS_TONE_Q`] it is out of the low-mid by 150 Hz.
pub const DEFAULT_BASS_TONE_HZ: f32 = 100.0;

/// Default slope (Q) of the bass tone shelf.
///
/// A low shelf's Q decides how abruptly it leaves the boosted band. At 0.85
/// the shelf still carried +1.3 dB at 120 Hz and +0.2 dB at 150 Hz. 1.1
/// tightens the upper transition to ≈0 dB at 150 Hz and ≈−1 dB at 200 Hz,
/// and adds a controlled ≈1 dB overshoot around 50 Hz at a +12 dB setting —
/// that overshoot is the punch, not a resonance to tame.
///
/// This is a deliberate departure from the fixed [`SHELF_Q`] used for AutoEQ
/// and graphic-EQ shelf endpoints: the tone shelf already exposes Q as a
/// user-facing slope ("Bass Slope (Q)"), so the default *is* the shape, and a
/// ≈1 dB overshoot on a +12 dB setting is the intended sound rather than a
/// slider whose readout disagrees with the curve.
pub const DEFAULT_BASS_TONE_Q: f32 = 1.1;

/// How much of the Bass Shelf's gain the sub-weight companion carries.
///
/// Carrying a fraction of the move an octave below the main shelf makes small
/// adjustments audible as deep *weight*, while keeping sub-50 Hz energy
/// balanced below the kick-thump band so sub-rumble does not steal limiter
/// headroom from the 65–110 Hz punch.
const BASS_WEIGHT_RATIO: f32 = 0.14;
const BASS_WEIGHT_EARLY_DB: f32 = 4.6;
const BASS_WEIGHT_MAX_DB: f32 = 6.5;
const BASS_WEIGHT_HZ: f32 = 48.0;

/// How much of a positive Bass Shelf move the kick/chest-thump companion adds.
///
/// Centred in the 65–110 Hz kick-drum body and chest-thump zone (85 Hz at the
/// factory 100 Hz shelf, Q = 1.25), with a responsive early curve so even a
/// small 1–3 dB slider move delivers unmistakable physical thump while rolling
/// off smoothly before the 200+ Hz low-mid region.
const BASS_PUNCH_RATIO: f32 = 0.19;
const BASS_PUNCH_EARLY_DB: f32 = 8.7;
const BASS_PUNCH_MAX_DB: f32 = 11.0;
const BASS_PUNCH_HZ: f32 = 85.0;
const BASS_PUNCH_Q: f32 = 1.25;

/// How much low-mid the Bass Shelf takes away as it adds low end.
///
/// Taking a smooth, broad slice out of the 250–500 Hz mud/boxiness region
/// prevents heavy bass boosts from sounding thick or congested, keeping vocals,
/// snares, and guitars crystal clear as bass rises.
const BASS_CLARITY_RATIO: f32 = 0.50;
const BASS_CLARITY_EARLY_DB: f32 = 1.5;
const BASS_CLARITY_MAX_DB: f32 = 8.5;
const BASS_CLARITY_Q: f32 = 1.05;

// Reach the bass companions sooner, without deepening the low-mid cut.
const BASS_EARLY_SCALE_DB: f32 = 1.45;
const CLARITY_EARLY_SCALE_DB: f32 = 3.5;

/// How much of the Treble Shelf's gain the presence companion carries.
///
/// A 10 kHz high shelf is mostly "air": a 1–2 dB move there is easy to miss on
/// most material. Putting a fraction of the same move in the 4–5 kHz presence
/// region gives the control audible detail at small settings while the shelf
/// still provides the requested upper-treble slope.
const TREBLE_PRESENCE_RATIO: f32 = 0.22;
const TREBLE_PRESENCE_MAX_DB: f32 = 3.0;
const TREBLE_PRESENCE_HZ: f32 = 4_500.0;

/// Length of the wet/dry crossfade applied when the whole EQ is enabled or
/// bypassed.
///
/// A bypass is not a parameter change the filter smoothing can hide: the
/// stage either runs or it does not. Switching it instantly means the output
/// jumps from the dry signal to the filtered one (or back), which is a
/// full-scale discontinuity whenever the curve is boosting or cutting. Five
/// milliseconds is long enough to be inaudible as a click and short enough to
/// read as an instant bypass.
const BYPASS_FADE_MS: f32 = 5.0;

/// Per-sample step of the bypass crossfade at `sample_rate`.
fn bypass_step_for(sample_rate: f32) -> f32 {
    let samples = (sample_rate.max(1.0) * BYPASS_FADE_MS / 1000.0)
        .round()
        .max(8.0);
    1.0 / samples
}

/// Multi-band parametric equalizer.
#[derive(Debug, Clone)]
pub struct ParametricEq {
    bands: Vec<EqBand>,
    bass_band: EqBand,
    /// Proportional sub-weight shelf below the bass region. A bass control
    /// that stops at 100 Hz is a mid-bass control on most speakers; this
    /// octave-down companion restores the *weight* that makes a small boost
    /// read as deep bass rather than as a level change.
    bass_weight_band: EqBand,
    /// Proportional punch fill just above the bass region. This is the octave
    /// small speakers and headphones actually move, so the first few dB of a
    /// Bass Shelf move are audible instead of disappearing below the cone.
    bass_punch_band: EqBand,
    /// Proportional low-mid cut applied when bass is boosted. A little less
    /// 300–500 Hz keeps a stronger low shelf punchy rather than merely
    /// louder and muddy; it needs no separate rendered control.
    mud_cut_band: EqBand,
    /// Proportional presence band below the treble corner. A high shelf alone
    /// lives in the 10 kHz "air" region, where a 1–2 dB move is barely
    /// audible; this puts a fraction of the move into the 3–5 kHz presence
    /// band that carries clarity and bite.
    treble_presence_band: EqBand,
    treble_band: EqBand,
    sample_rate: f32,
    enabled: bool,
    preamp_db: f32,
    /// Pre-EQ gain, slewed. A setter only moves the *target*; the applied gain
    /// ramps toward it, so changing a preamp is a fade rather than a click.
    preamp: GainProcessor,
    post_gain_db: f32,
    /// Post-EQ gain, slewed. See [`Self::preamp`].
    post_gain: GainProcessor,
    /// Opt-in output-level matching, slewed independently of user post-gain.
    ///
    /// When enabled with auto-headroom, this restores the peak boost reserved
    /// by [`Self::headroom`] instead of leaving every band quieter. It never
    /// changes curve shape; output protection remains responsible for peaks.
    match_gain: GainProcessor,
    /// Whether auto-headroom reservations are restored at the output.
    match_output_level: bool,
    /// Static pre-EQ headroom in dB (≤ 0). Applied once per sample as a
    /// fixed gain before the filter chain — see struct doc.
    headroom_db: f32,
    /// Pre-EQ headroom, slewed. See [`Self::preamp`].
    ///
    /// This one is why the ramp was needed at all: `auto_headroom` recomputes
    /// it from the curve on *any* band edit, so before the slew, moving a
    /// single EQ slider changed the headroom and stepped the whole signal.
    headroom: GainProcessor,
    /// When true, the static pre-EQ headroom is recomputed automatically from
    /// the curve's peak combined boost whenever the curve changes.
    auto_headroom: bool,
    /// The last manually configured headroom, restored when auto headroom is
    /// disabled. Kept separate so automatic updates never overwrite it.
    manual_headroom_db: f32,
    /// Preallocated f64 scratch for whole-block vectorized processing on the f32 path.
    scratch_l: Vec<f64>,
    scratch_r: Vec<f64>,
    /// What every band's `q` means. See [`ParametricEq::set_bandwidth_mode`].
    bandwidth_mode: BandwidthMode,
    /// How much of the processed chain reaches the output: 0 = fully bypassed,
    /// 1 = fully processed. Ramped over [`BYPASS_FADE_MS`] by
    /// [`Self::advance_bypass`], so enabling and disabling the stage fades
    /// rather than stepping.
    bypass_mix: f32,
    bypass_target: f32,
    bypass_step: f32,
    /// Whether this stage has processed a sample yet. A stage that has not
    /// cannot click, so enabling it starts fully wet instead of fading in —
    /// that is what makes a freshly built generation bit-identical to one
    /// that has been running.
    has_processed: bool,
    /// Independent enable switch for the Bass & Treble tone stage (decoupled
    /// from the multi-band EQ bypass).
    tone_enabled: bool,
    /// Program bass boost (the larger of the Bass Shelf and boosted low EQ
    /// bands) in dB, ≥ 0. Arms the subsonic protection without re-scanning
    /// every band per sample.
    program_bass_boost_db: f32,
    /// Active cutoff of the subsonic guard HPF (16–25 Hz). Tracks the bass
    /// shelf corner when Tone owns the boost so infrasonic rumble below the
    /// audible bass band does not steal limiter headroom from kick punch.
    subsonic_cutoff_hz: f32,
    /// Gentle Butterworth HPF activated automatically on significant bass
    /// boosts (> +1 dB) so sub-audible rumble doesn't steal limiter headroom.
    subsonic_l: SvfFilter<f64>,
    subsonic_r: SvfFilter<f64>,
    /// Subsonic guard filters for channels 2..MAX_CHANNELS (see
    /// [`EqBand::extra_filters`] for the same front-pair-plus-extras split).
    subsonic_extra: Vec<SvfFilter<f64>>,
    /// Preallocated f64 plane bank for the f32 multichannel block path:
    /// one promoted plane per channel, allocated at construction so the
    /// >2-channel path never allocates.
    scratch_planes: Vec<Vec<f64>>,
}

fn new_mud_cut_band() -> EqBand {
    let mut band = EqBand::new();
    band.params = EqBandParams::peaking(330.0, 0.0, BASS_CLARITY_Q);
    band
}

/// The three contour companions that turn the tone shelves into a bass and
/// treble control that stays audible at small settings.
///
/// All three are disabled at 0 dB, so a flat tone stage remains a true
/// pass-through and the EQ stays bit-perfect until the user moves a control.
fn new_tone_aux_bands() -> (EqBand, EqBand, EqBand) {
    let mut weight = EqBand::new();
    weight.params = EqBandParams::lowshelf(BASS_WEIGHT_HZ, 0.0, SHELF_Q);

    let mut punch = EqBand::new();
    punch.params = EqBandParams::peaking(BASS_PUNCH_HZ, 0.0, BASS_PUNCH_Q);

    let mut presence = EqBand::new();
    presence.params = EqBandParams::peaking(TREBLE_PRESENCE_HZ, 0.0, 1.0);

    (weight, punch, presence)
}

/// Scale a user-controlled gain into a companion contour band.
///
/// The clamp is what keeps a +24 dB shelf musical: past the cap the companion
/// stops growing, so the main shelf keeps its requested shape instead of
/// turning into an unbounded sub-bass boost.
#[inline]
fn contour_gain_db(gain_db: f32, ratio: f32, cap_db: f32) -> f32 {
    if !gain_db.is_finite() {
        return 0.0;
    }
    (gain_db * ratio).clamp(-cap_db, cap_db)
}

/// Smoothly progressive contour scaling for positive Bass Shelf boosts.
///
/// Returns exact `0.0` at `<= 0.0`, responds strongly to small 1–3 dB moves
/// so slight adjustments are immediately felt, and tapers smoothly into `cap_db`.
#[inline]
fn responsive_contour_db(
    gain_db: f32,
    linear_ratio: f32,
    early_boost_db: f32,
    early_scale_db: f32,
    cap_db: f32,
) -> f32 {
    if !gain_db.is_finite() || gain_db <= 0.0 {
        return 0.0;
    }
    let boost = gain_db * linear_ratio + early_boost_db * (1.0 - (-gain_db / early_scale_db).exp());
    boost.min(cap_db)
}

fn default_subsonic_hpf(sample_rate: f32) -> (SvfFilter<f64>, SvfFilter<f64>) {
    let sr = (sample_rate as f64).max(1000.0);
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let mut l = SvfFilter::new(sr);
    let mut r = SvfFilter::new(sr);
    l.set_params(16.0, q);
    r.set_params(16.0, q);
    (l, r)
}

/// Subsonic guard filters for channels 2..MAX_CHANNELS, at the default
/// 16 Hz corner (callers re-aim them at the active cutoff, like the pair).
fn subsonic_extras(sample_rate: f32) -> Vec<SvfFilter<f64>> {
    let sr = (sample_rate as f64).max(1000.0);
    let q = std::f64::consts::FRAC_1_SQRT_2;
    (0..crate::buffer::MAX_CHANNELS - 2)
        .map(|_| {
            let mut f = SvfFilter::new(sr);
            f.set_params(16.0, q);
            f
        })
        .collect()
}

/// The f64 promotion bank for the f32 multichannel path (one plane per
/// channel, block-sized). Allocated at construction; see `scratch_planes`.
fn mc_scratch_planes() -> Vec<Vec<f64>> {
    (0..crate::buffer::MAX_CHANNELS)
        .map(|_| vec![0.0; crate::buffer::MAX_AUDIO_BLOCK_FRAMES])
        .collect()
}

/// The Q a band actually needs: a shelf's `q` is a slope, not a bandwidth.
///
/// Every band-layout generator here spaces bands by bandwidth, which yields a
/// peaking Q. Feeding that number to the endpoint shelves makes them resonate
/// instead of shelve (see [`SHELF_Q`]), so the shape decides the value.
fn shape_q(filter_type: EqFilterType, bandwidth_q: f32) -> f32 {
    match filter_type {
        EqFilterType::LowShelf | EqFilterType::HighShelf => SHELF_Q,
        _ => bandwidth_q,
    }
}

/// Time constant of the preamp, headroom and post-gain ramps.
///
/// 10 ms is the same one-pole the output volume and pipeline preamp use. It
/// is long enough that a full-range gain change is a fade rather than a step,
/// and short enough that a slider move is heard immediately: 95 % of the new
/// gain is applied within 30 ms, 99 % within 46 ms. The old `GainProcessor`
/// default (`slew_rate = 0.001`) was a fixed 1000-sample time constant — 23 ms
/// at 44.1 kHz but only 5 ms at 192 kHz — so the same slider move changed
/// speed with the device, and at the common rates it took about 100 ms to
/// settle after the drag ended. That is the "EQ takes time" feel this
/// replaces.
const GAIN_STAGE_TIME_CONSTANT_MS: f32 = 10.0;

/// A unity gain stage configured for the EQ's control-rate ramp.
fn gain_stage(sample_rate: f32) -> GainProcessor {
    let mut stage = GainProcessor::unbounded();
    stage.set_time_constant_ms(GAIN_STAGE_TIME_CONSTANT_MS, sample_rate);
    stage
}

impl ParametricEq {
    /// Create a new 10-band parametric EQ with standard ISO frequencies
    pub fn default_10_band(sample_rate: f32) -> Self {
        let freqs = [
            31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
        ];
        let types = [
            EqFilterType::LowShelf,
            EqFilterType::Peaking,
            EqFilterType::Peaking,
            EqFilterType::Peaking,
            EqFilterType::Peaking,
            EqFilterType::Peaking,
            EqFilterType::Peaking,
            EqFilterType::Peaking,
            EqFilterType::Peaking,
            EqFilterType::HighShelf,
        ];

        let bands = freqs
            .iter()
            .zip(types.iter())
            .map(|(&freq, &ft)| EqBand {
                params: EqBandParams {
                    filter_type: ft,
                    frequency: freq,
                    gain_db: 0.0,
                    q: shape_q(ft, 1.4),
                    enabled: false,
                },
                filter_left: SmoothedBiquad::new(),
                filter_right: SmoothedBiquad::new(),
                extra_filters: super::types::default_extra_filters(),
            })
            .collect();

        let bass_band = EqBand {
            params: EqBandParams::lowshelf(DEFAULT_BASS_TONE_HZ, 0.0, DEFAULT_BASS_TONE_Q),
            filter_left: SmoothedBiquad::new(),
            filter_right: SmoothedBiquad::new(),
            extra_filters: super::types::default_extra_filters(),
        };
        let (bass_weight_band, bass_punch_band, treble_presence_band) = new_tone_aux_bands();
        let mud_cut_band = new_mud_cut_band();
        let treble_band = EqBand {
            params: EqBandParams::highshelf(10000.0, 0.0, SHELF_Q),
            filter_left: SmoothedBiquad::new(),
            filter_right: SmoothedBiquad::new(),
            extra_filters: super::types::default_extra_filters(),
        };
        let (subsonic_l, subsonic_r) = default_subsonic_hpf(sample_rate);
        let subsonic_extra = subsonic_extras(sample_rate);

        Self {
            bands,
            bass_band,
            bass_weight_band,
            bass_punch_band,
            mud_cut_band,
            treble_presence_band,
            treble_band,
            sample_rate,
            enabled: false,
            preamp_db: 0.0,
            preamp: gain_stage(sample_rate),
            post_gain_db: 0.0,
            post_gain: gain_stage(sample_rate),
            match_gain: gain_stage(sample_rate),
            match_output_level: false,
            headroom_db: 0.0,
            headroom: gain_stage(sample_rate),
            auto_headroom: false,
            manual_headroom_db: 0.0,
            scratch_l: vec![0.0; crate::buffer::MAX_AUDIO_BLOCK_FRAMES],
            scratch_r: vec![0.0; crate::buffer::MAX_AUDIO_BLOCK_FRAMES],
            scratch_planes: mc_scratch_planes(),
            bandwidth_mode: BandwidthMode::EquivalentQ,
            bypass_mix: 0.0,
            has_processed: false,
            bypass_target: 0.0,
            bypass_step: bypass_step_for(sample_rate),
            tone_enabled: true,
            program_bass_boost_db: 0.0,
            subsonic_cutoff_hz: 16.0,
            subsonic_l,
            subsonic_r,
            subsonic_extra,
        }
    }

    /// Create a standard 31-band graphic/parametric EQ (1/3 octave ISO frequencies from 20 Hz to 20 kHz).
    pub fn standard_31_band(sample_rate: f32) -> Self {
        let freqs = [
            20.0, 25.0, 31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0,
            400.0, 500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0,
            5000.0, 6300.0, 8000.0, 10000.0, 12500.0, 16000.0, 20000.0,
        ];
        let bands = freqs
            .iter()
            .enumerate()
            .map(|(i, &freq)| {
                let ft = if i == 0 {
                    EqFilterType::LowShelf
                } else if i == freqs.len() - 1 {
                    EqFilterType::HighShelf
                } else {
                    EqFilterType::Peaking
                };
                EqBand {
                    params: EqBandParams {
                        filter_type: ft,
                        frequency: freq,
                        gain_db: 0.0,
                        q: shape_q(ft, 4.31), // Standard 1/3 octave Q
                        enabled: false,
                    },
                    filter_left: SmoothedBiquad::new(),
                    filter_right: SmoothedBiquad::new(),
                    extra_filters: super::types::default_extra_filters(),
                }
            })
            .collect();

        let bass_band = EqBand {
            params: EqBandParams::lowshelf(DEFAULT_BASS_TONE_HZ, 0.0, DEFAULT_BASS_TONE_Q),
            filter_left: SmoothedBiquad::new(),
            filter_right: SmoothedBiquad::new(),
            extra_filters: super::types::default_extra_filters(),
        };
        let (bass_weight_band, bass_punch_band, treble_presence_band) = new_tone_aux_bands();
        let mud_cut_band = new_mud_cut_band();
        let treble_band = EqBand {
            params: EqBandParams::highshelf(10000.0, 0.0, SHELF_Q),
            filter_left: SmoothedBiquad::new(),
            filter_right: SmoothedBiquad::new(),
            extra_filters: super::types::default_extra_filters(),
        };
        let (subsonic_l, subsonic_r) = default_subsonic_hpf(sample_rate);
        let subsonic_extra = subsonic_extras(sample_rate);

        Self {
            bands,
            bass_band,
            bass_weight_band,
            bass_punch_band,
            mud_cut_band,
            treble_presence_band,
            treble_band,
            sample_rate,
            enabled: false,
            preamp_db: 0.0,
            preamp: gain_stage(sample_rate),
            post_gain_db: 0.0,
            post_gain: gain_stage(sample_rate),
            match_gain: gain_stage(sample_rate),
            match_output_level: false,
            headroom_db: 0.0,
            headroom: gain_stage(sample_rate),
            auto_headroom: false,
            manual_headroom_db: 0.0,
            scratch_l: vec![0.0; crate::buffer::MAX_AUDIO_BLOCK_FRAMES],
            scratch_r: vec![0.0; crate::buffer::MAX_AUDIO_BLOCK_FRAMES],
            scratch_planes: mc_scratch_planes(),
            bandwidth_mode: BandwidthMode::EquivalentQ,
            bypass_mix: 0.0,
            has_processed: false,
            bypass_target: 0.0,
            bypass_step: bypass_step_for(sample_rate),
            tone_enabled: true,
            program_bass_boost_db: 0.0,
            subsonic_cutoff_hz: 16.0,
            subsonic_l,
            subsonic_r,
            subsonic_extra,
        }
    }

    /// Create a high-resolution 64-band parametric EQ with true 1/6-octave
    /// spacing.
    ///
    /// Band `i` sits at `f_i = 20 Hz × 2^(i/6)` — an exact 1/6-octave ladder
    /// starting at 20 Hz, not an arbitrary log-spacing that merely *looks*
    /// like one.  The last band (i = 63) therefore lands at
    /// 20 × 2^10.5 ≈ 28 963 Hz, which is usable at sample rates ≥ ~58 kHz
    /// and harmless (disabled, unity gain) below that.
    ///
    /// The default Q is **derived from the bandwidth**, not invented:
    /// for a peaking filter with bandwidth `B` octaves,
    /// `Q = 1 / (2·sinh(ln(2)·B/2))`; for B = 1/6 octave that is ≈ 8.65.
    /// Each band remains individually configurable through `EqBandParams`
    /// (frequency / Q / gain / filter type) — the generator only supplies
    /// the mathematically-consistent default.
    pub fn standard_64_band(sample_rate: f32) -> Self {
        const BANDS: usize = 64;
        const OCTAVES_PER_BAND: f64 = 1.0 / 6.0;
        let f_min = 20.0f64;
        let q = 1.0 / (2.0 * (2.0f64.ln() * OCTAVES_PER_BAND / 2.0).sinh());
        let mut bands = Vec::with_capacity(BANDS);
        for i in 0..BANDS {
            let freq = f_min * (2.0f64).powf(i as f64 * OCTAVES_PER_BAND);
            let ft = if i == 0 {
                EqFilterType::LowShelf
            } else if i == BANDS - 1 {
                EqFilterType::HighShelf
            } else {
                EqFilterType::Peaking
            };
            bands.push(EqBand {
                params: EqBandParams {
                    filter_type: ft,
                    frequency: freq as f32,
                    gain_db: 0.0,
                    q: shape_q(ft, q as f32),
                    enabled: false,
                },
                filter_left: SmoothedBiquad::new(),
                filter_right: SmoothedBiquad::new(),
                extra_filters: super::types::default_extra_filters(),
            });
        }

        let bass_band = EqBand {
            params: EqBandParams::lowshelf(DEFAULT_BASS_TONE_HZ, 0.0, DEFAULT_BASS_TONE_Q),
            filter_left: SmoothedBiquad::new(),
            filter_right: SmoothedBiquad::new(),
            extra_filters: super::types::default_extra_filters(),
        };
        let (bass_weight_band, bass_punch_band, treble_presence_band) = new_tone_aux_bands();
        let mud_cut_band = new_mud_cut_band();
        let treble_band = EqBand {
            params: EqBandParams::highshelf(10000.0, 0.0, SHELF_Q),
            filter_left: SmoothedBiquad::new(),
            filter_right: SmoothedBiquad::new(),
            extra_filters: super::types::default_extra_filters(),
        };
        let (subsonic_l, subsonic_r) = default_subsonic_hpf(sample_rate);
        let subsonic_extra = subsonic_extras(sample_rate);

        Self {
            bands,
            bass_band,
            bass_weight_band,
            bass_punch_band,
            mud_cut_band,
            treble_presence_band,
            treble_band,
            sample_rate,
            enabled: false,
            preamp_db: 0.0,
            preamp: gain_stage(sample_rate),
            post_gain_db: 0.0,
            post_gain: gain_stage(sample_rate),
            match_gain: gain_stage(sample_rate),
            match_output_level: false,
            headroom_db: 0.0,
            headroom: gain_stage(sample_rate),
            auto_headroom: false,
            manual_headroom_db: 0.0,
            scratch_l: vec![0.0; crate::buffer::MAX_AUDIO_BLOCK_FRAMES],
            scratch_r: vec![0.0; crate::buffer::MAX_AUDIO_BLOCK_FRAMES],
            scratch_planes: mc_scratch_planes(),
            bandwidth_mode: BandwidthMode::EquivalentQ,
            bypass_mix: 0.0,
            has_processed: false,
            bypass_target: 0.0,
            bypass_step: bypass_step_for(sample_rate),
            tone_enabled: true,
            program_bass_boost_db: 0.0,
            subsonic_cutoff_hz: 16.0,
            subsonic_l,
            subsonic_r,
            subsonic_extra,
        }
    }

    /// Build a ParametricEq from a configured [`config::EqPreset`].
    pub fn from_preset(sample_rate: f32, preset: &config::EqPreset) -> Self {
        let num_bands = preset.bands.len().clamp(10, MAX_EQ_BANDS);
        let mut eq = Self::new(num_bands, sample_rate);
        eq.set_preamp_db(preset.preamp_db);
        for (i, b) in preset.bands.iter().enumerate().take(MAX_EQ_BANDS) {
            let ft = match b.filter_type {
                config::FilterType::Peaking => EqFilterType::Peaking,
                config::FilterType::LowShelf => EqFilterType::LowShelf,
                config::FilterType::HighShelf => EqFilterType::HighShelf,
                config::FilterType::LowPass => EqFilterType::LowPass,
                config::FilterType::HighPass => EqFilterType::HighPass,
                config::FilterType::Bandpass => EqFilterType::Bandpass,
                config::FilterType::Notch => EqFilterType::Notch,
                config::FilterType::AllPass => EqFilterType::AllPass,
            };
            eq.set_band(
                i,
                EqBandParams {
                    frequency: b.frequency,
                    gain_db: b.gain_db,
                    q: b.q,
                    filter_type: ft,
                    enabled: b.enabled,
                },
            );
        }
        eq.set_enabled(true);
        // A preset is a *starting state*, not a change to one. The gain stages
        // were constructed at unity and then given targets by the setters
        // above, so without this they would slew in over ~20 000 samples —
        // which for a preset carrying attenuation means the first 200 ms play
        // louder than the preset says. Construction snaps; a setter ramps.
        eq.snap_gain_stages();
        eq
    }

    /// Create a new EQ with all bands disabled
    pub fn new(num_bands: usize, sample_rate: f32) -> Self {
        let clamped_bands = num_bands.min(MAX_EQ_BANDS);
        let bands = (0..clamped_bands).map(|_| EqBand::new()).collect();
        let mut bass_band = EqBand::new();
        bass_band.params = EqBandParams::lowshelf(DEFAULT_BASS_TONE_HZ, 0.0, DEFAULT_BASS_TONE_Q);
        let mud_cut_band = new_mud_cut_band();
        let mut treble_band = EqBand::new();
        treble_band.params = EqBandParams::highshelf(10000.0, 0.0, SHELF_Q);
        let (bass_weight_band, bass_punch_band, treble_presence_band) = new_tone_aux_bands();
        let (subsonic_l, subsonic_r) = default_subsonic_hpf(sample_rate);
        let subsonic_extra = subsonic_extras(sample_rate);

        Self {
            bands,
            bass_band,
            bass_weight_band,
            bass_punch_band,
            mud_cut_band,
            treble_presence_band,
            treble_band,
            sample_rate,
            enabled: false,
            preamp_db: 0.0,
            preamp: gain_stage(sample_rate),
            post_gain_db: 0.0,
            post_gain: gain_stage(sample_rate),
            match_gain: gain_stage(sample_rate),
            match_output_level: false,
            headroom_db: 0.0,
            headroom: gain_stage(sample_rate),
            auto_headroom: false,
            manual_headroom_db: 0.0,
            scratch_l: vec![0.0; crate::buffer::MAX_AUDIO_BLOCK_FRAMES],
            scratch_r: vec![0.0; crate::buffer::MAX_AUDIO_BLOCK_FRAMES],
            scratch_planes: mc_scratch_planes(),
            bandwidth_mode: BandwidthMode::EquivalentQ,
            bypass_mix: 0.0,
            has_processed: false,
            bypass_target: 0.0,
            bypass_step: bypass_step_for(sample_rate),
            tone_enabled: true,
            program_bass_boost_db: 0.0,
            subsonic_cutoff_hz: 16.0,
            subsonic_l,
            subsonic_r,
            subsonic_extra,
        }
    }

    /// Enable or disable the EQ.
    ///
    /// The switch is a wet/dry crossfade over `BYPASS_FADE_MS`, not an
    /// instant change of what the stage does: a hard bypass steps the output
    /// by the whole curve, which is audible as a click on every toggle.
    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        self.bypass_target = if enabled { 1.0 } else { 0.0 };
        // The subsonic guard follows the *program*, not just the tone shelf:
        // a graphic/parametric low band can boost the same rumble band.
        self.refresh_bass_protection();
        if !self.has_processed {
            // Nothing has passed through this stage yet: a preset applied
            // before playback, or a generation built and enabled before its
            // first block. There is no audible step to smooth, and fading in
            // would attenuate the first milliseconds of the material this
            // stage is about to receive.
            self.bypass_mix = self.bypass_target;
        }
        if enabled {
            // A disabled curve has no boost to reserve; recompute on the way
            // in. On the way out the old headroom keeps fading with the wet
            // signal instead of snapping the mix level up mid-crossfade.
            self.refresh_auto_headroom();
        }
    }

    /// Whether EQ is enabled
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Current preamp gain in dB.
    pub fn preamp_db(&self) -> f32 {
        self.preamp_db
    }

    /// Set preamp gain in dB (applied before EQ).
    pub fn set_preamp_db(&mut self, gain_db: f32) {
        if !gain_db.is_finite() {
            log::warn!(
                "ParametricEq::set_preamp_db: non-finite value {}; ignoring",
                gain_db
            );
            return;
        }
        let clamped = gain_db.clamp(-30.0, 30.0);
        let changed = self.preamp_db != clamped;
        self.preamp_db = clamped;
        if changed && self.tone_bass_priority_db() > 0.0 {
            self.refresh_tone_contour();
        }
        // Target only. The applied gain ramps toward it, so a preamp change
        // is a fade rather than a click.
        self.preamp.set_gain_unclamped(db_to_linear(clamped));
        if self.auto_headroom {
            self.refresh_auto_headroom();
        }
    }

    /// Set post-EQ gain in dB
    pub fn set_post_gain_db(&mut self, gain_db: f32) {
        if !gain_db.is_finite() {
            log::warn!(
                "ParametricEq::set_post_gain_db: non-finite value {}; ignoring",
                gain_db
            );
            return;
        }
        let clamped = gain_db.clamp(-30.0, 30.0);
        self.post_gain_db = clamped;
        // Target only — see `set_preamp_db`. The linear equivalent is still
        // computed here rather than per sample, so `process_f64` does no powf.
        self.post_gain.set_gain_unclamped(db_to_linear(clamped));
    }

    /// Current static pre-EQ headroom in dB (≤ 0; 0 = unity).
    ///
    /// This is the *requested* value. While the slew is in progress the applied
    /// gain lags it — see [`Self::applied_headroom_gain`].
    pub fn headroom_db(&self) -> f32 {
        self.headroom_db
    }

    /// Jump all three gain stages to their targets, cancelling any ramp.
    ///
    /// For construction and for explicit "no transition" paths only. A preset
    /// load, a track change and a device switch are boundaries the listener
    /// expects to be discontinuous; ramping across them would silence the
    /// first samples of the new material, or — worse, for a preset that
    /// attenuates, play the first 200 ms louder than the preset asked for.
    pub fn snap_gain_stages(&mut self) {
        self.preamp.gain = self.preamp.target_gain;
        self.post_gain.gain = self.post_gain.target_gain;
        self.match_gain.gain = self.match_gain.target_gain;
        self.headroom.gain = self.headroom.target_gain;
        self.bypass_mix = self.bypass_target;
    }

    /// Advance the wet/dry bypass crossfade by one sample and return the wet
    /// mix to apply (`0` = bypassed, `1` = fully processed).
    #[inline]
    fn advance_bypass(&mut self) -> f32 {
        self.has_processed = true;
        if self.bypass_mix < self.bypass_target {
            self.bypass_mix = (self.bypass_mix + self.bypass_step).min(self.bypass_target);
        } else if self.bypass_mix > self.bypass_target {
            self.bypass_mix = (self.bypass_mix - self.bypass_step).max(self.bypass_target);
        }
        self.bypass_mix
    }

    /// The wet mix the bypass crossfade is currently applying.
    ///
    /// `0.0` means the stage is passing its input through untouched; `1.0`
    /// means the full chain is running. A value in between only exists for the
    /// few milliseconds after an enable or bypass.
    #[inline]
    pub fn bypass_mix(&self) -> f32 {
        self.bypass_mix
    }

    /// The pre-EQ headroom actually being applied, as a linear gain.
    ///
    /// Distinct from `headroom_db()` because that reports the setting and this
    /// reports the signal. With the slew in place the two differ for a few
    /// milliseconds after any change, and only this one describes what came
    /// out. A host that reports the applied figure will show the dip that the
    /// ramp is traversing rather than jumping to the new setting.
    pub fn applied_headroom_gain(&self) -> f32 {
        self.headroom.current_gain_t()
    }

    /// The preamp actually being applied, as a linear gain.
    pub fn applied_preamp_gain(&self) -> f32 {
        self.preamp.current_gain_t()
    }

    /// The post-EQ gain actually being applied, as a linear gain.
    pub fn applied_post_gain(&self) -> f32 {
        self.post_gain.current_gain_t()
    }

    /// Set the static pre-EQ headroom in dB (range [-60, 0]).
    ///
    /// This is a fixed attenuation applied *before* the filter chain — it is
    /// deliberately NOT a dynamic gain-reduction stage (see the struct doc).
    /// The default is 0 dB (unity).
    pub fn set_headroom_db(&mut self, headroom_db: f32) {
        if !headroom_db.is_finite() {
            log::warn!(
                "ParametricEq::set_headroom_db: non-finite value {}; ignoring",
                headroom_db
            );
            return;
        }
        let clamped = headroom_db.clamp(-60.0, 0.0);
        self.headroom_db = clamped;
        // Target only — see `set_preamp_db`. This is the hot one:
        // `refresh_auto_headroom` calls this on every band edit, so before the
        // ramp an ordinary EQ tweak stepped the whole signal.
        self.headroom.set_gain_unclamped(db_to_linear(clamped));
        // Track the manual value only when auto headroom is not the one
        // driving the knob; auto updates must not clobber it.
        if !self.auto_headroom {
            self.manual_headroom_db = clamped;
        }
    }

    /// Enable or disable automatic headroom management.
    ///
    /// When enabled, the static pre-EQ headroom is recomputed from the curve's
    /// own peak combined boost ([`Self::combined_max_gain_db`]) after every
    /// band, tone shelf, enable, or sample-rate change, so the downstream
    /// limiter never has to absorb the EQ's boost. Disabling restores the
    /// last manually configured headroom.
    pub fn set_auto_headroom(&mut self, enabled: bool) {
        if self.auto_headroom == enabled {
            return;
        }
        self.auto_headroom = enabled;
        if enabled {
            self.refresh_auto_headroom();
        } else {
            self.headroom_db = self.manual_headroom_db;
            self.headroom
                .set_gain_unclamped(db_to_linear(self.manual_headroom_db));
        }
        self.refresh_match_output();
    }

    /// Whether automatic headroom management is enabled.
    pub fn is_auto_headroom(&self) -> bool {
        self.auto_headroom
    }

    /// Restore an auto-headroom reservation at the output when requested.
    ///
    /// Existing auto-headroom keeps every curve detail but leaves the whole
    /// mix quieter. This opt-in restores the reserved peak boost as smooth
    /// output gain; it cannot promise the original peak level on material
    /// where output protection still has to control overs. User post-gain is
    /// left untouched, and no compensation is added when auto-headroom is off.
    pub fn set_match_output_level(&mut self, enabled: bool) {
        if self.match_output_level == enabled {
            return;
        }
        self.match_output_level = enabled;
        self.refresh_match_output();
    }

    /// Whether auto-headroom reservations are restored at the output.
    pub fn is_match_output_level(&self) -> bool {
        self.match_output_level
    }

    fn refresh_match_output(&mut self) {
        let boost = if self.match_output_level && self.auto_headroom {
            self.combined_max_gain_db(self.sample_rate).max(0.0)
        } else {
            0.0
        };
        self.match_gain.set_gain_unclamped(db_to_linear(boost));
    }

    /// Recompute the static pre-EQ headroom from the current curve when
    /// automatic headroom is enabled; a no-op otherwise (preserving any
    /// manually configured headroom).
    fn refresh_auto_headroom(&mut self) {
        if !self.auto_headroom {
            self.refresh_match_output();
            return;
        }
        let curve_boost = self.combined_max_gain_db(self.sample_rate);
        let preamp_boost = if self.enabled || self.is_tone_active() {
            self.preamp_db.max(0.0)
        } else {
            0.0
        };
        let boost = curve_boost + preamp_boost;
        let headroom = if boost > 0.0 { -boost } else { 0.0 };
        self.set_headroom_db(headroom);
        self.refresh_match_output();
    }

    /// Process a stereo sample pair through the full EQ chain (f32).
    ///
    /// The signal is promoted to f64 once, cascaded through every band in
    /// f64, and demoted once — see the struct-level precision note. This is
    /// numerically identical to [`Self::process_f64`] up to the final cast.
    #[inline]
    pub fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        // Silence still counts as audio passing through the stage: an enable
        // that arrives after playback started must fade, even if this stage
        // was bypassed on the previous frame.
        self.has_processed = true;
        if !self.enabled && self.bypass_mix == 0.0 && !self.tone_is_processing() {
            return (left, right);
        }
        let (l, r) = self.process_f64(left as f64, right as f64);
        (l as f32, r as f32)
    }

    /// Process a stereo sample pair in native f64 precision (Quality mode).
    #[inline]
    pub fn process_f64(&mut self, left: f64, right: f64) -> (f64, f64) {
        self.has_processed = true;
        // Advance the bypass crossfade first: a disabled stage that has
        // finished fading out is a true pass-through, and an enabled one that
        // is still fading in blends the dry input with the processed chain.
        let wet = self.advance_bypass();
        let tone_running = self.tone_is_processing();
        let protector_running = self.program_bass_boost_db > 1.0;
        if wet <= 0.0 && !tone_running && !protector_running {
            return (left, right);
        }
        let (dry_l, dry_r) = (left, right);

        // Advance both input-side ramps, then read them. Order matters only for
        // reproducibility: the preamp and the headroom are applied as a
        // product, so their order within the frame is not observable.
        let preamp = self.preamp.process_sample(1.0f32) as f64;
        let headroom = self.headroom.process_sample(1.0f32) as f64;
        let in_gain = preamp * headroom;
        let mut l = left * in_gain;
        let mut r = right * in_gain;

        if wet > 0.0 {
            let (eq_in_l, eq_in_r) = (l, r);
            for band in &mut self.bands {
                (l, r) = band.process_f64(l, r);
            }
            if tone_running && wet < 1.0 {
                let w = wet as f64;
                let d = 1.0 - w;
                l = l * w + eq_in_l * d;
                r = r * w + eq_in_r * d;
            }
        }

        if protector_running {
            l = self.subsonic_l.process(l, SvfMode::HighPass);
            r = self.subsonic_r.process(r, SvfMode::HighPass);
        }

        if tone_running {
            (l, r) = self.bass_weight_band.process_f64(l, r);
            (l, r) = self.bass_band.process_f64(l, r);
            (l, r) = self.bass_punch_band.process_f64(l, r);
            (l, r) = self.mud_cut_band.process_f64(l, r);
            (l, r) = self.treble_presence_band.process_f64(l, r);
            (l, r) = self.treble_band.process_f64(l, r);
        }

        // `process_sample(1.0)` advances the ramp and returns the gain to
        // apply. The post-gain and optional match-gain are output stages, so a
        // change made during this frame takes effect from the next one.
        let post_linear = self.post_gain.process_sample(1.0f32) as f64;
        let match_linear = self.match_gain.process_sample(1.0f32) as f64;
        let output_gain = post_linear * match_linear;
        let (l, r) = (l * output_gain, r * output_gain);

        if wet >= 1.0 || tone_running {
            return (l, r);
        }
        let wet = wet as f64;
        let dry = 1.0 - wet;
        (l * wet + dry_l * dry, r * wet + dry_r * dry)
    }

    /// Process a block of stereo frames through the full EQ chain in place.
    /// Promotes the block to f64 scratch once, runs the SSE2/vectorized multi-band
    /// block cascade, and demotes once back to f32.
    #[inline]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.has_processed = true;
        if !self.enabled && self.bypass_mix == 0.0 && !self.tone_is_processing() {
            return;
        }
        let n = left.len().min(right.len()).min(self.scratch_l.len());
        if n == 0 {
            return;
        }
        let mut sl = std::mem::take(&mut self.scratch_l);
        let mut sr = std::mem::take(&mut self.scratch_r);
        for i in 0..n {
            sl[i] = f64::from(left[i]);
            sr[i] = f64::from(right[i]);
        }
        self.process_block_f64(&mut sl[..n], &mut sr[..n]);
        for i in 0..n {
            left[i] = sl[i] as f32;
            right[i] = sr[i] as f32;
        }
        self.scratch_l = sl;
        self.scratch_r = sr;
    }

    /// Process a block of stereo frames through the full EQ chain in native
    /// f64 precision. Hoists the whole-EQ enabled check out of the loop.
    #[inline]
    pub fn process_block_f64(&mut self, left: &mut [f64], right: &mut [f64]) {
        self.has_processed = true;
        let tone_running = self.tone_is_processing();
        let protector_running = self.program_bass_boost_db > 1.0;
        if !self.enabled && self.bypass_mix == 0.0 && !tone_running && !protector_running {
            return;
        }
        let n = left.len().min(right.len());
        // A bypass crossfade needs the dry and wet sample of the same frame,
        // so it takes the per-sample path for its few milliseconds and the
        // block path resumes once the mix has settled.
        if self.bypass_mix != self.bypass_target {
            for i in 0..n {
                let (l, r) = self.process_f64(left[i], right[i]);
                left[i] = l;
                right[i] = r;
            }
            return;
        }
        // The input gain can no longer be hoisted out of the loop: it is two
        // slewed processors, so it is a different value on every sample of the
        // block whenever a ramp is in progress. Hoisting it was correct only
        // while the gain was a cached constant, which is the thing that made an
        // EQ tweak click. The extra work is three flops and two multiplies per
        // sample, against a stage whose entire job is to be transparent.
        for i in 0..n {
            let preamp = self.preamp.process_sample(1.0f32) as f64
                * self.headroom.process_sample(1.0f32) as f64;
            left[i] *= preamp;
            right[i] *= preamp;
        }
        if self.enabled || self.bypass_mix > 0.0 {
            for band in &mut self.bands {
                band.process_block_f64(left, right);
            }
        }
        if protector_running {
            for i in 0..n {
                left[i] = self.subsonic_l.process(left[i], SvfMode::HighPass);
                right[i] = self.subsonic_r.process(right[i], SvfMode::HighPass);
            }
        }
        if tone_running {
            self.bass_weight_band.process_block_f64(left, right);
            self.bass_band.process_block_f64(left, right);
            self.bass_punch_band.process_block_f64(left, right);
            self.mud_cut_band.process_block_f64(left, right);
            self.treble_presence_band.process_block_f64(left, right);
            self.treble_band.process_block_f64(left, right);
        }
        for i in 0..n {
            let output_gain = self.post_gain.process_sample(1.0f32) as f64
                * self.match_gain.process_sample(1.0f32) as f64;
            left[i] *= output_gain;
            right[i] *= output_gain;
        }
    }

    /// The subsonic-guard filter serving channel `ch`.
    fn subsonic_mut(&mut self, ch: usize) -> &mut SvfFilter<f64> {
        match ch {
            0 => &mut self.subsonic_l,
            1 => &mut self.subsonic_r,
            _ => {
                let idx = ch - 2;
                if idx < self.subsonic_extra.len() {
                    &mut self.subsonic_extra[idx]
                } else {
                    &mut self.subsonic_l
                }
            }
        }
    }

    /// Process one multichannel frame (one sample per channel, in place)
    /// in native f64 precision.
    ///
    /// This is [`Self::process_f64`] generalized over the frame's channel
    /// count: the shared gain ramps and the bypass crossfade advance
    /// **once per frame** (never once per channel), while every band runs
    /// each channel through that channel's own filter. The stereo entry
    /// point above is unchanged and remains the bit-exact stereo path;
    /// this frame path serves the >2-channel bypass-fade corner and mono.
    pub fn process_frame_values_f64(&mut self, frame: &mut [f64]) {
        self.has_processed = true;
        let channels = frame.len().min(crate::buffer::MAX_CHANNELS);
        if channels == 0 {
            return;
        }
        let wet = self.advance_bypass();
        let tone_running = self.tone_is_processing();
        let protector_running = self.program_bass_boost_db > 1.0;
        if wet <= 0.0 && !tone_running && !protector_running {
            return;
        }
        let mut dry = [0.0f64; crate::buffer::MAX_CHANNELS];
        dry[..channels].copy_from_slice(&frame[..channels]);

        let preamp = self.preamp.process_sample(1.0f32) as f64;
        let headroom = self.headroom.process_sample(1.0f32) as f64;
        let in_gain = preamp * headroom;
        for sample in frame[..channels].iter_mut() {
            *sample *= in_gain;
        }

        if wet > 0.0 {
            let mut eq_in = [0.0f64; crate::buffer::MAX_CHANNELS];
            eq_in[..channels].copy_from_slice(&frame[..channels]);
            for band in &mut self.bands {
                for (ch, sample) in frame[..channels].iter_mut().enumerate() {
                    *sample = band.process_plane_f64(ch, *sample);
                }
            }
            if tone_running && wet < 1.0 {
                let w = wet as f64;
                let d = 1.0 - w;
                for ch in 0..channels {
                    frame[ch] = frame[ch] * w + eq_in[ch] * d;
                }
            }
        }

        if protector_running {
            for ch in 0..channels {
                let sample = frame[ch];
                frame[ch] = self.subsonic_mut(ch).process(sample, SvfMode::HighPass);
            }
        }

        if tone_running {
            let tone_bands: [&mut EqBand; 6] = [
                &mut self.bass_weight_band,
                &mut self.bass_band,
                &mut self.bass_punch_band,
                &mut self.mud_cut_band,
                &mut self.treble_presence_band,
                &mut self.treble_band,
            ];
            for band in tone_bands {
                for (ch, sample) in frame[..channels].iter_mut().enumerate() {
                    *sample = band.process_plane_f64(ch, *sample);
                }
            }
        }

        let post_linear = self.post_gain.process_sample(1.0f32) as f64;
        let match_linear = self.match_gain.process_sample(1.0f32) as f64;
        let output_gain = post_linear * match_linear;
        for sample in frame[..channels].iter_mut() {
            *sample *= output_gain;
        }

        if wet >= 1.0 || tone_running {
            return;
        }
        let wet = wet as f64;
        let dry_mix = 1.0 - wet;
        for ch in 0..channels {
            frame[ch] = frame[ch] * wet + dry[ch] * dry_mix;
        }
    }

    /// Process a planar block of any channel count through the full EQ
    /// chain in native f64 precision.
    ///
    /// Two channels delegates to [`Self::process_block_f64`] untouched, so
    /// the stereo path is bit-identical by construction. Beyond the front
    /// pair, each channel runs the same curve through its own per-channel
    /// filters (`EqBand::extra_filters`); the shared preamp/headroom and
    /// output gains advance once per sample for the whole frame, exactly
    /// as in the stereo path.
    pub fn process_planes_block_f64(&mut self, planes: &mut [&mut [f64]]) {
        self.has_processed = true;
        let channels = planes.len();
        if channels == 0 {
            return;
        }
        if channels == 1 {
            let plane = &mut planes[0];
            let mut frame = [0.0f64; 1];
            for sample in plane.iter_mut() {
                frame[0] = *sample;
                self.process_frame_values_f64(&mut frame);
                *sample = frame[0];
            }
            return;
        }
        if channels == 2 {
            let (front, rest) = planes.split_at_mut(1);
            self.process_block_f64(front[0], rest[0]);
            return;
        }
        let tone_running = self.tone_is_processing();
        let protector_running = self.program_bass_boost_db > 1.0;
        if !self.enabled && self.bypass_mix == 0.0 && !tone_running && !protector_running {
            return;
        }
        let n = planes.iter().map(|p| p.len()).min().unwrap_or(0);
        if n == 0 {
            return;
        }
        if self.bypass_mix != self.bypass_target {
            // Bypass crossfade: per-frame path, gains advance once per frame.
            let mut frame = [0.0f64; crate::buffer::MAX_CHANNELS];
            for i in 0..n {
                for (ch, plane) in planes.iter().enumerate() {
                    frame[ch] = plane[i];
                }
                self.process_frame_values_f64(&mut frame[..channels]);
                for (ch, plane) in planes.iter_mut().enumerate() {
                    plane[i] = frame[ch];
                }
            }
            return;
        }
        for i in 0..n {
            let in_gain = self.preamp.process_sample(1.0f32) as f64
                * self.headroom.process_sample(1.0f32) as f64;
            for plane in planes.iter_mut() {
                plane[i] *= in_gain;
            }
        }
        if self.enabled || self.bypass_mix > 0.0 {
            for band in &mut self.bands {
                {
                    let (front, rest) = planes.split_at_mut(1);
                    band.process_block_f64(front[0], rest[0]);
                }
                for ch in 2..channels {
                    band.process_plane_block_f64(ch, planes[ch]);
                }
            }
        }
        if protector_running {
            for i in 0..n {
                planes[0][i] = self.subsonic_l.process(planes[0][i], SvfMode::HighPass);
                planes[1][i] = self.subsonic_r.process(planes[1][i], SvfMode::HighPass);
            }
            for ch in 2..channels {
                let filter = &mut self.subsonic_extra[ch - 2];
                for i in 0..n {
                    let sample = planes[ch][i];
                    planes[ch][i] = filter.process(sample, SvfMode::HighPass);
                }
            }
        }
        if tone_running {
            let tone_bands: [&mut EqBand; 6] = [
                &mut self.bass_weight_band,
                &mut self.bass_band,
                &mut self.bass_punch_band,
                &mut self.mud_cut_band,
                &mut self.treble_presence_band,
                &mut self.treble_band,
            ];
            for band in tone_bands {
                {
                    let (front, rest) = planes.split_at_mut(1);
                    band.process_block_f64(front[0], rest[0]);
                }
                for ch in 2..channels {
                    band.process_plane_block_f64(ch, planes[ch]);
                }
            }
        }
        for i in 0..n {
            let output_gain = self.post_gain.process_sample(1.0f32) as f64
                * self.match_gain.process_sample(1.0f32) as f64;
            for plane in planes.iter_mut() {
                plane[i] *= output_gain;
            }
        }
    }

    /// Process a planar block of any channel count through the full EQ
    /// chain in place (f32 in/out, f64 inside — see the struct precision
    /// note). Two channels delegates to [`Self::process_block`] untouched.
    pub fn process_planes_block(&mut self, planes: &mut [&mut [f32]]) {
        let channels = planes.len();
        if channels == 0 {
            return;
        }
        if channels == 2 {
            let (front, rest) = planes.split_at_mut(1);
            self.process_block(front[0], rest[0]);
            return;
        }
        self.has_processed = true;
        let n = planes.iter().map(|p| p.len()).min().unwrap_or(0);
        if n == 0 || n > crate::buffer::MAX_AUDIO_BLOCK_FRAMES {
            return;
        }
        // Promote into the preallocated bank (taken out of `self` so the
        // chain call can borrow `self` without aliasing the scratch).
        let mut bank = std::mem::take(&mut self.scratch_planes);
        for (ch, plane) in planes.iter().enumerate().take(channels) {
            for i in 0..n {
                bank[ch][i] = f64::from(plane[i]);
            }
        }
        {
            let mut views: [&mut [f64]; crate::buffer::MAX_CHANNELS] =
                std::array::from_fn(|_| &mut [][..0]);
            let mut rest = bank.iter_mut();
            for view in views.iter_mut() {
                match rest.next() {
                    Some(plane) => {
                        let end = n.min(plane.len());
                        *view = &mut plane[..end];
                    }
                    None => break,
                }
            }
            self.process_planes_block_f64(&mut views[..channels]);
        }
        for (ch, plane) in planes.iter_mut().enumerate().take(channels) {
            for i in 0..n {
                plane[i] = bank[ch][i] as f32;
            }
        }
        self.scratch_planes = bank;
    }

    /// Helper to compute band coefficients matching the active bandwidth mode.
    #[inline]
    fn compute_band_coeffs(
        &self,
        sr: f32,
        kind: FilterType,
        freq: f32,
        gain_db: f32,
        q: f32,
    ) -> crate::dsp::biquad::BiquadCoeffs<f64> {
        match self.bandwidth_mode {
            BandwidthMode::EquivalentQ => kind.compute_coeffs(sr, freq, gain_db, q),
            BandwidthMode::NyquistOctaves => design(
                kind,
                FilterDesign::NyquistOctaves,
                sr,
                freq,
                gain_db,
                config::Bandwidth::Octaves(config::Bandwidth::octaves_for_q(q)),
            ),
        }
    }

    /// Collect the coefficients of every active band (parametric bands when EQ
    /// is enabled, plus bass/treble tone shelves when Tone is enabled) at the
    /// given sample rate.
    fn active_band_coeffs(&self, sr: f32) -> Vec<crate::dsp::biquad::BiquadCoeffs<f64>> {
        let mut coeffs: Vec<crate::dsp::biquad::BiquadCoeffs<f64>> = Vec::new();
        if self.enabled {
            for band in &self.bands {
                let is_gain_active = band.params.gain_db.abs() > 0.001;
                let is_shape_active = matches!(
                    band.params.filter_type,
                    EqFilterType::LowPass
                        | EqFilterType::HighPass
                        | EqFilterType::Bandpass
                        | EqFilterType::Notch
                );
                if band.params.enabled && (is_gain_active || is_shape_active) {
                    coeffs.push(self.compute_band_coeffs(
                        sr,
                        band.params.filter_type.to_filter_type(),
                        band.params.frequency,
                        band.params.gain_db,
                        band.params.q,
                    ));
                }
            }
        }
        if self.tone_enabled {
            // The tone stage is a contour, not a single band: the main shelf
            // and its proportional companions must all appear in the rendered
            // response, or the canvas and the readout would understate what
            // the audio path is doing.
            for band in [
                &self.bass_weight_band,
                &self.bass_band,
                &self.bass_punch_band,
                &self.mud_cut_band,
                &self.treble_presence_band,
                &self.treble_band,
            ] {
                if band.params.enabled && band.params.gain_db.abs() > 0.001 {
                    coeffs.push(self.compute_band_coeffs(
                        sr,
                        band.params.filter_type.to_filter_type(),
                        band.params.frequency,
                        band.params.gain_db,
                        band.params.q,
                    ));
                }
            }
        }
        coeffs
    }

    /// Total steady-state magnitude at `freq_hz`, in dB, for curve display.
    ///
    /// This evaluates the same biquad cascade the audio path runs — including
    /// active bass/treble shelves — rather than interpolating slider nodes.
    /// The value includes preamp but excludes output protection, auto-headroom
    /// reservation, matching and post-gain: it describes the EQ curve itself.
    pub fn frequency_response_db(&self, freq_hz: f32) -> f32 {
        if !freq_hz.is_finite() || freq_hz <= 0.0 {
            return 0.0;
        }
        if !self.enabled && !self.is_tone_active() {
            return 0.0;
        }
        let sr = if self.sample_rate.is_finite() && self.sample_rate > 0.0 {
            self.sample_rate
        } else {
            44_100.0
        };
        let nyquist = sr * 0.5;
        let freq = freq_hz.min(nyquist);
        let active_coeffs = self.active_band_coeffs(sr);
        let mut magnitude = 1.0f64;
        for coeffs in active_coeffs {
            magnitude *= coeffs.evaluate_magnitude(freq, sr);
        }
        if self.program_bass_boost_db > 1.0 && (self.enabled || self.is_tone_active()) {
            // The subsonic guard is part of the realized response: show its
            // active high-pass on the curve instead of drawing low bass the
            // output will not actually deliver. It is intentionally absent
            // from `active_band_coeffs`: the guard only cuts, so it must not
            // lower the boost peak that auto headroom reserves.
            let hpf = crate::dsp::biquad::BiquadCoeffs::<f64>::highpass(
                sr,
                self.subsonic_cutoff_hz,
                std::f32::consts::FRAC_1_SQRT_2,
            );
            magnitude *= hpf.evaluate_magnitude(freq, sr);
        }
        let curve_db = if magnitude > 1e-12 {
            20.0 * magnitude.log10()
        } else {
            -240.0
        };
        let total_db = curve_db + self.preamp_db as f64;
        if total_db.is_finite() {
            total_db.clamp(-240.0, 120.0) as f32
        } else {
            0.0
        }
    }

    /// Compute the maximum combined magnitude response (in dB) of all cascaded EQ bands
    /// across the audible spectrum (20 Hz to 20 kHz) at the given sample rate.
    ///
    /// The estimate is deliberately conservative: DC and Nyquist are evaluated
    /// analytically (where shelving filters realise their full boost), and the
    /// interior is covered by a dense logarithmic sweep with local
    /// golden-section refinement so narrow, high-Q peaks are not missed.
    pub fn combined_max_gain_db(&self, sample_rate: f32) -> f32 {
        if !self.enabled && !self.is_tone_active() {
            return 0.0;
        }
        let sr = if sample_rate > 0.0 {
            sample_rate
        } else {
            self.sample_rate
        };
        let min_f = 20.0_f64;
        let max_f = (sr as f64 * 0.49).min(20000.0);
        if max_f <= min_f {
            return 0.0;
        }
        let active_coeffs = self.active_band_coeffs(sr);
        headroom::max_curve_gain_db(&active_coeffs, sr as f64, min_f, max_f) as f32
    }

    /// Process an audio frame (alternative API)
    ///
    /// to avoid out-of-bounds access on `frame.channels[1]`.
    pub fn process_frame(&mut self, frame: &mut AudioFrame) {
        if frame.num_channels <= 1 {
            // Mono: process the single channel through both L and R filters
            // to maintain consistent filter state, then copy result back.
            let (l, _r) = self.process(frame.channels[0], frame.channels[0]);
            frame.channels[0] = l;
        } else {
            let (l, r) = self.process(frame.channels[0], frame.channels[1]);
            frame.channels[0] = l;
            frame.channels[1] = r;
        }
    }

    /// Set a band's parameters and update its coefficients
    /// Set band parameters.
    ///
    /// Validates and clamps like [`Self::set_bass_shelf`] does, and for the
    /// same reason. `update_coefficients` is not validation: it stores the
    /// target parameters verbatim and the biquad clamps non-finite *gains*
    /// later, at coefficient-computation time. That leaves `params.gain_db`
    /// holding a NaN, which is worse than it sounds — `combined_max_gain_db`
    /// sums the band gains, so one NaN makes it return NaN forever, and
    /// `refresh_auto_headroom` then feeds that NaN to `set_headroom_db`, which
    /// rejects it. The result is that auto-headroom silently stops responding
    /// to *every* band edit for the rest of the session, with no indication
    /// of why. Validating here keeps the stored parameters honest.
    pub fn set_band(&mut self, index: usize, params: EqBandParams) {
        let Some(band) = self.bands.get_mut(index) else {
            return;
        };
        apply_band_params(band, index, params);
        band.update_coefficients(self.sample_rate);
        self.refresh_bass_protection();
        self.refresh_auto_headroom();
    }

    /// Set a band's parameters with its width given in any of the spellings
    /// the file formats use (`Q`, `BW Oct`, `BW Hz`, `S`).
    ///
    /// The width is converted to the Q this EQ's biquads take
    /// ([`config::Bandwidth::to_q`]), after the gain is clamped the way
    /// [`Self::set_band`] clamps it — so an imported `S 0.5` shelf and a hand-
    /// typed `Q 0.49` land on the same filter. `EqBandParams::q` in `params`
    /// is ignored; the width argument is the width.
    pub fn set_band_width(&mut self, index: usize, params: EqBandParams, width: config::Bandwidth) {
        let mut params = params;
        let gain = if params.gain_db.is_finite() {
            params.gain_db.clamp(-MAX_BAND_GAIN_DB, MAX_BAND_GAIN_DB)
        } else {
            params.gain_db
        };
        params.q = width.to_q(params.frequency, gain);
        self.set_band(index, params);
    }

    /// Replace the complete band layout in one atomic update.
    ///
    /// This is the path every multi-band edit must take. Calling [`Self::set_band`]
    /// once per slider works, but each call re-runs the auto-headroom
    /// `combined_max_gain_db` sweep — O(bands²) work for a preset load, and a
    /// second source of truth (the final per-band refresh wins while the
    /// intermediate ones were wasted). Here the coefficients are installed for
    /// every band first and the headroom is recomputed exactly once.
    ///
    /// A band-count change resets the biquad state because the frequencies
    /// moved; a same-count update leaves the filters' history intact so slider
    /// drags keep riding the existing click-free parameter smoothing.
    pub fn set_band_layout(&mut self, params: &[EqBandParams]) {
        let n = params.len().min(MAX_EQ_BANDS);
        if self.bands.len() != n {
            self.bands.clear();
            self.bands.reserve(n);
            let mode = self.bandwidth_mode;
            self.bands.extend((0..n).map(|_| {
                let mut band = EqBand::new();
                band.set_bandwidth_mode(mode);
                band
            }));
        }
        for (index, params) in params.iter().copied().take(n).enumerate() {
            let band = &mut self.bands[index];
            apply_band_params(band, index, params);
            band.update_coefficients(self.sample_rate);
        }
        self.refresh_bass_protection();
        self.refresh_auto_headroom();
    }

    /// Grow or shrink the band bank while preserving the bands that remain.
    ///
    /// Used when a live parametric edit addresses a band beyond the current
    /// count. New bands start disabled at unity; shrinking drops the tail so
    /// stale filters cannot keep processing. The headroom is refreshed once
    /// for the whole resize.
    pub fn set_band_count(&mut self, count: usize) {
        let n = count.clamp(1, MAX_EQ_BANDS);
        if self.bands.len() == n {
            return;
        }
        let mode = self.bandwidth_mode;
        self.bands.resize_with(n, || {
            let mut band = EqBand::new();
            band.set_bandwidth_mode(mode);
            band
        });
        self.refresh_bass_protection();
        self.refresh_auto_headroom();
    }

    /// Get number of bands
    pub fn num_bands(&self) -> usize {
        self.bands.len()
    }

    /// Get band parameters
    pub fn band_params(&self, index: usize) -> Option<&EqBandParams> {
        self.bands.get(index).map(|b| &b.params)
    }

    /// The bass shelf's current gain in dB, after
    /// [`Self::set_bass_shelf`]'s ±30 dB clamp.
    ///
    /// Exposed for settings read-back — a host cannot otherwise learn what
    /// the engine holds after the clamp.
    pub fn bass_shelf_gain_db(&self) -> f32 {
        self.bass_band.params.gain_db
    }

    /// The treble shelf's current gain in dB, after
    /// [`Self::set_treble_shelf`]'s ±30 dB clamp.
    pub fn treble_shelf_gain_db(&self) -> f32 {
        self.treble_band.params.gain_db
    }

    /// The low-frequency boost currently arming the subsonic guard.
    ///
    /// Test-only: the value is an internal program derivation, not a setting
    /// a host can write. Exposing it in production would invite a second
    /// source of truth for the guard.
    #[cfg(test)]
    pub(crate) fn program_bass_boost_db(&self) -> f32 {
        self.program_bass_boost_db
    }

    /// Active Bass Shelf boost priority in dB (`>= 0.0`) for downstream
    /// split-band protection, or `0.0` when Tone is off / cutting / flat.
    #[inline]
    pub fn tone_bass_priority_db(&self) -> f32 {
        if self.tone_enabled && self.bass_band.params.enabled {
            self.bass_band.params.gain_db.max(0.0)
        } else {
            0.0
        }
    }

    /// Re-derive the automatic low-mid cut from positive Bass Shelf gain.
    ///
    /// A bass boost should not simply lift the entire low-mid region. A
    /// proportional cut above the chosen bass corner, clamped to the
    /// 240–500 Hz mud/boxiness region, keeps kick punch and low-frequency
    /// weight clean while preventing the thickness a large shelf can expose.
    fn refresh_mud_cut(&mut self) {
        let positive_bass_db = if self.tone_enabled && self.bass_band.params.enabled {
            self.bass_band.params.gain_db.max(0.0)
        } else {
            0.0
        };
        let early_ramp = (positive_bass_db / 2.8).min(1.0);
        let cut_db = -responsive_contour_db(
            positive_bass_db,
            BASS_CLARITY_RATIO,
            BASS_CLARITY_EARLY_DB * early_ramp,
            CLARITY_EARLY_SCALE_DB,
            BASS_CLARITY_MAX_DB,
        );
        let enabled = positive_bass_db > 0.001 && cut_db.abs() > 0.001;
        let mud_freq = (self.bass_band.params.frequency * 3.3).clamp(240.0, 500.0);
        let params = &mut self.mud_cut_band.params;
        params.frequency = mud_freq;
        params.gain_db = cut_db;
        params.q = BASS_CLARITY_Q;
        params.filter_type = EqFilterType::Peaking;
        params.enabled = enabled;
        self.mud_cut_band.update_coefficients(self.sample_rate);
    }

    /// Derive the proportional contour companions and update every tone band.
    ///
    /// This is the single source of truth for the tone shape: the main shelf,
    /// the sub-weight and punch fill for bass, the presence fill for treble,
    /// and the automatic mud cut. Keeping it in one place is what stops the
    /// rendered curve, the headroom estimate, and the audio path from drifting
    /// apart after a gain, frequency, or Q change.
    fn refresh_tone_contour(&mut self) {
        let tone_on = self.tone_enabled;
        let bass_db = self.bass_band.params.gain_db;
        let treble_db = self.treble_band.params.gain_db;

        self.bass_band.params.enabled = tone_on && bass_db.abs() > 0.001;
        self.treble_band.params.enabled = tone_on && treble_db.abs() > 0.001;

        // Only colour an intentional boost. Fade in over the first 2 dB so
        // crossing zero stays continuous and flat calibration stays flat.
        let follow = (self.preamp_db * 0.20).clamp(-2.0, 2.0) * (bass_db / 2.0).clamp(0.0, 1.0);
        let weight_db = if bass_db >= 0.0 {
            responsive_contour_db(
                bass_db,
                BASS_WEIGHT_RATIO,
                BASS_WEIGHT_EARLY_DB,
                BASS_EARLY_SCALE_DB,
                BASS_WEIGHT_MAX_DB,
            ) + follow * 0.5
        } else {
            contour_gain_db(bass_db, 0.40, 8.0)
        };
        let punch_db = if bass_db >= 0.0 {
            responsive_contour_db(
                bass_db,
                BASS_PUNCH_RATIO,
                BASS_PUNCH_EARLY_DB,
                BASS_EARLY_SCALE_DB,
                BASS_PUNCH_MAX_DB,
            ) + follow
        } else {
            contour_gain_db(bass_db, 0.45, 6.0)
        };
        let presence_db = contour_gain_db(treble_db, TREBLE_PRESENCE_RATIO, TREBLE_PRESENCE_MAX_DB);

        // Track the shelf corners so moving Frequency changes the whole
        // contour, not just the main band. Sub-weight sits an octave below,
        // while kick-thump punch sits right in the 55–125 Hz chest-slam band.
        self.bass_weight_band.params.frequency =
            (self.bass_band.params.frequency * 0.48).clamp(25.0, 75.0);
        self.bass_punch_band.params.frequency =
            (self.bass_band.params.frequency * 0.85).clamp(55.0, 125.0);
        self.bass_punch_band.params.q = BASS_PUNCH_Q;
        self.treble_presence_band.params.frequency =
            (self.treble_band.params.frequency * 0.45).clamp(3_000.0, 6_500.0);

        self.bass_weight_band.params.gain_db = weight_db;
        self.bass_weight_band.params.enabled = tone_on && weight_db.abs() > 0.001;
        self.bass_punch_band.params.gain_db = punch_db;
        self.bass_punch_band.params.enabled = tone_on && punch_db.abs() > 0.001;
        self.treble_presence_band.params.gain_db = presence_db;
        self.treble_presence_band.params.enabled = tone_on && presence_db.abs() > 0.001;

        self.bass_weight_band.update_coefficients(self.sample_rate);
        self.bass_band.update_coefficients(self.sample_rate);
        self.bass_punch_band.update_coefficients(self.sample_rate);
        self.treble_presence_band
            .update_coefficients(self.sample_rate);
        self.treble_band.update_coefficients(self.sample_rate);

        self.refresh_mud_cut();
        self.refresh_bass_protection();
    }

    /// Re-scan the program for low-frequency boost that needs subsonic
    /// protection.
    ///
    /// The tone shelf is only one source. A graphic or parametric low band can
    /// put just as much energy into the subsonic region, and that rumble
    /// steals limiter headroom from the bass the listener actually asked for.
    /// Only bands that are enabled, are boosting, and sit low enough to feed
    /// the subsonic region arm the guard; a 300 Hz mud cut must not.
    fn refresh_bass_protection(&mut self) {
        let mut boost_db = 0.0f32;
        let mut tone_bass_boost = 0.0f32;
        if self.tone_enabled && self.bass_band.params.enabled {
            tone_bass_boost = self.bass_band.params.gain_db.max(0.0);
            boost_db = boost_db.max(tone_bass_boost);
        }
        let mut eq_sub_boost = false;
        if self.enabled {
            for band in &self.bands {
                let params = &band.params;
                if !params.enabled || params.gain_db <= 0.0 {
                    continue;
                }
                let feeds_sub = match params.filter_type {
                    EqFilterType::LowShelf => params.frequency <= 250.0,
                    EqFilterType::Peaking => params.frequency <= 160.0,
                    _ => false,
                };
                if feeds_sub {
                    boost_db = boost_db.max(params.gain_db);
                    if params.frequency < 60.0 {
                        eq_sub_boost = true;
                    }
                }
            }
        }
        self.program_bass_boost_db = boost_db;
        let cutoff = if !eq_sub_boost && tone_bass_boost > 1.0 {
            (self.bass_band.params.frequency * 0.25).clamp(16.0, 25.0)
        } else {
            16.0
        };
        if (self.subsonic_cutoff_hz - cutoff).abs() > 0.01 {
            self.subsonic_cutoff_hz = cutoff;
            let q = std::f64::consts::FRAC_1_SQRT_2;
            self.subsonic_l.set_params(cutoff as f64, q);
            self.subsonic_r.set_params(cutoff as f64, q);
            for filter in &mut self.subsonic_extra {
                filter.set_params(cutoff as f64, q);
            }
        }
    }

    /// Enable or disable the independent Tone stage (Bass & Treble shelves).
    pub fn set_tone_enabled(&mut self, enabled: bool) {
        if self.tone_enabled == enabled {
            return;
        }
        self.tone_enabled = enabled;
        self.refresh_tone_contour();
        self.refresh_auto_headroom();
    }

    /// Whether the Tone stage itself is enabled (independent of EQ bands).
    #[inline]
    pub fn is_tone_enabled(&self) -> bool {
        self.tone_enabled
    }

    /// Whether Tone currently modifies the signal (enabled and non-flat).
    #[inline]
    pub fn is_tone_active(&self) -> bool {
        self.tone_enabled
            && (self.bass_band.params.gain_db.abs() > 0.001
                || self.bass_weight_band.params.gain_db.abs() > 0.001
                || self.bass_punch_band.params.gain_db.abs() > 0.001
                || self.treble_presence_band.params.gain_db.abs() > 0.001
                || self.treble_band.params.gain_db.abs() > 0.001)
    }

    /// True if tone stage filters are actively running OR settling smoothly toward bypass.
    #[inline]
    fn tone_is_processing(&self) -> bool {
        self.is_tone_active()
            || !self.bass_weight_band.filter_left.is_settled()
            || !self.bass_band.filter_left.is_settled()
            || !self.bass_punch_band.filter_left.is_settled()
            || !self.mud_cut_band.filter_left.is_settled()
            || !self.treble_presence_band.filter_left.is_settled()
            || !self.treble_band.filter_left.is_settled()
    }

    /// Whether either the EQ bands or the independent Tone stage is actively processing.
    #[inline]
    pub fn is_eq_or_tone_active(&self) -> bool {
        self.enabled || self.is_tone_active()
    }

    /// Current `(gain_db, frequency_hz, q)` of the independent bass tone shelf.
    pub fn bass_tone_params(&self) -> (f32, f32, f32) {
        (
            self.bass_band.params.gain_db,
            self.bass_band.params.frequency,
            self.bass_band.params.q,
        )
    }

    /// Current `(gain_db, frequency_hz, q)` of the independent treble tone shelf.
    pub fn treble_tone_params(&self) -> (f32, f32, f32) {
        (
            self.treble_band.params.gain_db,
            self.treble_band.params.frequency,
            self.treble_band.params.q,
        )
    }

    /// Set bass tone shelf gain, corner frequency, and Q slope.
    pub fn set_bass_tone(&mut self, gain_db: f32, freq_hz: f32, q: f32) {
        if gain_db.is_finite() {
            self.bass_band.params.gain_db = gain_db.clamp(-30.0, 30.0);
        }
        if freq_hz.is_finite() {
            self.bass_band.params.frequency = freq_hz.clamp(20.0, 250.0);
        }
        if q.is_finite() {
            self.bass_band.params.q = q.clamp(0.3, 2.0);
        }
        self.refresh_tone_contour();
        self.refresh_auto_headroom();
    }

    /// Set treble tone shelf gain, corner frequency, and Q slope.
    pub fn set_treble_tone(&mut self, gain_db: f32, freq_hz: f32, q: f32) {
        if gain_db.is_finite() {
            self.treble_band.params.gain_db = gain_db.clamp(-30.0, 30.0);
        }
        if freq_hz.is_finite() {
            self.treble_band.params.frequency = freq_hz.clamp(4000.0, 16000.0);
        }
        if q.is_finite() {
            self.treble_band.params.q = q.clamp(0.3, 2.0);
        }
        self.refresh_tone_contour();
        self.refresh_auto_headroom();
    }

    /// Set bass shelf gain
    pub fn set_bass_shelf(&mut self, gain_db: f32) {
        if !gain_db.is_finite() {
            log::warn!(
                "ParametricEq::set_bass_shelf: non-finite value {}; ignoring",
                gain_db
            );
            return;
        }
        self.bass_band.params.gain_db = gain_db.clamp(-30.0, 30.0);
        self.refresh_tone_contour();
        self.refresh_auto_headroom();
    }

    /// Set treble shelf gain
    pub fn set_treble_shelf(&mut self, gain_db: f32) {
        if !gain_db.is_finite() {
            log::warn!(
                "ParametricEq::set_treble_shelf: non-finite value {}; ignoring",
                gain_db
            );
            return;
        }
        self.treble_band.params.gain_db = gain_db.clamp(-30.0, 30.0);
        self.refresh_tone_contour();
        self.refresh_auto_headroom();
    }

    /// Choose what every band's stored `q` means.
    ///
    /// The default, [`BandwidthMode::EquivalentQ`], is the cookbook Q the EQ
    /// has always used. [`BandwidthMode::NyquistOctaves`] reads each band's `q`
    /// as the low-frequency equivalent of an octave width and designs the band
    /// so that width holds up to Nyquist, which is what an Equalizer APO
    /// `BW Oct` curve means and what a 1/3-octave graphic EQ wants above
    /// ~10 kHz (a `Q`-parameterised band narrows there).
    ///
    /// Applies to the parametric bands and to the bass/treble tone shelves,
    /// and to any band created later, so it survives a layout change. This is
    /// a configuration switch: it swaps the filters the bands are running, so
    /// it snaps rather than ramps — set it while the stage is bypassed or
    /// between tracks. Returns `false` (and changes nothing) when the mode is
    /// already active, so a caller can skip the repaint.
    pub fn set_bandwidth_mode(&mut self, mode: BandwidthMode) -> bool {
        if self.bandwidth_mode == mode {
            return false;
        }
        self.bandwidth_mode = mode;
        for band in &mut self.bands {
            band.set_bandwidth_mode(mode);
        }
        self.bass_band.set_bandwidth_mode(mode);
        self.bass_weight_band.set_bandwidth_mode(mode);
        self.bass_punch_band.set_bandwidth_mode(mode);
        self.mud_cut_band.set_bandwidth_mode(mode);
        self.treble_presence_band.set_bandwidth_mode(mode);
        self.treble_band.set_bandwidth_mode(mode);
        // The curve did not change, but the response did: a graphic EQ's
        // octave bands reach higher than their Q-equivalents, so the headroom
        // derived from the curve has to be re-derived.
        self.refresh_auto_headroom();
        true
    }

    /// What this EQ's band `q` values mean.
    #[inline]
    pub fn bandwidth_mode(&self) -> BandwidthMode {
        self.bandwidth_mode
    }

    /// Update sample rate and recompute all coefficients
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.bypass_step = bypass_step_for(sample_rate);
        for band in &mut self.bands {
            band.update_coefficients(sample_rate);
        }
        self.bass_band.update_coefficients(sample_rate);
        self.bass_weight_band.update_coefficients(sample_rate);
        self.bass_punch_band.update_coefficients(sample_rate);
        self.mud_cut_band.update_coefficients(sample_rate);
        self.treble_presence_band.update_coefficients(sample_rate);
        self.treble_band.update_coefficients(sample_rate);
        let (mut sub_l, mut sub_r) = default_subsonic_hpf(sample_rate);
        let q = std::f64::consts::FRAC_1_SQRT_2;
        sub_l.set_params(self.subsonic_cutoff_hz as f64, q);
        sub_r.set_params(self.subsonic_cutoff_hz as f64, q);
        self.subsonic_l = sub_l;
        self.subsonic_r = sub_r;
        self.subsonic_extra = subsonic_extras(sample_rate);
        for filter in &mut self.subsonic_extra {
            filter.set_params(self.subsonic_cutoff_hz as f64, q);
        }
        // The ramp coefficient is sample-rate dependent. Re-derive it so a
        // device switch keeps the same 10 ms feel instead of silently
        // changing the fade duration.
        self.preamp
            .set_time_constant_ms(GAIN_STAGE_TIME_CONSTANT_MS, sample_rate);
        self.post_gain
            .set_time_constant_ms(GAIN_STAGE_TIME_CONSTANT_MS, sample_rate);
        self.match_gain
            .set_time_constant_ms(GAIN_STAGE_TIME_CONSTANT_MS, sample_rate);
        self.headroom
            .set_time_constant_ms(GAIN_STAGE_TIME_CONSTANT_MS, sample_rate);
        self.refresh_auto_headroom();
    }

    /// Reset all bands
    pub fn reset(&mut self) {
        for band in &mut self.bands {
            band.reset();
        }
        self.bass_band.reset();
        self.bass_weight_band.reset();
        self.bass_punch_band.reset();
        self.mud_cut_band.reset();
        self.treble_presence_band.reset();
        self.treble_band.reset();
        self.subsonic_l.reset();
        self.subsonic_r.reset();
        for filter in &mut self.subsonic_extra {
            filter.reset();
        }
        // Note: headroom_db / headroom_linear are persistent settings, not
        // runtime state — no reset needed. Downstream LookaheadLimiter owns overshoot
        // protection.
    }
}

/// Install one band's parameters with the same per-field validation used by
/// [`ParametricEq::set_band`].
///
/// Kept separate so the single-band and whole-layout paths cannot drift on
/// which non-finite values they reject.
fn apply_band_params(band: &mut EqBand, index: usize, params: EqBandParams) {
    // Per-field, not whole-struct: a non-finite gain should not also throw
    // away a perfectly good frequency change in the same command.
    if params.gain_db.is_finite() {
        band.params.gain_db = params.gain_db.clamp(-MAX_BAND_GAIN_DB, MAX_BAND_GAIN_DB);
    } else {
        log::warn!(
            "ParametricEq::set_band: band {} non-finite gain {}; keeping {}",
            index,
            params.gain_db,
            band.params.gain_db
        );
    }
    // Non-positive values must be rejected here, not merely warned about
    // downstream: they are installed as smoothing *targets*, and a target the
    // parameter lerp has to cross through zero makes every ramp step build
    // coefficients from an invalid parameter — logging (and the allocation in
    // the log message) per sample on the audio thread, inside
    // `advance_smoothing`. `BiquadCoeffs::validate_params` would clamp each
    // step back to validity, but only after paying that per-sample cost, so
    // the honest place to draw the line is the control path.
    if params.frequency.is_finite() && params.frequency > 0.0 {
        band.params.frequency = params.frequency;
    } else {
        log::warn!(
            "ParametricEq::set_band: band {} invalid frequency {}; keeping {}",
            index,
            params.frequency,
            band.params.frequency
        );
    }
    if params.q.is_finite() && params.q > 0.0 {
        band.params.q = params.q;
    } else {
        log::warn!(
            "ParametricEq::set_band: band {} invalid Q {}; keeping {}",
            index,
            params.q,
            band.params.q
        );
    }
    band.params.filter_type = params.filter_type;
    band.params.enabled = params.enabled;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Full-scale DC, for measuring a stage's gain directly.
    const RATE: f32 = 44_100.0;

    /// An enabled 10-band EQ. `process_f64` returns its input untouched when
    /// the stage is disabled, so a test that forgot to enable it would measure
    /// a passthrough and conclude the ramp never happens.
    fn enabled_eq() -> ParametricEq {
        enabled_eq_at(RATE)
    }

    fn enabled_eq_at(sample_rate: f32) -> ParametricEq {
        let mut eq = ParametricEq::default_10_band(sample_rate);
        eq.set_enabled(true);
        eq
    }

    /// Feed DC through the EQ and return the applied gain once settled.
    fn settled_gain(eq: &mut ParametricEq) -> f64 {
        for _ in 0..100_000 {
            eq.process_f64(1.0, 1.0);
        }
        eq.process_f64(1.0, 1.0).0
    }

    /// The largest inter-sample step in a block, and the total change.
    fn step_profile(values: &[f64]) -> (f64, f64) {
        let mut max_step: f64 = 0.0;
        for w in values.windows(2) {
            max_step = max_step.max((w[1] - w[0]).abs());
        }
        (max_step, values[values.len() - 1] - values[0])
    }

    /// A preamp change must be a ramp, not a step.
    ///
    /// The bound is the one the one-pole actually implies: the first sample
    /// after the change moves by `slew_rate * |Δgain|`, and the profile only
    /// gets flatter from there. Asserting against `|Δgain| / 1` would pass for
    /// a ramp and fail for a step; asserting against the slew coefficient is
    /// what makes the test a statement about the ramp rather than about "it is
    /// not instantly equal".
    #[test]
    fn a_preamp_change_ramps_instead_of_stepping() {
        let mut eq = enabled_eq();
        // Settle at unity so the only change measured is the preamp's.
        assert!((settled_gain(&mut eq) - 1.0).abs() < 1e-4);

        // +12 dB is a 3.98x gain: a step here is a full-scale click.
        eq.set_preamp_db(12.0);
        let target = 10f64.powf(12.0 / 20.0);

        let mut out = Vec::with_capacity(20_000);
        for _ in 0..20_000 {
            out.push(eq.process_f64(1.0, 1.0).0);
        }
        let (max_step, _) = step_profile(&out);

        // One sample of a jump would be the whole |Δgain|; one sample of the
        // ramp is `slew_rate` of it, and the bound allows a little slack for
        // the f32/f64 hop in the multiplier.
        let bound = (target - 1.0) / 50.0;
        assert!(
            max_step < bound,
            "preamp ramp step {max_step:.6} exceeds {bound:.6} — the change is \
             landing as a step, not a ramp"
        );
        assert!(
            (out[out.len() - 1] - target).abs() < 1e-3,
            "the ramp must still reach the target: got {}, wanted {target}",
            out[out.len() - 1]
        );
    }

    /// A preamp change must be *heard* within 50 ms at every supported rate.
    ///
    /// This is the user-facing half of the ramp contract. The old
    /// `GainProcessor` default was a fixed 1000-sample time constant — 23 ms
    /// at 44.1 kHz, 10 ms at 96 kHz, 5 ms at 192 kHz — so the same preamp move
    /// changed speed with the device, and at 44.1/48 kHz it took about 100 ms
    /// to settle after the drag ended. The 10 ms time constant leaves under
    /// 1 % of a +6 dB step after five time constants.
    #[test]
    fn a_preamp_change_is_heard_within_fifty_milliseconds() {
        let target = 10f64.powf(6.0 / 20.0);
        for sr in [44_100.0f32, 48_000.0, 192_000.0] {
            // Cover both ways a stage gets its rate: the constructor and a
            // live device switch through `set_sample_rate`.
            for rebuilt in [false, true] {
                let mut eq = if rebuilt {
                    let mut eq = enabled_eq_at(44_100.0);
                    eq.set_sample_rate(sr);
                    eq
                } else {
                    enabled_eq_at(sr)
                };
                assert!((settled_gain(&mut eq) - 1.0).abs() < 1e-6);
                eq.set_preamp_db(6.0);

                let frames = (sr * 0.050).round() as usize;
                let mut out = 0.0;
                for _ in 0..frames {
                    out = eq.process_f64(1.0, 1.0).0;
                }
                assert!(
                    (out - target).abs() < 0.01,
                    "at {sr} Hz (rebuilt={rebuilt}), 50 ms after a +6 dB preamp \
                     change the output is {out:.4}, not within 1 % of {target:.4}"
                );
            }
        }
    }
    /// A non-positive frequency or Q must be rejected at the install point,
    /// not merely clamped at coefficient time: the value is installed as a
    /// smoothing *target*, and a target the parameter lerp has to cross
    /// through zero makes every ramp step build coefficients from an invalid
    /// parameter — a per-sample `log::warn!` (with its `format!` allocation)
    /// on the audio thread, inside `advance_smoothing`.
    #[test]
    fn non_positive_frequency_and_q_are_rejected_not_installed() {
        let mut eq = enabled_eq();
        eq.set_band(0, EqBandParams::peaking(200.0, 2.0, 1.0));
        let settled_freq = eq.bands[0].params.frequency;
        let settled_q = eq.bands[0].params.q;

        for bad_freq in [0.0, -5.0, f32::NAN] {
            eq.set_band(0, EqBandParams::peaking(bad_freq, 2.0, 1.0));
            assert_eq!(
                eq.bands[0].params.frequency, settled_freq,
                "invalid frequency {bad_freq} must keep the settled value"
            );
        }
        for bad_q in [0.0, -1.0, f32::NAN] {
            eq.set_band(0, EqBandParams::peaking(200.0, 2.0, bad_q));
            assert_eq!(
                eq.bands[0].params.q, settled_q,
                "invalid Q {bad_q} must keep the settled value"
            );
        }
    }

    /// Enabling and bypassing the whole EQ must crossfade the wet chain, not
    /// step it.
    ///
    /// The curve used here is a +12 dB DC shelf, so the processed signal is a
    /// constant ~3.98× the input. An instant bypass changes the output from
    /// 3.98 to 1.0 in one sample — a full-scale click — while both toggles
    /// must stay under the crossfade's own per-sample step.
    #[test]
    fn bypass_fades_the_whole_stage_instead_of_stepping() {
        let mut eq = enabled_eq();
        eq.set_band(0, EqBandParams::lowshelf(1_000.0, 12.0, SHELF_Q));
        let boosted = settled_gain(&mut eq);
        let target = 10f64.powf(12.0 / 20.0);
        assert!(
            (boosted - target).abs() < 1e-3,
            "the test needs a settled +12 dB shelf: got {boosted}, wanted {target}"
        );

        // Bypass: the output must fall to unity over the fade, never in one
        // sample.
        eq.set_enabled(false);
        let mut out = Vec::with_capacity(2048);
        for _ in 0..2048 {
            out.push(eq.process_f64(1.0, 1.0).0);
        }
        let (max_step, total) = step_profile(&out);
        let bound = (target - 1.0) / 50.0;
        assert!(
            max_step < bound,
            "bypass stepped the output by {max_step:.6} (bound {bound:.6})"
        );
        assert!(
            (out[out.len() - 1] - 1.0).abs() < 1e-6,
            "the fade must reach the dry signal, got {}",
            out[out.len() - 1]
        );
        assert!(total < 0.0);
        assert_eq!(eq.bypass_mix(), 0.0, "a settled bypass is true passthrough");

        // And a fresh bypass must be a bit-exact passthrough the moment the
        // fade has finished, not a near-unity blend.
        assert_eq!(eq.process_f64(0.37, -0.42), (0.37, -0.42));

        // Enable: the same bound on the way back in, ending at the curve gain.
        eq.set_enabled(true);
        let mut out = Vec::with_capacity(2048);
        for _ in 0..2048 {
            out.push(eq.process_f64(1.0, 1.0).0);
        }
        let (max_step, _) = step_profile(&out);
        assert!(
            max_step < bound,
            "enable stepped the output by {max_step:.6} (bound {bound:.6})"
        );
        assert!(
            (out[out.len() - 1] - target).abs() < 1e-3,
            "enable must reach the curve gain, got {}",
            out[out.len() - 1]
        );
    }

    /// A preset load is a boundary, not a live tweak: it must not fade in.
    #[test]
    fn a_constructed_preset_is_immediately_at_full_wet() {
        let mut preset = config::EqPreset {
            name: "test".into(),
            output_device_pattern: None,
            preamp_db: 0.0,
            bands: Vec::new(),
        };
        preset.bands.push(config::EqBandConfig {
            enabled: true,
            filter_type: config::FilterType::LowShelf,
            frequency: 1_000.0,
            gain_db: 6.0,
            q: 0.707,
        });
        let mut eq = ParametricEq::from_preset(44_100.0, &preset);
        assert_eq!(eq.bypass_mix(), 1.0);
        // The band's own parameter smoothing (64 samples) still runs, but the
        // bypass crossfade (220 samples here) must be snapped past: at 100
        // samples the output is already the shaped signal, not a dry/wet
        // blend of it.
        let mut out = 0.0;
        for _ in 0..100 {
            out = eq.process_f64(1.0, 1.0).0;
        }
        assert!(
            out > 1.7,
            "a preset must be fully wet once its bands have smoothed, got {out}"
        );
    }

    /// A stage that has not received a single frame cannot click, so an
    /// enable before playback lands fully wet. This is what keeps a freshly
    /// built generation identical to one that has been running.
    #[test]
    fn enabling_a_stage_before_its_first_frame_is_instantly_wet() {
        let mut eq = ParametricEq::new(10, 48_000.0);
        assert_eq!(eq.bypass_mix(), 0.0);
        eq.set_enabled(true);
        assert_eq!(eq.bypass_mix(), 1.0);

        // The same rule on the way out: disabling pre-playback must not leave
        // a half-wet stage that the first frame would fade out of.
        let mut eq = ParametricEq::new(10, 48_000.0);
        eq.set_enabled(true);
        eq.set_enabled(false);
        assert_eq!(eq.bypass_mix(), 0.0);
        assert_eq!(eq.process(0.5, -0.5), (0.5, -0.5));
    }

    /// Once frames have flowed — even silent ones, on a bypassed stage — an
    /// enable is a live toggle and must fade, not step.
    #[test]
    fn enabling_after_frames_have_flowed_fades_in() {
        let mut eq = ParametricEq::new(10, 48_000.0);
        let _ = eq.process(0.0, 0.0);
        eq.set_enabled(true);
        assert_eq!(eq.bypass_mix(), 0.0, "a live enable starts from dry");
        let step = 1.0 / (48_000.0 * BYPASS_FADE_MS / 1000.0).round();
        let _ = eq.process(0.0, 0.0);
        assert!((eq.bypass_mix() - step).abs() < 1e-6);
        assert!(eq.bypass_mix() < 0.01, "the fade must not snap to wet");
    }

    #[test]
    fn post_gain_and_headroom_also_ramp() {
        for (name, set) in [
            (
                "post_gain",
                ParametricEq::set_post_gain_db as fn(&mut ParametricEq, f32),
            ),
            (
                "headroom",
                ParametricEq::set_headroom_db as fn(&mut ParametricEq, f32),
            ),
        ] {
            let mut eq = enabled_eq();
            settled_gain(&mut eq);
            set(&mut eq, -12.0);
            let target = 10f64.powf(-12.0 / 20.0);

            let mut out = Vec::with_capacity(20_000);
            for _ in 0..20_000 {
                out.push(eq.process_f64(1.0, 1.0).0);
            }
            let (max_step, _) = step_profile(&out);
            let bound = (1.0 - target) / 50.0;
            assert!(
                max_step < bound,
                "{name} ramp step {max_step:.6} exceeds {bound:.6} — the change is \
                 landing as a step"
            );
            assert!(
                (out[out.len() - 1] - target).abs() < 1e-3,
                "{name}: the ramp must reach the target, got {}, wanted {target}",
                out[out.len() - 1]
            );
        }
    }

    /// The real reason the headroom needed a ramp: an ordinary EQ tweak used to
    /// change it, and therefore used to step the whole signal.
    ///
    /// Measured on the headroom itself rather than on the output, because a
    /// band edit moves *two* things at once — the biquad's own parameter
    /// smoothing and this stage's headroom — and a step measured on the output
    /// would be a blend of both, which is a number with no theory behind it.
    /// The preamp and post-gain tests above cover the output-signal case.
    #[test]
    fn a_band_edit_ramps_the_headroom_it_derives() {
        let mut eq = enabled_eq();
        eq.set_auto_headroom(true);
        eq.set_band(0, EqBandParams::peaking(200.0, 8.0, 1.0));
        eq.set_band(1, EqBandParams::peaking(3000.0, 6.0, 1.0));
        settled_gain(&mut eq);

        let before = eq.applied_headroom_gain();
        assert!(
            before < 0.9,
            "auto headroom should have attenuated: {before}"
        );

        // The ordinary case: a host moves one slider, which re-derives the
        // headroom from the new curve.
        eq.set_band(0, EqBandParams::peaking(200.0, 2.0, 1.0));

        let mut trace = Vec::with_capacity(20_000);
        for _ in 0..20_000 {
            // Advance the EQ so the headroom processor steps once per sample,
            // then read what it is actually applying.
            let _ = eq.process_f64(1.0, 1.0);
            trace.push(eq.applied_headroom_gain() as f64);
        }

        let (max_step, total) = step_profile(&trace);
        assert!(
            total.abs() > 1e-4,
            "the test is not exercising anything: the headroom did not move"
        );
        // The first sample of a one-pole moves by `slew_rate * |Δ|` and the
        // profile only flattens, so this is the worst case by construction.
        let bound = total.abs() / 50.0;
        assert!(
            max_step < bound,
            "the band edit moved the headroom in a step of {max_step:.6} (total \
             {total:.6}, bound {bound:.6})"
        );
    }

    #[test]
    fn tone_runs_independently_when_eq_bands_are_bypassed() {
        let sr = 48_000.0f32;
        let mut eq = ParametricEq::default_10_band(sr);
        // Set a dramatic +12 dB 1 kHz peak band, but leave EQ bands BYPASSED.
        eq.set_band(5, EqBandParams::peaking(1000.0, 12.0, 1.4));
        eq.set_enabled(false);
        // Independent Bass Tone boosted +10 dB @ 80 Hz.
        eq.set_tone_enabled(true);
        eq.set_bass_tone(10.0, 80.0, 0.85);

        let measure = |eq: &mut ParametricEq, f_hz: f32| -> f64 {
            let n = 4800usize;
            let mut peak = 0.0f64;
            for i in 0..8000 {
                let s = 0.2 * (std::f64::consts::TAU * f_hz as f64 * i as f64 / sr as f64).sin();
                let (l, _) = eq.process_f64(s, s);
                if i >= n {
                    peak = peak.max(l.abs());
                }
            }
            20.0 * (peak / 0.2).max(1e-9).log10()
        };

        let bass_gain = measure(&mut eq, 50.0);
        let mid_gain = measure(&mut eq, 1000.0);
        assert!(
            bass_gain > 7.5,
            "independent bass tone must boost 50 Hz even with EQ bypassed, got {bass_gain:.2} dB"
        );
        assert!(
            mid_gain.abs() < 0.5,
            "bypassed +12 dB 1 kHz EQ band must not boost vocals, got {mid_gain:.2} dB"
        );

        // Disabling Tone restores exact bypass passthrough.
        eq.set_tone_enabled(false);
        for _ in 0..4000 {
            eq.process_f64(0.0, 0.0);
        }
        let disabled_bass = measure(&mut eq, 50.0);
        assert!(
            disabled_bass.abs() < 0.2,
            "disabling Tone should return bass to 0 dB, got {disabled_bass:.2} dB"
        );
    }

    #[test]
    fn tone_defaults_and_tunable_params_are_clamped() {
        let mut eq = ParametricEq::default_10_band(48_000.0);
        assert_eq!(
            eq.bass_tone_params(),
            (0.0, DEFAULT_BASS_TONE_HZ, DEFAULT_BASS_TONE_Q)
        );
        assert_eq!(eq.treble_tone_params(), (0.0, 10_000.0, SHELF_Q));
        eq.set_bass_tone(14.0, 95.0, 1.1);
        assert_eq!(eq.bass_tone_params(), (14.0, 95.0, 1.1));
        eq.set_treble_tone(8.5, 12_500.0, 0.9);
        assert_eq!(eq.treble_tone_params(), (8.5, 12_500.0, 0.9));
    }

    /// A +12 dB factory bass shelf must deliver heavy chest-thump around
    /// 60–100 Hz, keep 200 Hz clean, and scoop the 300–450 Hz mud region:
    /// measured through the real stage (design → smoothing → subsonic guard).
    #[test]
    fn the_factory_bass_shelf_boosts_punch_and_releases_the_low_mid() {
        let sr = 48_000.0f32;
        let gain_at = |bass_db: f32, freq_hz: f32| -> f64 {
            let mut eq = ParametricEq::default_10_band(sr);
            eq.set_enabled(false);
            eq.set_tone_enabled(true);
            eq.set_bass_tone(bass_db, DEFAULT_BASS_TONE_HZ, DEFAULT_BASS_TONE_Q);

            let n = 24_000usize; // 0.5 s: ample for the coefficient smoothing
            let start = n / 2;
            let in_rms = 0.25 / std::f64::consts::SQRT_2;
            let mut sum_sq = 0.0f64;
            for i in 0..n {
                let s =
                    0.25 * (std::f64::consts::TAU * freq_hz as f64 * i as f64 / sr as f64).sin();
                let (l, _) = eq.process_f64(s, s);
                if i >= start {
                    sum_sq += l * l;
                }
            }
            let out_rms = (sum_sq / (n - start) as f64).sqrt();
            20.0 * (out_rms / in_rms).log10()
        };

        // Small +2 dB slider move must already produce palpable thump without mud.
        let small_80 = gain_at(2.0, 80.0);
        let small_330 = gain_at(2.0, 330.0);
        assert!(
            (8.0..10.0).contains(&small_80),
            "a small +2 dB slider move must already add clear thump (8–10 dB at 80 Hz), got {small_80:.2} dB"
        );
        assert!(
            small_330 < -1.0,
            "a +2 dB slider move must keep 330 Hz clean, got {small_330:.2} dB"
        );

        let at_80 = gain_at(12.0, 80.0);
        let at_100 = gain_at(12.0, 100.0);
        let at_150 = gain_at(12.0, 150.0);
        let at_200 = gain_at(12.0, 200.0);
        let at_330 = gain_at(12.0, 330.0);
        let at_800 = gain_at(12.0, 800.0);

        assert!(
            (18.0..=23.5).contains(&at_80),
            "+12 dB shelf plus its 85 Hz thump fill should reach ~+20 dB at 80 Hz, got {at_80:.2}"
        );
        assert!(
            (13.5..=19.0).contains(&at_100),
            "+12 dB shelf should carry strong punch at the 100 Hz corner, got {at_100:.2}"
        );
        assert!(
            (0.5..=6.5).contains(&at_150),
            "150 Hz should carry controlled upper-bass warmth without excess, got {at_150:.2} dB"
        );
        assert!(
            (-3.0..=1.5).contains(&at_200),
            "200 Hz must stay clean rather than thickening, got {at_200:.2} dB"
        );
        assert!(
            (-9.0..=-5.5).contains(&at_330),
            "the automatic clarity cut must clear 330 Hz mud strongly, got {at_330:.2} dB"
        );
        assert!(
            (-2.0..=0.0).contains(&at_800),
            "the contour must be mostly released by 800 Hz, got {at_800:.2} dB"
        );
    }

    /// The durable config and the DSP stage must agree on the factory bass
    /// shelf: the player pushes `ToneConfig::default()` at startup, so a
    /// corner tuned here but not there silently reverts the moment the app
    /// connects to the engine.
    #[test]
    fn config_default_matches_the_bass_tone_stage() {
        let cfg = config::ToneConfig::default();
        assert_eq!(cfg.bass_freq_hz, DEFAULT_BASS_TONE_HZ);
        assert_eq!(cfg.bass_q, DEFAULT_BASS_TONE_Q);
        assert_eq!(cfg.bass_gain_db, 0.0);
    }

    #[test]
    fn match_output_level_restores_the_auto_headroom_reservation_only() {
        let mut eq = ParametricEq::new(1, 48_000.0);
        eq.set_band(0, EqBandParams::peaking(1_000.0, 6.0, 1.0));
        eq.set_enabled(true);
        eq.set_post_gain_db(3.0);
        eq.set_auto_headroom(true);

        let reserved = eq.headroom.target_gain;
        let post_gain = eq.post_gain.target_gain;
        let boost = eq.combined_max_gain_db(48_000.0).max(0.0);
        assert!(boost > 0.0, "test curve must reserve headroom");
        assert!(reserved < 1.0, "auto headroom must attenuate the input");
        assert_eq!(eq.match_gain.target_gain, 1.0);

        eq.set_match_output_level(true);
        assert!(eq.is_match_output_level());
        assert!(
            (reserved * eq.match_gain.target_gain - 1.0).abs() < 1e-5,
            "matching must restore unaffected frequencies to EQ-off level"
        );
        assert_eq!(
            eq.post_gain.target_gain, post_gain,
            "match output must not rewrite user post-gain"
        );
        assert_eq!(eq.match_gain.target_gain, db_to_linear(boost));
    }

    #[test]
    fn match_output_level_does_nothing_without_auto_headroom() {
        let mut eq = ParametricEq::new(1, 48_000.0);
        eq.set_band(0, EqBandParams::peaking(1_000.0, 12.0, 1.0));
        eq.set_enabled(true);
        eq.set_match_output_level(true);
        assert_eq!(eq.match_gain.target_gain, 1.0);
        assert_eq!(eq.headroom.target_gain, 1.0);
    }
}
