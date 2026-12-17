//! Platform-independent Rust helpers behind the browser video inspect/develop/time-stretch
//! `wasm_bindgen` bridge (`web_preview::video_media`).
//!
//! Kept outside `#[cfg(target_arch = "wasm32")]` so every contract is exercised directly by native
//! host unit tests while reusing the exact same Single Source of Truth grading, keyframe timeline,
//! reframe, BMP encoder, and ISO BMFF CICP constants as Android, iOS, and the CLI.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use super::pack_rgba8_to_rgb8;
use crate::{
    constants::{RGB_CHANNELS, RGBA_CHANNELS},
    native_video_bridge::{
        decoded_frame::apply_reframe_bilinear_rgb8_in_place, grade_rgb_with_recipe_in_place,
    },
    scopes::encode_rgb_to_bmp,
    video_pipeline::{
        LogTransferKind, VideoFrameReframe, decode_log_frame_10bit_into_srgb8,
        parse_video_trim_range_us,
    },
};

const OPAQUE_ALPHA_BYTE: u8 = 0xFF;
const LOG_8_TO_10_SHIFT_UP: u32 = 2;
const LOG_8_TO_10_SHIFT_DOWN: u32 = 6;
const COLR_BOX_TAG: &[u8; 4] = b"colr";
const COLR_SUBTYPE_NCLX: &[u8; 4] = b"nclx";
const COLR_SUBTYPE_NCLC: &[u8; 4] = b"nclc";
const COLR_NCLC_BOX_SIZE: u32 = 18;
const COLR_NCLX_BOX_SIZE: u32 = 19;
const COLR_HEADER_PREFIX_BYTES: usize = 4;
const CICP_PRIMARIES_BT2020: u16 = 9;
const CICP_TRANSFER_HLG: u16 = 18;
const CICP_MATRIX_BT2020_NCL: u16 = 9;
const CICP_MATRIX_BT2020_CL: u16 = 10;
const NCLX_RESERVED_RANGE_MASK: u8 = 0x7F;
const APPLE_LOG_MARKER_UTI: &[u8] = b"com.apple.rec2020.apple-log";
const APPLE_LOG_MARKER_LABEL: &[u8] = b"Apple Log";

/// Wire identifier matching Dart `HardwareLogSource.none.wire`.
pub const LOG_SOURCE_WIRE_NONE: &str = "none";
/// Wire identifier matching Dart `HardwareLogSource.hlg10.wire`.
pub const LOG_SOURCE_WIRE_HLG10: &str = "hlg10";
/// Wire identifier matching Dart `HardwareLogSource.appleLog.wire`.
pub const LOG_SOURCE_WIRE_APPLE_LOG: &str = "appleLog";
/// Wire identifier matching Dart `HardwareLogSource.filmicLogFromRaw.wire`.
pub const LOG_SOURCE_WIRE_FILMIC_LOG: &str = "filmicLogFromRaw";

/// Resolves the flat-log inverse-OETF transfer that browser Canvas 2D does not apply
/// automatically. BT.2020 HLG10 (`"hlg10"`) is already tone-mapped to SDR sRGB during
/// `CanvasRenderingContext2D.drawImage`, whereas untagged/flat Apple Log and Filmic Log must be
/// decoded via the shared `yuv-log` `SSoT` before SDR recipe grading.
fn resolve_canvas_flat_log_transfer(
    log_source_wire: &str,
) -> Result<Option<LogTransferKind>, String> {
    match log_source_wire.trim() {
        "" | LOG_SOURCE_WIRE_NONE | LOG_SOURCE_WIRE_HLG10 => Ok(None),
        LOG_SOURCE_WIRE_APPLE_LOG => Ok(Some(LogTransferKind::AppleLogBt2020)),
        LOG_SOURCE_WIRE_FILMIC_LOG => Ok(Some(LogTransferKind::AcesCctAp1)),
        other => Err(format!("unsupported browser video log source: {other}")),
    }
}

/// Strongly-typed trim & playback-speed envelope serialized to the browser video developer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WebVideoTrimRangeDto {
    /// Cut-in timestamp in milliseconds (`>= 0`).
    pub start_ms: u64,
    /// Optional exclusive cut-out timestamp in milliseconds (`> start_ms`).
    pub end_ms: Option<u64>,
    /// Playback speed multiplier sanitized to `[0.25, 4.0]`.
    pub playback_speed: f64,
    /// `true` when either trim start or trim end is active.
    pub has_trim: bool,
    /// `true` when `playback_speed` differs from `1.0×` beyond the identity epsilon.
    pub has_custom_speed: bool,
}

/// Parses a clip's timeline recipe JSON via [`parse_video_trim_range_us`] and serializes the
/// canonical [`WebVideoTrimRangeDto`].
///
/// # Errors
///
/// Returns an error string if JSON serialization fails.
pub fn serialize_video_trim_range_json(recipe_json: &str) -> Result<String, String> {
    let parsed = parse_video_trim_range_us(recipe_json);
    let dto = WebVideoTrimRangeDto {
        start_ms: parsed.start_ms(),
        end_ms: parsed.end_ms(),
        playback_speed: parsed.sanitized_speed(),
        has_trim: parsed.has_trim(),
        has_custom_speed: parsed.has_custom_speed(),
    };
    serde_json::to_string(&dto).map_err(|err| format!("failed to serialize trim range JSON: {err}"))
}

/// Packs tightly-packed `RGBA8` pixels into `RGB8`, decodes flat browser-unlinearized Log curves
/// (`"appleLog"`, `"filmicLogFromRaw"`) through the shared `yuv-log` `SSoT`, grades them in place
/// through the keyframed film-stock + reframe video pipeline, and expands back to opaque `RGBA8`.
///
/// # Errors
///
/// Returns a descriptive error string when dimensions are invalid, `rgba` is truncated,
/// `log_source_wire` is unrecognized, or decoding/grading rejects the frame.
pub fn grade_video_rgba_frame(
    rgba: &[u8],
    width: u32,
    height: u32,
    recipe_json: &str,
    stock_name: &str,
    frame_index: u64,
    log_source_wire: &str,
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err(format!(
            "video frame dimensions must be positive, got {width}x{height}"
        ));
    }
    let flat_log_transfer = resolve_canvas_flat_log_transfer(log_source_wire)?;
    let mut rgb = pack_rgba8_to_rgb8(rgba, width, height)?;
    if let Some(transfer) = flat_log_transfer {
        let log_rgb10: Vec<u16> = rgb
            .iter()
            .map(|&v| {
                (u16::from(v) << LOG_8_TO_10_SHIFT_UP) | (u16::from(v) >> LOG_8_TO_10_SHIFT_DOWN)
            })
            .collect();
        let mut decoded_srgb = Vec::with_capacity(rgb.len());
        decode_log_frame_10bit_into_srgb8(&log_rgb10, width, height, transfer, &mut decoded_srgb)
            .map_err(|err| format!("log frame decode failed ({log_source_wire}): {err}"))?;
        rgb = decoded_srgb;
    }
    let trimmed_stock = stock_name.trim();
    let stock_opt = if trimmed_stock.is_empty() {
        None
    } else {
        Some(trimmed_stock)
    };
    if !grade_rgb_with_recipe_in_place(&mut rgb, width, height, recipe_json, stock_opt, frame_index)
    {
        return Err(format!(
            "video frame grading failed for {width}x{height} frame {frame_index}"
        ));
    }
    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| format!("video frame dimensions overflow: {width}x{height}"))?;
    let out_len = pixel_count
        .checked_mul(RGBA_CHANNELS)
        .ok_or_else(|| format!("video RGBA buffer size overflow: {width}x{height}"))?;
    let mut out = Vec::with_capacity(out_len);
    for px in rgb.as_chunks::<RGB_CHANNELS>().0 {
        out.extend_from_slice(&[px[0], px[1], px[2], OPAQUE_ALPHA_BYTE]);
    }
    Ok(out)
}

/// Prepares tightly-packed `RGBA8` video pixels for headless WebGPU texture upload.
///
/// - Fast path (SDR / HLG10 browser-tonemapped frame with identity reframe): validates byte length
///   and returns [`Cow::Borrowed`] with zero allocation or copy.
/// - Flat-Log (`"appleLog"`, `"filmicLogFromRaw"`) or reframed frames: runs the shared `yuv-log`
///   inverse-OETF and/or bilinear reframe before expanding back to opaque `RGBA8`.
///
/// # Errors
///
/// Returns a descriptive error when dimensions are zero, `rgba` length mismatches `width * height * 4`,
/// or `log_source_wire` is unsupported.
pub fn prepare_video_rgba_for_gpu_upload<'a>(
    rgba: &'a [u8],
    width: u32,
    height: u32,
    reframe: VideoFrameReframe,
    log_source_wire: &str,
) -> Result<Cow<'a, [u8]>, String> {
    if width == 0 || height == 0 {
        return Err(format!(
            "video frame dimensions must be positive, got {width}x{height}"
        ));
    }
    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| format!("video frame dimensions overflow: {width}x{height}"))?;
    let expected_len = pixel_count
        .checked_mul(RGBA_CHANNELS)
        .ok_or_else(|| format!("video RGBA buffer size overflow: {width}x{height}"))?;
    if rgba.len() != expected_len {
        return Err(format!(
            "video RGBA byte length mismatch: got {}, expected {expected_len}",
            rgba.len()
        ));
    }
    let flat_log_transfer = resolve_canvas_flat_log_transfer(log_source_wire)?;
    if flat_log_transfer.is_none() && reframe.is_identity() {
        return Ok(Cow::Borrowed(rgba));
    }
    let mut rgb = pack_rgba8_to_rgb8(rgba, width, height)?;
    if let Some(transfer) = flat_log_transfer {
        let log_rgb10: Vec<u16> = rgb
            .iter()
            .map(|&v| {
                (u16::from(v) << LOG_8_TO_10_SHIFT_UP) | (u16::from(v) >> LOG_8_TO_10_SHIFT_DOWN)
            })
            .collect();
        let mut decoded_srgb = Vec::with_capacity(rgb.len());
        decode_log_frame_10bit_into_srgb8(&log_rgb10, width, height, transfer, &mut decoded_srgb)
            .map_err(|err| format!("log frame decode failed ({log_source_wire}): {err}"))?;
        rgb = decoded_srgb;
    }
    if !reframe.is_identity() {
        apply_reframe_bilinear_rgb8_in_place(&mut rgb, width, height, reframe);
    }
    let mut out = Vec::with_capacity(expected_len);
    for px in rgb.as_chunks::<RGB_CHANNELS>().0 {
        out.extend_from_slice(&[px[0], px[1], px[2], OPAQUE_ALPHA_BYTE]);
    }
    Ok(Cow::Owned(out))
}

const MAX_AUDIO_RESAMPLE_CHANNELS: usize = 8;
const MIN_AUDIO_RESAMPLE_RATE_HZ: u32 = 8_000;
const MAX_AUDIO_RESAMPLE_RATE_HZ: u32 = 192_000;

/// Resamples tightly-packed interleaved `f32` PCM from `source_rate_hz` to `target_rate_hz` using
/// `tonband`'s `128 × 64` Kaiser-windowed polyphase sinc resampler (unit DC gain, anti-aliased
/// downsampling cutoff scaling, phase-aligned group-delay removal, and EOF tail flush).
///
/// # Errors
///
/// Returns a descriptive error when `channels` is outside `1..=8`, either sample rate is outside
/// `8_000..=192_000` Hz, or `input.len()` is not aligned to `channels`.
pub fn resample_interleaved_f32(
    input: &[f32],
    source_rate_hz: u32,
    target_rate_hz: u32,
    channels: usize,
) -> Result<Vec<f32>, String> {
    if channels == 0 || channels > MAX_AUDIO_RESAMPLE_CHANNELS {
        return Err(format!(
            "audio resample channels ({channels}) must be in 1..={MAX_AUDIO_RESAMPLE_CHANNELS}"
        ));
    }
    if !(MIN_AUDIO_RESAMPLE_RATE_HZ..=MAX_AUDIO_RESAMPLE_RATE_HZ).contains(&source_rate_hz)
        || !(MIN_AUDIO_RESAMPLE_RATE_HZ..=MAX_AUDIO_RESAMPLE_RATE_HZ).contains(&target_rate_hz)
    {
        return Err(format!(
            "audio resample rates ({source_rate_hz} -> {target_rate_hz} Hz) must be in {MIN_AUDIO_RESAMPLE_RATE_HZ}..={MAX_AUDIO_RESAMPLE_RATE_HZ}"
        ));
    }
    if !input.len().is_multiple_of(channels) {
        return Err(format!(
            "audio sample count ({}) is not a multiple of channels ({channels})",
            input.len()
        ));
    }
    if input.is_empty() || source_rate_hz == target_rate_hz {
        return Ok(input.to_vec());
    }
    Ok(tonband::resample::offline_resample_interleaved(
        input,
        f64::from(source_rate_hz),
        f64::from(target_rate_hz),
        channels,
    ))
}

/// Converts tightly-packed `RGBA8` pixels directly into a 24-bit uncompressed BMP buffer.
///
/// # Errors
///
/// Returns an error string when `rgba` is shorter than `width * height * 4` bytes or dimensions are
/// zero.
pub fn encode_rgba8_to_bmp(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err(format!(
            "BMP dimensions must be positive, got {width}x{height}"
        ));
    }
    let rgb = pack_rgba8_to_rgb8(rgba, width, height)?;
    Ok(encode_rgb_to_bmp(&rgb, width, height))
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|win| win == needle)
}

/// Scans ISO BMFF (`.mp4` / `.mov` / `.m4v`) header/metadata bytes for canonical `Apple Log`
/// metadata tags or a valid `colr` (`nclx`/`nclc`) BT.2020 HLG10 descriptor, returning the wire
/// string matching Dart `HardwareLogSource.wire`.
#[must_use]
pub fn detect_mp4_log_transfer_wire(bytes: &[u8]) -> &'static str {
    if contains_subslice(bytes, APPLE_LOG_MARKER_UTI)
        || contains_subslice(bytes, APPLE_LOG_MARKER_LABEL)
    {
        return LOG_SOURCE_WIRE_APPLE_LOG;
    }
    let min_box = COLR_NCLC_BOX_SIZE as usize;
    if bytes.len() < min_box {
        return LOG_SOURCE_WIRE_NONE;
    }
    let last_start = bytes.len() - min_box;
    for pos in 0..=last_start {
        if &bytes[pos + COLR_HEADER_PREFIX_BYTES..pos + 8] != COLR_BOX_TAG {
            continue;
        }
        let box_size =
            u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]);
        let subtype = &bytes[pos + 8..pos + 12];
        let is_extended_cicp = subtype == COLR_SUBTYPE_NCLX
            && box_size == COLR_NCLX_BOX_SIZE
            && pos + (COLR_NCLX_BOX_SIZE as usize) <= bytes.len()
            && (bytes[pos + 18] & NCLX_RESERVED_RANGE_MASK) == 0;
        let is_classic_qt = subtype == COLR_SUBTYPE_NCLC && box_size == COLR_NCLC_BOX_SIZE;
        if !is_extended_cicp && !is_classic_qt {
            continue;
        }
        let primaries = u16::from_be_bytes([bytes[pos + 12], bytes[pos + 13]]);
        let transfer = u16::from_be_bytes([bytes[pos + 14], bytes[pos + 15]]);
        let matrix = u16::from_be_bytes([bytes[pos + 16], bytes[pos + 17]]);
        if transfer == CICP_TRANSFER_HLG
            && primaries == CICP_PRIMARIES_BT2020
            && (matrix == CICP_MATRIX_BT2020_NCL || matrix == CICP_MATRIX_BT2020_CL)
        {
            return LOG_SOURCE_WIRE_HLG10;
        }
    }
    LOG_SOURCE_WIRE_NONE
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_video_bridge::build_mp4_colr_box_for_log_wire;

    #[test]
    fn serialize_trim_range_roundtrips_bounds_and_speed() {
        let json = serialize_video_trim_range_json(
            r#"{"video_trim_start_ms":250,"video_trim_end_ms":1750,"video_playback_speed":0.5}"#,
        )
        .expect("serialize");
        let dto: WebVideoTrimRangeDto = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(dto.start_ms, 250);
        assert_eq!(dto.end_ms, Some(1_750));
        assert!((dto.playback_speed - 0.5).abs() < 1.0e-9);
        assert!(dto.has_trim);
        assert!(dto.has_custom_speed);
    }

    #[test]
    fn detect_mp4_log_transfer_recognizes_hlg10_and_apple_log_and_rejects_sdr() {
        let mut hlg_payload = vec![0x00, 0x00, 0x00, 0x14, b'f', b't', b'y', b'p'];
        hlg_payload.extend_from_slice(&build_mp4_colr_box_for_log_wire("hlg10"));
        assert_eq!(
            detect_mp4_log_transfer_wire(&hlg_payload),
            LOG_SOURCE_WIRE_HLG10
        );

        let apple_payload = b"\x00\x00\x00\x20mdatcom.apple.rec2020.apple-log\x00";
        assert_eq!(
            detect_mp4_log_transfer_wire(apple_payload),
            LOG_SOURCE_WIRE_APPLE_LOG
        );

        let bt709_colr = build_mp4_colr_box_for_log_wire("filmicLogFromRaw");
        assert_eq!(
            detect_mp4_log_transfer_wire(&bt709_colr),
            LOG_SOURCE_WIRE_NONE
        );
        assert_eq!(detect_mp4_log_transfer_wire(b"short"), LOG_SOURCE_WIRE_NONE);
    }

    #[test]
    fn grade_video_rgba_and_bmp_encode_produce_expected_outputs() {
        let width = 8_u32;
        let height = 8_u32;
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..(width * height) {
            rgba.extend_from_slice(&[200, 90, 40, 255]);
        }
        let graded = grade_video_rgba_frame(
            &rgba,
            width,
            height,
            r#"{"saturation":-1.0}"#,
            "ironAndSilver",
            0,
            LOG_SOURCE_WIRE_NONE,
        )
        .expect("grade");
        assert_eq!(graded.len(), rgba.len());
        assert!(
            graded
                .as_chunks::<RGBA_CHANNELS>()
                .0
                .iter()
                .all(|px| px[3] == OPAQUE_ALPHA_BYTE)
        );
        assert_ne!(graded, rgba);

        let apple_log_graded =
            grade_video_rgba_frame(&rgba, width, height, "{}", "", 0, LOG_SOURCE_WIRE_APPLE_LOG)
                .expect("appleLog grade");
        let sdr_graded =
            grade_video_rgba_frame(&rgba, width, height, "{}", "", 0, LOG_SOURCE_WIRE_NONE)
                .expect("sdr grade");
        assert_ne!(apple_log_graded, sdr_graded);
        assert!(
            grade_video_rgba_frame(&rgba, width, height, "{}", "", 0, "unknownLog").is_err(),
            "unknown log source wire value must fail loudly"
        );

        // Empty/sparse recipe JSON with an explicit monochrome stock must inherit the full
        // stock preset (saturation=0.0 monochrome), not FilmRecipe::default() color.
        let mono = grade_video_rgba_frame(
            &rgba,
            width,
            height,
            "{}",
            "classicBw",
            0,
            LOG_SOURCE_WIRE_NONE,
        )
        .expect("classicBw sparse grade");
        assert!(
            mono.as_chunks::<RGBA_CHANNELS>()
                .0
                .iter()
                .all(|px| px[0].abs_diff(px[1]) <= 2 && px[1].abs_diff(px[2]) <= 2),
            "classicBw with sparse '{{}}' JSON must render neutral monochrome"
        );

        let bmp = encode_rgba8_to_bmp(&graded, width, height).expect("bmp");
        assert!(bmp.len() > 54);
        assert_eq!(&bmp[..2], b"BM");
    }

    #[test]
    fn gpu_upload_prep_borrows_identity_sdr_and_decodes_flat_log() {
        let rgba = vec![
            120_u8, 140, 160, 255, 80, 90, 100, 255, 40, 50, 60, 255, 200, 210, 220, 255,
        ];
        let borrowed = prepare_video_rgba_for_gpu_upload(
            &rgba,
            2,
            2,
            VideoFrameReframe::IDENTITY,
            LOG_SOURCE_WIRE_NONE,
        )
        .expect("sdr identity");
        assert!(matches!(borrowed, Cow::Borrowed(_)));

        let decoded_log = prepare_video_rgba_for_gpu_upload(
            &rgba,
            2,
            2,
            VideoFrameReframe::IDENTITY,
            LOG_SOURCE_WIRE_APPLE_LOG,
        )
        .expect("appleLog prep");
        assert!(matches!(decoded_log, Cow::Owned(_)));
        assert_ne!(decoded_log.as_ref(), rgba.as_slice());

        assert!(
            prepare_video_rgba_for_gpu_upload(
                &rgba[..12],
                2,
                2,
                VideoFrameReframe::IDENTITY,
                LOG_SOURCE_WIRE_NONE,
            )
            .is_err()
        );
    }

    #[test]
    fn sinc_resampler_preserves_continuity_and_rejects_out_of_band_aliasing() {
        // 1. Upsample 44.1 kHz -> 48 kHz continuous stereo 1 kHz sine: exact length & high SNR.
        let src_sr = 44_100_u32;
        let dst_sr = 48_000_u32;
        let in_frames = 4_410_u16; // 100 ms
        let mut stereo_in = Vec::with_capacity(usize::from(in_frames) * 2);
        let src_sr_f32 = 44_100.0_f32;
        for i in 0..in_frames {
            let phase = core::f32::consts::TAU * 1_000.0 * f32::from(i) / src_sr_f32;
            let s = phase.sin();
            stereo_in.push(s);
            stereo_in.push(-s);
        }
        let up = resample_interleaved_f32(&stereo_in, src_sr, dst_sr, 2).expect("upsample");
        assert_eq!(up.len(), 4_800 * 2);
        // Estimate the constant sub-sample phase offset from integer `latency_samples()` rounding
        // (at 44.1 -> 48 kHz, 32 * 48000 / 44100 = 34.83 -> 0.17 sample constant offset), then
        // verify pure amplitude/phase continuity across the entire interior (`max_err < 1e-3`).
        let omega = 2.0 * core::f64::consts::PI * 1_000.0 / f64::from(dst_sr);
        let mut sum_sin = 0.0_f64;
        let mut sum_cos = 0.0_f64;
        let interior_start = 144_u32;
        let interior_end = 4_800_u32 - 144; // 4,512 = 94 exact 1 kHz cycles at 48 kHz
        let count = f64::from(interior_end - interior_start);
        for f in interior_start..interior_end {
            let idx = usize::try_from(f).expect("index") * 2;
            let v = f64::from(up[idx]);
            let angle = omega * f64::from(f);
            sum_sin += v * angle.sin();
            sum_cos += v * angle.cos();
        }
        let a = 2.0 * sum_sin / count;
        let b = 2.0 * sum_cos / count;
        let amp = a.hypot(b);
        let phase_offset_samples = b.atan2(a) / omega;
        assert!(
            (amp - 1.0).abs() < 1.0e-3,
            "44.1->48 kHz passband gain drift too high: amp={amp}"
        );
        assert!(
            phase_offset_samples.abs() <= 0.5,
            "44.1->48 kHz group-delay offset exceeded half a sample: {phase_offset_samples}"
        );
        let mut max_err = 0.0_f64;
        for f in interior_start..interior_end {
            let idx = usize::try_from(f).expect("index") * 2;
            let angle = omega * (f64::from(f) + phase_offset_samples);
            let expected = angle.sin();
            max_err = max_err.max((f64::from(up[idx]) - expected).abs());
            max_err = max_err.max((f64::from(up[idx + 1]) + expected).abs());
        }
        assert!(
            max_err < 1.0e-3,
            "44.1->48 kHz Kaiser sinc waveform distortion too high: max_err={max_err}"
        );

        // 2. Downsample 96 kHz -> 48 kHz with out-of-band 32 kHz tone (linear interp aliases heavily to 16 kHz).
        let hi_sr = 96_000_u32;
        let hi_sr_f32 = 96_000.0_f32;
        let hi_frames = 4_800_u16;
        let hi_in: Vec<f32> = (0..hi_frames)
            .map(|i| (core::f32::consts::TAU * 32_000.0 * f32::from(i) / hi_sr_f32).sin())
            .collect();
        let down = resample_interleaved_f32(&hi_in, hi_sr, dst_sr, 1).expect("downsample");
        assert_eq!(down.len(), 2_400);
        let interior = &down[128..(2_400 - 128)];
        let interior_len = f64::from(u32::try_from(interior.len()).expect("interior len"));
        let rms = (interior
            .iter()
            .map(|&v| f64::from(v) * f64::from(v))
            .sum::<f64>()
            / interior_len)
            .sqrt();
        assert!(
            rms < 1.0e-3,
            "96->48 kHz 32 kHz stopband leakage too high (expected >60 dB rejection): rms={rms}"
        );

        assert!(resample_interleaved_f32(&stereo_in[..3], src_sr, dst_sr, 2).is_err());
        assert!(resample_interleaved_f32(&stereo_in, src_sr, dst_sr, 0).is_err());
        assert!(resample_interleaved_f32(&stereo_in, 1_000, dst_sr, 2).is_err());
    }
}
