//! CPU reference ISO-adaptive Poisson-Gaussian Bayer denoiser (`bayer_denoise.tmpl.wgsl`)
//! and post-demosaic 5×5 Opponent YCbCr NLM + 3×3 local Wiener micro-texture preservation.

use wide::f32x8;

use crate::{
    constants::{LUMA_B, LUMA_G, LUMA_R},
    recipe::FilmRecipe,
};

const INV_LUMA_G: f32 = 1.0 / LUMA_G;

const BAYER_INV_TWO_SIGMA_S_SQ: f32 = 0.083_333_336;
const BAYER_DENOISE_K_BASE: f32 = 1.10;
const BAYER_DENOISE_K_SLOPE: f32 = 2.80;
const BAYER_USER_SIGMA_SCALE: f32 = 0.018;
const BAYER_MIN_SIGMA_R_SQ: f32 = 1e-6;
const BAYER_GREEN_GUIDE_WEIGHT: f32 = 1.65;
const BAYER_MID_SAME_PHASE_WEIGHT: f32 = 0.50;

const NLM_PATCH_SAMPLES: f32 = 5.0;
const NLM_SEARCH_RADIUS: isize = 2;
const NLM_CHROMA_BASE_SIGMA: f32 = 0.085;
const NLM_LUMA_BASE_SIGMA: f32 = 0.055;
const NLM_DARK_SIGMA_BOOST: f32 = 0.12;
const NLM_ISO_SIGMA_GAIN: f32 = 2.4;
const NLM_MIN_STRENGTH: f32 = 0.001;
#[cfg(test)]
const NLM_SPATIAL_DENOM: f32 = 8.0;
/// Precomputed `exp(-(dx^2 + dy^2) / 8.0)` for `d2 = dx^2 + dy^2 in 0..=8` across 5×5 / 3×3 rings.
const NLM_SPATIAL_W_BY_D2: [f32; 9] = [
    1.0,
    0.882_496_9,
    0.778_800_8,
    0.687_289_3,
    0.606_530_66,
    0.535_261_45,
    0.472_366_54,
    0.416_862,
    0.367_879_45,
];
/// Spatial Gaussian weights for the 8 ring neighbors around `(0, 0)`:
/// `[(-1,-1), (0,-1), (1,-1), (-1,0), (1,0), (-1,1), (0,1), (1,1)]`.
const NLM_SPATIAL_W_RING_3X3: [f32; 8] = [
    NLM_SPATIAL_W_BY_D2[2],
    NLM_SPATIAL_W_BY_D2[1],
    NLM_SPATIAL_W_BY_D2[2],
    NLM_SPATIAL_W_BY_D2[1],
    NLM_SPATIAL_W_BY_D2[1],
    NLM_SPATIAL_W_BY_D2[2],
    NLM_SPATIAL_W_BY_D2[1],
    NLM_SPATIAL_W_BY_D2[2],
];
const NLM_CHROMA_PATCH_COLOR_WEIGHT: f32 = 0.18;
const CHROMA_IMPULSE_CLAMP_GAIN: f32 = 1.5;
const CHROMA_SPIKE_LUMA_THRESH: f32 = 0.12;
const LUMA_OUTLIER_DAMPING_SCALE: f32 = 0.55;
const WIENER_NOISE_FACTOR: f32 = 1.5;

#[inline]
fn luma_rgb(c: [f32; 3]) -> f32 {
    LUMA_R * c[0] + LUMA_G * c[1] + LUMA_B * c[2]
}

#[inline]
fn rgb_to_ycbcr_opponent(c: [f32; 3]) -> [f32; 3] {
    let y = luma_rgb(c);
    [y, c[2] - y, c[0] - y]
}

#[inline]
fn ycbcr_opponent_to_rgb(y: f32, cb: f32, cr: f32) -> [f32; 3] {
    let r = (y + cr).max(0.0);
    let b = (y + cb).max(0.0);
    let g = (y - (LUMA_R * cr + LUMA_B * cb) * INV_LUMA_G).max(0.0);
    [r, g, b]
}

struct BayerDenoiseCtx<'a> {
    samples: &'a [f32],
    width: usize,
    height: usize,
    black_lvl: f32,
    divisor: f32,
    dpc_thresh: f32,
    k_sq: f32,
    user_floor_sq: f32,
    noise_a: f32,
    noise_b: f32,
}

impl BayerDenoiseCtx<'_> {
    #[inline]
    fn load(&self, x: isize, y: isize) -> f32 {
        let cx = x
            .clamp(0, self.width.saturating_sub(1).cast_signed())
            .cast_unsigned();
        let cy = y
            .clamp(0, self.height.saturating_sub(1).cast_signed())
            .cast_unsigned();
        ((self.samples[cy * self.width + cx] - self.black_lvl) / self.divisor).clamp(0.0, 1.0)
    }

    #[inline]
    fn guide_mean(&self, x: isize, y: isize) -> f32 {
        0.25 * (self.load(x - 1, y)
            + self.load(x + 1, y)
            + self.load(x, y - 1)
            + self.load(x, y + 1))
    }

    fn denoise_pixel(&self, ix: isize, iy: isize) -> f32 {
        let mut center_val = self.load(ix, iy);
        let mut min_ring = self.load(ix - 2, iy - 2);
        let mut max_ring = min_ring;
        let mut sum_ring = 0.0_f32;
        for dy in (-2_isize..=2).step_by(2) {
            for dx in (-2_isize..=2).step_by(2) {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let n = self.load(ix + dx, iy + dy);
                min_ring = min_ring.min(n);
                max_ring = max_ring.max(n);
                sum_ring += n;
            }
        }
        let mean_ring = sum_ring * 0.125;
        if center_val > max_ring + self.dpc_thresh || center_val < min_ring - self.dpc_thresh {
            center_val = crate::constants::clamp_ordered_f32(center_val, min_ring, max_ring);
        }

        let y_est = f32::midpoint(center_val, mean_ring).max(0.0);
        let sigma_r_sq = (self.k_sq * (self.noise_a * y_est + self.noise_b) + self.user_floor_sq)
            .max(BAYER_MIN_SIGMA_R_SQ);
        let inv_two_sigma_r_sq = 1.0 / (2.0 * sigma_r_sq);
        let center_guide = self.guide_mean(ix, iy);

        let mut sum_val = 0.0_f32;
        let mut sum_w = 0.0_f32;
        for dy_i8 in (-4_i8..=4).step_by(2) {
            let dy = isize::from(dy_i8);
            for dx_i8 in (-4_i8..=4).step_by(2) {
                let dx = isize::from(dx_i8);
                let val = if dx == 0 && dy == 0 {
                    center_val
                } else {
                    self.load(ix + dx, iy + dy)
                };
                let guide_diff = self.guide_mean(ix + dx, iy + dy) - center_guide;
                let diff = val - center_val;
                let mid_sq = if (dx % 4 == 0) && (dy % 4 == 0) && (dx != 0 || dy != 0) {
                    let md = self.load(ix + dx / 2, iy + dy / 2) - center_val;
                    BAYER_MID_SAME_PHASE_WEIGHT * md * md
                } else {
                    0.0
                };
                let dist_sq = f32::from(dx_i8 * dx_i8 + dy_i8 * dy_i8) * BAYER_INV_TWO_SIGMA_S_SQ;
                let range_sq =
                    diff * diff + BAYER_GREEN_GUIDE_WEIGHT * guide_diff * guide_diff + mid_sq;
                let w = (-dist_sq - range_sq * inv_two_sigma_r_sq).exp();
                sum_val += val * w;
                sum_w += w;
            }
        }
        let denoised = sum_val / sum_w.max(1e-5);
        denoised * self.divisor + self.black_lvl
    }
}

/// Same-phase 5×5 (9×9 sensor span) heteroscedastic Poisson-Gaussian Bayer denoiser with
/// Green-gradient edge guide, matching `src/shaders/bayer_denoise.tmpl.wgsl`.
#[must_use]
pub fn denoise_bayer_plane_cpu(
    samples: &[f32],
    width: usize,
    height: usize,
    recipe: &FilmRecipe,
    noise_a: f32,
    noise_b: f32,
) -> Vec<f32> {
    if width == 0 || height == 0 || samples.len() < width * height {
        return samples.to_vec();
    }
    if recipe.denoise_luma <= 0.0 && recipe.denoise_chroma <= 0.0 {
        return samples[..width * height].to_vec();
    }
    let pc = crate::gpu_compute_kernels::create_push_constants(
        u32::try_from(width).unwrap_or(u32::MAX),
        u32::try_from(height).unwrap_or(u32::MAX),
        recipe,
        recipe.time,
        false,
    );
    let black_lvl = pc.black_level();
    let divisor = (1.0 - black_lvl).max(1e-5);
    let denoise_c = pc.denoise_chroma();
    let denoise_l = pc.denoise_luma();
    let eff_denoise = denoise_l.max(denoise_c * 0.80).clamp(0.0, 1.0);
    let k = eff_denoise * (BAYER_DENOISE_K_BASE + BAYER_DENOISE_K_SLOPE * eff_denoise);
    let user_floor = eff_denoise * BAYER_USER_SIGMA_SCALE;
    let ctx = BayerDenoiseCtx {
        samples,
        width,
        height,
        black_lvl,
        divisor,
        dpc_thresh: (pc.dpc_threshold() * (1.0 - 0.85 * denoise_c)).max(0.004),
        k_sq: k * k,
        user_floor_sq: user_floor * user_floor,
        noise_a,
        noise_b,
    };

    let mut out = vec![0.0_f32; width * height];
    let process_row = |(py, out_row): (usize, &mut [f32])| {
        let iy = py.cast_signed();
        for (px, slot) in out_row.iter_mut().enumerate() {
            *slot = ctx.denoise_pixel(px.cast_signed(), iy);
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    if width.saturating_mul(height) >= super::MIN_CPU_PARALLEL_PIXELS {
        use rayon::prelude::*;
        out.par_chunks_exact_mut(width)
            .enumerate()
            .for_each(process_row);
        return out;
    }
    out.chunks_exact_mut(width)
        .enumerate()
        .for_each(process_row);
    out
}

#[inline]
fn clamped_px(plane: &[[f32; 3]], img_w: usize, img_h: usize, x: isize, y: isize) -> [f32; 3] {
    let cx = x
        .clamp(0, img_w.saturating_sub(1).cast_signed())
        .cast_unsigned();
    let cy = y
        .clamp(0, img_h.saturating_sub(1).cast_signed())
        .cast_unsigned();
    plane[cy * img_w + cx]
}

#[inline]
fn patch_ycbcr_diff_sq(a: [f32; 3], b: [f32; 3], cw: f32) -> f32 {
    let ya = rgb_to_ycbcr_opponent(a);
    let yb = rgb_to_ycbcr_opponent(b);
    let dy = ya[0] - yb[0];
    let dcb = ya[1] - yb[1];
    let dcr = ya[2] - yb[2];
    dy * dy + cw * (dcb * dcb + dcr * dcr)
}

#[inline]
fn compute_patch_distance_cpu(
    plane: &[[f32; 3]],
    img_w: usize,
    img_h: usize,
    (ix, iy): (isize, isize),
    (dx, dy): (isize, isize),
    for_chroma: bool,
) -> f32 {
    let cw = if for_chroma {
        NLM_CHROMA_PATCH_COLOR_WEIGHT
    } else {
        0.0
    };
    let c0 = clamped_px(plane, img_w, img_h, ix, iy);
    let c0_off = clamped_px(plane, img_w, img_h, ix + dx, iy + dy);
    let d0_y = luma_rgb(c0) - luma_rgb(c0_off);
    let p1 = patch_ycbcr_diff_sq(
        clamped_px(plane, img_w, img_h, ix, iy - 1),
        clamped_px(plane, img_w, img_h, ix + dx, iy + dy - 1),
        cw,
    );
    let p2 = patch_ycbcr_diff_sq(
        clamped_px(plane, img_w, img_h, ix, iy + 1),
        clamped_px(plane, img_w, img_h, ix + dx, iy + dy + 1),
        cw,
    );
    let p3 = patch_ycbcr_diff_sq(
        clamped_px(plane, img_w, img_h, ix - 1, iy),
        clamped_px(plane, img_w, img_h, ix + dx - 1, iy + dy),
        cw,
    );
    let p4 = patch_ycbcr_diff_sq(
        clamped_px(plane, img_w, img_h, ix + 1, iy),
        clamped_px(plane, img_w, img_h, ix + dx + 1, iy + dy),
        cw,
    );
    (d0_y * d0_y + p1 + p2 + p3 + p4) / NLM_PATCH_SAMPLES
}

#[derive(Clone, Copy)]
struct Ring3x3YCbCrSimd {
    y: f32x8,
    cb: f32x8,
    cr: f32x8,
}

#[inline]
fn load_ring_3x3_ycbcr_simd(
    plane: &[[f32; 3]],
    (img_w, img_h): (usize, usize),
    (ix, iy): (isize, isize),
) -> Ring3x3YCbCrSimd {
    let p0 = clamped_px(plane, img_w, img_h, ix - 1, iy - 1);
    let p1 = clamped_px(plane, img_w, img_h, ix, iy - 1);
    let p2 = clamped_px(plane, img_w, img_h, ix + 1, iy - 1);
    let p3 = clamped_px(plane, img_w, img_h, ix - 1, iy);
    let p4 = clamped_px(plane, img_w, img_h, ix + 1, iy);
    let p5 = clamped_px(plane, img_w, img_h, ix - 1, iy + 1);
    let p6 = clamped_px(plane, img_w, img_h, ix, iy + 1);
    let p7 = clamped_px(plane, img_w, img_h, ix + 1, iy + 1);
    let r = f32x8::from([p0[0], p1[0], p2[0], p3[0], p4[0], p5[0], p6[0], p7[0]]);
    let g = f32x8::from([p0[1], p1[1], p2[1], p3[1], p4[1], p5[1], p6[1], p7[1]]);
    let b = f32x8::from([p0[2], p1[2], p2[2], p3[2], p4[2], p5[2], p6[2], p7[2]]);
    let y = r * f32x8::splat(LUMA_R) + g * f32x8::splat(LUMA_G) + b * f32x8::splat(LUMA_B);
    Ring3x3YCbCrSimd {
        y,
        cb: b - y,
        cr: r - y,
    }
}

#[inline]
fn lane_min_max_f32x8(v: f32x8) -> (f32, f32) {
    let arr = v.to_array();
    let mut mn = arr[0];
    let mut mx = arr[0];
    for &lane in &arr[1..] {
        mn = mn.min(lane);
        mx = mx.max(lane);
    }
    (mn, mx)
}

/// Evaluates 3×3 ring min/max bounds and local luma variance from preloaded `wide::f32x8` vectors.
#[inline]
fn ring_bounds_and_var_from_simd(
    ring: &Ring3x3YCbCrSimd,
    (img_w, img_h): (usize, usize),
    center_ycbcr: [f32; 3],
) -> ([f32; 3], [f32; 3], f32) {
    let center_luma = center_ycbcr[0];
    let sum_y = center_luma + ring.y.reduce_add();
    let sum_y2 = center_luma * center_luma + (ring.y * ring.y).reduce_add();
    let (min_v, max_v) = if img_w <= 1 && img_h <= 1 {
        (center_ycbcr, center_ycbcr)
    } else {
        let (min_luma, max_luma) = lane_min_max_f32x8(ring.y);
        let (min_blue, max_blue) = lane_min_max_f32x8(ring.cb);
        let (min_red, max_red) = lane_min_max_f32x8(ring.cr);
        ([min_luma, min_blue, min_red], [max_luma, max_blue, max_red])
    };
    let mean_y = sum_y * (1.0 / 9.0);
    let var_loc = (sum_y2 * (1.0 / 9.0) - mean_y * mean_y).max(0.0);
    (min_v, max_v, var_loc)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum OpponentDenoiseKernel {
    PatchNlm5x5,
    PreviewBilateral3x3,
}

/// Applies Opponent `YCbCr` chroma-first 5×5 patch NLM + local 3×3 Wiener (`detail_keep`)
/// micro-texture preservation at `(px, py)`, matching `apply_nlm_denoise` (`PREVIEW = false`)
/// in `pregrade_optics.tmpl.wgsl`.
#[must_use]
pub fn apply_opponent_ycbcr_5x5_nlm_and_wiener_pixel(
    plane: &[[f32; 3]],
    dims: (usize, usize),
    coords: (usize, usize),
    center_color: [f32; 3],
    recipe: &FilmRecipe,
    noise_and_preserve: (f32, f32, f32),
) -> [f32; 3] {
    apply_opponent_ycbcr_denoise_and_wiener_pixel(
        plane,
        dims,
        coords,
        center_color,
        recipe,
        noise_and_preserve,
        OpponentDenoiseKernel::PatchNlm5x5,
    )
}

/// Applies the live-preview 3×3 8-neighbor direct Opponent `YCbCr` bilateral + local 3×3 Wiener
/// (`detail_keep`) fast path at `(px, py)`, matching `apply_nlm_denoise` (`PREVIEW = true`) in
/// `pregrade_optics.tmpl.wgsl`.
#[must_use]
pub fn apply_opponent_ycbcr_3x3_preview_bilateral_and_wiener_pixel(
    plane: &[[f32; 3]],
    dims: (usize, usize),
    coords: (usize, usize),
    center_color: [f32; 3],
    recipe: &FilmRecipe,
    noise_and_preserve: (f32, f32, f32),
) -> [f32; 3] {
    apply_opponent_ycbcr_denoise_and_wiener_pixel(
        plane,
        dims,
        coords,
        center_color,
        recipe,
        noise_and_preserve,
        OpponentDenoiseKernel::PreviewBilateral3x3,
    )
}

#[derive(Clone, Copy)]
struct DenoiseNeighborhoodAccum {
    sum_cbcr: [f32; 2],
    weight_c: f32,
    sum_luma: f32,
    weight_l: f32,
}

#[derive(Clone, Copy)]
struct DenoiseCenterState {
    ycbcr: [f32; 3],
    min_v: [f32; 3],
    max_v: [f32; 3],
    despike_chroma: [f32; 2],
    despike_y: f32,
    h2_c: f32,
    h2_l: f32,
    do_chroma: bool,
    do_luma: bool,
}

#[inline]
fn accumulate_preview_bilateral_3x3_simd(
    ring: &Ring3x3YCbCrSimd,
    state: &DenoiseCenterState,
) -> DenoiseNeighborhoodAccum {
    let spatial_w = f32x8::from(NLM_SPATIAL_W_RING_3X3);
    let dy = f32x8::splat(state.ycbcr[0]) - ring.y;
    let dy_sq = dy * dy;

    let mut accum = DenoiseNeighborhoodAccum {
        sum_cbcr: state.despike_chroma,
        weight_c: 1.0,
        sum_luma: state.despike_y,
        weight_l: 1.0,
    };

    if state.do_chroma {
        let lo_blue = state.min_v[1].min(state.max_v[1]);
        let hi_blue = state.min_v[1].max(state.max_v[1]);
        let lo_red = state.min_v[2].min(state.max_v[2]);
        let hi_red = state.min_v[2].max(state.max_v[2]);
        let sample_blue = ring
            .cb
            .max(f32x8::splat(lo_blue))
            .min(f32x8::splat(hi_blue));
        let sample_red = ring.cr.max(f32x8::splat(lo_red)).min(f32x8::splat(hi_red));
        let d_blue = f32x8::splat(state.ycbcr[1]) - ring.cb;
        let d_red = f32x8::splat(state.ycbcr[2]) - ring.cr;
        let dist_c =
            dy_sq + f32x8::splat(NLM_CHROMA_PATCH_COLOR_WEIGHT) * (d_blue * d_blue + d_red * d_red);
        let wc = spatial_w * (-dist_c * f32x8::splat(1.0 / state.h2_c)).exp();
        accum.sum_cbcr[0] += (sample_blue * wc).reduce_add();
        accum.sum_cbcr[1] += (sample_red * wc).reduce_add();
        accum.weight_c += wc.reduce_add();
    }

    if state.do_luma {
        let wl = spatial_w * (-dy_sq * f32x8::splat(1.0 / state.h2_l)).exp();
        accum.sum_luma += (ring.y * wl).reduce_add();
        accum.weight_l += wl.reduce_add();
    }

    accum
}

fn accumulate_patch_nlm_5x5_neighborhood(
    plane: &[[f32; 3]],
    dims: (usize, usize),
    coords: (isize, isize),
    state: &DenoiseCenterState,
) -> DenoiseNeighborhoodAccum {
    let mut accum = DenoiseNeighborhoodAccum {
        sum_cbcr: state.despike_chroma,
        weight_c: 1.0,
        sum_luma: state.despike_y,
        weight_l: 1.0,
    };
    let inv_h2_c = 1.0 / state.h2_c;
    let inv_h2_l = 1.0 / state.h2_l;
    for dy in -NLM_SEARCH_RADIUS..=NLM_SEARCH_RADIUS {
        for dx in -NLM_SEARCH_RADIUS..=NLM_SEARCH_RADIUS {
            if dx == 0 && dy == 0 {
                continue;
            }
            let n_ycbcr = rgb_to_ycbcr_opponent(clamped_px(
                plane,
                dims.0,
                dims.1,
                coords.0 + dx,
                coords.1 + dy,
            ));
            let spatial_w = NLM_SPATIAL_W_BY_D2[(dx * dx + dy * dy).cast_unsigned()];
            if state.do_chroma {
                let sample_chroma = [
                    crate::constants::clamp_ordered_f32(n_ycbcr[1], state.min_v[1], state.max_v[1]),
                    crate::constants::clamp_ordered_f32(n_ycbcr[2], state.min_v[2], state.max_v[2]),
                ];
                let dist_c =
                    compute_patch_distance_cpu(plane, dims.0, dims.1, coords, (dx, dy), true);
                let w = spatial_w * (-dist_c * inv_h2_c).exp();
                accum.sum_cbcr[0] += sample_chroma[0] * w;
                accum.sum_cbcr[1] += sample_chroma[1] * w;
                accum.weight_c += w;
            }
            if state.do_luma {
                let dist_l =
                    compute_patch_distance_cpu(plane, dims.0, dims.1, coords, (dx, dy), false);
                let w = spatial_w * (-dist_l * inv_h2_l).exp();
                accum.sum_luma += n_ycbcr[0] * w;
                accum.weight_l += w;
            }
        }
    }
    accum
}

fn apply_opponent_ycbcr_denoise_and_wiener_pixel(
    plane: &[[f32; 3]],
    (img_w, img_h): (usize, usize),
    (px, py): (usize, usize),
    center_color: [f32; 3],
    recipe: &FilmRecipe,
    (noise_a, noise_b, luma_detail_preserve): (f32, f32, f32),
    kernel: OpponentDenoiseKernel,
) -> [f32; 3] {
    let do_chroma = recipe.denoise_chroma > 0.0;
    let do_luma = recipe.denoise_luma > 0.0;
    if !do_chroma && !do_luma {
        return center_color;
    }

    let (ix, iy) = (px.cast_signed(), py.cast_signed());
    let center_ycbcr = rgb_to_ycbcr_opponent(center_color);
    let center_luma = center_ycbcr[0];
    let ring = load_ring_3x3_ycbcr_simd(plane, (img_w, img_h), (ix, iy));
    let (min_v, max_v, var_loc) =
        ring_bounds_and_var_from_simd(&ring, (img_w, img_h), center_ycbcr);

    let clamped_chroma = [
        crate::constants::clamp_ordered_f32(center_ycbcr[1], min_v[1], max_v[1]),
        crate::constants::clamp_ordered_f32(center_ycbcr[2], min_v[2], max_v[2]),
    ];
    let impulse_t = (recipe.denoise_chroma * CHROMA_IMPULSE_CLAMP_GAIN).clamp(0.0, 1.0);
    let despike_chroma = [
        center_ycbcr[1] + (clamped_chroma[0] - center_ycbcr[1]) * impulse_t,
        center_ycbcr[2] + (clamped_chroma[1] - center_ycbcr[2]) * impulse_t,
    ];

    let chroma_spike = (center_ycbcr[1] - clamped_chroma[0])
        .abs()
        .max((center_ycbcr[2] - clamped_chroma[1]).abs());
    let clamped_y = crate::constants::clamp_ordered_f32(center_luma, min_v[0], max_v[0]);
    let spike_luma_t =
        ((chroma_spike - CHROMA_SPIKE_LUMA_THRESH) * 4.0).clamp(0.0, 1.0) * impulse_t;
    let luma_outlier_t = spike_luma_t.max(recipe.denoise_luma * LUMA_OUTLIER_DAMPING_SCALE * 0.5);
    let despike_y = center_luma + (clamped_y - center_luma) * luma_outlier_t;

    let luma_norm = despike_y.clamp(0.0, 1.0);
    let var_noise = (noise_a * luma_norm.max(0.02) + noise_b).max(1e-6);
    let sigma_noise = var_noise.sqrt();

    let sigma_c = (NLM_CHROMA_BASE_SIGMA
        + NLM_DARK_SIGMA_BOOST * (1.0 - luma_norm)
        + NLM_ISO_SIGMA_GAIN * sigma_noise)
        * recipe.denoise_chroma.max(NLM_MIN_STRENGTH);
    let sigma_l = (NLM_LUMA_BASE_SIGMA
        + 0.5 * NLM_DARK_SIGMA_BOOST * (1.0 - luma_norm)
        + NLM_ISO_SIGMA_GAIN * sigma_noise)
        * recipe.denoise_luma.max(NLM_MIN_STRENGTH);

    let state = DenoiseCenterState {
        ycbcr: center_ycbcr,
        min_v,
        max_v,
        despike_chroma,
        despike_y,
        h2_c: 2.0 * sigma_c * sigma_c,
        h2_l: 2.0 * sigma_l * sigma_l,
        do_chroma,
        do_luma,
    };
    let accum = match kernel {
        OpponentDenoiseKernel::PreviewBilateral3x3 => {
            accumulate_preview_bilateral_3x3_simd(&ring, &state)
        }
        OpponentDenoiseKernel::PatchNlm5x5 => {
            accumulate_patch_nlm_5x5_neighborhood(plane, (img_w, img_h), (ix, iy), &state)
        }
    };

    let mut out_y = despike_y;
    let mut out_chroma = [center_ycbcr[1], center_ycbcr[2]];
    if do_chroma && accum.weight_c > 0.0 {
        let smooth_chroma = [
            accum.sum_cbcr[0] / accum.weight_c,
            accum.sum_cbcr[1] / accum.weight_c,
        ];
        let t_c = recipe.denoise_chroma.clamp(0.0, 1.0);
        out_chroma[0] = despike_chroma[0] + (smooth_chroma[0] - despike_chroma[0]) * t_c;
        out_chroma[1] = despike_chroma[1] + (smooth_chroma[1] - despike_chroma[1]) * t_c;
    }
    if do_luma && accum.weight_l > 0.0 {
        let smooth_l = accum.sum_luma / accum.weight_l;
        let detail_keep =
            ((var_loc - WIENER_NOISE_FACTOR * var_noise) / var_loc.max(1e-6)).clamp(0.0, 1.0);
        let preserve = luma_detail_preserve.clamp(0.0, 1.0);
        let nlm_y = despike_y + (smooth_l - despike_y) * recipe.denoise_luma.clamp(0.0, 1.0);
        out_y = nlm_y + (despike_y - nlm_y) * (preserve * detail_keep);
    }
    ycbcr_opponent_to_rgb(out_y, out_chroma[0], out_chroma[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precomputed_nlm_spatial_weights_match_exact_exp() {
        for (d2, &weight) in NLM_SPATIAL_W_BY_D2.iter().enumerate() {
            #[expect(
                clippy::cast_precision_loss,
                reason = "d2 in 0..=8 fits losslessly in f32"
            )]
            let exact = (-(d2 as f32) / NLM_SPATIAL_DENOM).exp();
            assert!(
                (weight - exact).abs() < 1.0e-6,
                "spatial weight mismatch at d2={d2}: lut={weight} exact={exact}"
            );
        }
    }

    fn scalar_3x3_preview_bilateral_reference(
        plane: &[[f32; 3]],
        (w, h): (usize, usize),
        center: [f32; 3],
        (dc, dl): (f32, f32),
    ) -> [f32; 3] {
        let c_ycc = rgb_to_ycbcr_opponent(center);
        let mut min_v = [f32::INFINITY; 3];
        let mut max_v = [f32::NEG_INFINITY; 3];
        let mut sum_y = c_ycc[0];
        let mut sum_y2 = c_ycc[0] * c_ycc[0];
        for dy in -1_isize..=1 {
            for dx in -1_isize..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let n = rgb_to_ycbcr_opponent(clamped_px(plane, w, h, 2 + dx, 2 + dy));
                sum_y += n[0];
                sum_y2 += n[0] * n[0];
                for i in 0..3 {
                    min_v[i] = min_v[i].min(n[i]);
                    max_v[i] = max_v[i].max(n[i]);
                }
            }
        }
        let mean_y = sum_y / 9.0;
        let var_loc = (sum_y2 / 9.0 - mean_y * mean_y).max(0.0);
        let clamped_blue = crate::constants::clamp_ordered_f32(c_ycc[1], min_v[1], max_v[1]);
        let clamped_red = crate::constants::clamp_ordered_f32(c_ycc[2], min_v[2], max_v[2]);
        let imp = (dc * CHROMA_IMPULSE_CLAMP_GAIN).clamp(0.0, 1.0);
        let despike_blue = c_ycc[1] + (clamped_blue - c_ycc[1]) * imp;
        let despike_red = c_ycc[2] + (clamped_red - c_ycc[2]) * imp;
        let spike = (c_ycc[1] - clamped_blue)
            .abs()
            .max((c_ycc[2] - clamped_red).abs());
        let clamped_luma = crate::constants::clamp_ordered_f32(c_ycc[0], min_v[0], max_v[0]);
        let l_out_t = (((spike - CHROMA_SPIKE_LUMA_THRESH) * 4.0).clamp(0.0, 1.0) * imp)
            .max(dl * LUMA_OUTLIER_DAMPING_SCALE * 0.5);
        let dsp_y = c_ycc[0] + (clamped_luma - c_ycc[0]) * l_out_t;
        let ln = dsp_y.clamp(0.0, 1.0);
        let vn = (0.002 * ln.max(0.02) + 0.0005).max(1e-6);
        let sn = vn.sqrt();
        let sc =
            (NLM_CHROMA_BASE_SIGMA + NLM_DARK_SIGMA_BOOST * (1.0 - ln) + NLM_ISO_SIGMA_GAIN * sn)
                * dc.max(NLM_MIN_STRENGTH);
        let sl = (NLM_LUMA_BASE_SIGMA
            + 0.5 * NLM_DARK_SIGMA_BOOST * (1.0 - ln)
            + NLM_ISO_SIGMA_GAIN * sn)
            * dl.max(NLM_MIN_STRENGTH);
        let (mut sum_blue, mut sum_red, mut wc, mut sum_luma, mut wl) =
            (despike_blue, despike_red, 1.0_f32, dsp_y, 1.0_f32);
        for dy in -1_isize..=1 {
            for dx in -1_isize..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let n = rgb_to_ycbcr_opponent(clamped_px(plane, w, h, 2 + dx, 2 + dy));
                #[expect(clippy::cast_precision_loss, reason = "small offsets fit in f32")]
                let sw = (-((dx * dx + dy * dy) as f32) / NLM_SPATIAL_DENOM).exp();
                let d_luma = c_ycc[0] - n[0];
                if dc > 0.0 {
                    let d_blue = c_ycc[1] - n[1];
                    let d_red = c_ycc[2] - n[2];
                    let dist = d_luma * d_luma
                        + NLM_CHROMA_PATCH_COLOR_WEIGHT * (d_blue * d_blue + d_red * d_red);
                    let weight = sw * (-dist / (2.0 * sc * sc)).exp();
                    sum_blue +=
                        crate::constants::clamp_ordered_f32(n[1], min_v[1], max_v[1]) * weight;
                    sum_red +=
                        crate::constants::clamp_ordered_f32(n[2], min_v[2], max_v[2]) * weight;
                    wc += weight;
                }
                if dl > 0.0 {
                    let weight = sw * (-(d_luma * d_luma) / (2.0 * sl * sl)).exp();
                    sum_luma += n[0] * weight;
                    wl += weight;
                }
            }
        }
        let out_blue = if dc > 0.0 {
            despike_blue + (sum_blue / wc - despike_blue) * dc
        } else {
            c_ycc[1]
        };
        let out_red = if dc > 0.0 {
            despike_red + (sum_red / wc - despike_red) * dc
        } else {
            c_ycc[2]
        };
        let out_y = if dl > 0.0 {
            let keep = ((var_loc - WIENER_NOISE_FACTOR * vn) / var_loc.max(1e-6)).clamp(0.0, 1.0);
            let ny = dsp_y + (sum_luma / wl - dsp_y) * dl;
            ny + (dsp_y - ny) * (0.8 * keep)
        } else {
            dsp_y
        };
        ycbcr_opponent_to_rgb(out_y, out_blue, out_red)
    }

    #[test]
    fn simd_3x3_preview_bilateral_matches_exact_scalar_reference() {
        const W: usize = 5;
        const H: usize = 5;
        let mut plane = Vec::with_capacity(W * H);
        for y in 0..H {
            for x in 0..W {
                let fx = f32::from(u8::try_from(x).expect("x < 5")) / 4.0;
                let fy = f32::from(u8::try_from(y).expect("y < 5")) / 4.0;
                let xor_f = f32::from(u8::try_from(x ^ y).expect("x^y < 8"));
                plane.push([
                    (0.15 + 0.65 * fx + 0.1 * (xor_f * 0.25)).clamp(0.0, 1.0),
                    (0.20 + 0.55 * fy).clamp(0.0, 1.0),
                    (0.10 + 0.70 * (1.0 - fx) * fy).clamp(0.0, 1.0),
                ]);
            }
        }
        for (dc, dl) in [(0.12_f32, 0.0_f32), (0.0, 0.25), (0.20, 0.30)] {
            let recipe = FilmRecipe {
                denoise_chroma: dc,
                denoise_luma: dl,
                ..FilmRecipe::default()
            };
            let center = plane[2 * W + 2];
            let simd_out = apply_opponent_ycbcr_3x3_preview_bilateral_and_wiener_pixel(
                &plane,
                (W, H),
                (2, 2),
                center,
                &recipe,
                (0.002, 0.0005, 0.8),
            );
            let expected = scalar_3x3_preview_bilateral_reference(&plane, (W, H), center, (dc, dl));
            for ch in 0..3 {
                assert!(
                    (simd_out[ch] - expected[ch]).abs() < 2.0e-6,
                    "SIMD 3x3 bilateral mismatch ({dc}, {dl}) ch={ch}: simd={} ref={}",
                    simd_out[ch],
                    expected[ch]
                );
            }
        }
    }
}
