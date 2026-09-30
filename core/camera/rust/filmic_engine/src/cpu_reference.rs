//! Deterministic CPU reference film-grading pipeline and preview overlays.
//!
//! Mirrors the GPU compute shader stages in `film_grade_image.tmpl.wgsl` (exposure, WB,
//! 4×4 color matrix, master S-curve, per-channel toe/shoulder curves, 8-band HSL selective
//! color, saturation, split toning, smoothstep vignette, tetrahedral 33³ 3D LUT interpolation,
//! and monochrome/color film grain) plus False Color IRE, Zebra Stripes, and Sobel Focus Peaking
//! viewfinder overlays.

use crate::{
    presets::{
        FilmStockId, SHADER_BUFFER_LUT_DIM, evaluate_channel_curve_scalar,
        evaluate_master_curve_scalar, resolve_active_lut_33,
    },
    recipe::FilmRecipe,
    scopes::{
        FALSE_COLOR_CRUSH_MAX, FALSE_COLOR_HIGHLIGHT_MIN, FALSE_COLOR_MIDTONE_CENTER,
        FALSE_COLOR_MIDTONE_HALF_WIDTH, FALSE_COLOR_SHADOW_MAX, FALSE_COLOR_SHOULDER_MAX,
        FALSE_COLOR_SKIN_MAX, FALSE_COLOR_SKIN_MIN, LUMA_B_COEFF as LUMA_B, LUMA_G_COEFF as LUMA_G,
        LUMA_R_COEFF as LUMA_R, PEAKING_SENSITIVITY_SCALE, RGB_CHANNELS, U8_MAX_F32,
        ZEBRA_LUMA_THRESHOLD, ZEBRA_STRIPE_PERIOD, ZEBRA_TIME_SPEED,
    },
};

const NEUTRAL_KELVIN: f32 = 5500.0;
const TINT_DIVISOR: f32 = 100.0;
const WB_MIN_GAIN: f32 = 0.5;
const WB_MAX_GAIN: f32 = 2.0;
const TINT_MAX_OFFSET: f32 = 0.5;

const VIGNETTE_INNER_RADIUS: f32 = 0.4;
const VIGNETTE_OUTER_RADIUS: f32 = 0.8;
const LUT_RGBA_STRIDE: usize = 4;

const GRAIN_PARABOLIC_PEAK_FACTOR: f32 = 4.0;
const GRAIN_ROUGHNESS_SCALE: f32 = 1.35;
const GRAIN_MAX_CLUMP_DIV: f32 = 4.5;
const GRAIN_TIME_FPS_SCALE: f32 = 60.0;
const GRAIN_HASH_PRIME_X: u32 = 1_597_334_677;
const GRAIN_HASH_PRIME_Y: u32 = 3_812_015_801;
const GRAIN_HASH_MIX_A: u32 = 0xed5a_d4bb;
const GRAIN_HASH_MIX_B: u32 = 0xac4c_1b51;
const GRAIN_SALT_MONO: u32 = 0x517c_c1b7;
const GRAIN_DYE_DISPERSION_RED: f32 = 1.02;
const GRAIN_DYE_DISPERSION_GREEN: f32 = 1.00;
const GRAIN_DYE_DISPERSION_BLUE: f32 = 0.98;
const GRAIN_CURVE_BASE: f32 = 0.35;
const GRAIN_CURVE_SLOPE: f32 = 0.65;
const GRAIN_AMPLITUDE_SCALE: f32 = 0.42;

const HSL_TRANSITION_WIDTH: f32 = 30.0;
const HUE_CENTERS_DEG: [f32; 8] = [0.0, 30.0, 60.0, 120.0, 180.0, 240.0, 270.0, 300.0];
const HSL_CHROMA_MASK_EDGE: f32 = 0.15;
const HSL_EPSILON: f32 = 1e-3;
const FULL_CIRCLE_DEG: f32 = 360.0;
const HUE_SECTOR_DEG: f32 = 60.0;

const SPLIT_TONE_BLEND_WIDTH: f32 = 0.3;
const SPLIT_TONE_PHASE_OFFSET: f32 = 2.094_395_2;
const SPLIT_TONE_LUMA_SCALE: f32 = 2.0;
const DEG_TO_RAD: f32 = std::f32::consts::PI / 180.0;

const IRE_COLOR_CRUSH_PURPLE: [u8; 3] = [110, 30, 180];
const IRE_COLOR_SHADOW_BLUE: [u8; 3] = [20, 90, 220];
const IRE_COLOR_MID_GREEN: [u8; 3] = [30, 190, 70];
const IRE_COLOR_SKIN_AMBER: [u8; 3] = [235, 145, 60];
const IRE_COLOR_SHOULDER_YELLOW: [u8; 3] = [240, 220, 40];
const IRE_COLOR_CLIP_RED: [u8; 3] = [235, 35, 35];
const ZEBRA_STRIPE_COLOR: [u8; 3] = [255, 32, 32];
const PEAKING_COLOR_RED: [u8; 3] = [255, 40, 40];
const PEAKING_COLOR_GREEN: [u8; 3] = [40, 255, 80];
const PEAKING_COLOR_BLUE: [u8; 3] = [60, 160, 255];
const PEAKING_COLOR_AMBER: [u8; 3] = [255, 220, 40];

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = (edge1 - edge0).abs().max(1e-6);
    let t = ((x - edge0) / (if edge1 >= edge0 { denom } else { -denom })).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1.0] RGB channels are scaled to 0..=32 3D LUT lattice coordinates"
)]
fn sample_packed_lut33_tetrahedral(lut_data: &[f32], rgb: [f32; 3]) -> [f32; 3] {
    let dim = SHADER_BUFFER_LUT_DIM;
    let max_i = dim - 1;
    let scale = max_i as f32;
    let sx = rgb[0].clamp(0.0, 1.0) * scale;
    let sy = rgb[1].clamp(0.0, 1.0) * scale;
    let sz = rgb[2].clamp(0.0, 1.0) * scale;

    let bx = (sx.floor() as usize).min(max_i);
    let by = (sy.floor() as usize).min(max_i);
    let bz = (sz.floor() as usize).min(max_i);
    let fx = sx - bx as f32;
    let fy = sy - by as f32;
    let fz = sz - bz as f32;

    let fetch = |ox: usize, oy: usize, oz: usize| -> [f32; 3] {
        let ix = (bx + ox).min(max_i);
        let iy = (by + oy).min(max_i);
        let iz = (bz + oz).min(max_i);
        let base = ((iz * dim + iy) * dim + ix) * LUT_RGBA_STRIDE;
        if base + 2 < lut_data.len() {
            [lut_data[base], lut_data[base + 1], lut_data[base + 2]]
        } else {
            rgb
        }
    };

    let v000 = fetch(0, 0, 0);
    let v111 = fetch(1, 1, 1);
    let (c1, c2, w0, w1, w2, w3) = if fx > fy {
        if fy > fz {
            (
                fetch(1, 0, 0),
                fetch(1, 1, 0),
                1.0 - fx,
                fx - fy,
                fy - fz,
                fz,
            )
        } else if fx > fz {
            (
                fetch(1, 0, 0),
                fetch(1, 0, 1),
                1.0 - fx,
                fx - fz,
                fz - fy,
                fy,
            )
        } else {
            (
                fetch(0, 0, 1),
                fetch(1, 0, 1),
                1.0 - fz,
                fz - fx,
                fx - fy,
                fy,
            )
        }
    } else if fz > fy {
        (
            fetch(0, 0, 1),
            fetch(0, 1, 1),
            1.0 - fz,
            fz - fy,
            fy - fx,
            fx,
        )
    } else if fz > fx {
        (
            fetch(0, 1, 0),
            fetch(0, 1, 1),
            1.0 - fy,
            fy - fz,
            fz - fx,
            fx,
        )
    } else {
        (
            fetch(0, 1, 0),
            fetch(1, 1, 0),
            1.0 - fy,
            fy - fx,
            fx - fz,
            fz,
        )
    };

    [
        (v000[0] * w0 + c1[0] * w1 + c2[0] * w2 + v111[0] * w3).clamp(0.0, 1.0),
        (v000[1] * w0 + c1[1] * w1 + c2[1] * w2 + v111[1] * w3).clamp(0.0, 1.0),
        (v000[2] * w0 + c1[2] * w1 + c2[2] * w2 + v111[2] * w3).clamp(0.0, 1.0),
    ]
}

fn rgb_to_hsl(rgb: [f32; 3]) -> [f32; 3] {
    let red = rgb[0].clamp(0.0, 1.0);
    let green = rgb[1].clamp(0.0, 1.0);
    let blue = rgb[2].clamp(0.0, 1.0);
    let max_c = red.max(green).max(blue);
    let min_c = red.min(green).min(blue);
    let lum = f32::midpoint(max_c, min_c);
    let delta = max_c - min_c;
    if delta <= 1e-5 {
        return [0.0, 0.0, lum];
    }
    let sat = if lum < 0.5 {
        delta / (max_c + min_c).max(1e-5)
    } else {
        delta / (2.0 - max_c - min_c).max(1e-5)
    };
    let mut hue = if (max_c - red).abs() <= f32::EPSILON {
        let mut hue_red = (green - blue) / delta;
        if green < blue {
            hue_red += 6.0;
        }
        hue_red
    } else if (max_c - green).abs() <= f32::EPSILON {
        (blue - red) / delta + 2.0
    } else {
        (red - green) / delta + 4.0
    };
    hue *= HUE_SECTOR_DEG;
    [hue, sat, lum]
}

fn hue_to_rgb(low: f32, high: f32, phase_in: f32) -> f32 {
    let phase = (phase_in + 1.0).fract();
    if phase < 1.0 / 6.0 {
        return low + (high - low) * 6.0 * phase;
    }
    if phase < 0.5 {
        return high;
    }
    if phase < 2.0 / 3.0 {
        return low + (high - low) * (2.0 / 3.0 - phase) * 6.0;
    }
    low
}

fn hsl_to_rgb(hsl: [f32; 3]) -> [f32; 3] {
    let [hue, sat, lum] = hsl;
    if sat <= 0.0 {
        return [lum, lum, lum];
    }
    let high = if lum < 0.5 {
        lum * (1.0 + sat)
    } else {
        lum + sat - lum * sat
    };
    let low = 2.0 * lum - high;
    let hue_norm = (hue / FULL_CIRCLE_DEG).clamp(0.0, 1.0);
    [
        hue_to_rgb(low, high, hue_norm + 1.0 / 3.0),
        hue_to_rgb(low, high, hue_norm),
        hue_to_rgb(low, high, hue_norm + 2.0 / 3.0),
    ]
}

fn apply_hsl_selective_color_cpu(rgb: [f32; 3], recipe: &FilmRecipe) -> [f32; 3] {
    let sat_bands = [
        recipe.hsl_sat_reds,
        recipe.hsl_sat_oranges,
        recipe.hsl_sat_yellows,
        recipe.hsl_sat_greens,
        recipe.hsl_sat_cyans,
        recipe.hsl_sat_blues,
        recipe.hsl_sat_purples,
        recipe.hsl_sat_magentas,
    ];
    let lum_bands = [
        recipe.hsl_lum_reds,
        recipe.hsl_lum_oranges,
        recipe.hsl_lum_yellows,
        recipe.hsl_lum_greens,
        recipe.hsl_lum_cyans,
        recipe.hsl_lum_blues,
        recipe.hsl_lum_purples,
        recipe.hsl_lum_magentas,
    ];
    if sat_bands.iter().all(|v| v.abs() < HSL_EPSILON)
        && lum_bands.iter().all(|v| v.abs() < HSL_EPSILON)
    {
        return rgb;
    }
    let mut hsl = rgb_to_hsl(rgb);
    let h = hsl[0];
    let mut sat_adj = 0.0f32;
    let mut lum_adj = 0.0f32;
    let mut total_w = 0.0f32;
    for (i, &center) in HUE_CENTERS_DEG.iter().enumerate() {
        let diff = (h - center).abs();
        let dist = diff.min(FULL_CIRCLE_DEG - diff);
        let w = (1.0 - dist / HSL_TRANSITION_WIDTH).clamp(0.0, 1.0);
        sat_adj += w * sat_bands[i];
        lum_adj += w * lum_bands[i];
        total_w += w;
    }
    if total_w <= 0.0 {
        return rgb;
    }
    sat_adj /= total_w;
    lum_adj /= total_w;
    if sat_adj.abs() < HSL_EPSILON && lum_adj.abs() < HSL_EPSILON {
        return rgb;
    }
    let chroma_mask = smoothstep(0.0, HSL_CHROMA_MASK_EDGE, hsl[1]);
    hsl[1] = (hsl[1] + sat_adj * chroma_mask).clamp(0.0, 1.0);
    hsl[2] = (hsl[2] + lum_adj * chroma_mask).clamp(0.0, 1.0);
    hsl_to_rgb(hsl)
}

fn apply_split_toning_cpu(rgb: [f32; 3], recipe: &FilmRecipe) -> [f32; 3] {
    if recipe.split_shadow_saturation <= 0.0 && recipe.split_highlight_saturation <= 0.0 {
        return rgb;
    }
    let luma = LUMA_R * rgb[0] + LUMA_G * rgb[1] + LUMA_B * rgb[2];
    let midpoint = 0.5 + recipe.split_balance * 0.5;
    let shadow_blend = smoothstep(midpoint, midpoint - SPLIT_TONE_BLEND_WIDTH, luma);
    let highlight_blend = smoothstep(midpoint, midpoint + SPLIT_TONE_BLEND_WIDTH, luma);

    let mut out = rgb;
    if recipe.split_shadow_saturation > 0.0 && shadow_blend > 0.0 {
        let rad = recipe.split_shadow_hue * DEG_TO_RAD;
        let tint = [
            0.5 + 0.5 * rad.cos(),
            0.5 + 0.5 * (rad - SPLIT_TONE_PHASE_OFFSET).cos(),
            0.5 + 0.5 * (rad + SPLIT_TONE_PHASE_OFFSET).cos(),
        ];
        let s = (shadow_blend * recipe.split_shadow_saturation).clamp(0.0, 1.0);
        for ch in 0..3 {
            let target = tint[ch] * luma * SPLIT_TONE_LUMA_SCALE;
            out[ch] = out[ch] * (1.0 - s) + target * s;
        }
    }
    if recipe.split_highlight_saturation > 0.0 && highlight_blend > 0.0 {
        let rad = recipe.split_highlight_hue * DEG_TO_RAD;
        let tint = [
            0.5 + 0.5 * rad.cos(),
            0.5 + 0.5 * (rad - SPLIT_TONE_PHASE_OFFSET).cos(),
            0.5 + 0.5 * (rad + SPLIT_TONE_PHASE_OFFSET).cos(),
        ];
        let s = (highlight_blend * recipe.split_highlight_saturation).clamp(0.0, 1.0);
        for ch in 0..3 {
            let target = tint[ch] * luma * SPLIT_TONE_LUMA_SCALE;
            out[ch] = out[ch] * (1.0 - s) + target * s;
        }
    }
    [
        out[0].clamp(0.0, 1.0),
        out[1].clamp(0.0, 1.0),
        out[2].clamp(0.0, 1.0),
    ]
}

const CLARITY_SPATIAL_DENOM: f32 = 2.0;
const HALATION_LUMA_THRESHOLD: f32 = 0.6;
const HALATION_STRENGTH_SCALE: f32 = 0.7;
const HALATION_GREEN_RATIO: f32 = 0.25;
const CAS_MIN_CONTRAST: f32 = 1e-5;
const CAS_WEIGHT_SCALE: f32 = -0.125;
const CAS_NEIGHBOR_COUNT: f32 = 4.0;
const SATURATION_EPSILON: f32 = 0.01;
const SUBTRACTIVE_DENSITY_STRENGTH: f32 = 0.14;
const SUBTRACTIVE_MIN_ATTENUATION: f32 = 0.72;
const LIGHT_LEAK_RED: f32 = 0.98;
const LIGHT_LEAK_GREEN: f32 = 0.31;

#[expect(
    clippy::cast_precision_loss,
    reason = "small [-2, 2] integer neighborhood offsets converted to f32 for Gaussian weight"
)]
fn apply_spatial_clarity_halation_cas_cpu(
    plane: &[[f32; 3]],
    img_w: usize,
    img_h: usize,
    recipe: &FilmRecipe,
) -> Vec<[f32; 3]> {
    if (recipe.clarity <= 0.0 && recipe.halation_amount <= 0.0 && recipe.sharpening <= 0.0)
        || img_w == 0
        || img_h == 0
    {
        return plane.to_vec();
    }
    let fetch = |px: usize, py: usize, ox: isize, oy: isize| -> [f32; 3] {
        let cx = px.saturating_add_signed(ox).min(img_w - 1);
        let cy = py.saturating_add_signed(oy).min(img_h - 1);
        plane[cy * img_w + cx]
    };
    let luma_of = |c: [f32; 3]| -> f32 { LUMA_R * c[0] + LUMA_G * c[1] + LUMA_B * c[2] };

    let mut out = Vec::with_capacity(plane.len());
    for py in 0..img_h {
        for px in 0..img_w {
            let mut color = fetch(px, py, 0, 0);
            let center_luma = luma_of(color);

            if recipe.clarity > 0.0 {
                let mut blur_luma = 0.0f32;
                let mut total_w = 0.0f32;
                for dy in -1_isize..=1 {
                    for dx in -1_isize..=1 {
                        let n = fetch(px, py, dx, dy);
                        let dist2 = (dx * dx + dy * dy) as f32;
                        let w = (-dist2 / CLARITY_SPATIAL_DENOM).exp();
                        blur_luma += luma_of(n) * w;
                        total_w += w;
                    }
                }
                let detail = center_luma - (blur_luma / total_w.max(1e-6));
                let delta = recipe.clarity * detail;
                color = [
                    (color[0] + delta).clamp(0.0, 1.0),
                    (color[1] + delta).clamp(0.0, 1.0),
                    (color[2] + delta).clamp(0.0, 1.0),
                ];
            }

            if recipe.halation_amount > 0.0 {
                let mut sum_excess = 0.0f32;
                let mut total_w = 0.0f32;
                for dy in -2_isize..=2 {
                    for dx in -2_isize..=2 {
                        let n_luma = luma_of(fetch(px, py, dx, dy));
                        let excess = (n_luma - HALATION_LUMA_THRESHOLD).max(0.0);
                        let dist2 = (dx * dx + dy * dy) as f32;
                        let w = (-dist2 / CLARITY_SPATIAL_DENOM).exp();
                        sum_excess += excess * w;
                        total_w += w;
                    }
                }
                let blurred_excess = sum_excess / total_w.max(1e-6);
                if blurred_excess > 0.0 {
                    let bloom = blurred_excess * recipe.halation_amount * HALATION_STRENGTH_SCALE;
                    color[0] = (color[0] + bloom).clamp(0.0, 1.0);
                    color[1] = (color[1] + bloom * HALATION_GREEN_RATIO).clamp(0.0, 1.0);
                }
            }

            if recipe.sharpening > 0.0 {
                let n_up = fetch(px, py, 0, -1);
                let n_left = fetch(px, py, -1, 0);
                let n_right = fetch(px, py, 1, 0);
                let n_down = fetch(px, py, 0, 1);
                for ch in 0..3 {
                    let mn = n_up[ch].min(n_left[ch]).min(n_right[ch]).min(n_down[ch]);
                    let mx = n_up[ch].max(n_left[ch]).max(n_right[ch]).max(n_down[ch]);
                    let amp = (mn.min(1.0 - mx) / (mx - mn).max(CAS_MIN_CONTRAST)).clamp(0.0, 1.0);
                    let w = amp.sqrt() * (CAS_WEIGHT_SCALE * recipe.sharpening);
                    let sum_n = n_up[ch] + n_left[ch] + n_right[ch] + n_down[ch];
                    let denom = (1.0 + CAS_NEIGHBOR_COUNT * w).max(CAS_MIN_CONTRAST);
                    color[ch] = ((color[ch] + sum_n * w) / denom).clamp(0.0, 1.0);
                }
            }

            out.push(color);
        }
    }
    out
}

/// Deterministic CPU reference grading pipeline matching `film_grade_image.tmpl.wgsl`.
// SAFETY-OF-CAST: Clamped [0.0, 1.0] RGB channels and bounded pixel coordinates are converted between usize/f32/u8.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1.0] RGB channels and bounded pixel coordinates are converted between usize, f32, and u8"
)]
#[must_use]
pub fn cpu_grade_rgb_reference(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Vec<u8> {
    let img_w = width as usize;
    let img_h = height as usize;
    let pixel_count = img_w * img_h;
    if pixel_count == 0 || rgb_bytes.len() < pixel_count * RGB_CHANNELS {
        return vec![0u8; pixel_count * RGB_CHANNELS];
    }

    let mut base_plane = Vec::with_capacity(pixel_count);
    for px_rgb in rgb_bytes
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .take(pixel_count)
    {
        base_plane.push([
            f32::from(px_rgb[0]) / U8_MAX_F32,
            f32::from(px_rgb[1]) / U8_MAX_F32,
            f32::from(px_rgb[2]) / U8_MAX_F32,
        ]);
    }
    let spatial_plane = apply_spatial_clarity_halation_cas_cpu(&base_plane, img_w, img_h, recipe);

    let mut out = vec![0u8; pixel_count * RGB_CHANNELS];
    let ev_gain = 2.0_f32.powf(recipe.exposure_compensation);
    let temp_factor = (recipe.temperature / NEUTRAL_KELVIN).clamp(WB_MIN_GAIN, WB_MAX_GAIN);
    let tint_factor = (recipe.tint / TINT_DIVISOR).clamp(-TINT_MAX_OFFSET, TINT_MAX_OFFSET);
    let awb_r = (1.0 / temp_factor).clamp(WB_MIN_GAIN, WB_MAX_GAIN);
    let awb_g = (1.0 - tint_factor).clamp(WB_MIN_GAIN, WB_MAX_GAIN);
    let awb_b = temp_factor.clamp(WB_MIN_GAIN, WB_MAX_GAIN);
    let cm = recipe.color_matrix_array();
    let lut_opt = resolve_active_lut_33(stock_id);

    for py in 0..img_h {
        let v_coord = (py as f32 + 0.5) / img_h.max(1) as f32;
        for px in 0..img_w {
            let u_coord = (px as f32 + 0.5) / img_w.max(1) as f32;
            let p_idx = py * img_w + px;
            let idx = p_idx * RGB_CHANNELS;
            let base_rgb = spatial_plane[p_idx];
            let red_in = base_rgb[0] * ev_gain * awb_r;
            let green_in = base_rgb[1] * ev_gain * awb_g;
            let blue_in = base_rgb[2] * ev_gain * awb_b;

            let (mr, mg, mb) = if recipe.monochrome_mode() {
                let [wr, wg, wb] = recipe.mono_contrast_filter.channel_weights();
                let mono_luma = (wr * red_in + wg * green_in + wb * blue_in).clamp(0.0, 1.0);
                (mono_luma, mono_luma, mono_luma)
            } else {
                (
                    (cm[0] * red_in + cm[1] * green_in + cm[2] * blue_in + cm[3]).clamp(0.0, 1.0),
                    (cm[4] * red_in + cm[5] * green_in + cm[6] * blue_in + cm[7]).clamp(0.0, 1.0),
                    (cm[8] * red_in + cm[9] * green_in + cm[10] * blue_in + cm[11]).clamp(0.0, 1.0),
                )
            };

            let mut red = evaluate_channel_curve_scalar(
                evaluate_master_curve_scalar(mr, recipe),
                recipe.curves_toe_r,
                recipe.curves_shoulder_r,
            );
            let mut green = evaluate_channel_curve_scalar(
                evaluate_master_curve_scalar(mg, recipe),
                recipe.curves_toe_g,
                recipe.curves_shoulder_g,
            );
            let mut blue = evaluate_channel_curve_scalar(
                evaluate_master_curve_scalar(mb, recipe),
                recipe.curves_toe_b,
                recipe.curves_shoulder_b,
            );

            [red, green, blue] = apply_hsl_selective_color_cpu([red, green, blue], recipe);

            let [wr, wg, wb] = recipe.mono_contrast_filter.channel_weights();
            let luma = wr * red + wg * green + wb * blue;
            red = (luma + (red - luma) * recipe.saturation).clamp(0.0, 1.0);
            green = (luma + (green - luma) * recipe.saturation).clamp(0.0, 1.0);
            blue = (luma + (blue - luma) * recipe.saturation).clamp(0.0, 1.0);
            if recipe.saturation > 1.0 + SATURATION_EPSILON {
                let max_c = red.max(green).max(blue);
                let min_c = red.min(green).min(blue);
                let chroma = max_c - min_c;
                let boost = recipe.saturation - 1.0;
                let density = (1.0 - SUBTRACTIVE_DENSITY_STRENGTH * chroma * chroma * boost)
                    .clamp(SUBTRACTIVE_MIN_ATTENUATION, 1.0);
                red *= density;
                green *= density;
                blue *= density;
            }

            [red, green, blue] = apply_split_toning_cpu([red, green, blue], recipe);

            if recipe.vignette_amount > 0.0 {
                let dist = ((u_coord - 0.5).powi(2) + (v_coord - 0.5).powi(2)).sqrt();
                let vig = 1.0
                    - recipe.vignette_amount
                        * smoothstep(VIGNETTE_INNER_RADIUS, VIGNETTE_OUTER_RADIUS, dist);
                red = (red * vig).clamp(0.0, 1.0);
                green = (green * vig).clamp(0.0, 1.0);
                blue = (blue * vig).clamp(0.0, 1.0);
            }

            if recipe.light_leak_intensity > 0.0 {
                let one_minus_u = (1.0 - u_coord).max(0.0);
                let leak = one_minus_u * one_minus_u * recipe.light_leak_intensity;
                red = (red + LIGHT_LEAK_RED * leak).clamp(0.0, 1.0);
                green = (green + LIGHT_LEAK_GREEN * leak).clamp(0.0, 1.0);
            }

            if let Some(ref lut_data) = lut_opt {
                [red, green, blue] = sample_packed_lut33_tetrahedral(lut_data, [red, green, blue]);
            }

            if recipe.grain_amount > 0.0 {
                [red, green, blue] = apply_cpu_film_grain_pixel(
                    [red, green, blue],
                    (px, py),
                    recipe.grain_amount,
                    recipe.grain_roughness,
                    recipe.grain_color_correlation,
                    recipe.time,
                );
            }

            out[idx] = (red * U8_MAX_F32) as u8;
            out[idx + 1] = (green * U8_MAX_F32) as u8;
            out[idx + 2] = (blue * U8_MAX_F32) as u8;
        }
    }
    out
}

/// Authentic silver-halide parabolic tonal distribution curve:
/// `W(L) = 4 * L * (1 - L)`.
///
/// Peak response is exactly 1.0 at midtone `L = 0.5`, with smooth quadratic
/// roll-off to 0.0 at pure shadows (`L = 0.0`) and pure highlights (`L = 1.0`).
#[inline]
#[must_use]
pub fn grain_tonal_weight_reference(luma: f32) -> f32 {
    let l = luma.clamp(0.0, 1.0);
    GRAIN_PARABOLIC_PEAK_FACTOR * l * (1.0 - l)
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "pixel coordinates and time seed are converted between usize, f32, and u32 for deterministic PRNG"
)]
fn apply_cpu_film_grain_pixel(
    rgb: [f32; 3],
    coords: (usize, usize),
    amount: f32,
    roughness: f32,
    color_correlation: f32,
    time_sec: f32,
) -> [f32; 3] {
    let luma = LUMA_R * rgb[0] + LUMA_G * rgb[1] + LUMA_B * rgb[2];
    let luma_scale = grain_tonal_weight_reference(luma);
    let clump_div =
        (1.0 + roughness.max(0.0) * GRAIN_ROUGHNESS_SCALE).clamp(1.0, GRAIN_MAX_CLUMP_DIV);
    let sx = ((coords.0 as f32) / clump_div) as u32;
    let sy = ((coords.1 as f32) / clump_div) as u32;
    let seed = (time_sec * GRAIN_TIME_FPS_SCALE) as u32;
    let hash_channel = |salt: u32| -> f32 {
        let mut state = sx.wrapping_mul(GRAIN_HASH_PRIME_X)
            ^ sy.wrapping_mul(GRAIN_HASH_PRIME_Y)
            ^ seed.wrapping_add(salt);
        state = state.wrapping_mul(GRAIN_HASH_MIX_A);
        state ^= state >> 11;
        state = state.wrapping_mul(GRAIN_HASH_MIX_B);
        state ^= state >> 15;
        ((state as f32) / (u32::MAX as f32)) * 2.0 - 1.0
    };
    let mono_noise = hash_channel(GRAIN_SALT_MONO);
    let corr = color_correlation.clamp(0.0, 1.0);
    let effective_amount = amount * (GRAIN_CURVE_BASE + GRAIN_CURVE_SLOPE * amount.clamp(0.0, 1.0));
    let amp = effective_amount * luma_scale * GRAIN_AMPLITUDE_SCALE;

    // Organic warm dye cloud dispersion without independent green noise:
    // Red layer is gently warmed, green is pure monochromatic, blue is slightly cooled.
    let warm_dispersion = [
        mono_noise * GRAIN_DYE_DISPERSION_RED,
        mono_noise * GRAIN_DYE_DISPERSION_GREEN,
        mono_noise * GRAIN_DYE_DISPERSION_BLUE,
    ];
    let final_noise = [
        warm_dispersion[0] + (mono_noise - warm_dispersion[0]) * corr,
        mono_noise,
        warm_dispersion[2] + (mono_noise - warm_dispersion[2]) * corr,
    ];

    [
        (rgb[0] + final_noise[0] * amp).clamp(0.0, 1.0),
        (rgb[1] + final_noise[1] * amp).clamp(0.0, 1.0),
        (rgb[2] + final_noise[2] * amp).clamp(0.0, 1.0),
    ]
}

/// Applies False Color IRE zones, Zebra highlight stripes, and Sobel Focus Peaking in-place.
// SAFETY-OF-CAST: Clamped [0.0, 255.0] luminance and pixel coordinates are converted between usize, f32, and u8.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] luminance and pixel coordinates are converted between usize, f32, and u8"
)]
pub fn apply_preview_overlays_in_place(
    rgb_bytes: &mut [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) {
    let img_w = width as usize;
    let img_h = height as usize;
    if img_w < 3 || img_h < 3 || rgb_bytes.len() < img_w * img_h * RGB_CHANNELS {
        return;
    }

    let mut luma_plane = vec![0.0f32; img_w * img_h];
    for (i, px_rgb) in rgb_bytes
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .take(img_w * img_h)
        .enumerate()
    {
        let red = f32::from(px_rgb[0]) / U8_MAX_F32;
        let green = f32::from(px_rgb[1]) / U8_MAX_F32;
        let blue = f32::from(px_rgb[2]) / U8_MAX_F32;
        luma_plane[i] = LUMA_R * red + LUMA_G * green + LUMA_B * blue;
    }
    let luma_at = |px: usize, py: usize| -> f32 { luma_plane[py * img_w + px] };

    for py in 0..img_h {
        for px in 0..img_w {
            let idx = (py * img_w + px) * RGB_CHANNELS;
            let mut sum = 0.0f32;
            let mut count = 0.0f32;
            for sy in py.saturating_sub(2)..=(py + 2).min(img_h - 1) {
                for sx in px.saturating_sub(2)..=(px + 2).min(img_w - 1) {
                    sum += luma_at(sx, sy);
                    count += 1.0;
                }
            }
            let smoothed_luma = sum / count;

            if recipe.false_color_enabled {
                let ire = smoothed_luma;
                let fc = if ire < FALSE_COLOR_CRUSH_MAX {
                    IRE_COLOR_CRUSH_PURPLE
                } else if ire < FALSE_COLOR_SHADOW_MAX {
                    IRE_COLOR_SHADOW_BLUE
                } else if (ire - FALSE_COLOR_MIDTONE_CENTER).abs() < FALSE_COLOR_MIDTONE_HALF_WIDTH
                {
                    IRE_COLOR_MID_GREEN
                } else if (FALSE_COLOR_SKIN_MIN..=FALSE_COLOR_SKIN_MAX).contains(&ire) {
                    IRE_COLOR_SKIN_AMBER
                } else if (FALSE_COLOR_SKIN_MAX..=FALSE_COLOR_SHOULDER_MAX).contains(&ire) {
                    IRE_COLOR_SHOULDER_YELLOW
                } else if ire > FALSE_COLOR_HIGHLIGHT_MIN {
                    IRE_COLOR_CLIP_RED
                } else {
                    let gray = (ire * U8_MAX_F32) as u8;
                    [gray, gray, gray]
                };
                rgb_bytes[idx..idx + 3].copy_from_slice(&fc);
                continue;
            }

            if recipe.zebra_stripes_enabled {
                let mut zebra_sum = 0.0f32;
                let mut zebra_count = 0.0f32;
                for sy in py.saturating_sub(4)..=(py + 4).min(img_h - 1) {
                    for sx in px.saturating_sub(4)..=(px + 4).min(img_w - 1) {
                        zebra_sum += luma_at(sx, sy);
                        zebra_count += 1.0;
                    }
                }
                if (zebra_sum / zebra_count) > ZEBRA_LUMA_THRESHOLD {
                    let stripe = ((px as f32 + py as f32 + recipe.time * ZEBRA_TIME_SPEED)
                        / ZEBRA_STRIPE_PERIOD)
                        .fract();
                    if stripe > 0.5 {
                        rgb_bytes[idx..idx + 3].copy_from_slice(&ZEBRA_STRIPE_COLOR);
                    }
                }
            }

            if recipe.peaking_sensitivity > 0.0
                && px > 0
                && px + 1 < img_w
                && py > 0
                && py + 1 < img_h
            {
                let gx = luma_at(px + 1, py) - luma_at(px - 1, py);
                let gy = luma_at(px, py + 1) - luma_at(px, py - 1);
                let edge = (gx * gx + gy * gy).sqrt();
                let threshold =
                    1.0 - recipe.peaking_sensitivity.clamp(0.0, 1.0) * PEAKING_SENSITIVITY_SCALE;
                if edge > threshold {
                    let pk = match recipe.peaking_color {
                        0 => PEAKING_COLOR_RED,
                        1 => PEAKING_COLOR_GREEN,
                        2 => PEAKING_COLOR_BLUE,
                        _ => PEAKING_COLOR_AMBER,
                    };
                    rgb_bytes[idx..idx + 3].copy_from_slice(&pk);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        presets::{FilmStockId, get_preset_lut_33, preset_for_stock},
        recipe::MonoContrastFilter,
    };

    #[test]
    fn test_mono_contrast_filter_red_darkens_blue_sky_and_preserves_neutral_gray() {
        // 3 pixels: [Blue sky (40, 120, 240), Warm red (230, 50, 40), Neutral gray (128, 128, 128)]
        let patches: [u8; 9] = [40, 120, 240, 230, 50, 40, 128, 128, 128];
        let mut base_recipe = preset_for_stock(FilmStockId::ClassicBw).recipe;
        base_recipe.is_raw = 0;
        base_recipe.grain_amount = 0.0;
        base_recipe.vignette_amount = 0.0;

        let mut none_recipe = base_recipe.clone();
        none_recipe.mono_contrast_filter = MonoContrastFilter::None;
        let none_out = cpu_grade_rgb_reference(&patches, 3, 1, &none_recipe, None);

        let mut red_recipe = base_recipe.clone();
        red_recipe.mono_contrast_filter = MonoContrastFilter::Red;
        let red_out = cpu_grade_rgb_reference(&patches, 3, 1, &red_recipe, None);

        // Red filter (#25) must measurably darken the blue patch vs None
        assert!(
            red_out[0] + 25 < none_out[0],
            "Expected Red filter to darken blue patch: red_out={} vs none_out={}",
            red_out[0],
            none_out[0]
        );
        // Red filter (#25) must measurably brighten the red patch vs None
        assert!(
            red_out[3] > none_out[3] + 25,
            "Expected Red filter to brighten red patch: red_out={} vs none_out={}",
            red_out[3],
            none_out[3]
        );
        // Neutral gray patch (128, 128, 128) must remain invariant across all 5 filters
        for &filter in MonoContrastFilter::all() {
            let mut r = base_recipe.clone();
            r.mono_contrast_filter = filter;
            let out = cpu_grade_rgb_reference(&patches, 3, 1, &r, None);
            assert!(
                out[6].abs_diff(none_out[6]) <= 1,
                "Neutral gray must remain invariant for {filter:?}: got {}, expected {}",
                out[6],
                none_out[6]
            );
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_mono_contrast_filter_gpu_cpu_parity_on_classic_bw() {
        use std::sync::Arc;

        use crate::gpu_compute_kernels::FilmicComputePipeline;

        let device: Option<Arc<dyn gpu_compute::ComputeDevice>> =
            if let Ok(ctx) = gpu_compute::vulkan::Context::new() {
                Some(Arc::new(ctx) as Arc<dyn gpu_compute::ComputeDevice>)
            } else if let Ok(dev) = gpu_compute::wgpu::WgpuDevice::new() {
                Some(Arc::new(dev) as Arc<dyn gpu_compute::ComputeDevice>)
            } else {
                None
            };
        let Some(device) = device else {
            return;
        };
        let pipeline = FilmicComputePipeline::new(device)
            .expect("FilmicComputePipeline::new should succeed for parity test");

        // 4x1 test strip: Blue sky, Foliage green, Warm red, Mid gray
        let input_rgb: [u8; 12] = [40, 120, 240, 50, 200, 60, 230, 55, 45, 128, 128, 128];
        let lut_33 = get_preset_lut_33(FilmStockId::ClassicBw);

        let mut base_recipe = preset_for_stock(FilmStockId::ClassicBw).recipe;
        base_recipe.is_raw = 0;
        base_recipe.grain_amount = 0.0;
        base_recipe.vignette_amount = 0.0;

        for &filter in MonoContrastFilter::all() {
            let mut recipe = base_recipe.clone();
            recipe.mono_contrast_filter = filter;

            let cpu_out =
                cpu_grade_rgb_reference(&input_rgb, 4, 1, &recipe, Some(FilmStockId::ClassicBw));
            let gpu_out = pipeline
                .process_rgb(
                    &input_rgb,
                    4,
                    1,
                    &recipe,
                    lut_33.as_deref().map(Vec::as_slice),
                )
                .expect("GPU process_rgb should succeed for MonoContrastFilter parity");

            for (idx, (&c, &g)) in cpu_out.iter().zip(gpu_out.iter()).enumerate() {
                assert!(
                    c.abs_diff(g) <= 2,
                    "GPU/CPU parity mismatch for {filter:?} at byte {idx}: cpu={c}, gpu={g}"
                );
            }
        }
    }
}
