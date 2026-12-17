//! GPU and `wide::f32x8` SIMD CPU video frame grading for both 8-float [`NativeVideoGradeParams`]
//! (`OP_VIDEO_GRADE_RGB`) and full [`FilmRecipe`] (`VideoFast` / `SceneLinearRec2020`).

use std::{
    cell::RefCell,
    sync::{OnceLock, RwLock},
};

use wide::f32x8;

use super::{
    DEFAULT_TEMPERATURE_KELVIN, GRAIN_AMPLITUDE_SCALE, GRAIN_DYE_DISPERSION_B,
    GRAIN_DYE_DISPERSION_G, GRAIN_DYE_DISPERSION_R, GRAIN_PARABOLIC_SCALE, KELVIN_WARMTH_DIVISOR,
    MIN_WB_CHANNEL_GAIN, NativeVideoGradeParams, SIGNED_UNIT_MAX, SIGNED_UNIT_MIN,
    TINT_GREEN_GAIN_SCALE, TINT_NORMALIZE_DIVISOR, WARMTH_CHANNEL_GAIN_SCALE,
    acescct8_to_ap1_linear_lut, for_each_row_mut, hlg8_to_ap1_linear_lut, quantize_u8,
    srgb8_to_linear_lut, valid_rgb_frame_bounds,
};
use crate::{
    color_science::{
        aces_cct::AP1_TO_SRGB_LINEAR_MATRIX, apply_black_anchored_shadow_lift_scalar,
        apply_black_anchored_shadow_lift_simd,
    },
    constants::{
        AP1_TO_REC2020, CONTRAST_EPSILON, LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS, SRGB_GAMMA_OFFSET,
        SRGB_GAMMA_SCALE, SRGB_INV_GAMMA, SRGB_LINEAR_CUT, SRGB_LINEAR_SLOPE, U8_MODULUS,
    },
    cpu_reference::grain_emulsion::hash_lattice_2d_u32,
    pipeline::grading::{
        grade_rgb_video_fast_in_place_or_fallback, grade_scene_rec2020_plane_into_or_fallback,
        is_hardware_gpu_device, try_get_compute_pipeline,
    },
    recipe::{FilmRecipe, SensorLogMode, sanitize_recipe, try_get_registered_active_recipe},
    tone_curves::apply_contrast_pivot_scalar,
    video_pipeline::{advance_recipe_grain_seed, prepare_log_video_frame_recipe},
    yuv_preview::RgbPlaneMut,
};

const SIMD_LANES: usize = 8;
const SIMD_RGB_BYTES: usize = SIMD_LANES * RGB_CHANNELS;
const GRAIN_VIDEO_FINE_FREQ: f32 = 0.85;
const GRAIN_VIDEO_COARSE_FREQ: f32 = 0.45;
const GRAIN_VIDEO_FINE_WEIGHT: f32 = 0.65;
const GRAIN_VIDEO_COARSE_WEIGHT: f32 = 0.35;
const GRAIN_VIDEO_HERMITE_VAR_COMP: f32 = 1.346_153_8;
const GRAIN_VIDEO_FINE_SALT: u32 = 0x9E37_79B9;
const PREVIEW_IH_BYTE_MASK: u32 = 0xFF;
const PREVIEW_IH_MEAN: f32 = 510.0;
const PREVIEW_IH_INV_STD: f32 = 0.006_765_875;
const MAX_RETAINED_LOG_PLANE_PIXELS: usize = 3840 * 2160;

#[inline]
#[expect(
    clippy::cast_precision_loss,
    reason = "8-bit masked hash bytes (0..=255) convert losslessly to f32"
)]
fn preview_irwin_hall_normal_u32(cx: i32, cy: i32, seed_u32: u32) -> f32 {
    let h = hash_lattice_2d_u32(cx, cy, seed_u32);
    let sum_bytes = ((h & PREVIEW_IH_BYTE_MASK) as f32)
        + (((h >> 8) & PREVIEW_IH_BYTE_MASK) as f32)
        + (((h >> 16) & PREVIEW_IH_BYTE_MASK) as f32)
        + ((h >> 24) as f32);
    (sum_bytes - PREVIEW_IH_MEAN) * PREVIEW_IH_INV_STD
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded pixel lattice coordinates (<= 8192) fit losslessly in i32"
)]
fn sample_smooth_gaussian_preview_u32(px: f32, py: f32, seed_u32: u32) -> f32 {
    let col_floor = px.floor();
    let row_floor = py.floor();
    let base_col = col_floor as i32;
    let base_row = row_floor as i32;
    let frac_u = crate::tone_curves::smoothstep_scalar(0.0, 1.0, px - col_floor);
    let frac_v = crate::tone_curves::smoothstep_scalar(0.0, 1.0, py - row_floor);
    let n00 = preview_irwin_hall_normal_u32(base_col, base_row, seed_u32);
    let n10 = preview_irwin_hall_normal_u32(base_col.wrapping_add(1), base_row, seed_u32);
    let n01 = preview_irwin_hall_normal_u32(base_col, base_row.wrapping_add(1), seed_u32);
    let n11 =
        preview_irwin_hall_normal_u32(base_col.wrapping_add(1), base_row.wrapping_add(1), seed_u32);
    let top = n00 + (n10 - n00) * frac_u;
    let bot = n01 + (n11 - n01) * frac_u;
    top + (bot - top) * frac_v
}

#[inline]
#[expect(
    clippy::cast_precision_loss,
    reason = "frame pixel coordinates (<= 8192) fit losslessly in f32"
)]
fn eval_video_organic_grain_norm(x: u32, y: u32, frame_seed: i32) -> f32 {
    let seed_u32 = frame_seed.cast_unsigned();
    let xf = x as f32;
    let yf = y as f32;
    let n_fine = sample_smooth_gaussian_preview_u32(
        xf * GRAIN_VIDEO_FINE_FREQ,
        yf * GRAIN_VIDEO_FINE_FREQ,
        seed_u32 ^ GRAIN_VIDEO_FINE_SALT,
    );
    let n_coarse = sample_smooth_gaussian_preview_u32(
        xf * GRAIN_VIDEO_COARSE_FREQ,
        yf * GRAIN_VIDEO_COARSE_FREQ,
        seed_u32,
    );
    (GRAIN_VIDEO_FINE_WEIGHT * n_fine + GRAIN_VIDEO_COARSE_WEIGHT * n_coarse)
        * GRAIN_VIDEO_HERMITE_VAR_COMP
}

static ACTIVE_VIDEO_RECIPE_OVERRIDE: OnceLock<RwLock<Option<FilmRecipe>>> = OnceLock::new();

thread_local! {
    /// Per-thread recipe override set via [`sync_active_video_recipe_from_json`] so offline clip
    /// development fallback never clobbers or leaks into concurrent live video recording threads.
    static THREAD_VIDEO_RECIPE_OVERRIDE: RefCell<Option<FilmRecipe>> = const { RefCell::new(None) };
    /// Reusable scene-linear Rec.2020 scratch buffer for 8-bit Log video fallback grading (zero
    /// per-frame heap allocation after frame 0 up to 4K UHD).
    static LOG_REC2020_SCRATCH: RefCell<Vec<[f32; RGB_CHANNELS]>> = const { RefCell::new(Vec::new()) };
}

fn video_recipe_override_lock() -> &'static RwLock<Option<FilmRecipe>> {
    ACTIVE_VIDEO_RECIPE_OVERRIDE.get_or_init(|| RwLock::new(None))
}

/// Sets or clears an explicit [`FilmRecipe`] override for native live video recording (and clears
/// any thread-local JSON recipe override on the calling thread).
pub fn set_active_video_grade_recipe(recipe: Option<FilmRecipe>) {
    THREAD_VIDEO_RECIPE_OVERRIDE.with(|slot| {
        *slot.borrow_mut() = None;
    });
    let sanitized = recipe.map(sanitize_recipe);
    let mut guard = video_recipe_override_lock()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *guard = sanitized;
}

/// Parses `recipe_json` as a full [`FilmRecipe`] and stores it in the calling thread's scoped
/// video recipe override slot without mutating process-global live-recording state. Passing an
/// empty or blank string clears the calling thread's override and returns `false`.
#[must_use]
pub fn sync_active_video_recipe_from_json(recipe_json: &str) -> bool {
    let trimmed = recipe_json.trim();
    if trimmed.is_empty() {
        THREAD_VIDEO_RECIPE_OVERRIDE.with(|slot| {
            *slot.borrow_mut() = None;
        });
        return false;
    }
    match FilmRecipe::from_json(trimmed) {
        Ok(parsed) => {
            THREAD_VIDEO_RECIPE_OVERRIDE.with(|slot| {
                *slot.borrow_mut() = Some(sanitize_recipe(parsed));
            });
            true
        }
        Err(err) => {
            log::debug!("sync_active_video_recipe_from_json: partial or non-recipe JSON: {err}");
            THREAD_VIDEO_RECIPE_OVERRIDE.with(|slot| {
                *slot.borrow_mut() = None;
            });
            false
        }
    }
}

/// Returns the active [`FilmRecipe`] for video grading, preferring the calling thread's scoped
/// JSON override, then any explicit process-wide override, and finally the engine's registered
/// live preview [`FilmRecipe`].
#[must_use]
pub fn active_video_grade_recipe() -> Option<FilmRecipe> {
    if let Some(scoped) = THREAD_VIDEO_RECIPE_OVERRIDE.with(|slot| slot.borrow().clone()) {
        return Some(scoped);
    }
    if let Some(explicit) = video_recipe_override_lock()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
    {
        return Some(explicit);
    }
    try_get_registered_active_recipe()
}

/// Returns a copy of `base` with per-frame [`NativeVideoGradeParams`] exposure, white-balance,
/// contrast, saturation, rolloff, shadow-lift, and grain overrides applied.
#[must_use]
pub fn apply_video_params_to_recipe(
    base: &FilmRecipe,
    params: &NativeVideoGradeParams,
) -> FilmRecipe {
    let mut merged = base.clone();
    merged.exposure_compensation = params.exposure_ev;
    merged.contrast = params.contrast;
    merged.smart_awb = false;
    merged.temperature = DEFAULT_TEMPERATURE_KELVIN
        + params.warmth.clamp(SIGNED_UNIT_MIN, SIGNED_UNIT_MAX) * KELVIN_WARMTH_DIVISOR;
    merged.tint = params.tint.clamp(SIGNED_UNIT_MIN, SIGNED_UNIT_MAX) * TINT_NORMALIZE_DIVISOR;
    merged.saturation = params.saturation;
    merged.highlight_rolloff = params.highlight_rolloff;
    merged.shadow_lift = params.shadow_lift;
    merged.grain_amount = params.grain_amount;
    merged
}

#[derive(Clone, Copy)]
struct VideoRowGradeCtx {
    width: u32,
    height: u32,
    is_already_log_encoded: bool,
    decode_lut: &'static [f32; U8_MODULUS],
    frame_seed: i32,
    exposure_gain: f32,
    wb_gains: [f32; RGB_CHANNELS],
    saturation: f32,
    highlight_rolloff: f32,
    shadow_lift: f32,
    contrast: f32,
    grain_amount: f32,
}

#[inline]
fn select_video_decode_lut(
    is_already_log_encoded: bool,
    is_hlg: bool,
) -> &'static [f32; U8_MODULUS] {
    if !is_already_log_encoded {
        srgb8_to_linear_lut()
    } else if is_hlg {
        hlg8_to_ap1_linear_lut()
    } else {
        acescct8_to_ap1_linear_lut()
    }
}

#[inline]
fn linear_to_srgb_display_scalar(lin: f32) -> f32 {
    let c = lin.clamp(0.0, 1.0);
    if c <= SRGB_LINEAR_CUT {
        c * SRGB_LINEAR_SLOPE
    } else {
        SRGB_GAMMA_SCALE * c.powf(SRGB_INV_GAMMA) - SRGB_GAMMA_OFFSET
    }
}

#[inline]
fn tonemap_video_display_rolloff(sat: [f32; RGB_CHANNELS], rolloff: f32) -> [f32; RGB_CHANNELS] {
    let r = rolloff.max(0.0);
    sat.map(|c| {
        let compressed = if r > 0.0 {
            (c * (1.0 + r) / (1.0 + c * r)).clamp(0.0, 1.0)
        } else {
            c.clamp(0.0, 1.0)
        };
        linear_to_srgb_display_scalar(compressed)
    })
}

#[inline]
fn eval_video_grade_scalar_pixel(px: &mut [u8], x: u32, y: u32, ctx: &VideoRowGradeCtx) {
    let r0 = ctx.decode_lut[usize::from(px[0])];
    let g0 = ctx.decode_lut[usize::from(px[1])];
    let b0 = ctx.decode_lut[usize::from(px[2])];
    let (base_r, base_g, base_b) = if ctx.is_already_log_encoded {
        let m = &AP1_TO_SRGB_LINEAR_MATRIX;
        (
            m[0] * r0 + m[1] * g0 + m[2] * b0,
            m[3] * r0 + m[4] * g0 + m[5] * b0,
            m[6] * r0 + m[7] * g0 + m[8] * b0,
        )
    } else {
        (r0, g0, b0)
    };
    let srgb_lin = [
        (base_r * ctx.exposure_gain * ctx.wb_gains[0]).max(0.0),
        (base_g * ctx.exposure_gain * ctx.wb_gains[1]).max(0.0),
        (base_b * ctx.exposure_gain * ctx.wb_gains[2]).max(0.0),
    ];
    let luma_lin = LUMA_R * srgb_lin[0] + LUMA_G * srgb_lin[1] + LUMA_B * srgb_lin[2];
    let sat = srgb_lin.map(|ch| (luma_lin + (ch - luma_lin) * ctx.saturation).max(0.0));
    let mut color = tonemap_video_display_rolloff(sat, ctx.highlight_rolloff);
    color = color
        .map(|ch| apply_black_anchored_shadow_lift_scalar(ch, ctx.shadow_lift).clamp(0.0, 1.0));
    if (ctx.contrast - 1.0).abs() > CONTRAST_EPSILON {
        color = color.map(|ch| apply_contrast_pivot_scalar(ch, ctx.contrast).clamp(0.0, 1.0));
    }
    if ctx.grain_amount > 0.0 {
        let luma_disp = (LUMA_R * color[0] + LUMA_G * color[1] + LUMA_B * color[2]).clamp(0.0, 1.0);
        let parabolic_w = GRAIN_PARABOLIC_SCALE * luma_disp * (1.0 - luma_disp);
        let organic_norm = eval_video_organic_grain_norm(x, y, ctx.frame_seed);
        let mono_noise = organic_norm * ctx.grain_amount * GRAIN_AMPLITUDE_SCALE * parabolic_w;
        color = [
            (color[0] + mono_noise * GRAIN_DYE_DISPERSION_R).clamp(0.0, 1.0),
            (color[1] + mono_noise * GRAIN_DYE_DISPERSION_G).clamp(0.0, 1.0),
            (color[2] + mono_noise * GRAIN_DYE_DISPERSION_B).clamp(0.0, 1.0),
        ];
    }
    px[0] = quantize_u8(color[0]);
    px[1] = quantize_u8(color[1]);
    px[2] = quantize_u8(color[2]);
}

#[inline]
fn eval_video_grade_simd_block(chunk: &mut [u8], x_base: u32, y: u32, ctx: &VideoRowGradeCtx) {
    let lut = ctx.decode_lut;
    let mut dec_r = [0.0_f32; SIMD_LANES];
    let mut dec_g = [0.0_f32; SIMD_LANES];
    let mut dec_b = [0.0_f32; SIMD_LANES];
    for lane in 0..SIMD_LANES {
        let base = lane * RGB_CHANNELS;
        dec_r[lane] = lut[usize::from(chunk[base])];
        dec_g[lane] = lut[usize::from(chunk[base + 1])];
        dec_b[lane] = lut[usize::from(chunk[base + 2])];
    }
    let rx = f32x8::from(dec_r);
    let gx = f32x8::from(dec_g);
    let bx = f32x8::from(dec_b);
    let (base_r, base_g, base_b) = if ctx.is_already_log_encoded {
        let m = &AP1_TO_SRGB_LINEAR_MATRIX;
        (
            f32x8::splat(m[0]) * rx + f32x8::splat(m[1]) * gx + f32x8::splat(m[2]) * bx,
            f32x8::splat(m[3]) * rx + f32x8::splat(m[4]) * gx + f32x8::splat(m[5]) * bx,
            f32x8::splat(m[6]) * rx + f32x8::splat(m[7]) * gx + f32x8::splat(m[8]) * bx,
        )
    } else {
        (rx, gx, bx)
    };
    let sr = (base_r * f32x8::splat(ctx.exposure_gain * ctx.wb_gains[0])).max(f32x8::ZERO);
    let sg = (base_g * f32x8::splat(ctx.exposure_gain * ctx.wb_gains[1])).max(f32x8::ZERO);
    let sb = (base_b * f32x8::splat(ctx.exposure_gain * ctx.wb_gains[2])).max(f32x8::ZERO);
    let luma = f32x8::splat(LUMA_R) * sr + f32x8::splat(LUMA_G) * sg + f32x8::splat(LUMA_B) * sb;
    let sat_s = f32x8::splat(ctx.saturation);
    let sat_r = (luma + (sr - luma) * sat_s).max(f32x8::ZERO).to_array();
    let sat_g = (luma + (sg - luma) * sat_s).max(f32x8::ZERO).to_array();
    let sat_b = (luma + (sb - luma) * sat_s).max(f32x8::ZERO).to_array();
    let tm_px: [[f32; RGB_CHANNELS]; SIMD_LANES] = std::array::from_fn(|i| {
        tonemap_video_display_rolloff([sat_r[i], sat_g[i], sat_b[i]], ctx.highlight_rolloff)
    });

    let cr =
        apply_black_anchored_shadow_lift_simd(f32x8::from(tm_px.map(|p| p[0])), ctx.shadow_lift)
            .max(f32x8::ZERO)
            .min(f32x8::ONE)
            .to_array();
    let cg =
        apply_black_anchored_shadow_lift_simd(f32x8::from(tm_px.map(|p| p[1])), ctx.shadow_lift)
            .max(f32x8::ZERO)
            .min(f32x8::ONE)
            .to_array();
    let cb =
        apply_black_anchored_shadow_lift_simd(f32x8::from(tm_px.map(|p| p[2])), ctx.shadow_lift)
            .max(f32x8::ZERO)
            .min(f32x8::ONE)
            .to_array();
    let mut colors: [[f32; RGB_CHANNELS]; SIMD_LANES] =
        std::array::from_fn(|i| [cr[i], cg[i], cb[i]]);
    finish_simd_block_post_and_grain(chunk, &mut colors, x_base, y, ctx);
}

#[inline]
fn finish_simd_block_post_and_grain(
    chunk: &mut [u8],
    colors: &mut [[f32; RGB_CHANNELS]; SIMD_LANES],
    x_base: u32,
    y: u32,
    ctx: &VideoRowGradeCtx,
) {
    if (ctx.contrast - 1.0).abs() > CONTRAST_EPSILON {
        for color in colors.iter_mut() {
            *color = color.map(|ch| apply_contrast_pivot_scalar(ch, ctx.contrast).clamp(0.0, 1.0));
        }
    }
    if ctx.grain_amount > 0.0 {
        for (lane, color) in colors.iter_mut().enumerate() {
            let x = x_base + u32::try_from(lane).unwrap_or(0);
            let luma_disp =
                (LUMA_R * color[0] + LUMA_G * color[1] + LUMA_B * color[2]).clamp(0.0, 1.0);
            let parabolic_w = GRAIN_PARABOLIC_SCALE * luma_disp * (1.0 - luma_disp);
            let organic_norm = eval_video_organic_grain_norm(x, y, ctx.frame_seed);
            let mono_noise = organic_norm * ctx.grain_amount * GRAIN_AMPLITUDE_SCALE * parabolic_w;
            *color = [
                (color[0] + mono_noise * GRAIN_DYE_DISPERSION_R).clamp(0.0, 1.0),
                (color[1] + mono_noise * GRAIN_DYE_DISPERSION_G).clamp(0.0, 1.0),
                (color[2] + mono_noise * GRAIN_DYE_DISPERSION_B).clamp(0.0, 1.0),
            ];
        }
    }
    for (lane, color) in colors.iter().enumerate() {
        let base = lane * RGB_CHANNELS;
        chunk[base] = quantize_u8(color[0]);
        chunk[base + 1] = quantize_u8(color[1]);
        chunk[base + 2] = quantize_u8(color[2]);
    }
}

fn run_video_grade_cpu(rgb: &mut [u8], ctx: &VideoRowGradeCtx) -> bool {
    let Some((row_bytes, total_bytes)) = valid_rgb_frame_bounds(rgb.len(), ctx.width, ctx.height)
    else {
        return false;
    };
    for_each_row_mut(&mut rgb[..total_bytes], row_bytes, |y_usize, row| {
        let y = u32::try_from(y_usize).unwrap_or(0);
        let simd_blocks = (ctx.width as usize) / SIMD_LANES;
        let simd_byte_end = simd_blocks * SIMD_RGB_BYTES;
        for (blk_idx, chunk) in row[..simd_byte_end]
            .as_chunks_mut::<SIMD_RGB_BYTES>()
            .0
            .iter_mut()
            .enumerate()
        {
            let x_base = u32::try_from(blk_idx * SIMD_LANES).unwrap_or(0);
            eval_video_grade_simd_block(chunk, x_base, y, ctx);
        }
        let x_tail_start = simd_blocks * SIMD_LANES;
        for (tail_idx, px) in row[simd_byte_end..]
            .as_chunks_mut::<RGB_CHANNELS>()
            .0
            .iter_mut()
            .enumerate()
        {
            let x = u32::try_from(x_tail_start + tail_idx).unwrap_or(0);
            eval_video_grade_scalar_pixel(px, x, y, ctx);
        }
    });
    true
}

fn decode_log_rgb8_into_linear_rec2020_simd(
    rgb: &[u8],
    decode_lut: &[f32; U8_MODULUS],
    out: &mut Vec<[f32; RGB_CHANNELS]>,
) {
    let (pixels, _) = rgb.as_chunks::<RGB_CHANNELS>();
    out.clear();
    out.reserve(pixels.len());
    let (blocks, tail) = pixels.as_chunks::<SIMD_LANES>();
    let m = AP1_TO_REC2020;
    let m00 = f32x8::splat(m[0][0]);
    let m01 = f32x8::splat(m[0][1]);
    let m02 = f32x8::splat(m[0][2]);
    let m10 = f32x8::splat(m[1][0]);
    let m11 = f32x8::splat(m[1][1]);
    let m12 = f32x8::splat(m[1][2]);
    let m20 = f32x8::splat(m[2][0]);
    let m21 = f32x8::splat(m[2][1]);
    let m22 = f32x8::splat(m[2][2]);
    for blk in blocks {
        let r_ap1 = f32x8::from(blk.map(|px| decode_lut[usize::from(px[0])]));
        let g_ap1 = f32x8::from(blk.map(|px| decode_lut[usize::from(px[1])]));
        let b_ap1 = f32x8::from(blk.map(|px| decode_lut[usize::from(px[2])]));
        let r_2020 = (m00 * r_ap1 + m01 * g_ap1 + m02 * b_ap1).to_array();
        let g_2020 = (m10 * r_ap1 + m11 * g_ap1 + m12 * b_ap1).to_array();
        let b_2020 = (m20 * r_ap1 + m21 * g_ap1 + m22 * b_ap1).to_array();
        for lane in 0..SIMD_LANES {
            out.push([r_2020[lane], g_2020[lane], b_2020[lane]]);
        }
    }
    for px in tail {
        let r0 = decode_lut[usize::from(px[0])];
        let g0 = decode_lut[usize::from(px[1])];
        let b0 = decode_lut[usize::from(px[2])];
        out.push([
            m[0][0] * r0 + m[0][1] * g0 + m[0][2] * b0,
            m[1][0] * r0 + m[1][1] * g0 + m[1][2] * b0,
            m[2][0] * r0 + m[2][1] * g0 + m[2][2] * b0,
        ]);
    }
}

/// Grades an `RGB8` video frame in place using the full [`FilmRecipe`] pipeline (`VideoFast`
/// `film_grade_image` multi-octave CMY Selwyn density-space grain + 33³ 3D LUT + HSL + split
/// toning + halation, with redundant bilateral denoise zeroed for already ISP-denoised video).
///
/// For `is_already_log_encoded == true` (8-bit HLG/ACEScct Log fallback), decodes directly via
/// `wide::f32x8` SIMD + `AP1_TO_REC2020` into a reusable thread-local `SceneLinearRec2020` plane
/// (zero intermediate sRGB gamut clamp, zero per-frame heap allocation up to 4K) and grades
/// through `grade_scene_rec2020_plane_into_or_fallback`.
#[must_use]
pub fn grade_rgb_frame_with_recipe_in_place(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    is_hlg: bool,
    is_already_log_encoded: bool,
    recipe: &FilmRecipe,
    frame_seed: i32,
) -> bool {
    let Some((_, total_bytes)) = valid_rgb_frame_bounds(rgb.len(), width, height) else {
        return false;
    };
    let frame_index = u64::from(frame_seed.cast_unsigned());
    if !is_already_log_encoded {
        let mut frame_recipe = sanitize_recipe(recipe.clone()).for_rgb_input();
        frame_recipe.log_mode = SensorLogMode::LinearScene;
        frame_recipe.denoise_luma = 0.0;
        frame_recipe.denoise_chroma = 0.0;
        advance_recipe_grain_seed(&mut frame_recipe, frame_index);
        let execution_backend = grade_rgb_video_fast_in_place_or_fallback(
            &mut rgb[..total_bytes],
            width,
            height,
            &frame_recipe,
            None,
            frame_recipe.film_stock,
        );
        log::trace!("graded SDR video frame with full FilmRecipe via {execution_backend}");
        return true;
    }

    let decode_lut = select_video_decode_lut(true, is_hlg);
    let mut linear_rec2020 =
        LOG_REC2020_SCRATCH.with(|slot| std::mem::take(&mut *slot.borrow_mut()));
    decode_log_rgb8_into_linear_rec2020_simd(&rgb[..total_bytes], decode_lut, &mut linear_rec2020);
    let frame_recipe = prepare_log_video_frame_recipe(recipe, frame_index);
    let execution_backend = grade_scene_rec2020_plane_into_or_fallback(
        &linear_rec2020,
        &mut rgb[..total_bytes],
        (width, height),
        &frame_recipe,
        None,
        frame_recipe.film_stock,
        None,
    );
    if linear_rec2020.capacity() <= MAX_RETAINED_LOG_PLANE_PIXELS {
        LOG_REC2020_SCRATCH.with(|slot| {
            *slot.borrow_mut() = linear_rec2020;
        });
    }
    log::trace!("graded 8-bit Log video frame with full FilmRecipe via {execution_backend}");
    true
}

/// Applies color grading, tone mapping, and grain to an RGB frame in place, routing through
/// [`grade_rgb_frame_with_recipe_in_place`] when an active [`FilmRecipe`] is registered on the
/// live preview/video bridge (preserving `params` overrides), or executing the 8-float
/// `OP_VIDEO_GRADE_RGB` path on GPU / CPU fallback.
#[must_use]
pub fn grade_rgb_frame_in_place(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    is_hlg: bool,
    params: &NativeVideoGradeParams,
    frame_seed: i32,
    is_already_log_encoded: bool,
) -> bool {
    if valid_rgb_frame_bounds(rgb.len(), width, height).is_none() {
        return false;
    }
    if let Some(active_recipe) = active_video_grade_recipe() {
        let merged = apply_video_params_to_recipe(&active_recipe, params);
        return grade_rgb_frame_with_recipe_in_place(
            rgb,
            width,
            height,
            is_hlg,
            is_already_log_encoded,
            &merged,
            frame_seed,
        );
    }
    if let Some((pipeline, _)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.gpu_grade_rgb_frame_in_place(
            &mut RgbPlaneMut {
                data: rgb,
                width,
                height,
            },
            is_hlg,
            params,
            frame_seed,
            is_already_log_encoded,
        ) {
            Ok(()) => return true,
            Err(err) => log::debug!("gpu_grade_rgb_frame_in_place fallback to CPU: {err}"),
        }
    }
    grade_rgb_frame_in_place_cpu(
        rgb,
        width,
        height,
        is_hlg,
        params,
        frame_seed,
        is_already_log_encoded,
    )
}

/// CPU implementation of 8-float [`grade_rgb_frame_in_place`] matching `OP_VIDEO_GRADE_RGB` in
/// `shaders/include/frame_transform_video_grade.tmpl.wgsl`.
#[must_use]
pub fn grade_rgb_frame_in_place_cpu(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    is_hlg: bool,
    params: &NativeVideoGradeParams,
    frame_seed: i32,
    is_already_log_encoded: bool,
) -> bool {
    let ctx = VideoRowGradeCtx {
        width,
        height,
        is_already_log_encoded,
        decode_lut: select_video_decode_lut(is_already_log_encoded, is_hlg),
        frame_seed,
        exposure_gain: 2.0_f32.powf(params.exposure_ev),
        wb_gains: [
            (1.0 + params.warmth * WARMTH_CHANNEL_GAIN_SCALE).max(MIN_WB_CHANNEL_GAIN),
            (1.0 - params.tint * TINT_GREEN_GAIN_SCALE).max(MIN_WB_CHANNEL_GAIN),
            (1.0 - params.warmth * WARMTH_CHANNEL_GAIN_SCALE).max(MIN_WB_CHANNEL_GAIN),
        ],
        saturation: params.saturation,
        highlight_rolloff: params.highlight_rolloff,
        shadow_lift: params.shadow_lift,
        contrast: params.contrast,
        grain_amount: params.grain_amount,
    };
    run_video_grade_cpu(rgb, &ctx)
}
