//! Pitch-preserving multi-channel audio time-stretching powered by `tonband` (`[0.25×, 4.0×]`).
//!
//! Delegates to `tonband::dsp::time_stretch` as the Single Source of Truth across mobile/offline
//! video exports (`JNI` / `FFI` / `WASM`), combining sample-rate-scaled split-real FFT (`rfft`),
//! stereo-phase-locked Phase Gradient Heap Integration (`Pghi`) & prominence-gated IPL
//! (`PhaseVocoder`), 8-subband spectral-flux transient anchors, True-Envelope cepstral formant
//! preservation, stateful zero-seam streaming ([`OfflineStretchSession`]), variable-rate speed
//! ramps ([`SpeedRampPoint`] / [`time_stretch_ramp_interleaved_f32`]), and short-clip `WSOLA`.

use std::{
    collections::HashMap,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

pub use tonband::dsp::time_stretch::{
    BandRole, CrossoverConfig, OfflineStretchAlgorithm, OfflineStretchConfig,
    OfflineStretchSession, SpeedRampPoint, eval_speed_ramp,
};
use tonband::dsp::time_stretch::{
    DEFAULT_PLAYBACK_SPEED, IDENTITY_SPEED_EPSILON, MAX_PLAYBACK_SPEED, MIN_PLAYBACK_SPEED,
    time_stretch_interleaved_f32 as tonband_time_stretch_interleaved_f32,
    time_stretch_pcm16_interleaved as tonband_time_stretch_pcm16_interleaved,
    time_stretch_ramp_interleaved_f32 as tonband_time_stretch_ramp_interleaved_f32,
};

use super::timeline_json::{
    DEFAULT_VIDEO_PLAYBACK_SPEED, IDENTITY_VIDEO_PLAYBACK_SPEED_EPSILON, MAX_VIDEO_PLAYBACK_SPEED,
    MIN_VIDEO_PLAYBACK_SPEED,
};

const _: () = {
    assert!((MIN_VIDEO_PLAYBACK_SPEED - MIN_PLAYBACK_SPEED).abs() < 1.0e-12);
    assert!((MAX_VIDEO_PLAYBACK_SPEED - MAX_PLAYBACK_SPEED).abs() < 1.0e-12);
    assert!((DEFAULT_VIDEO_PLAYBACK_SPEED - DEFAULT_PLAYBACK_SPEED).abs() < 1.0e-12);
    assert!((IDENTITY_VIDEO_PLAYBACK_SPEED_EPSILON - IDENTITY_SPEED_EPSILON).abs() < 1.0e-12);
};

/// Time-stretches interleaved `f32` audio (`1..=8` channels, `8..=192 kHz`) by `speed`
/// (`0.25..=4.0`) using `tonband`'s zero-latency-compensated stereo-phase-locked DSP suite.
///
/// # Errors
///
/// Returns a descriptive error string when `channels`, `sample_rate_hz`, `speed`, or slice
/// alignment are outside supported bounds.
pub fn time_stretch_interleaved_f32(
    input: &[f32],
    sample_rate_hz: u32,
    channels: usize,
    speed: f64,
    config: OfflineStretchConfig,
) -> Result<Vec<f32>, String> {
    tonband_time_stretch_interleaved_f32(input, sample_rate_hz, channels, speed, config)
}

/// Time-stretches interleaved signed 16-bit `PCM` audio (`1..=8` channels, `8..=192 kHz`) by
/// `speed` (`0.25..=4.0`) using a caller-supplied [`OfflineStretchConfig`].
///
/// # Errors
///
/// Returns a descriptive error string when `channels`, `sample_rate_hz`, `speed`, or slice
/// alignment are outside supported bounds.
pub fn time_stretch_pcm16_interleaved_with_config(
    input: &[i16],
    sample_rate_hz: u32,
    channels: usize,
    speed: f64,
    config: OfflineStretchConfig,
) -> Result<Vec<i16>, String> {
    tonband_time_stretch_pcm16_interleaved(input, sample_rate_hz, channels, speed, config)
}

/// Time-stretches interleaved signed 16-bit `PCM` audio (`1..=8` channels, `8..=192 kHz`) by
/// `speed` (`0.25..=4.0`) using [`OfflineStretchConfig::default`] (`OfflineStretchAlgorithm::Auto`).
///
/// Output frame count equals `round(input_frames / speed).max(1)` (or `0` for empty input).
///
/// # Errors
///
/// Returns a descriptive error string when `channels`, `sample_rate_hz`, `speed`, or slice
/// alignment are outside supported bounds.
pub fn time_stretch_pcm16_interleaved(
    input: &[i16],
    sample_rate_hz: u32,
    channels: usize,
    speed: f64,
) -> Result<Vec<i16>, String> {
    tonband_time_stretch_pcm16_interleaved(
        input,
        sample_rate_hz,
        channels,
        speed,
        OfflineStretchConfig::default(),
    )
}

/// Time-stretches interleaved `f32` audio along a variable-rate `speed_at_norm(t)` curve
/// (`t ∈ [0.0, 1.0]`, clamped to `[0.25, 4.0]`).
///
/// # Errors
///
/// Returns a descriptive error string when `channels`, `sample_rate_hz`, or slice alignment are
/// outside supported bounds.
pub fn time_stretch_ramp_interleaved_f32<G>(
    input: &[f32],
    sample_rate_hz: u32,
    channels: usize,
    config: OfflineStretchConfig,
    speed_at_norm: G,
) -> Result<Vec<f32>, String>
where
    G: FnMut(f64) -> f64,
{
    tonband_time_stretch_ramp_interleaved_f32(
        input,
        sample_rate_hz,
        channels,
        config,
        speed_at_norm,
    )
}

static NEXT_STRETCH_SESSION_ID: AtomicU64 = AtomicU64::new(1);
static STRETCH_SESSIONS: OnceLock<Mutex<HashMap<u64, OfflineStretchSession>>> = OnceLock::new();

fn stretch_sessions() -> &'static Mutex<HashMap<u64, OfflineStretchSession>> {
    STRETCH_SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Creates a stateful streaming PCM16 audio time-stretch session and returns its opaque handle.
///
/// # Errors
///
/// Returns a descriptive error string when `sample_rate_hz`, `channels`, or `speed` are invalid.
pub fn create_audio_stretch_session(
    sample_rate_hz: u32,
    channels: usize,
    speed: f64,
) -> Result<u64, String> {
    let session = OfflineStretchSession::new(
        sample_rate_hz,
        channels,
        speed,
        OfflineStretchConfig::default(),
    )?;
    let id = NEXT_STRETCH_SESSION_ID.fetch_add(1, Ordering::Relaxed);
    stretch_sessions()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(id, session);
    Ok(id)
}

/// Pushes an interleaved PCM16 chunk into an active streaming audio stretch session.
///
/// # Errors
///
/// Returns an error string if `handle` is unknown or `input.len()` is not aligned to `channels`.
pub fn push_audio_stretch_session_pcm16(handle: u64, input: &[i16]) -> Result<Vec<i16>, String> {
    let mut map = stretch_sessions()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let session = map
        .get_mut(&handle)
        .ok_or_else(|| format!("unknown audio stretch session handle: {handle}"))?;
    session.push_pcm16(input)
}

/// Flushes remaining buffered frames from an active streaming audio stretch session.
///
/// # Errors
///
/// Returns an error string if `handle` is unknown.
pub fn flush_audio_stretch_session_pcm16(handle: u64) -> Result<Vec<i16>, String> {
    let mut map = stretch_sessions()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let session = map
        .get_mut(&handle)
        .ok_or_else(|| format!("unknown audio stretch session handle: {handle}"))?;
    Ok(session.flush_pcm16())
}

/// Dynamically updates playback speed (`0.25..=4.0`) on an active streaming audio stretch session.
///
/// # Errors
///
/// Returns an error string if `handle` is unknown or `speed` is outside `[0.25, 4.0]`.
pub fn set_audio_stretch_session_speed(handle: u64, speed: f64) -> Result<(), String> {
    let mut map = stretch_sessions()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let session = map
        .get_mut(&handle)
        .ok_or_else(|| format!("unknown audio stretch session handle: {handle}"))?;
    session.set_speed(speed)
}

/// Destroys a streaming audio stretch session handle, releasing its buffers.
pub fn destroy_audio_stretch_session(handle: u64) -> bool {
    stretch_sessions()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&handle)
        .is_some()
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;

    fn synth_quadrature_stereo_sine(
        sample_rate_hz: u32,
        duration_s: f64,
        freq_hz: f64,
        phase_offset_rad: f64,
    ) -> Vec<i16> {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "test fixture"
        )]
        let frames = (f64::from(sample_rate_hz) * duration_s).round() as usize;
        let mut pcm = Vec::with_capacity(frames * 2);
        for idx in 0..frames {
            #[expect(clippy::cast_precision_loss, reason = "test fixture")]
            let t = (idx as f64) / f64::from(sample_rate_hz);
            let phase = TAU * freq_hz * t;
            #[expect(clippy::cast_possible_truncation, reason = "test fixture")]
            let l = (phase.sin() * 18_000.0).round() as i16;
            #[expect(clippy::cast_possible_truncation, reason = "test fixture")]
            let r = ((phase + phase_offset_rad).sin() * 14_000.0).round() as i16;
            pcm.push(l);
            pcm.push(r);
        }
        pcm
    }

    fn estimate_channel_frequency_hz(
        pcm: &[i16],
        channels: usize,
        channel: usize,
        sample_rate_hz: u32,
    ) -> f64 {
        let total_frames = pcm.len() / channels;
        let start = total_frames / 6;
        let end = (total_frames * 5) / 6;
        let mut rising_crossings = 0_u64;
        for frame in (start + 1)..end {
            let prev = pcm[(frame - 1) * channels + channel];
            let curr = pcm[frame * channels + channel];
            if prev <= 0 && curr > 0 {
                rising_crossings += 1;
            }
        }
        #[expect(clippy::cast_precision_loss, reason = "test fixture")]
        let duration_s = ((end - start) as f64) / f64::from(sample_rate_hz);
        #[expect(clippy::cast_precision_loss, reason = "test fixture")]
        ((rising_crossings as f64) / duration_s)
    }

    #[test]
    fn identity_speed_is_bit_exact_and_bounds_fail_loudly() {
        let src = synth_quadrature_stereo_sine(48_000, 0.25, 440.0, 0.6);
        let passthrough = time_stretch_pcm16_interleaved(&src, 48_000, 2, 1.0).expect("identity");
        assert_eq!(passthrough, src);

        let empty = time_stretch_pcm16_interleaved(&[], 48_000, 2, 0.5).expect("empty");
        assert_eq!(empty, [] as [i16; 0]);

        assert!(time_stretch_pcm16_interleaved(&src, 48_000, 0, 0.5).is_err());
        assert!(time_stretch_pcm16_interleaved(&src, 4_000, 2, 0.5).is_err());
        assert!(time_stretch_pcm16_interleaved(&src, 48_000, 2, 0.1).is_err());
        assert!(time_stretch_pcm16_interleaved(&src, 48_000, 2, 5.0).is_err());
        assert!(time_stretch_pcm16_interleaved(&[1, 2, 3], 48_000, 2, 0.5).is_err());
    }

    #[test]
    fn preserves_pitch_stereo_phase_coherence_and_duration_across_tonband_algorithms() {
        let sr = 48_000_u32;
        let phase_offset = 0.6_f64;
        let src = synth_quadrature_stereo_sine(sr, 0.5, 440.0, phase_offset);
        let in_frames = src.len() / 2;
        let expected_corr = phase_offset.cos();

        for algo in [
            OfflineStretchAlgorithm::Auto,
            OfflineStretchAlgorithm::MultiResHpss,
            OfflineStretchAlgorithm::Pghi,
            OfflineStretchAlgorithm::PhaseVocoder,
            OfflineStretchAlgorithm::Wsola,
        ] {
            let cfg = OfflineStretchConfig {
                algorithm: algo,
                ..OfflineStretchConfig::default()
            };
            for speed in [0.25_f64, 0.5, 0.75, 1.5, 2.0, 4.0] {
                let stretched = time_stretch_pcm16_interleaved_with_config(&src, sr, 2, speed, cfg)
                    .expect("stretch");
                let out_frames = stretched.len() / 2;
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    clippy::cast_precision_loss,
                    reason = "test"
                )]
                let expected_frames = ((in_frames as f64) / speed).round() as usize;
                assert_eq!(
                    out_frames, expected_frames,
                    "frame count mismatch for {algo:?} at {speed}x"
                );

                let est_l = estimate_channel_frequency_hz(&stretched, 2, 0, sr);
                let est_r = estimate_channel_frequency_hz(&stretched, 2, 1, sr);
                assert!(
                    (est_l - 440.0).abs() <= 18.0 && (est_r - 440.0).abs() <= 18.0,
                    "{algo:?} pitch drifted at {speed}x: L={est_l:.1} Hz, R={est_r:.1} Hz"
                );

                let s0 = out_frames / 5;
                let s1 = (out_frames * 4) / 5;
                let mut dot = 0.0_f64;
                let mut el = 0.0_f64;
                let mut er = 0.0_f64;
                for frame in s0..s1 {
                    let lv = f64::from(stretched[frame * 2]);
                    let rv = f64::from(stretched[frame * 2 + 1]);
                    dot += lv * rv;
                    el += lv * lv;
                    er += rv * rv;
                }
                let corr = dot / (el * er).sqrt();
                assert!(
                    (corr - expected_corr).abs() <= 0.06,
                    "{algo:?} stereo phase wandered at {speed}x: corr={corr:.3} vs {expected_corr:.3}"
                );
            }
        }
    }

    #[test]
    fn short_buffers_multichannel_and_zero_skew_transient_alignment() {
        let sr = 48_000_u32;

        // 1. Short & boundary frame counts across mono (1ch), stereo (2ch), and 5.1 (6ch).
        for channels in [1_usize, 2, 6] {
            for in_frames in [1_usize, 7, 15, 16, 127, 128, 512, 1023, 1024, 1025] {
                let mut f32_in = vec![0.0_f32; in_frames * channels];
                for (idx, slot) in f32_in.iter_mut().enumerate() {
                    #[expect(clippy::cast_precision_loss, reason = "test fixture")]
                    {
                        *slot = ((idx as f32) * 0.07).sin() * 0.6;
                    }
                }
                for algo in [
                    OfflineStretchAlgorithm::Auto,
                    OfflineStretchAlgorithm::PhaseVocoder,
                    OfflineStretchAlgorithm::Wsola,
                ] {
                    let cfg = OfflineStretchConfig {
                        algorithm: algo,
                        ..OfflineStretchConfig::default()
                    };
                    for speed in [0.25_f64, 0.5, 1.0, 2.0, 4.0] {
                        let out = time_stretch_interleaved_f32(&f32_in, sr, channels, speed, cfg)
                            .expect("short stretch");
                        #[expect(
                            clippy::cast_possible_truncation,
                            clippy::cast_sign_loss,
                            clippy::cast_precision_loss,
                            reason = "test"
                        )]
                        let expected_frames =
                            ((in_frames as f64) / speed).round().max(1.0) as usize;
                        assert_eq!(out.len(), expected_frames * channels);
                        assert!(out.iter().all(|v| v.is_finite()));
                    }
                }
            }
        }

        // 2. Zero-PDC lip-sync transient alignment: click burst at t = 200 ms (frame 9,600 of 24,000)
        //    must land at 200 ms / speed within <= 12 ms (576 frames) with zero startup latency offset.
        let in_frames = 24_000_usize;
        let click_center = 9_600_usize;
        let mut click_clip = vec![0_i16; in_frames * 2];
        for offset in 0..48_usize {
            let frame = click_center - 24 + offset;
            let sign = if offset % 2 == 0 { 1_i16 } else { -1_i16 };
            click_clip[frame * 2] = 26_000_i16 * sign;
            click_clip[frame * 2 + 1] = 22_000_i16 * sign;
        }

        for algo in [
            OfflineStretchAlgorithm::Auto,
            OfflineStretchAlgorithm::MultiResHpss,
            OfflineStretchAlgorithm::Pghi,
            OfflineStretchAlgorithm::PhaseVocoder,
            OfflineStretchAlgorithm::Wsola,
        ] {
            let cfg = OfflineStretchConfig {
                algorithm: algo,
                ..OfflineStretchConfig::default()
            };
            for speed in [0.5_f64, 0.75, 1.5, 2.0] {
                let out =
                    time_stretch_pcm16_interleaved_with_config(&click_clip, sr, 2, speed, cfg)
                        .expect("click stretch");
                let out_frames = out.len() / 2;
                let mut peak_frame = 0_usize;
                let mut peak_energy = 0_i64;
                for f in 0..out_frames {
                    let l = i64::from(out[f * 2]);
                    let r = i64::from(out[f * 2 + 1]);
                    let e = l * l + r * r;
                    if e > peak_energy {
                        peak_energy = e;
                        peak_frame = f;
                    }
                }
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    clippy::cast_precision_loss,
                    reason = "test"
                )]
                let expected_peak = ((click_center as f64) / speed).round() as usize;
                let skew_frames = peak_frame.abs_diff(expected_peak);
                assert!(
                    peak_energy > 50_000_000 && skew_frames <= 576,
                    "{algo:?} transient peak misaligned at {speed}x: peak_frame={peak_frame}, expected={expected_peak}, skew={skew_frames} frames"
                );
            }
        }
    }

    #[test]
    fn streaming_session_matches_oneshot_without_chunk_boundary_seams() {
        let sr = 48_000_u32;
        let channels = 2_usize;
        // 1.5s stereo chord (220 Hz + 440 Hz + 660 Hz) pushed across irregular small chunks.
        let in_frames = 72_000_usize;
        let mut src = Vec::with_capacity(in_frames * channels);
        for f in 0..in_frames {
            #[expect(clippy::cast_precision_loss, reason = "test fixture")]
            let t = (f as f32) / 48_000.0;
            let l = 0.28 * (core::f32::consts::TAU * 220.0 * t).sin()
                + 0.22 * (core::f32::consts::TAU * 440.0 * t).sin()
                + 0.14 * (core::f32::consts::TAU * 660.0 * t).sin();
            let r = 0.26 * (core::f32::consts::TAU * 220.0 * t + 0.4).sin()
                + 0.20 * (core::f32::consts::TAU * 440.0 * t + 0.8).sin()
                + 0.12 * (core::f32::consts::TAU * 660.0 * t + 1.2).sin();
            src.push(l);
            src.push(r);
        }

        let cfg = OfflineStretchConfig::default();
        for algo in [
            OfflineStretchAlgorithm::MultiResHpss,
            OfflineStretchAlgorithm::Pghi,
            OfflineStretchAlgorithm::PhaseVocoder,
        ] {
            let algo_cfg = OfflineStretchConfig {
                algorithm: algo,
                ..cfg
            };
            for speed in [0.5_f64, 0.75, 1.5, 2.0] {
                let oneshot = time_stretch_interleaved_f32(&src, sr, channels, speed, algo_cfg)
                    .expect("oneshot");
                let mut session =
                    OfflineStretchSession::new(sr, channels, speed, algo_cfg).expect("session");
                let mut streamed = Vec::with_capacity(oneshot.len());
                let mut pos = 0_usize;
                let chunk_sizes = [333_usize, 1_777, 4_096, 8_192, 12_345];
                let mut ci = 0_usize;
                while pos < in_frames {
                    let take = chunk_sizes[ci % chunk_sizes.len()].min(in_frames - pos);
                    ci += 1;
                    let slice = &src[pos * channels..(pos + take) * channels];
                    streamed.extend_from_slice(&session.push_f32(slice).expect("push"));
                    pos += take;
                }
                streamed.extend_from_slice(&session.flush_f32());
                assert_eq!(
                    streamed.len(),
                    oneshot.len(),
                    "{algo:?} streamed length mismatch at {speed}x"
                );
                let max_diff = streamed
                    .iter()
                    .zip(oneshot.iter())
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0_f32, f32::max);
                assert!(
                    max_diff < 1.0e-5,
                    "{algo:?} streamed session diverged from one-shot at {speed}x: max_diff={max_diff}"
                );
            }
        }

        // Lazy promotion out of unity 1.0x bypass via dynamic set_speed().
        let mut lazy = OfflineStretchSession::new(sr, channels, 1.0, cfg).expect("lazy");
        let half_samples = (in_frames / 2) * channels;
        let part1 = lazy.push_f32(&src[..half_samples]).expect("unity push");
        assert_eq!(part1.len(), half_samples);
        lazy.set_speed(0.5).expect("promote to 0.5x");
        let mut part2 = lazy.push_f32(&src[half_samples..]).expect("slow push");
        part2.extend_from_slice(&lazy.flush_f32());
        assert_eq!(part2.len(), half_samples * 2);
        assert!(part2.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn pghi_preserves_low_voice_80hz_vibrato_mixed_transients_noise_and_speed_ramps() {
        let sr = 48_000_u32;

        // 1. Deep 80 Hz voice fundamental across PGHI and WSOLA (verifies wider ±14 ms WSOLA search).
        let low_src = synth_quadrature_stereo_sine(sr, 0.75, 80.0, 0.3);
        for algo in [
            OfflineStretchAlgorithm::Pghi,
            OfflineStretchAlgorithm::Wsola,
        ] {
            let cfg = OfflineStretchConfig {
                algorithm: algo,
                ..OfflineStretchConfig::default()
            };
            let out = time_stretch_pcm16_interleaved_with_config(&low_src, sr, 2, 0.5, cfg)
                .expect("80hz");
            let est = estimate_channel_frequency_hz(&out, 2, 0, sr);
            assert!(
                (est - 80.0).abs() <= 8.0,
                "{algo:?} 80 Hz fundamental drifted to {est:.1} Hz"
            );
        }

        // 2. Centered-stereo flip-flop stress test (L and R equal amplitude with 0.9 rad offset).
        let center_src = synth_quadrature_stereo_sine(sr, 0.5, 523.25, 0.9);
        let out = time_stretch_pcm16_interleaved(&center_src, sr, 2, 0.75).expect("center");
        let out_frames = out.len() / 2;
        let mut max_step = 0_i32;
        for f in (out_frames / 5)..((out_frames * 4) / 5 - 1) {
            let step = (i32::from(out[(f + 1) * 2]) - i32::from(out[f * 2])).abs();
            max_step = max_step.max(step);
        }
        // Smooth 523 Hz sine at 18,000 amp has max sample step ~ 2π*523/48000*18000 ≈ 1232.
        assert!(
            max_step < 2_400,
            "stereo master-channel flip-flop glitch detected: max_step={max_step}"
        );

        // 3. Broadband white noise stays flat/un-ringy and finite across PGHI stretch.
        let mut rng = 0x1234_5678_u32;
        let mut noise = Vec::with_capacity(24_000);
        for _ in 0..24_000 {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            #[expect(clippy::cast_precision_loss, reason = "test fixture")]
            noise.push(((rng as f32) / (u32::MAX as f32)) * 0.5 - 0.25);
        }
        let stretched_noise =
            time_stretch_interleaved_f32(&noise, sr, 1, 0.5, OfflineStretchConfig::default())
                .expect("noise");
        assert!(stretched_noise.iter().all(|v| v.is_finite()));
        let rms_in = (noise.iter().map(|v| v * v).sum::<f32>() / 24_000.0).sqrt();
        #[expect(clippy::cast_precision_loss, reason = "test fixture")]
        let rms_out = (stretched_noise.iter().map(|v| v * v).sum::<f32>()
            / (stretched_noise.len() as f32))
            .sqrt();
        assert!(
            (rms_out / rms_in - 1.0).abs() < 0.25,
            "noise energy drifted: in={rms_in:.4}, out={rms_out:.4}"
        );

        // 4. Variable-rate speed ramp (`1.0x -> 0.5x -> 2.0x`) preserves pitch & expected duration.
        let ramp = [
            SpeedRampPoint {
                position_norm: 0.0,
                speed: 1.0,
            },
            SpeedRampPoint {
                position_norm: 0.5,
                speed: 0.5,
            },
            SpeedRampPoint {
                position_norm: 1.0,
                speed: 2.0,
            },
        ];
        let ramp_in_frames = 24_000_usize;
        let mut tone = Vec::with_capacity(ramp_in_frames);
        for f in 0..ramp_in_frames {
            #[expect(clippy::cast_precision_loss, reason = "test fixture")]
            tone.push((core::f32::consts::TAU * 440.0 * (f as f32) / 48_000.0).sin() * 0.6);
        }
        let ramped =
            time_stretch_ramp_interleaved_f32(&tone, sr, 1, OfflineStretchConfig::default(), |t| {
                eval_speed_ramp(&ramp, t, 1.0)
            })
            .expect("ramp");
        // Exact integral of dt/speed(t) over [0, 1] for 1.0->0.5->2.0 is (5/3)*ln(2) ≈ 1.1552453.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "test"
        )]
        let expected_ramped =
            ((ramp_in_frames as f64) * (5.0 / 3.0) * 2.0_f64.ln()).round() as usize;
        assert!(
            ramped.len().abs_diff(expected_ramped) <= 4,
            "unexpected ramped frame count: got {}, expected ~{expected_ramped}",
            ramped.len()
        );
        assert!(ramped.iter().all(|v| v.is_finite()));

        // 5. Handle registry lifecycle (create -> push -> set_speed -> flush -> destroy).
        let handle = create_audio_stretch_session(sr, 2, 1.5).expect("create handle");
        let p1 = push_audio_stretch_session_pcm16(handle, &low_src).expect("push handle");
        set_audio_stretch_session_speed(handle, 0.75).expect("set_speed handle");
        let p2 = push_audio_stretch_session_pcm16(handle, &low_src).expect("push handle 2");
        let p3 = flush_audio_stretch_session_pcm16(handle).expect("flush handle");
        assert!(!p1.is_empty() && !p2.is_empty() && !p3.is_empty());
        assert!(set_audio_stretch_session_speed(handle, 99.0).is_err());
        assert!(destroy_audio_stretch_session(handle));
        assert!(!destroy_audio_stretch_session(handle));
    }

    #[test]
    fn rfft_roundtrip_and_crossover_partition_of_unity() {
        use tonband::dsp::time_stretch::{
            RealFft256, RealFft512, RealFft1024, RealFft2048, RealFft4096, RealFftPlan, RealFftSpec,
        };

        fn check_rfft<S: RealFftSpec>() {
            let mut plan = RealFftPlan::<S>::new();
            let input: Vec<f32> = (0..S::SIZE)
                .map(|i| {
                    #[expect(clippy::cast_precision_loss, reason = "test")]
                    let x = i as f32;
                    0.5 * (x * 0.13).sin() - 0.3 * (x * 0.41 + 0.7).cos()
                })
                .collect();
            let mut spec =
                vec![tonband::dsp::microfft_wrapper::Complex::new(0.0, 0.0); S::HALF + 1];
            let mut out = vec![0.0_f32; S::SIZE];
            plan.forward(&input, &mut spec);
            plan.inverse(&spec, &mut out);
            let max_err = input
                .iter()
                .zip(out.iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f32, f32::max);
            assert!(max_err < 1.0e-4, "RealFft{} err={max_err}", S::SIZE);
        }

        check_rfft::<RealFft256>();
        check_rfft::<RealFft512>();
        check_rfft::<RealFft1024>();
        check_rfft::<RealFft2048>();
        check_rfft::<RealFft4096>();

        for sr in [8_000_u32, 16_000, 22_050, 44_100, 48_000, 96_000, 192_000] {
            let xover = CrossoverConfig::for_sample_rate(sr);
            assert!(xover.low_mid_start_hz < xover.low_mid_end_hz);
            assert!(xover.low_mid_end_hz < xover.mid_high_start_hz);
            assert!(xover.mid_high_start_hz < xover.mid_high_end_hz);
            #[expect(clippy::cast_precision_loss, reason = "test")]
            let nyq = (sr as f32) * 0.5;
            for step in 0..=200 {
                #[expect(clippy::cast_precision_loss, reason = "test")]
                let f = nyq * (step as f32) / 200.0;
                let sum = xover.gain(BandRole::Low, f)
                    + xover.gain(BandRole::Mid, f)
                    + xover.gain(BandRole::High, f);
                assert!(
                    (sum - 1.0).abs() < 1.0e-5,
                    "crossover sum != 1 at sr={sr} f={f}: {sum}"
                );
            }
        }
    }

    #[test]
    fn centered_stereo_flipflop_and_crossover_midpoint_flatness() {
        let sr = 48_000_u32;
        let phase_off = 0.9_f32;
        let mut alt_stereo = Vec::with_capacity(24_000 * 2);
        for f in 0..24_000 {
            #[expect(clippy::cast_precision_loss, reason = "test")]
            let t = (f as f32) / 48_000.0;
            let wobble = 0.08 * (core::f32::consts::TAU * 13.0 * t).sin();
            let ph = core::f32::consts::TAU * 523.25 * t;
            alt_stereo.push((0.5 + wobble) * ph.sin());
            alt_stereo.push((0.5 - wobble) * (ph + phase_off).sin());
        }
        for algo in [
            OfflineStretchAlgorithm::MultiResHpss,
            OfflineStretchAlgorithm::Pghi,
            OfflineStretchAlgorithm::PhaseVocoder,
        ] {
            let cfg = OfflineStretchConfig {
                algorithm: algo,
                ..OfflineStretchConfig::default()
            };
            let out = time_stretch_interleaved_f32(&alt_stereo, sr, 2, 0.75, cfg).expect("alt");
            let of = out.len() / 2;
            let (mut max_step, mut dot, mut el, mut er) = (0.0_f32, 0.0_f64, 0.0_f64, 0.0_f64);
            for f in (of / 5)..((of * 4) / 5 - 1) {
                let (l, r) = (out[f * 2], out[f * 2 + 1]);
                max_step = max_step
                    .max((out[(f + 1) * 2] - l).abs())
                    .max((out[(f + 1) * 2 + 1] - r).abs());
                dot += f64::from(l) * f64::from(r);
                el += f64::from(l) * f64::from(l);
                er += f64::from(r) * f64::from(r);
            }
            assert!(
                max_step < 0.09,
                "{algo:?} centered-stereo flip-flop click: max_step={max_step:.4}"
            );
            let corr = dot / (el * er).sqrt();
            let expected = f64::from(phase_off.cos());
            assert!(
                (corr - expected).abs() < 0.07,
                "{algo:?} stereo corr drifted: {corr:.3} vs {expected:.3}"
            );
        }

        // Zero-notch flatness right on both crossover midpoints (700 Hz & 3200 Hz).
        let in_rms = (0.5_f32 * 0.5 * 0.5).sqrt();
        for freq_hz in [700.0_f32, 3_200.0] {
            let tone: Vec<f32> = (0..36_000)
                .map(|f| {
                    #[expect(clippy::cast_precision_loss, reason = "test")]
                    let t = (f as f32) / 48_000.0;
                    0.5 * (core::f32::consts::TAU * freq_hz * t).sin()
                })
                .collect();
            for speed in [0.5_f64, 0.7, 0.75, 1.5, 2.0] {
                let out = time_stretch_interleaved_f32(
                    &tone,
                    sr,
                    1,
                    speed,
                    OfflineStretchConfig::default(),
                )
                .expect("xover tone");
                let (s0, s1) = (out.len() / 5, (out.len() * 4) / 5);
                #[expect(clippy::cast_precision_loss, reason = "test")]
                let out_rms =
                    (out[s0..s1].iter().map(|v| v * v).sum::<f32>() / ((s1 - s0) as f32)).sqrt();
                let ratio = out_rms / in_rms;
                assert!(
                    (0.85..=1.15).contains(&ratio),
                    "crossover notch/boost at {freq_hz} Hz, {speed}x: rms ratio={ratio:.3}"
                );
            }
        }
    }

    #[test]
    fn hpss_noise_rms_spectral_flatness_pan_and_preecho_suppression() {
        use tonband::dsp::time_stretch::{RealFft1024, RealFftPlan};

        let sr = 48_000_u32;
        let mut rng = 0xDEAD_BEEF_u32;
        let mut panned_noise = Vec::with_capacity(32_000 * 2);
        for _ in 0..32_000 {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            #[expect(clippy::cast_precision_loss, reason = "test")]
            let s = ((rng as f32) / (u32::MAX as f32)) * 0.4 - 0.2;
            panned_noise.push(s);
            panned_noise.push(s * 0.25);
        }
        let in_l_rms =
            (panned_noise.iter().step_by(2).map(|v| v * v).sum::<f32>() / 32_000.0).sqrt();
        let mut plan = RealFftPlan::<RealFft1024>::new();
        let mut psd = vec![0.0_f64; 513];
        let mut spec = vec![tonband::dsp::microfft_wrapper::Complex::new(0.0, 0.0); 513];
        let mut win_buf = vec![0.0_f32; 1_024];

        for speed in [0.25_f64, 0.5, 0.75, 1.5, 2.0, 4.0] {
            let out = time_stretch_interleaved_f32(
                &panned_noise,
                sr,
                2,
                speed,
                OfflineStretchConfig::default(),
            )
            .expect("panned noise");
            let of = out.len() / 2;
            let (s0, s1) = (of / 5, (of * 4) / 5);
            let (mut sum_l, mut sum_r) = (0.0_f32, 0.0_f32);
            for f in s0..s1 {
                sum_l += out[f * 2] * out[f * 2];
                sum_r += out[f * 2 + 1] * out[f * 2 + 1];
            }
            #[expect(clippy::cast_precision_loss, reason = "test")]
            let denom = (s1 - s0) as f32;
            let (rms_l, rms_r) = ((sum_l / denom).sqrt(), (sum_r / denom).sqrt());
            let gain = rms_l / in_l_rms;
            let pan_ratio = rms_r / rms_l.max(1.0e-6);
            assert!(
                (0.75..=1.25).contains(&gain),
                "noise RMS drifted at {speed}x: gain={gain:.3}"
            );
            assert!(
                (pan_ratio - 0.25).abs() < 0.04,
                "noise stereo pan drifted at {speed}x: ratio={pan_ratio:.3}"
            );

            // Welch-averaged spectral flatness (Wiener entropy) catches metallic comb ringing.
            psd.fill(0.0);
            let mut blocks = 0_usize;
            let mut pos = s0;
            while pos + 1_024 <= s1 {
                for (i, slot) in win_buf.iter_mut().enumerate() {
                    *slot = out[(pos + i) * 2];
                }
                plan.forward(&win_buf, &mut spec);
                for (p, c) in psd.iter_mut().zip(spec.iter()) {
                    *p += f64::from(c.re * c.re + c.im * c.im);
                }
                blocks += 1;
                pos += 512;
            }
            if blocks >= 4 {
                let slice = &psd[4..508];
                #[expect(clippy::cast_precision_loss, reason = "test")]
                let n = slice.len() as f64;
                let arith = slice.iter().sum::<f64>() / n;
                let geom = (slice.iter().map(|&v| v.max(1.0e-12).ln()).sum::<f64>() / n).exp();
                let flatness = geom / arith.max(1.0e-12);
                assert!(
                    flatness > 0.72,
                    "noise sounds metallic/combed at {speed}x: flatness={flatness:.3}"
                );
            }
        }
    }

    #[test]
    fn multires_preecho_bass_plus_click_antiphase_vibrato_sr_and_pitch() {
        let sr = 48_000_u32;
        let click_pos = 12_000_usize;
        let mut click = vec![0.0_f32; 24_000];
        for i in 0..16_usize {
            click[click_pos + i] = if i % 2 == 0 { 0.9 } else { -0.9 };
        }
        let measure_preecho = |algo: OfflineStretchAlgorithm| -> (f32, f32, usize) {
            let cfg = OfflineStretchConfig {
                algorithm: algo,
                ..OfflineStretchConfig::default()
            };
            let out = time_stretch_interleaved_f32(&click, sr, 1, 0.5, cfg).expect("click");
            let (pk_i, _) = out
                .iter()
                .enumerate()
                .fold((0_usize, 0.0_f32), |b, (i, &v)| {
                    if v.abs() > b.1 { (i, v.abs()) } else { b }
                });
            let energy = |lo: usize, hi: usize| -> f32 {
                out[lo..hi.min(out.len())].iter().map(|v| v * v).sum()
            };
            let wide = energy(pk_i.saturating_sub(1_920), pk_i.saturating_sub(384))
                / energy(pk_i.saturating_sub(384), pk_i + 384).max(1.0e-9);
            let tight = energy(pk_i.saturating_sub(384), pk_i.saturating_sub(96))
                / energy(pk_i.saturating_sub(96), pk_i + 96).max(1.0e-9);
            (wide, tight, pk_i)
        };
        let (mr_wide, mr_tight, mr_pk) = measure_preecho(OfflineStretchAlgorithm::MultiResHpss);
        let (pv_wide, pv_tight, _) = measure_preecho(OfflineStretchAlgorithm::PhaseVocoder);
        println!(
            "METRICS pre_echo_40_8ms: mr={mr_wide:.5} pv={pv_wide:.5} pk={mr_pk}; tight_8_2ms: mr={mr_tight:.5} pv={pv_tight:.5}"
        );
        assert!(mr_pk.abs_diff(click_pos * 2) <= 288, "pk={mr_pk}");
        assert!(
            mr_wide < 0.003 && pv_wide < 0.003,
            "wide pre-echo at 0.5x: mr={mr_wide:.5} pv={pv_wide:.5}"
        );
        assert!(
            mr_tight < pv_tight || mr_tight < 0.02,
            "tight pre-echo at 0.5x: mr={mr_tight:.5} pv={pv_tight:.5}"
        );

        // Simultaneous 110 Hz steady bass + sharp high-frequency click: bass stays intact around click.
        let mut mixed = click.clone();
        for (f, slot) in mixed.iter_mut().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "test")]
            let t = (f as f32) / 48_000.0;
            *slot = *slot * 0.4 + 0.45 * (core::f32::consts::TAU * 110.0 * t).sin();
        }
        let mix_out =
            time_stretch_interleaved_f32(&mixed, sr, 1, 0.5, OfflineStretchConfig::default())
                .expect("mixed");
        let mid_rms = (mix_out[20_000..28_000].iter().map(|v| v * v).sum::<f32>() / 8_000.0).sqrt();
        assert!((0.25..=0.45).contains(&mid_rms), "mixed rms={mid_rms:.3}");

        // Anti-phase stereo (L == -R) WSOLA stays locked instead of Mid-cancelling.
        let mut antiphase = Vec::with_capacity(24_000 * 2);
        for f in 0..24_000 {
            #[expect(clippy::cast_precision_loss, reason = "test")]
            let t = (f as f32) / 48_000.0;
            let s = 0.5 * (core::f32::consts::TAU * 220.0 * t).sin();
            antiphase.push(s);
            antiphase.push(-s);
        }
        let anti_cfg = OfflineStretchConfig {
            algorithm: OfflineStretchAlgorithm::Wsola,
            ..OfflineStretchConfig::default()
        };
        let anti_out =
            time_stretch_interleaved_f32(&antiphase, sr, 2, 0.5, anti_cfg).expect("anti");
        let anti_pcm: Vec<i16> = anti_out
            .iter()
            .map(|&v| {
                #[expect(clippy::cast_possible_truncation, reason = "test")]
                {
                    (v * 32_000.0).round() as i16
                }
            })
            .collect();
        let est_anti = estimate_channel_frequency_hz(&anti_pcm, 2, 0, sr);
        assert!((est_anti - 220.0).abs() <= 10.0, "anti={est_anti:.1} Hz");
    }

    #[test]
    fn vibrato_sample_rate_tiers_formant_pitch_shift_and_soft_limiter() {
        let sr = 48_000_u32;
        let vibrato: Vec<f32> = (0..24_000)
            .map(|f| {
                #[expect(clippy::cast_precision_loss, reason = "test")]
                let t = (f as f32) / 48_000.0;
                let fm = (30.0 / (core::f32::consts::TAU * 5.0))
                    * (core::f32::consts::TAU * 5.0 * t).sin();
                0.5 * (core::f32::consts::TAU * (440.0 * t + fm)).sin()
            })
            .collect();
        let vib_out =
            time_stretch_interleaved_f32(&vibrato, sr, 1, 0.5, OfflineStretchConfig::default())
                .expect("vibrato");
        let vib_step = vib_out
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0_f32, f32::max);
        assert!(vib_step < 0.09, "vibrato max_step={vib_step:.4}");

        for test_sr in [8_000_u32, 16_000, 44_100, 96_000, 192_000] {
            let len = (test_sr as usize) / 4;
            let s_in: Vec<f32> = (0..len)
                .map(|f| {
                    #[expect(clippy::cast_precision_loss, reason = "test")]
                    let t = (f as f32) / (test_sr as f32);
                    0.4 * (core::f32::consts::TAU * 300.0 * t).sin()
                })
                .collect();
            let s_out = time_stretch_interleaved_f32(
                &s_in,
                test_sr,
                1,
                1.5,
                OfflineStretchConfig::default(),
            )
            .expect("sr tier");
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss,
                reason = "test"
            )]
            let exp_len = ((len as f64) / 1.5).round() as usize;
            assert_eq!(s_out.len(), exp_len, "sr={test_sr}");
            assert!(s_out.iter().all(|v| v.is_finite()));
        }

        let pitched = time_stretch_interleaved_f32(
            &vibrato[..16_000],
            sr,
            1,
            1.0,
            OfflineStretchConfig {
                pitch_ratio: 1.5,
                preserve_formants: true,
                ..OfflineStretchConfig::default()
            },
        )
        .expect("pitch");
        let p_rms = (pitched.iter().map(|v| v * v).sum::<f32>() / 16_000.0).sqrt();
        assert!(p_rms > 0.15 && p_rms < 0.7, "pitch RMS={p_rms:.3}");

        // Full-scale PCM16 with sharp polarity burst stays softly bounded without sign wrap.
        let hot: Vec<i16> = (0..8_192)
            .map(|i| {
                #[expect(
                    clippy::cast_precision_loss,
                    clippy::cast_possible_truncation,
                    reason = "test"
                )]
                {
                    ((core::f32::consts::TAU * 330.0 * (i as f32) / 48_000.0).sin() * 32_767.0)
                        .round() as i16
                }
            })
            .collect();
        let hot_out = time_stretch_pcm16_interleaved(&hot, sr, 1, 0.5).expect("hot");
        let (in_idx, in_jump) = hot_out[1_024..hot_out.len() - 1_024]
            .windows(2)
            .enumerate()
            .map(|(i, w)| (i + 1_024, (i32::from(w[1]) - i32::from(w[0])).abs()))
            .max_by_key(|&(_, d)| d)
            .unwrap_or((0, 0));
        let (all_idx, all_jump) = hot_out
            .windows(2)
            .enumerate()
            .map(|(i, w)| (i, (i32::from(w[1]) - i32::from(w[0])).abs()))
            .max_by_key(|&(_, d)| d)
            .unwrap_or((0, 0));
        println!(
            "METRICS hot_pcm16: interior={in_jump}@{in_idx} all={all_jump}@{all_idx} len={}",
            hot_out.len()
        );
        assert!(in_jump < 2_600, "hot interior glitch: {in_jump}@{in_idx}");
        assert!(all_jump < 20_000, "hot sign wrap: {all_jump}@{all_idx}");
    }
}
