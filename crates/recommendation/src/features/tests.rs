use super::*;
use crate::{AudioReadError, AudioWindowSource, PcmWindow};
use std::f32::consts::PI;

struct MemorySource {
    samples: Vec<f32>,
    sample_rate: u32,
    duration: f64,
    fail_window: Option<usize>,
    calls: usize,
}

impl AudioWindowSource for MemorySource {
    fn duration_seconds(&self) -> f64 {
        self.duration
    }

    fn read_window(
        &mut self,
        start_seconds: f64,
        duration_seconds: f64,
    ) -> Result<PcmWindow, AudioReadError> {
        let call = self.calls;
        self.calls += 1;
        if self.fail_window == Some(call) {
            return Err(AudioReadError::new("synthetic seek failure"));
        }
        let start = (start_seconds * self.sample_rate as f64) as usize;
        let end = ((start_seconds + duration_seconds) * self.sample_rate as f64) as usize;
        let start = start.min(self.samples.len());
        let end = end.min(self.samples.len()).max(start);
        Ok(PcmWindow {
            samples: self.samples[start..end].to_vec(),
            sample_rate: self.sample_rate,
            channels: 1,
        })
    }
}

fn tone_source(duration: f64, frequencies: &[(f32, f32)]) -> MemorySource {
    let sample_rate = 22_050_u32;
    let samples: Vec<f32> = (0..(sample_rate as f64 * duration) as usize)
        .map(|index| {
            let t = index as f32 / sample_rate as f32;
            frequencies
                .iter()
                .map(|(frequency, amplitude)| (2.0 * PI * frequency * t).sin() * amplitude)
                .sum()
        })
        .collect();
    MemorySource {
        samples,
        sample_rate,
        duration,
        fail_window: None,
        calls: 0,
    }
}

fn naive_power_spectrum(samples: &[f32]) -> Vec<f32> {
    let n = samples.len();
    let mut output = Vec::with_capacity(n / 2 + 1);
    for k in 0..=n / 2 {
        let mut real = 0.0_f64;
        let mut imaginary = 0.0_f64;
        for (index, sample) in samples.iter().enumerate() {
            let angle = -2.0 * std::f64::consts::PI * k as f64 * index as f64 / n as f64;
            real += *sample as f64 * angle.cos();
            imaginary += *sample as f64 * angle.sin();
        }
        output.push((real * real + imaginary * imaginary) as f32);
    }
    output
}

#[test]
fn real_fft_matches_naive_dft() {
    let n = 64_usize;
    let mut input = vec![0.0_f32; n];
    let mut state = 0x1234_5678_u32;
    for sample in &mut input {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *sample = ((state >> 8) as f32 / 16_777_215.0) - 0.5;
    }
    let expected = naive_power_spectrum(&input);
    let mut fft = RealFft::new(n);
    let mut actual = vec![0.0_f32; n / 2 + 1];
    fft.forward_into(&input, &mut actual);
    for (index, (actual, expected)) in actual.iter().zip(expected.iter()).enumerate() {
        let tolerance = 1.0e-4_f32.max(expected.abs() * 1.0e-4);
        assert!(
            (actual - expected).abs() <= tolerance,
            "bin {index}: actual {actual}, expected {expected}"
        );
    }
}

#[test]
fn feature_blob_round_trip_and_rejects_wrong_version() {
    let mut values = [0.0_f32; FEATURE_COUNT];
    values[0] = 0.5;
    values[8 + 9] = 1.0;
    let features = FeatureVector::new(values, (1 << FEATURE_COUNT) - 1);
    assert_eq!(
        FeatureVector::from_bytes(&features.to_bytes()).unwrap(),
        features
    );
    assert_eq!(&features.to_bytes()[0..4], b"SRF2");
    let mut bytes = features.to_bytes();
    bytes[3] = b'1';
    assert_eq!(
        FeatureVector::from_bytes(&bytes),
        Err(FeatureCodecError::UnknownFormat)
    );
}

#[test]
fn feature_vector_canonicalizes_invalid_dimensions() {
    let mut values = [0.9_f32; FEATURE_COUNT];
    values[1] = f32::NAN;
    let features = FeatureVector::new(values, 1);
    assert_eq!(features.values[0], 0.9);
    assert_eq!(features.values[1], 0.0);
    assert_eq!(features.values[2], 0.0);
    assert_eq!(features.valid_count(), 1);
}

#[test]
fn similarity_ignores_missing_dimensions() {
    let mut left = [0.0_f32; FEATURE_COUNT];
    let mut right = [0.0_f32; FEATURE_COUNT];
    left[0] = 0.2;
    right[0] = 0.2;
    left[2] = 1.0;
    right[2] = 0.0;
    let left = FeatureVector::new(left, 1);
    let right = FeatureVector::new(right, 1);
    assert_eq!(left.similarity(&right), Some(1.0));
    assert_eq!(
        FeatureVector::new([0.0; FEATURE_COUNT], 0).similarity(&right),
        None
    );
}

#[test]
fn analyzes_three_regions_and_returns_finite_features() {
    let mut source = tone_source(30.0, &[(440.0, 0.35), (880.0, 0.12)]);
    let result = analyze_track(&mut source, &AnalysisConfig::default()).unwrap();
    assert_eq!(result.windows_analyzed, 3);
    assert_eq!(result.windows_failed, 0);
    assert!((17.0..=18.5).contains(&result.sampled_seconds));
    assert!(result
        .features
        .values
        .iter()
        .all(|value| value.is_finite() && (0.0..=1.0).contains(value)));
    assert!(result.features.valid_mask & 0x7f != 0);
    let chroma_total: f32 = result.features.values[8..20].iter().sum();
    assert!((chroma_total - 1.0).abs() < 1.0e-4);
    // A4 is chroma index 8 + 9.
    let a = result.features.values[17];
    let other_max = result.features.values[8..17]
        .iter()
        .chain(result.features.values[18..20].iter())
        .copied()
        .fold(0.0_f32, f32::max);
    assert!(a > other_max, "A bin {a} did not dominate {other_max}");
}

#[test]
fn chroma_handles_detuned_recordings() {
    let detune = 2.0_f32.powf(30.0 / 1_200.0);
    let mut source = tone_source(12.0, &[(440.0 * detune, 0.4), (880.0 * detune, 0.1)]);
    let result = analyze_track(&mut source, &AnalysisConfig::default()).unwrap();
    assert!(
        result.tuning_cents.abs() > 15.0,
        "tuning estimate was {} cents",
        result.tuning_cents
    );
    let a = result.features.values[17];
    let other_max = result.features.values[8..17]
        .iter()
        .chain(result.features.values[18..20].iter())
        .copied()
        .fold(0.0_f32, f32::max);
    assert!(a > other_max, "A bin {a} did not dominate {other_max}");
}

#[test]
fn tempo_is_detected_from_a_click_track() {
    let sample_rate = 22_050_u32;
    let duration = 12.0_f64;
    let bpm = 120.0_f32;
    let interval = 60.0 / bpm;
    let samples: Vec<f32> = (0..(sample_rate as f64 * duration) as usize)
        .map(|index| {
            let t = index as f32 / sample_rate as f32;
            let phase = (t / interval).fract();
            // Short decaying click with a little body.
            if phase < 0.02 {
                (-phase * 220.0).exp() * (2.0 * PI * 1_000.0 * t).sin() * 0.8
            } else {
                0.0
            }
        })
        .collect();
    let mut source = MemorySource {
        samples,
        sample_rate,
        duration,
        fail_window: None,
        calls: 0,
    };
    let result = analyze_track(&mut source, &AnalysisConfig::default()).unwrap();
    assert!(result.features.is_valid(7), "tempo was marked invalid");
    let detected = 50.0 + result.features.values[7] * 150.0;
    assert!(
        (detected - bpm).abs() < 8.0,
        "detected {detected} BPM, expected {bpm}"
    );
}

#[test]
fn low_frequency_ratio_separates_bass_from_treble() {
    let mut bass = tone_source(12.0, &[(100.0, 0.5)]);
    let mut treble = tone_source(12.0, &[(3_000.0, 0.5)]);
    let bass = analyze_track(&mut bass, &AnalysisConfig::default()).unwrap();
    let treble = analyze_track(&mut treble, &AnalysisConfig::default()).unwrap();
    assert!(bass.features.values[6] > treble.features.values[6]);
    assert!(bass.features.values[6] > 0.5);
}

#[test]
fn short_tracks_are_covered_by_three_shrunk_windows() {
    let mut source = tone_source(2.0, &[(440.0, 0.3)]);
    let result = analyze_track(&mut source, &AnalysisConfig::default()).unwrap();
    assert_eq!(result.windows_analyzed, 3);
    assert!((result.sampled_seconds - 2.0).abs() < 0.1);
}

#[test]
fn silent_track_is_rejected() {
    let source = MemorySource {
        samples: vec![0.0; 22_050 * 4],
        sample_rate: 22_050,
        duration: 4.0,
        fail_window: None,
        calls: 0,
    };
    let mut source = source;
    assert!(matches!(
        analyze_track(&mut source, &AnalysisConfig::default()),
        Err(AnalysisError::NoUsableAudio)
    ));
}

#[test]
fn a_failed_region_does_not_discard_the_other_regions() {
    let mut source = tone_source(30.0, &[(440.0, 0.3)]);
    source.fail_window = Some(1);
    let result = analyze_track(&mut source, &AnalysisConfig::default()).unwrap();
    assert_eq!(result.windows_analyzed, 2);
    assert_eq!(result.windows_failed, 1);
    assert!(result.features.is_valid(0));
}

#[test]
fn analysis_is_deterministic() {
    let mut first_source = tone_source(15.0, &[(220.0, 0.3), (660.0, 0.1)]);
    let mut second_source = tone_source(15.0, &[(220.0, 0.3), (660.0, 0.1)]);
    let first = analyze_track(&mut first_source, &AnalysisConfig::default()).unwrap();
    let second = analyze_track(&mut second_source, &AnalysisConfig::default()).unwrap();
    assert_eq!(first.features.to_bytes(), second.features.to_bytes());
    assert_eq!(first.tuning_cents, second.tuning_cents);
}

#[test]
fn invalid_config_is_rejected() {
    let mut source = tone_source(5.0, &[(440.0, 0.3)]);
    let config = AnalysisConfig {
        fft_size: 1_000,
        ..AnalysisConfig::default()
    };
    assert!(matches!(
        analyze_track(&mut source, &config),
        Err(AnalysisError::InvalidConfig(_))
    ));
}
