//! Native develop step for one hardware-decoded video frame (`S7`, `S7b`).
//!
//! Android develops a recorded negative by decoding it with `MediaCodec` and handing every
//! decoded `YUV_420_888` / `P010` image straight to [`develop_decoded_frame_into_planes`], which
//! converts it to upright `RGB8` (delegating 10-bit Log/HLG10 decode to [`yuv_log`] and 8/10-bit
//! SDR decode to safe `wide::f32x8` SIMD), grades it through the film-stock recipe pipeline, and
//! encodes the result directly into the encoder's input planes.

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use wide::f32x8;

use super::{
    RawYuvPlanes, YuvEncodeRequest, YuvSampleFormat, encode_rgb_to_yuv_planes_raw,
    video_scratch::{
        resolve_video_frame_recipe_and_stock_cached, resolve_video_frame_reframe_cached,
    },
    yuv_encode::{
        ResolvedSemiPlanarTarget, resolve_semi_planar_raw_target,
        scatter_semi_planar_frame_into_target,
    },
};
use crate::{
    constants::RGB_CHANNELS,
    pipeline::grading::{
        ensure_compute_pipeline_ready,
        extensions::{has_pregrade_spatial_edits, resolve_stock_and_blended_lut},
        grade_rgb_video_fast_in_place_or_fallback, is_hardware_gpu_device,
        try_get_compute_pipeline,
    },
    presets::FilmStockId,
    recipe::{FilmRecipe, sanitize_recipe},
    video_pipeline::{
        DEFAULT_VIDEO_FRAME_DT_S, LogTransferKind, VideoFrameReframe, VideoTemporalAutoExposure,
        advance_recipe_grain_seed, prepare_smoothed_video_frame_recipe,
    },
    yuv_preview::YuvPlane,
};

mod log_develop;

pub(crate) use log_develop::apply_reframe_bilinear_rec2020_in_place;
#[cfg(test)]
pub(crate) use log_develop::resolve_gpu_p010_chroma;

/// Sample storage of a decoded frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodedSampleBits {
    /// One byte per sample (`YUV_420_888`, `NV12`, `I420`).
    Eight,
    /// Little-endian 16-bit words with the 10 significant bits in the MSBs (`P010`).
    TenInSixteen,
}

impl DecodedSampleBits {
    const fn bytes(self) -> usize {
        match self {
            Self::Eight => 1,
            Self::TenInSixteen => 2,
        }
    }

    /// Largest sample code (`255` or `1023`).
    const fn max_code(self) -> f32 {
        match self {
            Self::Eight => 255.0,
            Self::TenInSixteen => 1023.0,
        }
    }

    const fn to_yuv_log_layout(self) -> yuv_log::YuvBitLayout {
        match self {
            Self::Eight => yuv_log::YuvBitLayout::U8,
            Self::TenInSixteen => yuv_log::YuvBitLayout::P010Le,
        }
    }

    #[inline]
    fn read(self, data: &[u8], idx: usize) -> f32 {
        match self {
            Self::Eight => f32::from(data[idx]),
            Self::TenInSixteen => {
                f32::from(u16::from_le_bytes([data[idx], data[idx + 1]]) >> P010_SAMPLE_SHIFT)
            }
        }
    }
}

/// `Y'CbCr` matrix of a decoded frame (Android `MediaFormat.COLOR_STANDARD_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodedYuvMatrix {
    Bt601,
    Bt709,
    Bt2020,
}

impl DecodedYuvMatrix {
    /// Maps `MediaFormat.KEY_COLOR_STANDARD` (`1` BT.709, `2`/`4` BT.601, `6` BT.2020); unknown
    /// values default to BT.709, the tag every Filmic SDR recording carries.
    #[must_use]
    pub const fn from_android_color_standard(standard: i32) -> Self {
        match standard {
            ANDROID_COLOR_STANDARD_BT601_PAL | ANDROID_COLOR_STANDARD_BT601_NTSC => Self::Bt601,
            ANDROID_COLOR_STANDARD_BT2020 => Self::Bt2020,
            _ => Self::Bt709,
        }
    }

    const fn to_yuv_log_matrix(self) -> yuv_log::YuvColorMatrix {
        match self {
            Self::Bt601 => yuv_log::YuvColorMatrix::Bt601,
            Self::Bt709 => yuv_log::YuvColorMatrix::Bt709,
            Self::Bt2020 => yuv_log::YuvColorMatrix::Bt2020,
        }
    }

    /// `(Kr, Kb)` luma coefficients.
    const fn kr_kb(self) -> (f32, f32) {
        match self {
            Self::Bt601 => (0.299, 0.114),
            Self::Bt709 => (0.2126, 0.0722),
            Self::Bt2020 => (0.2627, 0.0593),
        }
    }
}

/// Electro-optical transfer of a decoded video frame (`MediaFormat.KEY_COLOR_TRANSFER`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DecodedTransfer {
    /// Display-referred SDR (`COLOR_TRANSFER_SDR_VIDEO` / sRGB).
    #[default]
    Sdr,
    /// ITU-R BT.2100 Hybrid Log-Gamma (`COLOR_TRANSFER_HLG = 7`) in BT.2020 primaries.
    Hlg10Bt2020,
}

impl DecodedTransfer {
    /// Maps `MediaFormat.KEY_COLOR_TRANSFER` (`7` = ARIB STD-B67 HLG); all other tags use the
    /// display-referred SDR path.
    #[must_use]
    pub const fn from_android_color_transfer(transfer: i32) -> Self {
        match transfer {
            ANDROID_COLOR_TRANSFER_HLG => Self::Hlg10Bt2020,
            _ => Self::Sdr,
        }
    }

    const fn log_kind(self) -> Option<LogTransferKind> {
        match self {
            Self::Sdr => None,
            Self::Hlg10Bt2020 => Some(LogTransferKind::Hlg10Bt2020),
        }
    }
}

const P010_SAMPLE_SHIFT: u32 = 6;
const ANDROID_COLOR_STANDARD_BT601_PAL: i32 = 2;
const ANDROID_COLOR_STANDARD_BT601_NTSC: i32 = 4;
const ANDROID_COLOR_STANDARD_BT2020: i32 = 6;
const ANDROID_COLOR_TRANSFER_HLG: i32 = 7;

/// Limited ("video") range at 8 bits: luma `16..=235`, chroma `16..=240`.
const LIMITED_LUMA_OFFSET_8BIT: f32 = 16.0;
const LIMITED_LUMA_SPAN_8BIT: f32 = 219.0;
const LIMITED_CHROMA_SPAN_8BIT: f32 = 224.0;
const CHROMA_MID_8BIT: f32 = 128.0;
const BYTE_MAX: f32 = 255.0;
const HALF: f32 = 0.5;

const SIMD_LANES: usize = 8;
const CHROMA_SUBSAMPLE: usize = 2;
const FULL_TURN_DEGREES: u16 = 360;
const QUARTER_TURN_DEGREES: u16 = 90;
const HALF_QUARTER_TURN_DEGREES: u16 = QUARTER_TURN_DEGREES / 2;
const QUARTER_TURN_COUNT: u8 = 4;
const QUARTER_TURN_90_CW: u8 = 1;
const QUARTER_TURN_180_CW: u8 = 2;
const QUARTER_TURN_270_CW: u8 = 3;

/// Geometry, colour tags, and container rotation of one decoded frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodedFrameFormat {
    pub width: u32,
    pub height: u32,
    pub bits: DecodedSampleBits,
    pub matrix: DecodedYuvMatrix,
    pub full_range: bool,
    pub transfer: DecodedTransfer,
    /// Clockwise rotation (`0`, `90`, `180`, `270` degrees from `MediaFormat.KEY_ROTATION`)
    /// needed to orient sensor-coded frames upright before grading and encoding.
    pub rotation_degrees: u16,
}

impl DecodedFrameFormat {
    /// Clockwise quarter turns (`0..4`) snapped from [`Self::rotation_degrees`].
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "snapped quarter turn modulo 4 is in 0..=3"
    )]
    pub const fn quarter_turns_cw(&self) -> u8 {
        let normalized = self.rotation_degrees % FULL_TURN_DEGREES;
        let turns = (normalized + HALF_QUARTER_TURN_DEGREES) / QUARTER_TURN_DEGREES;
        (turns as u8) % QUARTER_TURN_COUNT
    }

    /// Upright `(width, height)` after applying [`Self::rotation_degrees`].
    #[must_use]
    pub const fn upright_dimensions(&self) -> (u32, u32) {
        if self.quarter_turns_cw() % 2 == 1 {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }

    /// Converts this frame descriptor into [`yuv_log::LogYuvFrameSpec`].
    #[must_use]
    pub(super) const fn as_yuv_log_spec(&self) -> yuv_log::LogYuvFrameSpec {
        yuv_log::LogYuvFrameSpec {
            width: self.width,
            height: self.height,
            bits: self.bits.to_yuv_log_layout(),
            matrix: self.matrix.to_yuv_log_matrix(),
            range: if self.full_range {
                yuv_log::YuvRange::Full
            } else {
                yuv_log::YuvRange::Limited
            },
            rotation_degrees: (self.quarter_turns_cw() as i32) * (QUARTER_TURN_DEGREES as i32),
        }
    }
}

/// Affine `Y'CbCr` → `R'G'B'` (`0..=255`) conversion for display-referred SDR frames.
#[derive(Debug, Clone, Copy)]
struct YcbcrToRgb {
    y_offset: f32,
    y_scale: f32,
    c_offset: f32,
    c_scale: f32,
    r_cr: f32,
    g_cb: f32,
    g_cr: f32,
    b_cb: f32,
}

impl YcbcrToRgb {
    fn new(format: &DecodedFrameFormat) -> Self {
        let code_scale = format.bits.max_code() / BYTE_MAX;
        let (y_offset, y_span, c_span) = if format.full_range {
            (0.0, BYTE_MAX, BYTE_MAX)
        } else {
            (
                LIMITED_LUMA_OFFSET_8BIT,
                LIMITED_LUMA_SPAN_8BIT,
                LIMITED_CHROMA_SPAN_8BIT,
            )
        };
        let (kr, kb) = format.matrix.kr_kb();
        let kg = 1.0 - kr - kb;
        Self {
            y_offset: y_offset * code_scale,
            // Normalized to 0..=255 output codes.
            y_scale: BYTE_MAX / (y_span * code_scale),
            c_offset: CHROMA_MID_8BIT * code_scale,
            c_scale: BYTE_MAX / (c_span * code_scale),
            r_cr: 2.0 * (1.0 - kr),
            g_cb: 2.0 * (1.0 - kb) * kb / kg,
            g_cr: 2.0 * (1.0 - kr) * kr / kg,
            b_cb: 2.0 * (1.0 - kb),
        }
    }

    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0.0..=255.0 before the cast"
    )]
    fn convert(&self, y: f32, cb: f32, cr: f32) -> [u8; RGB_CHANNELS] {
        let luma = (y - self.y_offset) * self.y_scale;
        let blue_diff = (cb - self.c_offset) * self.c_scale;
        let red_diff = (cr - self.c_offset) * self.c_scale;
        let to_u8 = |v: f32| (v + HALF).clamp(0.0, BYTE_MAX) as u8;
        [
            to_u8(luma + self.r_cr * red_diff),
            to_u8(luma - self.g_cb * blue_diff - self.g_cr * red_diff),
            to_u8(luma + self.b_cb * blue_diff),
        ]
    }
}

/// Highest byte index read from `plane` for `rows × cols` samples, plus the sample size.
const fn plane_extent(plane: &YuvPlane<'_>, rows: usize, cols: usize, bytes: usize) -> usize {
    (rows - 1) * plane.row_stride + (cols - 1) * plane.pixel_stride + bytes
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0.0..=255.0 before the cast"
)]
fn convert_sdr_row_wide_simd(
    conv: &YcbcrToRgb,
    bits: DecodedSampleBits,
    dims: (usize, usize),
    planes: (&YuvPlane<'_>, &YuvPlane<'_>, &YuvPlane<'_>),
    out_row: &mut [u8],
) -> usize {
    let (width, src_row) = dims;
    let (y, u, v) = planes;
    let luma_base = src_row * y.row_stride;
    let chroma_row = src_row / CHROMA_SUBSAMPLE;
    let u_base = chroma_row * u.row_stride;
    let v_base = chroma_row * v.row_stride;

    let y_off_v = f32x8::splat(conv.y_offset);
    let y_scale_v = f32x8::splat(conv.y_scale);
    let c_off_v = f32x8::splat(conv.c_offset);
    let c_scale_v = f32x8::splat(conv.c_scale);
    let r_cr_v = f32x8::splat(conv.r_cr);
    let green_blue_v = f32x8::splat(conv.g_cb);
    let green_red_v = f32x8::splat(conv.g_cr);
    let b_cb_v = f32x8::splat(conv.b_cb);
    let half_v = f32x8::splat(HALF);
    let zero_v = f32x8::ZERO;
    let max_v = f32x8::splat(BYTE_MAX);

    let (out_pixels, _) = out_row[..width * RGB_CHANNELS].as_chunks_mut::<RGB_CHANNELS>();
    let (out_blocks, _) = out_pixels.as_chunks_mut::<SIMD_LANES>();
    for (blk_idx, out_blk) in out_blocks.iter_mut().enumerate() {
        let col_base = blk_idx * SIMD_LANES;
        let luma_v = f32x8::from(std::array::from_fn(|lane| {
            bits.read(y.data, luma_base + (col_base + lane) * y.pixel_stride)
        }));
        let blue_samples = f32x8::from(std::array::from_fn(|lane| {
            let chroma_col = (col_base + lane) / CHROMA_SUBSAMPLE;
            bits.read(u.data, u_base + chroma_col * u.pixel_stride)
        }));
        let red_samples = f32x8::from(std::array::from_fn(|lane| {
            let chroma_col = (col_base + lane) / CHROMA_SUBSAMPLE;
            bits.read(v.data, v_base + chroma_col * v.pixel_stride)
        }));

        let luma = (luma_v - y_off_v) * y_scale_v;
        let blue_diff = (blue_samples - c_off_v) * c_scale_v;
        let red_diff = (red_samples - c_off_v) * c_scale_v;

        let r_arr = (luma + r_cr_v * red_diff + half_v)
            .max(zero_v)
            .min(max_v)
            .to_array();
        let g_arr = (luma - green_blue_v * blue_diff - green_red_v * red_diff + half_v)
            .max(zero_v)
            .min(max_v)
            .to_array();
        let b_arr = (luma + b_cb_v * blue_diff + half_v)
            .max(zero_v)
            .min(max_v)
            .to_array();
        *out_blk =
            std::array::from_fn(|lane| [r_arr[lane] as u8, g_arr[lane] as u8, b_arr[lane] as u8]);
    }
    out_blocks.len() * SIMD_LANES
}

fn convert_sdr_rows_into(
    y: YuvPlane<'_>,
    u: YuvPlane<'_>,
    v: YuvPlane<'_>,
    format: &DecodedFrameFormat,
    rotate_180: bool,
    dst: &mut [u8],
) {
    let (width, height) = (format.width as usize, format.height as usize);
    let bits = format.bits;
    let row_bytes = width * RGB_CHANNELS;
    let rows = &mut dst[..row_bytes * height];

    let conv = YcbcrToRgb::new(format);
    let convert_row = |(out_idx, out): (usize, &mut [u8])| {
        let row = if rotate_180 {
            height - 1 - out_idx
        } else {
            out_idx
        };
        let done = convert_sdr_row_wide_simd(&conv, bits, (width, row), (&y, &u, &v), out);

        let luma_base = row * y.row_stride;
        let (blue_diff_base, red_diff_base) = ((row / 2) * u.row_stride, (row / 2) * v.row_stride);
        for (offset, px) in out[done * RGB_CHANNELS..]
            .as_chunks_mut::<RGB_CHANNELS>()
            .0
            .iter_mut()
            .enumerate()
        {
            let col = done + offset;
            let chroma_col = col / 2;
            *px = conv.convert(
                bits.read(y.data, luma_base + col * y.pixel_stride),
                bits.read(u.data, blue_diff_base + chroma_col * u.pixel_stride),
                bits.read(v.data, red_diff_base + chroma_col * v.pixel_stride),
            );
        }
        if rotate_180 {
            out.as_chunks_mut::<RGB_CHANNELS>().0.reverse();
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if width.saturating_mul(height) >= crate::cpu_reference::MIN_CPU_PARALLEL_PIXELS {
        rows.par_chunks_mut(row_bytes)
            .enumerate()
            .for_each(convert_row);
        return;
    }
    rows.chunks_mut(row_bytes).enumerate().for_each(convert_row);
}

/// Rotates packed `RGB8` (`src_w × src_h`) by `90°` (`clockwise_90 == true`) or `270°` clockwise
/// into `dst` (`src_h × src_w`).
fn transpose_quarter_turn_rgb8(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    clockwise_90: bool,
    dst: &mut [u8],
) {
    let dst_w = src_h;
    let dst_h = src_w;
    let dst_row_bytes = dst_w * RGB_CHANNELS;
    let (src_pixels, _) = src[..src_w * src_h * RGB_CHANNELS].as_chunks::<RGB_CHANNELS>();
    let write_dst_row = |(dy, out_row): (usize, &mut [u8])| {
        let (out_pixels, _) = out_row.as_chunks_mut::<RGB_CHANNELS>();
        if clockwise_90 {
            let sx = dy;
            for (dx, out_px) in out_pixels.iter_mut().enumerate() {
                let sy = src_h - 1 - dx;
                *out_px = src_pixels[sy * src_w + sx];
            }
        } else {
            let sx = src_w - 1 - dy;
            for (dx, out_px) in out_pixels.iter_mut().enumerate() {
                let sy = dx;
                *out_px = src_pixels[sy * src_w + sx];
            }
        }
    };
    let dst_slice = &mut dst[..dst_row_bytes * dst_h];
    #[cfg(not(target_arch = "wasm32"))]
    if src_w.saturating_mul(src_h) >= crate::cpu_reference::MIN_CPU_PARALLEL_PIXELS {
        dst_slice
            .par_chunks_mut(dst_row_bytes)
            .enumerate()
            .for_each(write_dst_row);
        return;
    }
    dst_slice
        .chunks_mut(dst_row_bytes)
        .enumerate()
        .for_each(write_dst_row);
}

/// Converts a decoded 4:2:0 frame (`y`, `u`, `v`, strides in bytes) into upright packed `RGB8`
/// (`upright_width × upright_height × 3` bytes at the start of `dst`, applying
/// [`DecodedFrameFormat::transfer`] and [`DecodedFrameFormat::rotation_degrees`]).
///
/// Returns `false` without writing when the sizes are zero or a plane / `dst` is too short.
#[must_use]
pub fn decoded_yuv420_to_rgb_into(
    y: YuvPlane<'_>,
    u: YuvPlane<'_>,
    v: YuvPlane<'_>,
    format: &DecodedFrameFormat,
    dst: &mut [u8],
) -> bool {
    if let Some(log_kind) = format.transfer.log_kind() {
        let spec = format.as_yuv_log_spec();
        if format.quarter_turns_cw() % 2 == 1 {
            let mut scratch = std::mem::take(
                &mut *DEVELOP_LOG_SRGB_ROTATE_POOL
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
            let ok = yuv_log::decode_log_yuv420_to_srgb8_with_scratch(
                [y, u, v],
                &spec,
                log_kind,
                dst,
                &mut scratch,
            );
            if scratch.capacity() <= MAX_RETAINED_DEVELOP_RGB_PIXELS {
                *DEVELOP_LOG_SRGB_ROTATE_POOL
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = scratch;
            }
            return ok;
        }
        return yuv_log::decode_log_yuv420_to_srgb8_into([y, u, v], &spec, log_kind, dst);
    }
    let (width, height) = (format.width as usize, format.height as usize);
    let bytes = format.bits.bytes();
    let (chroma_w, chroma_h) = (width.div_ceil(2), height.div_ceil(2));
    let total_bytes = width.saturating_mul(height).saturating_mul(RGB_CHANNELS);
    if width == 0
        || height == 0
        || y.pixel_stride < bytes
        || u.pixel_stride < bytes
        || v.pixel_stride < bytes
        || y.data.len() < plane_extent(&y, height, width, bytes)
        || u.data.len() < plane_extent(&u, chroma_h, chroma_w, bytes)
        || v.data.len() < plane_extent(&v, chroma_h, chroma_w, bytes)
        || dst.len() < total_bytes
    {
        return false;
    }
    match format.quarter_turns_cw() {
        0 => convert_sdr_rows_into(y, u, v, format, false, dst),
        QUARTER_TURN_180_CW => convert_sdr_rows_into(y, u, v, format, true, dst),
        turns @ (QUARTER_TURN_90_CW | QUARTER_TURN_270_CW) => {
            let mut scratch = std::mem::take(
                &mut *DEVELOP_ROTATE_POOL
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
            scratch.resize(total_bytes, 0);
            convert_sdr_rows_into(y, u, v, format, false, &mut scratch);
            transpose_quarter_turn_rgb8(&scratch, width, height, turns == QUARTER_TURN_90_CW, dst);
            if scratch.capacity() <= MAX_RETAINED_DEVELOP_RGB_BYTES {
                *DEVELOP_ROTATE_POOL
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = scratch;
            }
        }
        _ => unreachable!(),
    }
    true
}

/// `RGB8` working buffer reused across the frames of a clip development (separate from the
/// live recording scratch, which the camera thread writes concurrently).
static DEVELOP_RGB_POOL: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

/// Unrotated `RGB8` transpose scratch reused when developing `90°` / `270°` clips.
static DEVELOP_ROTATE_POOL: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

/// Unrotated `[u8; 3]` transpose scratch reused when decoding `90°` / `270°` Log frames to `sRGB8`.
static DEVELOP_LOG_SRGB_ROTATE_POOL: std::sync::Mutex<Vec<[u8; RGB_CHANNELS]>> =
    std::sync::Mutex::new(Vec::new());

/// Largest pooled buffer kept between developments (4K pixel count).
const MAX_RETAINED_DEVELOP_RGB_PIXELS: usize = 3840 * 2160;

/// Largest pooled buffer kept between developments (4K `RGB8`).
const MAX_RETAINED_DEVELOP_RGB_BYTES: usize = MAX_RETAINED_DEVELOP_RGB_PIXELS * RGB_CHANNELS;

/// Developed frames per `FilmicPerfRust` stage-timing line.
const DEVELOP_TIMING_LOG_EVERY: u32 = 60;

/// Running `(frames, [convert, grade, encode] ms)` of the develop stage timings.
static DEVELOP_TIMINGS: std::sync::Mutex<(u32, [f64; 3])> = std::sync::Mutex::new((0, [0.0; 3]));

/// Temporal auto-exposure state for SDR video clip development when `recipe.smart_exposure` is on.
static DEVELOP_SDR_TEMPORAL_AE: std::sync::OnceLock<std::sync::Mutex<VideoTemporalAutoExposure>> =
    std::sync::OnceLock::new();

fn prepare_decoded_sdr_frame_recipe(
    rgb: &[u8],
    (upright_w, upright_h): (u32, u32),
    base_recipe: FilmRecipe,
    frame_index: u64,
) -> FilmRecipe {
    if base_recipe.smart_exposure {
        let ae_mutex = DEVELOP_SDR_TEMPORAL_AE
            .get_or_init(|| std::sync::Mutex::new(VideoTemporalAutoExposure::default()));
        let mut ae = ae_mutex
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if frame_index == 0 {
            ae.reset();
        }
        let result = prepare_smoothed_video_frame_recipe(
            &mut ae,
            rgb,
            upright_w,
            upright_h,
            &base_recipe,
            DEFAULT_VIDEO_FRAME_DT_S,
            frame_index,
        );
        drop(ae);
        match result {
            Ok((smoothed, reading)) => {
                log::trace!(
                    "develop_decoded_frame temporal AE frame {frame_index}: delta_ev={:+.2} gain={:.3}",
                    reading.exposure_delta_ev,
                    reading.linear_gain
                );
                return smoothed;
            }
            Err(err) => {
                log::warn!("develop_decoded_frame temporal AE skipped: {err}");
            }
        }
    }
    let mut prepared = sanitize_recipe(base_recipe).for_rgb_input();
    prepared.log_mode = crate::recipe::SensorLogMode::LinearScene;
    // SDR video frames are already denoised by the camera ISP; skip redundant bilateral
    // denoise so natural sensor micro-texture stays crisp beneath animated film grain.
    prepared.denoise_luma = 0.0;
    prepared.denoise_chroma = 0.0;
    advance_recipe_grain_seed(&mut prepared, frame_index);
    prepared
}

fn record_develop_timings(convert_ms: f64, grade_ms: f64, encode_ms: f64) {
    let mut guard = DEVELOP_TIMINGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (frames, totals) = &mut *guard;
    *frames += 1;
    totals[0] += convert_ms;
    totals[1] += grade_ms;
    totals[2] += encode_ms;
    if *frames >= DEVELOP_TIMING_LOG_EVERY {
        let n = f64::from(*frames);
        crate::perf_trace::write_log(&format!(
            "develop_convert={:.1}ms develop_grade={:.1}ms develop_encode={:.1}ms",
            totals[0] / n,
            totals[1] / n,
            totals[2] / n
        ));
        *guard = (0, [0.0; 3]);
    }
}

/// Number of horizontal pixels interpolated per `wide::f32x8` SIMD vector in bilinear reframing.
const REFRAME_SIMD_LANES: usize = 8;

/// Precomputed per-column bilinear tap offsets and fractional weights shared across every row
/// of a reframed video frame.
struct HorizontalReframeTaps {
    o_lo: Vec<usize>,
    o_hi: Vec<usize>,
    fx: Vec<f32>,
    rem_col: Vec<f32>,
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "video frame width fits inside f32 mantissa and sample x-coords are clamped to 0..width"
)]
fn precompute_horizontal_reframe_taps(
    width: usize,
    x0: f32,
    inv_zoom: f32,
) -> HorizontalReframeTaps {
    let max_col = width - 1;
    let max_x = max_col as f32;
    let mut o_lo = Vec::with_capacity(width);
    let mut o_hi = Vec::with_capacity(width);
    let mut fx_vec = Vec::with_capacity(width);
    let mut rem_col_vec = Vec::with_capacity(width);
    for dx in 0..width {
        let sx = (x0 + ((dx as f32) + HALF) * inv_zoom - HALF).clamp(0.0, max_x);
        let x_lo = (sx.floor() as usize).min(max_col);
        let x_hi = (x_lo + 1).min(max_col);
        let fx = sx - (x_lo as f32);
        o_lo.push(x_lo * RGB_CHANNELS);
        o_hi.push(x_hi * RGB_CHANNELS);
        fx_vec.push(fx);
        rem_col_vec.push(1.0 - fx);
    }
    HorizontalReframeTaps {
        o_lo,
        o_hi,
        fx: fx_vec,
        rem_col: rem_col_vec,
    }
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped bilinear channel outputs lie in 0.0..=255.5"
)]
fn bilinear_channel_simd(
    corners: [[f32; REFRAME_SIMD_LANES]; 4],
    col_weights: [f32x8; 2],
    row_weights: [f32x8; 2],
) -> [u8; REFRAME_SIMD_LANES] {
    let [tl, tr, bl, br] = corners;
    let [fx, rem_col] = col_weights;
    let [fy, rem_row] = row_weights;
    let top = f32x8::from_array(tl).mul_add(rem_col, f32x8::from_array(tr) * fx);
    let bot = f32x8::from_array(bl).mul_add(rem_col, f32x8::from_array(br) * fx);
    let val = top
        .mul_add(rem_row, bot * fy)
        .max(f32x8::ZERO)
        .min(f32x8::splat(BYTE_MAX))
        + f32x8::splat(HALF);
    val.to_array().map(|v| v as u8)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped bilinear scalar tail values lie in 0.0..=255.5"
)]
fn sample_reframe_row_simd(
    row_lo: &[u8],
    row_hi: &[u8],
    taps: &HorizontalReframeTaps,
    (fy, rem_row): (f32, f32),
    dst_row: &mut [u8],
) {
    let width = taps.o_lo.len();
    let row_weights = [f32x8::splat(fy), f32x8::splat(rem_row)];
    let simd_end = width - (width % REFRAME_SIMD_LANES);
    let mut dx = 0;
    while dx < simd_end {
        let mut fx_arr = [0.0_f32; REFRAME_SIMD_LANES];
        let mut rem_col_arr = [0.0_f32; REFRAME_SIMD_LANES];
        fx_arr.copy_from_slice(&taps.fx[dx..dx + REFRAME_SIMD_LANES]);
        rem_col_arr.copy_from_slice(&taps.rem_col[dx..dx + REFRAME_SIMD_LANES]);
        let col_weights = [f32x8::from_array(fx_arr), f32x8::from_array(rem_col_arr)];

        let mut tl = [[0.0_f32; REFRAME_SIMD_LANES]; RGB_CHANNELS];
        let mut tr = [[0.0_f32; REFRAME_SIMD_LANES]; RGB_CHANNELS];
        let mut bl = [[0.0_f32; REFRAME_SIMD_LANES]; RGB_CHANNELS];
        let mut br = [[0.0_f32; REFRAME_SIMD_LANES]; RGB_CHANNELS];
        for lane in 0..REFRAME_SIMD_LANES {
            let o_lo = taps.o_lo[dx + lane];
            let o_hi = taps.o_hi[dx + lane];
            for ch in 0..RGB_CHANNELS {
                tl[ch][lane] = f32::from(row_lo[o_lo + ch]);
                tr[ch][lane] = f32::from(row_lo[o_hi + ch]);
                bl[ch][lane] = f32::from(row_hi[o_lo + ch]);
                br[ch][lane] = f32::from(row_hi[o_hi + ch]);
            }
        }
        let r_out = bilinear_channel_simd([tl[0], tr[0], bl[0], br[0]], col_weights, row_weights);
        let g_out = bilinear_channel_simd([tl[1], tr[1], bl[1], br[1]], col_weights, row_weights);
        let b_out = bilinear_channel_simd([tl[2], tr[2], bl[2], br[2]], col_weights, row_weights);
        for lane in 0..REFRAME_SIMD_LANES {
            let out_o = (dx + lane) * RGB_CHANNELS;
            dst_row[out_o] = r_out[lane];
            dst_row[out_o + 1] = g_out[lane];
            dst_row[out_o + 2] = b_out[lane];
        }
        dx += REFRAME_SIMD_LANES;
    }

    while dx < width {
        let o_lo = taps.o_lo[dx];
        let o_hi = taps.o_hi[dx];
        let fx = taps.fx[dx];
        let rem_col = taps.rem_col[dx];
        let out_o = dx * RGB_CHANNELS;
        for ch in 0..RGB_CHANNELS {
            let top =
                f32::from(row_lo[o_lo + ch]).mul_add(rem_col, f32::from(row_lo[o_hi + ch]) * fx);
            let bot =
                f32::from(row_hi[o_lo + ch]).mul_add(rem_col, f32::from(row_hi[o_hi + ch]) * fx);
            let val = top.mul_add(rem_row, bot * fy).clamp(0.0, BYTE_MAX);
            dst_row[out_o + ch] = (val + HALF) as u8;
        }
        dx += 1;
    }
}

/// Applies a subpixel bilinear crop & pan [`VideoFrameReframe`] in place over an upright `RGB8`
/// buffer using precomputed horizontal taps and 8-wide `wide::f32x8` SIMD, reusing
/// `DEVELOP_ROTATE_POOL` as scratch so zero heap allocation occurs after frame 0.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "video frame dimensions fit well inside f32 mantissa; sample coords are clamped to 0..width/height"
)]
pub(crate) fn apply_reframe_bilinear_rgb8_in_place(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    reframe: VideoFrameReframe,
) {
    let clean = reframe.sanitized();
    if width <= 1 || height <= 1 || clean.is_identity() {
        return;
    }
    let w = width as usize;
    let h = height as usize;
    let row_bytes = w.saturating_mul(RGB_CHANNELS);
    let required = row_bytes.saturating_mul(h);
    if rgb.len() < required {
        return;
    }
    let mut src = std::mem::take(
        &mut *DEVELOP_ROTATE_POOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    src.resize(required, 0);
    src[..required].copy_from_slice(&rgb[..required]);

    let w_f = width as f32;
    let h_f = height as f32;
    let inv_zoom = 1.0 / clean.crop_zoom;
    let win_w = w_f * inv_zoom;
    let win_h = h_f * inv_zoom;
    let x0 = HALF * (w_f - win_w) * (1.0 + clean.pan_x);
    let y0 = HALF * (h_f - win_h) * (1.0 + clean.pan_y);
    let max_y = (h - 1) as f32;
    let max_row = h - 1;
    let taps = precompute_horizontal_reframe_taps(w, x0, inv_zoom);

    let sample_row = |dy: usize, dst_row: &mut [u8]| {
        let sy = (y0 + ((dy as f32) + HALF) * inv_zoom - HALF).clamp(0.0, max_y);
        let y_lo = (sy.floor() as usize).min(max_row);
        let y_hi = (y_lo + 1).min(max_row);
        let fy = sy - (y_lo as f32);
        let rem_row = 1.0 - fy;
        let row_lo = &src[y_lo * row_bytes..(y_lo + 1) * row_bytes];
        let row_hi = &src[y_hi * row_bytes..(y_hi + 1) * row_bytes];
        sample_reframe_row_simd(row_lo, row_hi, &taps, (fy, rem_row), dst_row);
    };

    if should_reframe_parallel(w.saturating_mul(h)) {
        #[cfg(not(target_arch = "wasm32"))]
        rgb[..required]
            .par_chunks_exact_mut(row_bytes)
            .enumerate()
            .for_each(|(dy, dst_row)| sample_row(dy, dst_row));
    } else {
        for (dy, dst_row) in rgb[..required].chunks_exact_mut(row_bytes).enumerate() {
            sample_row(dy, dst_row);
        }
    }

    if src.capacity() <= MAX_RETAINED_DEVELOP_RGB_BYTES {
        *DEVELOP_ROTATE_POOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = src;
    }
}

#[inline]
#[cfg(not(target_arch = "wasm32"))]
pub(super) const fn should_reframe_parallel(pixels: usize) -> bool {
    pixels >= crate::cpu_reference::MIN_CPU_PARALLEL_PIXELS
}

#[inline]
#[cfg(target_arch = "wasm32")]
pub(super) const fn should_reframe_parallel(_pixels: usize) -> bool {
    false
}

/// Single-submission hardware-GPU SDR grade + `NV12`/`NV21` encode directly into `target`.
///
/// # Safety
/// `target` must point to live, exclusively writable, disjoint encoder `Y` and `UV`/`VU` planes.
unsafe fn try_grade_sdr_rgb_into_nv12_gpu(
    rgb: &[u8],
    src_dims: (u32, u32),
    dst_dims: (u32, u32),
    frame_recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    frame_index: u64,
    target: ResolvedSemiPlanarTarget,
) -> bool {
    if has_pregrade_spatial_edits(frame_recipe) || frame_recipe.has_active_local_mask_overlays() {
        return false;
    }
    ensure_compute_pipeline_ready();
    let Some((pipeline, backend_name)) = try_get_compute_pipeline() else {
        return false;
    };
    if !is_hardware_gpu_device(pipeline.device()) {
        return false;
    }
    let mut effective_recipe = frame_recipe.for_rgb_input();
    let (_resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, None);
    match pipeline.grade_rgb_video_fast_to_nv12(
        rgb,
        crate::gpu_compute_pipeline::RgbVideoNv12Target {
            src_dims,
            dst_dims,
            swap_chroma_uv: target.swap_chroma_uv,
        },
        &effective_recipe,
        resolved_lut.as_slice(),
        |nv12_bytes| {
            // SAFETY: Upheld by the caller per this function's contract.
            unsafe { scatter_semi_planar_frame_into_target(nv12_bytes, target) };
        },
    ) {
        Ok(()) => {
            log::trace!("developed MediaCodec SDR frame {frame_index} to NV12 on {backend_name}");
            true
        }
        Err(err) => {
            log::debug!("chained GPU grade_rgb_video_fast_to_nv12 fallback: {err}");
            false
        }
    }
}

/// Converts a decoded SDR `Y'CbCr 4:2:0` frame into upright `rgb` and runs film grading (chaining
/// directly into `nv12_target` on GPU when available), returning `(convert_ms, grade_ms, fused)`.
///
/// # Safety
/// If `nv12_target` is `Some`, its raw plane pointers must remain valid for writes for this call.
unsafe fn convert_and_grade_sdr_frame(
    src_planes: [YuvPlane<'_>; 3],
    format: &DecodedFrameFormat,
    recipe_json: &str,
    stock_name: Option<&str>,
    frame_index: u64,
    (dst_dims, nv12_target): ((u32, u32), Option<ResolvedSemiPlanarTarget>),
    rgb: &mut [u8],
) -> Option<(f64, f64, bool)> {
    let [y, u, v] = src_planes;
    let (upright_w, upright_h) = format.upright_dimensions();
    let start = std::time::Instant::now();
    if !decoded_yuv420_to_rgb_into(y, u, v, format, rgb) {
        return None;
    }
    let mut converted_at = std::time::Instant::now();
    let (base_recipe, stock_id) =
        resolve_video_frame_recipe_and_stock_cached(recipe_json, stock_name, frame_index);
    let reframe = resolve_video_frame_reframe_cached(recipe_json, stock_name, frame_index);
    if !reframe.is_identity() {
        apply_reframe_bilinear_rgb8_in_place(rgb, upright_w, upright_h, reframe);
        converted_at = std::time::Instant::now();
    }
    let frame_recipe =
        prepare_decoded_sdr_frame_recipe(rgb, (upright_w, upright_h), base_recipe, frame_index);
    let fused_nv12 = nv12_target.is_some_and(|target| {
        // SAFETY: Upheld by the caller per this function's contract.
        unsafe {
            try_grade_sdr_rgb_into_nv12_gpu(
                rgb,
                (upright_w, upright_h),
                dst_dims,
                &frame_recipe,
                stock_id,
                frame_index,
                target,
            )
        }
    });
    if !fused_nv12 {
        let backend = grade_rgb_video_fast_in_place_or_fallback(
            rgb,
            upright_w,
            upright_h,
            &frame_recipe,
            None,
            stock_id,
        );
        log::trace!("developed MediaCodec SDR frame {frame_index} via {backend}");
    }
    let convert_ms = (converted_at - start).as_secs_f64() * 1e3;
    let grade_ms = converted_at.elapsed().as_secs_f64() * 1e3;
    Some((convert_ms, grade_ms, fused_nv12))
}

/// Develops one decoded frame end to end: `Y'CbCr` → upright `RGB8`, film-stock grading of
/// `recipe_json` / `stock_name` (frame `frame_index` seeds the grain), and encoding into the
/// encoder's input `planes` at `dst_spec` (`(dst_width, dst_height, out_format)`).
///
/// # Safety
/// Each plane's `ptr` must be valid for writes within `0..len` for the duration of this call.
#[must_use]
pub unsafe fn develop_decoded_frame_into_planes(
    src_planes: [YuvPlane<'_>; 3],
    format: &DecodedFrameFormat,
    recipe_json: &str,
    stock_name: Option<&str>,
    frame_index: u64,
    dst_spec: (u32, u32, YuvSampleFormat),
    planes: RawYuvPlanes,
) -> bool {
    let [y, u, v] = src_planes;
    let (dst_width, dst_height, out_format) = dst_spec;
    let (upright_w, upright_h) = format.upright_dimensions();
    let required = (upright_w as usize)
        .saturating_mul(upright_h as usize)
        .saturating_mul(RGB_CHANNELS);
    crate::workload_priority::yield_video_development_if_needed();
    let nv12_target = (out_format == YuvSampleFormat::Sdr8)
        .then(|| resolve_semi_planar_raw_target((dst_width, dst_height), out_format, planes))
        .flatten();
    if let (Some(log_kind), Some(target)) = (format.transfer.log_kind(), nv12_target) {
        // SAFETY: `target` was validated against caller-upheld `planes`.
        if let Some(gpu_ms) = unsafe {
            log_develop::try_develop_log_frame_into_nv12_gpu(
                [y, u, v],
                format,
                log_kind,
                recipe_json,
                stock_name,
                frame_index,
                target,
            )
        } {
            record_develop_timings(0.0, gpu_ms, 0.0);
            return true;
        }
    }
    let mut rgb = std::mem::take(
        &mut *DEVELOP_RGB_POOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    rgb.resize(required, 0);
    let stage_timings = if let Some(log_kind) = format.transfer.log_kind() {
        log_develop::convert_and_grade_log_frame_into_rgb(
            [y, u, v],
            format,
            log_kind,
            recipe_json,
            stock_name,
            frame_index,
            &mut rgb,
        )
        .map(|(convert_ms, grade_ms)| (convert_ms, grade_ms, false))
    } else {
        // SAFETY: `nv12_target` was validated against caller-upheld `planes`.
        unsafe {
            convert_and_grade_sdr_frame(
                [y, u, v],
                format,
                recipe_json,
                stock_name,
                frame_index,
                ((dst_width, dst_height), nv12_target),
                &mut rgb[..required],
            )
        }
    };
    let ok = if let Some((convert_ms, grade_ms, fused_nv12_done)) = stage_timings {
        if fused_nv12_done {
            record_develop_timings(convert_ms, grade_ms, 0.0);
            true
        } else {
            let request = YuvEncodeRequest {
                rgb: &rgb,
                src_width: upright_w,
                src_height: upright_h,
                dst_width,
                dst_height,
                format: out_format,
            };
            let encode_start = std::time::Instant::now();
            // SAFETY: Upheld by the caller per this function's contract.
            let encoded = unsafe { encode_rgb_to_yuv_planes_raw(&request, planes) };
            record_develop_timings(
                convert_ms,
                grade_ms,
                encode_start.elapsed().as_secs_f64() * 1e3,
            );
            encoded
        }
    } else {
        false
    };
    if rgb.capacity() <= MAX_RETAINED_DEVELOP_RGB_BYTES {
        *DEVELOP_RGB_POOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = rgb;
    }
    ok
}

#[cfg(test)]
mod tests;
