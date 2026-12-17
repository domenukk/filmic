//! Video and 10-bit Log video frame development API endpoints (`S7`, `S7b`, `S13.3`, `S16.2`).

use serde::{Deserialize, Serialize};

pub use crate::video_pipeline::{
    KeyframeEasing, LogTransferKind, Mp4ColrBox, VideoBenchmarkReport, VideoModeSpec,
    VideoTemporalSmoother, VideoTemporalState,
};
use crate::{
    capture::error::{CaptureError, CaptureErrorKind},
    constants::{
        BMP_BITS_PER_PIXEL_24, BMP_BPP_OFFSET, BMP_HEADER_BYTES, BMP_HEIGHT_OFFSET,
        BMP_SIGNATURE_B, BMP_SIGNATURE_M, BMP_WIDTH_OFFSET, ERR_EMPTY_DEVELOPED_BATCH,
        ERR_NONE_LOG_SOURCE, GRAIN_BASE_SEED_TIME_SCALE, LOG_10BIT_CODE_MASK, LOG_SYNTHETIC_B_STEP,
        LOG_SYNTHETIC_FRAME_STRIDE, LOG_SYNTHETIC_G_STEP, LOG_SYNTHETIC_MID_GRAY,
        LOG_SYNTHETIC_R_STEP, MIN_REINHARD_DENOM, NEUTRAL_EV_DELTA, NEUTRAL_WB_GAINS,
        SRGB_EOTF_CUT, SRGB_EOTF_GAMMA, SRGB_EOTF_LINEAR_SLOPE, SRGB_EOTF_OFFSET, SRGB_EOTF_SCALE,
    },
    presets::FilmStockId,
    recipe::{FilmRecipe, sanitize_recipe},
    video_pipeline::{MIN_LOG_VIDEO_BIT_DEPTH, MP4_COLR_NCLX_BOX_LEN},
};

/// Hardware 10-bit / RAW log video source capability (`S7b`, `S13.3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HardwareLogSource {
    /// No log transfer encoding applied (standard dynamic range).
    None,
    /// Apple Log transfer function in BT.2020 color space.
    AppleLog,
    /// Hybrid Log-Gamma 10-bit transfer function in BT.2020 color space.
    Hlg10,
    /// Filmic Log curve generated from sensor RAW (`ACEScct` AP1 color space).
    FilmicLogFromRaw,
}

impl HardwareLogSource {
    /// Wire identifier written into video XMP sidecars and platform channels.
    #[flutter_rust_bridge::frb(ignore)]
    #[must_use]
    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::AppleLog => "appleLog",
            Self::Hlg10 => "hlg10",
            Self::FilmicLogFromRaw => "filmicLogFromRaw",
        }
    }

    /// Maps [`HardwareLogSource`] to the corresponding [`LogTransferKind`].
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] if the log source is [`HardwareLogSource::None`].
    #[flutter_rust_bridge::frb(ignore)]
    pub fn to_log_transfer_kind(self) -> Result<LogTransferKind, CaptureError> {
        match self {
            Self::FilmicLogFromRaw => Ok(LogTransferKind::AcesCctAp1),
            Self::Hlg10 => Ok(LogTransferKind::Hlg10Bt2020),
            Self::AppleLog => Ok(LogTransferKind::AppleLogBt2020),
            Self::None => Err(CaptureError::new(
                CaptureErrorKind::InvalidInput,
                ERR_NONE_LOG_SOURCE,
            )),
        }
    }
}

impl From<LogTransferKind> for HardwareLogSource {
    fn from(kind: LogTransferKind) -> Self {
        match kind {
            LogTransferKind::AcesCctAp1 => Self::FilmicLogFromRaw,
            LogTransferKind::Hlg10Bt2020 => Self::Hlg10,
            LogTransferKind::AppleLogBt2020 => Self::AppleLog,
        }
    }
}

/// Returns the 180-degree cinema shutter-angle denominator (`2 * fps`) for `fps` (`S7`, `S16.2`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub const fn default_180_degree_shutter_for_fps(fps: u32) -> u32 {
    crate::video_pipeline::default_180_degree_shutter_denominator(fps)
}

/// Computes a deterministic per-frame `SplitMix64` grain seed in `(0.0, 1000.0)` (`S7`, `S16.2`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn next_video_grain_seed(base_seed: u64, frame_index: u64) -> f32 {
    crate::video_pipeline::next_video_frame_grain_seed(base_seed, frame_index)
}

/// Smooths auto-WB and auto-AE measurements via [`VideoTemporalSmoother`] and advances the
/// per-frame grain seed while locking spatial parameters (`S7`, `S16.2`).
#[flutter_rust_bridge::frb(ignore)]
#[must_use]
pub fn prepare_smoothed_video_frame_recipe(
    smoother: &mut VideoTemporalSmoother,
    base: &FilmRecipe,
    measured_wb_gains: [f32; 3],
    measured_ev_delta: f32,
    frame_index: u64,
) -> FilmRecipe {
    crate::video_pipeline::prepare_video_frame_recipe(
        smoother,
        base,
        measured_wb_gains,
        measured_ev_delta,
        frame_index,
    )
}

/// Grades a single 8-bit SDR RGB video frame through the shared [`crate::gpu_compute_pipeline::FilmicComputePipeline`]
/// with temporal recipe preparation and deterministic per-frame grain seed progression (`S7`, `S16.2`).
///
/// # Errors
///
/// Returns [`CaptureError`] if `width == 0`, `height == 0`, or `rgb_frame.len() != width * height * 3`.
#[flutter_rust_bridge::frb(ignore)]
pub fn grade_sdr_video_frame(
    rgb_frame: Vec<u8>,
    width: u32,
    height: u32,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    frame_index: u64,
) -> Result<Vec<u8>, CaptureError> {
    static VIDEO_SMOOTHER: std::sync::OnceLock<std::sync::Mutex<VideoTemporalSmoother>> =
        std::sync::OnceLock::new();
    let smoother_mutex =
        VIDEO_SMOOTHER.get_or_init(|| std::sync::Mutex::new(VideoTemporalSmoother::default()));
    let mut smoother = smoother_mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if frame_index == 0 {
        *smoother = VideoTemporalSmoother::default();
    }
    let mut prepared = prepare_smoothed_video_frame_recipe(
        &mut smoother,
        &recipe,
        NEUTRAL_WB_GAINS,
        NEUTRAL_EV_DELTA,
        frame_index,
    );
    drop(smoother);
    let base_seed = if recipe.time.is_finite() && recipe.time >= 0.0 {
        u64::from((recipe.time * GRAIN_BASE_SEED_TIME_SCALE).to_bits())
    } else {
        0
    };
    prepared.time = next_video_grain_seed(base_seed, frame_index);
    if recipe.smart_exposure {
        static VIDEO_TEMPORAL_AE: std::sync::OnceLock<
            std::sync::Mutex<crate::video_pipeline::VideoTemporalAutoExposure>,
        > = std::sync::OnceLock::new();
        let ae_mutex = VIDEO_TEMPORAL_AE.get_or_init(|| {
            std::sync::Mutex::new(crate::video_pipeline::VideoTemporalAutoExposure::default())
        });
        let mut ae = ae_mutex
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if frame_index == 0 {
            ae.reset();
        }
        let (graded, reading) = crate::video_pipeline::grade_video_frame_rgb_with_temporal_ae(
            &mut ae,
            &rgb_frame,
            (width, height),
            &prepared,
            stock_id,
            crate::video_pipeline::DEFAULT_VIDEO_FRAME_DT_S,
            frame_index,
        )?;
        drop(ae);
        log::trace!(
            "grade_sdr_video_frame temporal AE frame {frame_index}: delta_ev={:+.2} gain={:.3}",
            reading.exposure_delta_ev,
            reading.linear_gain
        );
        return Ok(graded);
    }
    crate::video_pipeline::grade_video_frame_rgb(
        &rgb_frame,
        width,
        height,
        &prepared,
        stock_id,
        frame_index,
    )
}

/// Evaluates a Rust SSOT [`KeyframeEasing`] curve (`Linear`, `Step`, `EaseIn`, `EaseOut`,
/// `Smoothstep`) at normalized transition fraction `t` in `[0.0, 1.0]`.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn evaluate_keyframe_easing(easing: KeyframeEasing, t: f32) -> f32 {
    easing.apply(t)
}

/// Interpolates two [`FilmRecipe`] keyframes using the Rust SSOT [`KeyframeEasing`] curve
/// (`Linear`, `Step`, `EaseIn`, `EaseOut`, `Smoothstep`) across all continuous grading,
/// optical, negative-scan, graduated-ND, Local Laplacian, and curve parameters.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn lerp_film_recipe_with_easing(
    from: FilmRecipe,
    to: FilmRecipe,
    t: f32,
    easing: KeyframeEasing,
) -> FilmRecipe {
    crate::video_pipeline::lerp_film_recipe_with_easing(&from, &to, t, easing)
}

/// Builds the 19-byte ISO BMFF `colr` (`nclx`) container atom for a 10-bit Log MP4/MOV track (`S7b`, `S16.2`).
///
/// # Errors
///
/// Returns [`CaptureError`] if `source` is [`HardwareLogSource::None`] or `bit_depth < 10`.
#[flutter_rust_bridge::frb(sync)]
pub fn build_10bit_mp4_colr_box(
    source: HardwareLogSource,
    bit_depth: u8,
) -> Result<Vec<u8>, CaptureError> {
    let transfer = source.to_log_transfer_kind()?;
    crate::video_pipeline::build_mp4_colr_box_10bit(transfer, bit_depth).map(Vec::from)
}

/// Develops a batch of 10-bit Log RGB video frames into graded 8-bit sRGB frames without mutating
/// the original Log clip buffers (`S7b`, `S16.2`).
///
/// # Errors
///
/// Returns [`CaptureError`] if `source` is [`HardwareLogSource::None`], `log_frames_10bit` is empty,
/// dimensions are zero, or any sample exceeds 1023.
#[flutter_rust_bridge::frb(sync)]
pub fn develop_log_video_clip_frames(
    log_frames_10bit: Vec<Vec<u16>>,
    width: u32,
    height: u32,
    recipe: FilmRecipe,
    source: HardwareLogSource,
    stock_id: Option<FilmStockId>,
) -> Result<Vec<Vec<u8>>, CaptureError> {
    let colr_box = build_10bit_mp4_colr_box(source, MIN_LOG_VIDEO_BIT_DEPTH)?;
    debug_assert_eq!(colr_box.len(), MP4_COLR_NCLX_BOX_LEN);
    let transfer = source.to_log_transfer_kind()?;
    let sanitized_recipe = sanitize_recipe(recipe);
    if sanitized_recipe.smart_exposure {
        return crate::video_pipeline::develop_log_clip_frames_with_temporal_ae(
            &log_frames_10bit,
            (width, height),
            transfer,
            &sanitized_recipe,
            stock_id,
        );
    }
    crate::video_pipeline::develop_log_clip_frames(
        &log_frames_10bit,
        width,
        height,
        transfer,
        &sanitized_recipe,
        stock_id,
    )
}

/// Develops a 10-bit Log RGB video frame into a graded 8-bit sRGB frame (`S7b`, `S13.3`, `S16.2`).
///
/// Accepts a 10-bit RGB buffer (`log_frame_10bit` where code values are in `[0, 1023]`),
/// dimensions `width` and `height`, target [`FilmRecipe`], and [`HardwareLogSource`].
///
/// # Errors
///
/// Returns [`CaptureError`] if:
/// - `source` is [`HardwareLogSource::None`].
/// - `width` or `height` is 0.
/// - `log_frame_10bit.len()` is not `width * height * 3`.
/// - Any 10-bit code value exceeds 1023.
#[flutter_rust_bridge::frb(sync)]
pub fn develop_log_video_frame(
    log_frame_10bit: Vec<u16>,
    width: u32,
    height: u32,
    recipe: FilmRecipe,
    source: HardwareLogSource,
) -> Result<Vec<u8>, CaptureError> {
    let mut frames =
        develop_log_video_clip_frames(vec![log_frame_10bit], width, height, recipe, source, None)?;
    frames
        .pop()
        .ok_or_else(|| CaptureError::new(CaptureErrorKind::Develop, ERR_EMPTY_DEVELOPED_BATCH))
}

/// Wraps a 16-bit little-endian RGGB Bayer buffer (or an encoded JPEG/PNG / 24-bit RGB camera
/// frame, which is inverse-tonemapped into a 16-bit scene-linear RGGB Bayer mosaic) in an
/// uncompressed DNG 1.4 container (`S2`, `S5`, `S6`).
///
/// # Errors
///
/// Returns an error string if DNG encoding fails.
#[flutter_rust_bridge::frb(ignore)]
pub fn build_dng_container_bytes(
    raw16_bytes: Vec<u8>,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    if raw16_bytes.starts_with(&crate::constants::JPEG_SOI_MARKER)
        || raw16_bytes.starts_with(b"\x89PNG")
    {
        return Err(
            "build_dng_container_bytes requires 16-bit linear Bayer sensor samples; refusing to wrap encoded sRGB JPEG/PNG as fake RAW DNG"
                .to_string(),
        );
    }
    let safe_width = width.max(2);
    let safe_height = height.max(2);
    let expected_bytes = (safe_width as usize)
        .saturating_mul(safe_height as usize)
        .saturating_mul(crate::constants::BYTES_PER_U16);
    if raw16_bytes.len() != expected_bytes {
        return Err(format!(
            "build_dng_container_bytes expected {expected_bytes} bytes of 16-bit Bayer RAW for {safe_width}x{safe_height}, got {} bytes",
            raw16_bytes.len(),
        ));
    }
    let mut cursor = std::io::Cursor::new(Vec::with_capacity(expected_bytes + 256));
    crate::pipeline::dng::export_dng(&mut cursor, &raw16_bytes, safe_width, safe_height)
        .map_err(|err| err.to_string())?;
    Ok(cursor.into_inner())
}

/// Builds a deterministic 10-bit Log test pattern (`0..=1023`) for video grading benchmarks (`S13.1`, `S16.2`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn build_synthetic_10bit_log_frame_samples(
    width: u32,
    height: u32,
    frame_index: u32,
) -> Vec<u16> {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let mut out = Vec::with_capacity(pixel_count * crate::constants::RGB_CHANNELS);
    let frame_offset = u64::from(frame_index) * LOG_SYNTHETIC_FRAME_STRIDE;
    for i in 0..pixel_count {
        let idx = i as u64;
        for step in [
            LOG_SYNTHETIC_R_STEP,
            LOG_SYNTHETIC_G_STEP,
            LOG_SYNTHETIC_B_STEP,
        ] {
            let code = u16::try_from(
                (LOG_SYNTHETIC_MID_GRAY + idx * step + frame_offset) & LOG_10BIT_CODE_MASK,
            )
            .unwrap_or(0);
            out.push(code);
        }
    }
    out
}

/// Decoded tightly packed top-down `RGB8` image frame returned from Rust BMP decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedRgbBmpFrame {
    /// Tightly packed row-major `R, G, B` pixel plane (`width * height * 3` bytes).
    pub rgb_bytes: Vec<u8>,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
}

/// Decodes a 24-bit `BI_RGB`, 32-bit `BI_RGB`, or 32-bit `BI_BITFIELDS` BMP buffer (top-down or
/// bottom-up) into tightly packed top-down `RGB8` pixels in Rust.
///
/// # Errors
///
/// Returns an error string if the BMP header, dimensions, channel masks, or payload are invalid.
#[flutter_rust_bridge::frb(sync)]
pub fn decode_bmp_to_rgb8_frame(bmp_bytes: Vec<u8>) -> Result<DecodedRgbBmpFrame, String> {
    let (rgb_bytes, width, height) =
        img_codecs::decode_bmp_to_rgb8(&bmp_bytes).map_err(|err| err.to_string())?;
    Ok(DecodedRgbBmpFrame {
        rgb_bytes,
        width,
        height,
    })
}

/// Encodes packed top-down `RGB8` pixels into a 24-bit or 32-bit `BI_RGB` BMP container
/// (top-down or bottom-up) in Rust.
///
/// # Errors
///
/// Returns an error string on invalid dimensions, unsupported `bits_per_pixel`, or short input.
#[flutter_rust_bridge::frb(sync)]
pub fn encode_rgb8_to_bmp_with_options(
    rgb_bytes: Vec<u8>,
    width: u32,
    height: u32,
    top_down: bool,
    bits_per_pixel: u16,
) -> Result<Vec<u8>, String> {
    let expected = usize::try_from(width)
        .ok()
        .and_then(|w| usize::try_from(height).ok()?.checked_mul(w))
        .and_then(|n| n.checked_mul(crate::constants::RGB_CHANNELS))
        .ok_or_else(|| "BMP dimensions overflow addressable size".to_owned())?;
    if rgb_bytes.len() < expected {
        return Err(format!(
            "RGB8 buffer too short: got {}, expected {expected}",
            rgb_bytes.len()
        ));
    }
    img_codecs::encode_rgb8_to_bmp_with_options(
        &rgb_bytes[..expected],
        width,
        height,
        top_down,
        bits_per_pixel,
    )
    .map_err(|err| err.to_string())
}

/// Encodes an 8-bit RGB buffer into a 24-bit uncompressed top-down BMP image (`S13.3`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn encode_rgb_to_bmp_bytes(rgb_bytes: Vec<u8>, width: u32, height: u32) -> Vec<u8> {
    let safe_w = width.max(1);
    let safe_h = height.max(1);
    let required = (safe_w as usize)
        .saturating_mul(safe_h as usize)
        .saturating_mul(crate::constants::RGB_CHANNELS);
    if rgb_bytes.len() >= required {
        return crate::scopes::encode_rgb_to_bmp(&rgb_bytes[..required], safe_w, safe_h);
    }
    let mut padded = vec![0_u8; required];
    padded[..rgb_bytes.len()].copy_from_slice(&rgb_bytes);
    crate::scopes::encode_rgb_to_bmp(&padded, safe_w, safe_h)
}

/// Encodes a compact 24-bit uncompressed BMP poster thumbnail (`S7`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn encode_solid_poster_bmp_bytes(width: u32, height: u32, r: u8, g: u8, b: u8) -> Vec<u8> {
    let safe_w = width.max(1);
    let safe_h = height.max(1);
    let mut rgb = Vec::with_capacity(
        (safe_w as usize)
            .saturating_mul(safe_h as usize)
            .saturating_mul(crate::constants::RGB_CHANNELS),
    );
    for y in 0..safe_h {
        for x in 0..safe_w {
            let pr = u8::try_from((u32::from(r) + x + y) % 256).unwrap_or(0);
            let pg = u8::try_from((u32::from(g) + y) % 256).unwrap_or(0);
            let pb = u8::try_from((u32::from(b) + x) % 256).unwrap_or(0);
            rgb.push(pr);
            rgb.push(pg);
            rgb.push(pb);
        }
    }
    crate::scopes::encode_rgb_to_bmp(&rgb, safe_w, safe_h)
}

fn compute_display_srgb_byte_to_scene_linear(byte_val: u8) -> f32 {
    let norm = f32::from(byte_val) / 255.0;
    let rolled = if norm <= SRGB_EOTF_CUT {
        norm / SRGB_EOTF_LINEAR_SLOPE
    } else {
        ((norm + SRGB_EOTF_OFFSET) / SRGB_EOTF_SCALE).powf(SRGB_EOTF_GAMMA)
    };
    rolled / (1.0 - rolled).max(MIN_REINHARD_DENOM)
}

fn display_srgb_byte_to_scene_linear_lut() -> &'static [f32; 256] {
    static LUT: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|idx| {
            compute_display_srgb_byte_to_scene_linear(u8::try_from(idx).unwrap_or(u8::MAX))
        })
    })
}

#[inline]
fn display_srgb_byte_to_scene_linear(byte_val: u8) -> f32 {
    display_srgb_byte_to_scene_linear_lut()[usize::from(byte_val)]
}

fn read_bmp_i32_le(bmp_bytes: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes([
        bmp_bytes[offset],
        bmp_bytes[offset + 1],
        bmp_bytes[offset + 2],
        bmp_bytes[offset + 3],
    ])
}

/// Decodes a 24-bit uncompressed BMP into `[width_u16, height_u16, ...log_frame_10bit]` in
/// 10-bit `ACEScct` AP1 space (`S13.3`), or returns an empty `Vec` if `bmp_bytes` is invalid.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn decode_bmp_to_10bit_log_frame_packed(bmp_bytes: Vec<u8>) -> Vec<u16> {
    if bmp_bytes.len() < BMP_HEADER_BYTES
        || bmp_bytes[0] != BMP_SIGNATURE_B
        || bmp_bytes[1] != BMP_SIGNATURE_M
    {
        return Vec::new();
    }
    let raw_width = read_bmp_i32_le(&bmp_bytes, BMP_WIDTH_OFFSET);
    let raw_height = read_bmp_i32_le(&bmp_bytes, BMP_HEIGHT_OFFSET);
    let bpp = u16::from_le_bytes([bmp_bytes[BMP_BPP_OFFSET], bmp_bytes[BMP_BPP_OFFSET + 1]]);
    if raw_width <= 0 || raw_height == 0 || bpp != BMP_BITS_PER_PIXEL_24 {
        return Vec::new();
    }
    let Ok(width) = usize::try_from(raw_width) else {
        return Vec::new();
    };
    let Ok(height) = usize::try_from(raw_height.unsigned_abs()) else {
        return Vec::new();
    };
    let (Ok(width_u16), Ok(height_u16)) = (u16::try_from(width), u16::try_from(height)) else {
        return Vec::new();
    };
    let is_top_down = raw_height < 0;
    let row_stride = (width * crate::constants::RGB_CHANNELS).next_multiple_of(4);
    let expected_size = BMP_HEADER_BYTES + row_stride * height;
    if bmp_bytes.len() < expected_size {
        return Vec::new();
    }
    let mut linear_srgb = Vec::with_capacity(width * height * crate::constants::RGB_CHANNELS);
    for y in 0..height {
        let file_y = if is_top_down { y } else { height - 1 - y };
        let row_offset = BMP_HEADER_BYTES + file_y * row_stride;
        for x in 0..width {
            let px_offset = row_offset + x * crate::constants::RGB_CHANNELS;
            let b_lin = display_srgb_byte_to_scene_linear(bmp_bytes[px_offset]);
            let g_lin = display_srgb_byte_to_scene_linear(bmp_bytes[px_offset + 1]);
            let r_lin = display_srgb_byte_to_scene_linear(bmp_bytes[px_offset + 2]);
            linear_srgb.push(r_lin);
            linear_srgb.push(g_lin);
            linear_srgb.push(b_lin);
        }
    }
    let encoded = crate::video_pipeline::encode_linear_srgb_to_aces_cct_10bit(&linear_srgb);
    let mut out = Vec::with_capacity(2 + encoded.len());
    out.push(width_u16);
    out.push(height_u16);
    out.extend_from_slice(&encoded);
    out
}

/// Develops a flattened batch of `frame_count` 10-bit Log RGB video frames into a flattened
/// buffer of `frame_count` 8-bit sRGB frames (`S7b`, `S16.2`).
///
/// # Errors
///
/// Returns an error string if dimensions, frame count, or sample values are invalid.
#[flutter_rust_bridge::frb(ignore)]
pub fn develop_log_video_clip_frames_flat(
    frames_flat: Vec<u16>,
    frame_count: u32,
    width: u32,
    height: u32,
    recipe: FilmRecipe,
    source: HardwareLogSource,
    stock_id: Option<FilmStockId>,
) -> Result<Vec<u8>, String> {
    let count = usize::try_from(frame_count).map_err(|e| e.to_string())?;
    let pixel_count = (width as usize).checked_mul(height as usize);
    let samples_per_frame =
        pixel_count.and_then(|px| px.checked_mul(crate::constants::RGB_CHANNELS));
    let total_samples = samples_per_frame.and_then(|spf| spf.checked_mul(count));
    let (Some(pixel_count), Some(samples_per_frame), Some(total_samples)) =
        (pixel_count, samples_per_frame, total_samples)
    else {
        return Err(format!(
            "invalid flattened log frame buffer dimensions: frame_count={frame_count}, {width}x{height}"
        ));
    };
    if count == 0 || samples_per_frame == 0 || frames_flat.len() < total_samples {
        return Err(format!(
            "invalid flattened log frame buffer: len={}, frame_count={frame_count}, {width}x{height}",
            frames_flat.len()
        ));
    }
    if count > crate::video_pipeline::MAX_LOG_CLIP_BATCH_FRAMES {
        return Err(format!(
            "batch frame count {count} exceeds maximum in-memory limit ({} frames)",
            crate::video_pipeline::MAX_LOG_CLIP_BATCH_FRAMES
        ));
    }
    let colr_box =
        build_10bit_mp4_colr_box(source, MIN_LOG_VIDEO_BIT_DEPTH).map_err(|e| e.to_string())?;
    debug_assert_eq!(colr_box.len(), MP4_COLR_NCLX_BOX_LEN);
    let transfer = source.to_log_transfer_kind().map_err(|e| e.to_string())?;
    let sanitized_recipe = sanitize_recipe(recipe);
    let resolved_stock = stock_id.or(sanitized_recipe.film_stock);
    let lut = crate::presets::resolve_active_lut(resolved_stock).map(|l| l.floats);
    let lut_slice = lut.as_deref().map(Vec::as_slice);

    let mut linear_rec2020 = Vec::with_capacity(pixel_count);
    let mut temporal_ae = crate::video_pipeline::VideoTemporalAutoExposure::default();
    let mut out = vec![0_u8; total_samples];
    for (idx, (frame_u16, dst_rgb)) in frames_flat
        .chunks_exact(samples_per_frame)
        .take(count)
        .zip(out.chunks_exact_mut(samples_per_frame))
        .enumerate()
    {
        crate::workload_priority::yield_video_development_if_needed();
        crate::video_pipeline::decode_log_frame_10bit_into_linear_rec2020(
            frame_u16,
            width,
            height,
            transfer,
            &mut linear_rec2020,
        )
        .map_err(|e| e.to_string())?;
        let frame_index = u64::try_from(idx).unwrap_or(0);
        let frame_recipe = if sanitized_recipe.smart_exposure {
            let (smoothed, reading) = temporal_ae.prepare_smoothed_log_video_frame_recipe(
                &linear_rec2020,
                &sanitized_recipe,
                crate::video_pipeline::DEFAULT_VIDEO_FRAME_DT_S,
                frame_index,
            );
            log::trace!(
                "temporal AE flat 10-bit log frame {frame_index}: delta_ev={:+.2} gain={:.3}",
                reading.exposure_delta_ev,
                reading.linear_gain
            );
            smoothed
        } else {
            crate::video_pipeline::prepare_log_video_frame_recipe(&sanitized_recipe, frame_index)
        };
        let execution_backend =
            crate::pipeline::grading::grade_scene_rec2020_plane_into_or_fallback(
                &linear_rec2020,
                dst_rgb,
                (width, height),
                &frame_recipe,
                lut_slice,
                stock_id,
                None,
            );
        log::trace!("developed flat 10-bit log clip frame {frame_index} via {execution_backend}");
    }
    Ok(out)
}

/// Evaluates `recipe` (and optional `stock_id`) through the Rust color-science pipeline on an
/// `N×N×N` sRGB identity lattice and formats a standards-compliant Adobe `.cube` 3D LUT string.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn export_srgb_recipe_cube_lut(
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    dimension: u32,
) -> String {
    crate::native_video_bridge::export_srgb_recipe_cube_lut(&recipe, stock_id, dimension)
}

/// Builds a compact ISO BMFF MP4 container (`ftyp` + `moov` [with optional 10-bit `colr` `nclx`
/// box] + `mdat`) in Rust (`S7`/`S7b`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn build_minimal_mp4_container(
    width: u32,
    height: u32,
    fps: u32,
    duration_ms: u32,
    orientation_degrees: i32,
    colr_box_bytes: Option<Vec<u8>>,
    payload_tag: String,
) -> Vec<u8> {
    crate::video_pipeline::build_minimal_mp4_container_bytes(
        width,
        height,
        fps,
        duration_ms,
        orientation_degrees,
        colr_box_bytes.as_deref(),
        &payload_tag,
    )
}

const fn min_sdr_video_bit_depth() -> u8 {
    8
}

fn escape_video_xmp_attribute(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\0' => {}
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => {}
            other => out.push(other),
        }
    }
    out
}

/// Builds an Adobe XMP sidecar XML document embedding the active `.filmic` recipe JSON,
/// transfer/bit-depth/geometry metadata, and optional ISO-6709 GPS coordinates alongside a
/// recorded SDR or 10-bit Log video clip (`S7b`).
///
/// # Errors
///
/// Returns an error string if `log_source != HardwareLogSource::None` with `bit_depth < 10`,
/// if `bit_depth < 8`, or if `gps` contains out-of-range/non-finite coordinates.
#[flutter_rust_bridge::frb(sync)]
pub fn build_video_recipe_xmp_sidecar_xml(
    recipe_json: String,
    log_source: HardwareLogSource,
    width: u32,
    height: u32,
    fps: u32,
    bit_depth: u8,
    gps: Option<crate::capture::gps::GpsCoordinates>,
) -> Result<String, String> {
    if log_source != HardwareLogSource::None && bit_depth < MIN_LOG_VIDEO_BIT_DEPTH {
        return Err(format!(
            "S7b violation: Log video XMP sidecar requires >= {MIN_LOG_VIDEO_BIT_DEPTH}-bit depth, got {bit_depth}"
        ));
    }
    if bit_depth < min_sdr_video_bit_depth() {
        return Err(format!(
            "Video XMP sidecar requires >= {}-bit depth, got {bit_depth}",
            min_sdr_video_bit_depth()
        ));
    }
    let gps_attr = match gps {
        Some(coords) => {
            coords.validate().map_err(|err| err.to_string())?;
            format!(
                "\n        {}=\"{}\"",
                crate::constants::XMP_ATTR_GPS_ISO6709,
                coords.to_iso6709()
            )
        }
        None => String::new(),
    };
    let escaped_recipe = escape_video_xmp_attribute(&recipe_json);
    Ok(format!(
        concat!(
            "<?xpacket begin=\"\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n",
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n",
            "  <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n",
            "    <rdf:Description rdf:about=\"\"\n",
            "        xmlns:filmic=\"{xmp_ns}\"\n",
            "        filmic:LogSource=\"{log_source}\"\n",
            "        filmic:BitDepth=\"{bit_depth}\"\n",
            "        filmic:Width=\"{width}\"\n",
            "        filmic:Height=\"{height}\"\n",
            "        filmic:Fps=\"{fps}\"\n",
            "        {recipe_attr}=\"{escaped_recipe}\"{gps_attr}/>\n",
            "  </rdf:RDF>\n",
            "</x:xmpmeta>\n",
            "<?xpacket end=\"w\"?>\n"
        ),
        xmp_ns = crate::capture::exif_xmp::FILMIC_XMP_NAMESPACE,
        log_source = log_source.wire_name(),
        bit_depth = bit_depth,
        width = width,
        height = height,
        fps = fps,
        recipe_attr = crate::constants::XMP_ATTR_RECIPE_JSON,
        escaped_recipe = escaped_recipe,
        gps_attr = gps_attr,
    ))
}

#[cfg(test)]
mod tests;
