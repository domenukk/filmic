//! Cross-platform native video, LUT, and pixel conversion bridge (`S7`, `S7b`, `S16.3`, `S20.12`).
//!
//! Centralizes all per-pixel video grading, Log decoding (`ACEScct` / `HLG10`), test pattern
//! synthesis, `RGB8` ↔ `YUV_420_888` / `P010` plane packing, `ARGB`/`RGBA` → `RGB8` unpacking,
//! 24-bit BMP encoding, and sRGB `.cube` 3D LUT export in Rust so Android (JNI), iOS/macOS
//! (C-ABI), WebGPU (`wasm32`), and Dart (FRB) share one unified GPU (`frame_transform.tmpl.wgsl`)
//! + CPU (`rayon` / `wasm32`) implementation with zero pixel loops outside Rust.

use std::sync::OnceLock;

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use crate::{
    constants::{
        AWB_SHIFT_KELVIN_MAX, AWB_SHIFT_KELVIN_MIN, AWB_SHIFT_TINT_MAX, AWB_SHIFT_TINT_MIN,
        RGB_CHANNELS, RGBA_CHANNELS, SRGB_GAMMA_OFFSET, SRGB_GAMMA_SCALE, SRGB_LINEAR_SLOPE,
        U8_MODULUS,
    },
    pipeline::grading::{is_hardware_gpu_device, try_get_compute_pipeline},
    recipe::FilmRecipe,
};

pub mod c_abi;
pub mod container;
pub mod decoded_frame;
pub mod develop_session;
pub mod video_grade;
pub mod video_scratch;
pub mod yuv_encode;

pub use c_abi::*;
pub use container::*;
pub use decoded_frame::*;
pub use video_grade::*;
pub use video_scratch::*;
pub use yuv_encode::*;

pub(crate) const BYTE_MAX_F32: f32 = 255.0;
pub(crate) const INV_BYTE_MAX_F32: f32 = 1.0 / 255.0;
const MIDPOINT_HALF: f32 = 0.5;
const SRGB_NONLINEAR_CUT: f32 = 0.04045;
const SRGB_GAMMA: f32 = 2.4;
pub(crate) const MIN_CUBE_DIM: u32 = 2;
pub(crate) const MAX_CUBE_DIM: u32 = 65;

// Academy S-2016-001 ACEScct transfer constants
const ACESCCT_CUT_LOG: f32 = 0.155_251_14;
const ACESCCT_A: f32 = 10.540_237;
const ACESCCT_B: f32 = 0.072_905_53;
const ACESCCT_SLOPE: f32 = 9.72;
const ACESCCT_OFFSET: f32 = 17.52;
const ACESCCT_MAX_LOG: f32 = 1.467_996_5;
const ACESCCT_TOE_MAX: f32 = 65_504.0;

// ITU-R BT.2100 HLG transfer constants
const HLG_A: f32 = 0.178_832_77;
const HLG_B: f32 = 0.284_668_92;
const HLG_C: f32 = 0.559_910_7;
const HLG_CUT: f32 = 0.5;
const HLG_LOW_DIVISOR: f32 = 3.0;
const HLG_LINEAR_SCALE: f32 = 0.083_333_336;

// White-balance & silver-halide grain constants
pub(super) const WARMTH_CHANNEL_GAIN_SCALE: f32 = 0.18;
pub(super) const TINT_GREEN_GAIN_SCALE: f32 = 0.12;
pub(super) const MIN_WB_CHANNEL_GAIN: f32 = 0.1;
pub(super) const GRAIN_PARABOLIC_SCALE: f32 = 4.0;
pub(super) const GRAIN_AMPLITUDE_SCALE: f32 = 0.035;
pub(super) const GRAIN_DYE_DISPERSION_R: f32 = 1.02;
pub(super) const GRAIN_DYE_DISPERSION_G: f32 = 1.00;
pub(super) const GRAIN_DYE_DISPERSION_B: f32 = 0.98;

// Synthetic scene gradient constants
const SYNTH_R_BASE: f32 = 44.0;
const SYNTH_R_SPAN: f32 = 180.0;
const SYNTH_G_BASE: f32 = 38.0;
const SYNTH_G_SPAN: f32 = 168.0;
const SYNTH_B_BASE: f32 = 32.0;
const SYNTH_B_U_WEIGHT: f32 = 0.5;
const SYNTH_B_SPAN: f32 = 150.0;

// Structured 8-bar test pattern constants
const PATTERN_BAR_COUNT: u32 = 8;
const PATTERN_BAR_INDEX_MAX: u32 = 7;
const PATTERN_BASE_CODE: u32 = 36;
const PATTERN_CHROMA_SPAN: u32 = 184;
const PATTERN_LUMA_WEIGHT_NUM: u32 = 3;
const PATTERN_CHROMA_WEIGHT_NUM: u32 = 2;
const PATTERN_MIX_DENOM: u32 = 5;
const PATTERN_BIT_R: u32 = 4;
const PATTERN_BIT_G: u32 = 2;
const PATTERN_BIT_B: u32 = 1;
const BYTE_MAX_U32: u32 = 255;
const BYTE_MAX_U8: u8 = 255;

pub(super) const DEFAULT_TEMPERATURE_KELVIN: f32 = 5500.0;
const MIN_TEMPERATURE_KELVIN: f32 = 2000.0;
const MAX_TEMPERATURE_KELVIN: f32 = 12_000.0;
pub(super) const KELVIN_WARMTH_DIVISOR: f32 = 6500.0;
pub(super) const TINT_NORMALIZE_DIVISOR: f32 = 100.0;
const EXPOSURE_EV_MIN: f32 = -4.0;
const EXPOSURE_EV_MAX: f32 = 4.0;
const CONTRAST_MIN: f32 = 0.5;
const CONTRAST_MAX: f32 = 2.0;
pub(super) const SIGNED_UNIT_MIN: f32 = -1.0;
pub(super) const SIGNED_UNIT_MAX: f32 = 1.0;
const UNIT_MIN: f32 = 0.0;
const UNIT_MAX: f32 = 1.0;
const RAW_TINT_MIN: f32 = -100.0;
const RAW_TINT_MAX: f32 = 100.0;
const SATURATION_MAX: f32 = 2.5;
const SHADOW_LIFT_MIN: f32 = -0.2;
const SHADOW_LIFT_MAX: f32 = 0.2;
const DEFAULT_CONTRAST: f32 = 1.04;
const DEFAULT_SATURATION: f32 = 1.05;
const DEFAULT_HIGHLIGHT_ROLLOFF: f32 = 0.06;
const DEFAULT_GRAIN_AMOUNT: f32 = 0.04;

/// Number of packed scalar fields in [`NativeVideoGradeParams::to_floats`].
pub const VIDEO_GRADE_PARAM_COUNT: usize = 8;

#[cfg(not(target_arch = "wasm32"))]
const UNPACK_PAR_MIN_LEN: usize = 4096;
const ARGB_R_SHIFT: u32 = 16;
const ARGB_G_SHIFT: u32 = 8;
const BYTE_MASK_U32: u32 = 0xFF;

/// Grading parameters passed from platform video recorders into [`grade_rgb_frame_in_place`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NativeVideoGradeParams {
    pub exposure_ev: f32,
    pub contrast: f32,
    pub warmth: f32,
    pub tint: f32,
    pub saturation: f32,
    pub highlight_rolloff: f32,
    pub shadow_lift: f32,
    pub grain_amount: f32,
}

impl Default for NativeVideoGradeParams {
    fn default() -> Self {
        Self {
            exposure_ev: UNIT_MIN,
            contrast: DEFAULT_CONTRAST,
            warmth: UNIT_MIN,
            tint: UNIT_MIN,
            saturation: DEFAULT_SATURATION,
            highlight_rolloff: DEFAULT_HIGHLIGHT_ROLLOFF,
            shadow_lift: UNIT_MIN,
            grain_amount: DEFAULT_GRAIN_AMOUNT,
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum JsonFloatOrString {
    Float(f32),
    Text(String),
}

impl JsonFloatOrString {
    fn into_finite_f32(self) -> Option<f32> {
        let value = match self {
            Self::Float(v) => v,
            Self::Text(s) => match s.parse::<f32>() {
                Ok(v) => v,
                Err(err) => {
                    log::debug!("NativeVideoGradeParams: ignoring non-f32 string {s:?}: {err}");
                    return None;
                }
            },
        };
        value.is_finite().then_some(value)
    }

    fn resolve(primary: Option<Self>, fallback: Option<Self>, default_val: f32) -> f32 {
        primary
            .and_then(Self::into_finite_f32)
            .or_else(|| fallback.and_then(Self::into_finite_f32))
            .unwrap_or(default_val)
    }
}

#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct RawVideoGradeRecipeJson {
    smart_awb: Option<bool>,
    awb_shift_kelvin: Option<JsonFloatOrString>,
    awb_shift_tint: Option<JsonFloatOrString>,
    exposure_compensation: Option<JsonFloatOrString>,
    exposure: Option<JsonFloatOrString>,
    contrast: Option<JsonFloatOrString>,
    warmth: Option<JsonFloatOrString>,
    temperature: Option<JsonFloatOrString>,
    tint: Option<JsonFloatOrString>,
    saturation: Option<JsonFloatOrString>,
    highlight_rolloff: Option<JsonFloatOrString>,
    shadow_lift: Option<JsonFloatOrString>,
    grain_amount: Option<JsonFloatOrString>,
    grain: Option<JsonFloatOrString>,
}

impl NativeVideoGradeParams {
    /// Derives [`NativeVideoGradeParams`] directly from a [`FilmRecipe`], resolving
    /// [`FilmRecipe::effective_temperature_k`] and [`FilmRecipe::effective_tint`].
    #[must_use]
    pub fn from_recipe(recipe: &FilmRecipe) -> Self {
        let kelvin = recipe.effective_temperature_k();
        let raw_tint = recipe.effective_tint();
        Self {
            exposure_ev: recipe
                .exposure_compensation
                .clamp(EXPOSURE_EV_MIN, EXPOSURE_EV_MAX),
            contrast: recipe.contrast.clamp(CONTRAST_MIN, CONTRAST_MAX),
            warmth: ((kelvin - DEFAULT_TEMPERATURE_KELVIN) / KELVIN_WARMTH_DIVISOR)
                .clamp(SIGNED_UNIT_MIN, SIGNED_UNIT_MAX),
            tint: (raw_tint / TINT_NORMALIZE_DIVISOR).clamp(SIGNED_UNIT_MIN, SIGNED_UNIT_MAX),
            saturation: recipe.saturation.clamp(UNIT_MIN, SATURATION_MAX),
            highlight_rolloff: recipe.highlight_rolloff.clamp(UNIT_MIN, UNIT_MAX),
            shadow_lift: recipe.shadow_lift.clamp(SHADOW_LIFT_MIN, SHADOW_LIFT_MAX),
            grain_amount: recipe.grain_amount.clamp(UNIT_MIN, UNIT_MAX),
        }
    }

    /// Parses and clamps [`NativeVideoGradeParams`] from a JSON string (`recipe_json`) in Rust,
    /// shared across Android, iOS, macOS, Windows, and Linux.
    #[must_use]
    pub fn from_recipe_json(recipe_json: &str) -> Self {
        let def = Self::default();
        let trimmed = recipe_json.trim();
        if trimmed.is_empty() {
            return def;
        }
        let parsed: RawVideoGradeRecipeJson = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(err) => {
                log::debug!("NativeVideoGradeParams: failed to parse recipe JSON: {err}");
                return def;
            }
        };
        let exposure_ev = JsonFloatOrString::resolve(
            parsed.exposure_compensation,
            parsed.exposure,
            def.exposure_ev,
        )
        .clamp(EXPOSURE_EV_MIN, EXPOSURE_EV_MAX);
        let contrast = JsonFloatOrString::resolve(parsed.contrast, None, def.contrast)
            .clamp(CONTRAST_MIN, CONTRAST_MAX);
        let use_smart_awb_shifts = parsed.smart_awb == Some(true);
        let warmth = if let Some(explicit_warmth) =
            parsed.warmth.and_then(JsonFloatOrString::into_finite_f32)
        {
            explicit_warmth.clamp(SIGNED_UNIT_MIN, SIGNED_UNIT_MAX)
        } else {
            let kelvin = if use_smart_awb_shifts {
                let shift = JsonFloatOrString::resolve(parsed.awb_shift_kelvin, None, 0.0)
                    .clamp(AWB_SHIFT_KELVIN_MIN, AWB_SHIFT_KELVIN_MAX);
                (DEFAULT_TEMPERATURE_KELVIN + shift)
                    .clamp(MIN_TEMPERATURE_KELVIN, MAX_TEMPERATURE_KELVIN)
            } else {
                JsonFloatOrString::resolve(parsed.temperature, None, DEFAULT_TEMPERATURE_KELVIN)
                    .clamp(MIN_TEMPERATURE_KELVIN, MAX_TEMPERATURE_KELVIN)
            };
            ((kelvin - DEFAULT_TEMPERATURE_KELVIN) / KELVIN_WARMTH_DIVISOR)
                .clamp(SIGNED_UNIT_MIN, SIGNED_UNIT_MAX)
        };
        let raw_tint = if use_smart_awb_shifts {
            JsonFloatOrString::resolve(parsed.awb_shift_tint, None, 0.0)
                .clamp(AWB_SHIFT_TINT_MIN, AWB_SHIFT_TINT_MAX)
        } else {
            JsonFloatOrString::resolve(parsed.tint, None, def.tint)
                .clamp(RAW_TINT_MIN, RAW_TINT_MAX)
        };
        let tint = (raw_tint / TINT_NORMALIZE_DIVISOR).clamp(SIGNED_UNIT_MIN, SIGNED_UNIT_MAX);
        let saturation = JsonFloatOrString::resolve(parsed.saturation, None, def.saturation)
            .clamp(UNIT_MIN, SATURATION_MAX);
        let highlight_rolloff =
            JsonFloatOrString::resolve(parsed.highlight_rolloff, None, def.highlight_rolloff)
                .clamp(UNIT_MIN, UNIT_MAX);
        let shadow_lift = JsonFloatOrString::resolve(parsed.shadow_lift, None, def.shadow_lift)
            .clamp(SHADOW_LIFT_MIN, SHADOW_LIFT_MAX);
        let grain_amount =
            JsonFloatOrString::resolve(parsed.grain_amount, parsed.grain, def.grain_amount)
                .clamp(UNIT_MIN, UNIT_MAX);

        Self {
            exposure_ev,
            contrast,
            warmth,
            tint,
            saturation,
            highlight_rolloff,
            shadow_lift,
            grain_amount,
        }
    }

    /// Packs the 8 grading parameters into a fixed `[f32; VIDEO_GRADE_PARAM_COUNT]` array for FFI transport.
    #[must_use]
    pub const fn to_floats(self) -> [f32; VIDEO_GRADE_PARAM_COUNT] {
        [
            self.exposure_ev,
            self.contrast,
            self.warmth,
            self.tint,
            self.saturation,
            self.highlight_rolloff,
            self.shadow_lift,
            self.grain_amount,
        ]
    }
}

#[inline]
pub(super) fn for_each_row_mut<F>(buf: &mut [u8], row_bytes: usize, f: F)
where
    F: Fn(usize, &mut [u8]) + Sync + Send,
{
    #[cfg(not(target_arch = "wasm32"))]
    {
        buf.par_chunks_mut(row_bytes)
            .enumerate()
            .for_each(|(y, row)| f(y, row));
    }
    #[cfg(target_arch = "wasm32")]
    {
        for (y, row) in buf.chunks_mut(row_bytes).enumerate() {
            f(y, row);
        }
    }
}

/// Generates a structured 8-bar color + luma gradient RGB test pattern (`width * height * 3`),
/// executing on the GPU (`OP_TEST_PATTERN_RGB`) when a hardware GPU is active or falling back to CPU.
#[must_use]
pub fn build_structured_test_pattern_rgb(width: u32, height: u32) -> Vec<u8> {
    if let Some((pipeline, _)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
        && let Ok(out) = pipeline.gpu_build_structured_test_pattern_rgb(width, height)
    {
        return out;
    }
    build_structured_test_pattern_rgb_cpu(width, height)
}

#[inline]
fn pattern_bar_channel(bar_bits: u32, bit_mask: u32, luma_ramp: u32) -> u8 {
    let bar_code = if (bar_bits & bit_mask) != 0 {
        PATTERN_BASE_CODE + PATTERN_CHROMA_SPAN
    } else {
        PATTERN_BASE_CODE
    };
    u8::try_from(
        ((bar_code * PATTERN_CHROMA_WEIGHT_NUM + luma_ramp * PATTERN_LUMA_WEIGHT_NUM)
            / PATTERN_MIX_DENOM)
            .min(BYTE_MAX_U32),
    )
    .unwrap_or(BYTE_MAX_U8)
}

/// CPU implementation of [`build_structured_test_pattern_rgb`].
#[must_use]
pub fn build_structured_test_pattern_rgb_cpu(width: u32, height: u32) -> Vec<u8> {
    let safe_w = width.max(1);
    let safe_h = height.max(1);
    let row_bytes = (safe_w as usize) * RGB_CHANNELS;
    let mut out = vec![0_u8; row_bytes * (safe_h as usize)];
    let denom_h = (safe_h.saturating_sub(1)).max(1);

    for_each_row_mut(&mut out, row_bytes, |y_usize, row| {
        let y = u32::try_from(y_usize).unwrap_or(0);
        let luma_ramp = (y * BYTE_MAX_U32) / denom_h;
        for x in 0..safe_w {
            let bar_index = ((x * PATTERN_BAR_COUNT) / safe_w).min(PATTERN_BAR_INDEX_MAX);
            let bar_bits = PATTERN_BAR_INDEX_MAX - bar_index;
            let idx = (x as usize) * RGB_CHANNELS;
            row[idx] = pattern_bar_channel(bar_bits, PATTERN_BIT_R, luma_ramp);
            row[idx + 1] = pattern_bar_channel(bar_bits, PATTERN_BIT_G, luma_ramp);
            row[idx + 2] = pattern_bar_channel(bar_bits, PATTERN_BIT_B, luma_ramp);
        }
    });
    out
}

/// Fills `out_rgb` (`width * height * 3`) with a smooth synthetic scene gradient on the GPU
/// (`OP_SYNTHETIC_SCENE_RGB`) when a hardware GPU is active, or in parallel on the CPU.
#[must_use]
pub fn fill_synthetic_scene_rgb(out_rgb: &mut [u8], width: u32, height: u32) -> bool {
    let safe_w = width.max(1);
    let safe_h = height.max(1);
    if valid_rgb_frame_bounds(out_rgb.len(), safe_w, safe_h).is_none() {
        return false;
    }
    if let Some((pipeline, _)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
        && pipeline
            .gpu_fill_synthetic_scene_rgb(out_rgb, safe_w, safe_h)
            .is_ok()
    {
        return true;
    }
    fill_synthetic_scene_rgb_cpu(out_rgb, width, height)
}

/// CPU implementation of [`fill_synthetic_scene_rgb`].
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "frame dimensions (<= 8192) fit losslessly in f32"
)]
pub fn fill_synthetic_scene_rgb_cpu(out_rgb: &mut [u8], width: u32, height: u32) -> bool {
    let safe_w = width.max(1);
    let safe_h = height.max(1);
    let Some((row_bytes, total_bytes)) = valid_rgb_frame_bounds(out_rgb.len(), safe_w, safe_h)
    else {
        return false;
    };
    let w_denom = (safe_w.saturating_sub(1)).max(1) as f32;
    let h_denom = (safe_h.saturating_sub(1)).max(1) as f32;
    for_each_row_mut(&mut out_rgb[..total_bytes], row_bytes, |y_usize, row| {
        let v = (y_usize as f32) / h_denom;
        for x in 0..safe_w {
            let u = (x as f32) / w_denom;
            let idx = (x as usize) * RGB_CHANNELS;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped to [0.0, 255.0] before casting to u8"
            )]
            {
                row[idx] = (SYNTH_R_BASE + u * SYNTH_R_SPAN)
                    .round()
                    .clamp(UNIT_MIN, BYTE_MAX_F32) as u8;
                row[idx + 1] = (SYNTH_G_BASE + v * SYNTH_G_SPAN)
                    .round()
                    .clamp(UNIT_MIN, BYTE_MAX_F32) as u8;
                row[idx + 2] = (SYNTH_B_BASE + (UNIT_MAX - u * SYNTH_B_U_WEIGHT) * SYNTH_B_SPAN)
                    .round()
                    .clamp(UNIT_MIN, BYTE_MAX_F32) as u8;
            }
        }
    });
    true
}

#[inline]
fn srgb_to_scene_linear(srgb: f32) -> f32 {
    let c = srgb.clamp(0.0, 1.0);
    if c <= SRGB_NONLINEAR_CUT {
        c / SRGB_LINEAR_SLOPE
    } else {
        ((c + SRGB_GAMMA_OFFSET) / SRGB_GAMMA_SCALE).powf(SRGB_GAMMA)
    }
}

#[inline]
fn decode_aces_cct(cct: f32) -> f32 {
    if cct <= ACESCCT_CUT_LOG {
        ((cct - ACESCCT_B) / ACESCCT_A).max(0.0)
    } else if cct < ACESCCT_MAX_LOG {
        2.0_f32.powf(cct * ACESCCT_OFFSET - ACESCCT_SLOPE)
    } else {
        ACESCCT_TOE_MAX
    }
}

#[inline]
fn decode_hlg(hlg: f32) -> f32 {
    let clamped = hlg.clamp(0.0, 1.0);
    if clamped <= HLG_CUT {
        (clamped * clamped) / HLG_LOW_DIVISOR
    } else {
        (((clamped - HLG_C) / HLG_A).exp() + HLG_B) * HLG_LINEAR_SCALE
    }
}

#[inline]
pub(super) fn quantize_u8(norm: f32) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to [0.0, 255.0] before casting to u8"
    )]
    {
        (norm.clamp(0.0, 1.0) * BYTE_MAX_F32 + MIDPOINT_HALF).clamp(0.0, BYTE_MAX_F32) as u8
    }
}

#[inline]
pub(super) fn valid_rgb_frame_bounds(
    rgb_len: usize,
    width: u32,
    height: u32,
) -> Option<(usize, usize)> {
    if width == 0 || height == 0 {
        return None;
    }
    let row_bytes = (width as usize) * RGB_CHANNELS;
    let total_bytes = row_bytes.saturating_mul(height as usize);
    (rgb_len >= total_bytes).then_some((row_bytes, total_bytes))
}

/// Cached 256-entry `u8 sRGB -> scene linear` decode LUT (0 per-pixel transcendentals).
pub(super) fn srgb8_to_linear_lut() -> &'static [f32; U8_MODULUS] {
    static LUT: OnceLock<[f32; U8_MODULUS]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            let norm = f32::from(u8::try_from(i).unwrap_or(0)) * INV_BYTE_MAX_F32;
            srgb_to_scene_linear(norm)
        })
    })
}

/// Cached 256-entry `u8 HLG -> AP1 linear` decode LUT (0 per-pixel transcendentals).
pub(super) fn hlg8_to_ap1_linear_lut() -> &'static [f32; U8_MODULUS] {
    static LUT: OnceLock<[f32; U8_MODULUS]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            let norm = f32::from(u8::try_from(i).unwrap_or(0)) * INV_BYTE_MAX_F32;
            decode_hlg(norm)
        })
    })
}

/// Cached 256-entry `u8 ACEScct -> AP1 linear` decode LUT (0 per-pixel transcendentals).
pub(super) fn acescct8_to_ap1_linear_lut() -> &'static [f32; U8_MODULUS] {
    static LUT: OnceLock<[f32; U8_MODULUS]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            let norm = f32::from(u8::try_from(i).unwrap_or(0)) * INV_BYTE_MAX_F32;
            decode_aces_cct(norm)
        })
    })
}

/// Unpacks 32-bit `0xAARRGGBB` ints (Android `Bitmap.getPixels`) into 3-byte `RGB8` in parallel
/// on CPU without contending on the Vulkan compute queue mutex or copying through GPU staging.
#[must_use]
pub fn unpack_argb_ints_to_rgb(argb: &[i32], out_rgb: &mut [u8]) -> bool {
    unpack_argb_ints_to_rgb_cpu(argb, out_rgb)
}

/// CPU implementation of [`unpack_argb_ints_to_rgb`].
#[must_use]
pub fn unpack_argb_ints_to_rgb_cpu(argb: &[i32], out_rgb: &mut [u8]) -> bool {
    let required = argb.len().saturating_mul(RGB_CHANNELS);
    if out_rgb.len() < required {
        return false;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        out_rgb[..required]
            .par_chunks_exact_mut(RGB_CHANNELS)
            .zip(argb.par_iter())
            .with_min_len(UNPACK_PAR_MIN_LEN)
            .for_each(|(dst, &px)| {
                let u = px.cast_unsigned();
                dst[0] = ((u >> ARGB_R_SHIFT) & BYTE_MASK_U32) as u8;
                dst[1] = ((u >> ARGB_G_SHIFT) & BYTE_MASK_U32) as u8;
                dst[2] = (u & BYTE_MASK_U32) as u8;
            });
    }
    #[cfg(target_arch = "wasm32")]
    {
        for (dst, &px) in out_rgb[..required]
            .as_chunks_mut::<RGB_CHANNELS>()
            .0
            .iter_mut()
            .zip(argb.iter())
        {
            let u = px.cast_unsigned();
            dst[0] = ((u >> ARGB_R_SHIFT) & BYTE_MASK_U32) as u8;
            dst[1] = ((u >> ARGB_G_SHIFT) & BYTE_MASK_U32) as u8;
            dst[2] = (u & BYTE_MASK_U32) as u8;
        }
    }
    true
}

/// Unpacks 4-byte `RGBA8` bytes (Apple `CGContext`) into 3-byte `RGB8` in parallel on CPU
/// without contending on the Vulkan compute queue mutex or copying through GPU staging.
#[must_use]
pub fn unpack_rgba_bytes_to_rgb(rgba: &[u8], out_rgb: &mut [u8]) -> bool {
    unpack_rgba_bytes_to_rgb_cpu(rgba, out_rgb)
}

/// CPU implementation of [`unpack_rgba_bytes_to_rgb`].
#[must_use]
pub fn unpack_rgba_bytes_to_rgb_cpu(rgba: &[u8], out_rgb: &mut [u8]) -> bool {
    let pixel_count = rgba.len() / RGBA_CHANNELS;
    let required = pixel_count.saturating_mul(RGB_CHANNELS);
    if out_rgb.len() < required {
        return false;
    }
    let src_len = pixel_count * RGBA_CHANNELS;
    #[cfg(not(target_arch = "wasm32"))]
    {
        out_rgb[..required]
            .par_chunks_exact_mut(RGB_CHANNELS)
            .zip(rgba[..src_len].par_chunks_exact(RGBA_CHANNELS))
            .with_min_len(UNPACK_PAR_MIN_LEN)
            .for_each(|(dst, src)| {
                dst.copy_from_slice(&src[..RGB_CHANNELS]);
            });
    }
    #[cfg(target_arch = "wasm32")]
    {
        for (dst, src) in out_rgb[..required]
            .as_chunks_mut::<RGB_CHANNELS>()
            .0
            .iter_mut()
            .zip(rgba[..src_len].as_chunks::<RGBA_CHANNELS>().0)
        {
            dst.copy_from_slice(&src[..RGB_CHANNELS]);
        }
    }
    true
}

#[cfg(test)]
mod tests;
