//! Fujifilm `6×6` X-Trans burst alignment (`3×3` superblock luminance pyramid), same-color
//! separable Catmull-Rom subgrid resampling, `wide::f32x8` SIMD Wiener ghost-rejected + HDR
//! merging, and shared GPU uniform structs for `burst_align_merge.tmpl.wgsl`.

use dng_io::{CfaColor, DngNoiseModel, RawCfaLayout, XTransCfaPattern};
#[cfg(feature = "gpu")]
use gpu_compute::layout::ShaderType;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use super::{
    BurstAccumSpec, BurstFrameRole, BurstHighlightSafeguard, BurstMergeMode, BurstWeightSimdInput,
    DEFAULT_BURST_NOISE_ISO, LinearBurstFrame, MAX_VARIANCE_SAMPLE_BLOCKS, MergedLinearBurst,
    VarianceTracker, WarpedSameColorCfa, clip_reliability_from_rmax_scalar,
    clip_reliability_from_rmax_simd, eval_pixel_weight_simd, plan_burst_exposure_schedule,
    pyramid_exposure_params, weights,
};
use crate::{
    RawDevelopError,
    alignment::{
        BurstAlignmentWarp, CfaLumaPyramid, estimate_ransac_homography, refine_dense_tile_flow,
    },
    constants::{
        WIENER_GHOST_QUAD_POINT_WEIGHT, XTRANS_BURST_SUPERBLOCK_DIM, XTRANS_CATMULL_SCALE_G,
        XTRANS_CATMULL_SCALE_RB, clamp_ordered_f32, f32_round_isize, f64_to_f32,
        pack_cfa_quad_colors, usize_to_f32,
    },
};

const SIMD_LANES: usize = 8;
const XTRANS_PERIOD: usize = 6;
const XTRANS_DIFF_RADIUS: usize = 3;
const XTRANS_DIFF_RADIUS_I: isize = 3;
const XTRANS_GREEN_CR_RADIUS: isize = 2;
const XTRANS_RB_CR_RADIUS: isize = 3;
const BLOCK_BAYER_U32: u32 = 2;
const BLOCK_XTRANS_U32: u32 = 3;
const INV_NINE: f32 = 1.0 / 9.0;
const EXACT_SAMPLE_EPS: f32 = 1.0e-4;
const XTRANS_FALLBACK_IDW_EPS: f32 = 0.05;
const XTRANS_CATMULL_MIN_DEN: f32 = 0.25;
const FALLBACK_POS_DEN_EPS: f32 = 1.0e-6;
const EXPOSURE_SCALE_FLOOR: f32 = 1.0e-12;
const CATMULL_C15: f32 = 1.5;
const CATMULL_C25: f32 = 2.5;
const CATMULL_C05: f32 = 0.5;
const CATMULL_C40: f32 = 4.0;
const CATMULL_C20: f32 = 2.0;

/// Uniform flag bit activating radiometric exposure-bracket HDR weighting.
pub const BURST_GPU_FLAG_IS_HDR: u32 = 1 << 0;
/// Uniform flag bit marking the reference frame accumulation pass.
pub const BURST_GPU_FLAG_IS_REF: u32 = 1 << 1;
/// Uniform flag bit marking the shortest-exposure (darkest) HDR safeguard frame.
pub const BURST_GPU_FLAG_IS_DARKEST: u32 = 1 << 2;
/// Uniform flag bit short-circuiting the CFA warp to exact identity copy.
pub const BURST_GPU_FLAG_IDENTITY_WARP: u32 = 1 << 3;

/// 208-byte GPU uniform buffer matching `struct BurstGpuUniforms` in `burst_align_merge.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable, ShaderType))]
pub struct BurstGpuUniforms {
    /// `[width, height, block_size (2=Bayer, 3=XTrans), flags]`.
    pub dims: [u32; 4],
    /// `[l0_w, l0_h, grid_cols, grid_rows]`.
    pub flow_dims: [u32; 4],
    /// `[tile_quad_dim, superblock_dim, stride_quads, half_quads]`.
    pub flow_meta: [u32; 4],
    /// Bayer `[packed_2x2, 0, 0, 0]` or X-Trans `[w0, w1, w2, 0]`.
    pub packed_cfa: [u32; 4],
    /// `[h0, h1, h2, gain]`.
    pub h_row0: [f32; 4],
    /// `[h3, h4, h5, eff_gain]`.
    pub h_row1: [f32; 4],
    /// `[h6, h7, h8, 0.0]`.
    pub h_row2: [f32; 4],
    /// Reference `[noise_a_r, noise_a_g, noise_a_b, 0.0]`.
    pub ref_noise_a: [f32; 4],
    /// Reference `[noise_b_r, noise_b_g, noise_b_b, 0.0]`.
    pub ref_noise_b: [f32; 4],
    /// Frame `[noise_a_r, noise_a_g, noise_a_b, 0.0]`.
    pub frm_noise_a: [f32; 4],
    /// Frame `[noise_b_r, noise_b_g, noise_b_b, 0.0]`.
    pub frm_noise_b: [f32; 4],
    /// Reference `[wb_r, wb_g, wb_b, 0.0]`.
    pub ref_wb: [f32; 4],
    /// Frame `[wb_r, wb_g, wb_b, 0.0]`.
    pub frm_wb: [f32; 4],
}

/// Warp execution strategy for `burst_align_merge.tmpl.wgsl` (`PASS_MODE = 1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BurstGpuWarpMode {
    /// Identity passthrough (exact copy of `tgt_cfa` without resampling).
    IdentityCopy,
    /// Full projective homography + GPU/CPU tile-flow Catmull-Rom resampling.
    ResampleHomographyAndFlow,
}

/// Parameters required to build [`BurstGpuUniforms`] for one frame pass.
#[derive(Clone, Copy, Debug)]
pub struct BurstGpuFrameSpec<'a> {
    /// Full-resolution CFA `(width, height)`.
    pub dims: (u32, u32),
    /// Active Bayer or X-Trans CFA layout.
    pub cfa: RawCfaLayout,
    /// Alignment warp from reference onto target frame.
    pub warp: &'a BurstAlignmentWarp,
    /// Explicit GPU warp mode (`IdentityCopy` vs `ResampleHomographyAndFlow`).
    pub warp_mode: BurstGpuWarpMode,
    /// Optional L0 pyramid dimensions `(l0_w, l0_h)` for GPU tile-flow pass.
    pub l0_dims: (u32, u32),
    /// Exposure ratio `E_ref / E_frame`.
    pub gain: f32,
    /// Active radiometric accumulation mode (`EqualEvDenoise` vs `HdrBracket`).
    pub mode: BurstMergeMode,
    /// Frame role (`Reference` vs `AlignedMember`).
    pub role: BurstFrameRole,
    /// Shortest-exposure highlight safeguard policy.
    pub safeguard: BurstHighlightSafeguard,
    /// Reference white-balance ceilings `[wb_r, wb_g, wb_b]`.
    pub ref_wb: [f32; 3],
    /// Target frame white-balance ceilings `[wb_r, wb_g, wb_b]`.
    pub frm_wb: [f32; 3],
    /// Optional calibrated reference noise model.
    pub ref_noise: Option<DngNoiseModel>,
    /// Optional calibrated frame noise model.
    pub frm_noise: Option<DngNoiseModel>,
}

#[inline]
const fn pad_rgb(v: [f32; 3]) -> [f32; 4] {
    [v[0], v[1], v[2], 0.0]
}

#[inline]
fn pad_wb(v: [f32; 3]) -> [f32; 4] {
    [v[0].max(1.0), v[1].max(1.0), v[2].max(1.0), 0.0]
}

fn checked_u32(val: usize, field: &str) -> Result<u32, RawDevelopError> {
    u32::try_from(val).map_err(|_| {
        RawDevelopError::InvalidDimensions(format!("burst GPU uniform {field}={val} overflows u32"))
    })
}

impl BurstGpuUniforms {
    /// Packs [`BurstGpuUniforms`] from a strongly-typed [`BurstGpuFrameSpec`], failing loudly on
    /// overflowing grid/tile dimensions.
    ///
    /// # Errors
    ///
    /// Returns [`RawDevelopError::InvalidDimensions`] if tile-flow metadata exceeds `u32::MAX`.
    pub fn try_from_spec(spec: &BurstGpuFrameSpec<'_>) -> Result<Self, RawDevelopError> {
        let (blk, packed_cfa) = match spec.cfa {
            RawCfaLayout::Bayer(b) => (BLOCK_BAYER_U32, [pack_cfa_quad_colors(b), 0, 0, 0]),
            RawCfaLayout::XTrans(xt) => {
                let [w0, w1, w2] = xt.pack_u32_words();
                (BLOCK_XTRANS_U32, [w0, w1, w2, 0])
            }
        };
        let flags = (u32::from(spec.mode.is_hdr()) * BURST_GPU_FLAG_IS_HDR)
            | (u32::from(spec.role.is_reference()) * BURST_GPU_FLAG_IS_REF)
            | (u32::from(spec.safeguard.is_darkest()) * BURST_GPU_FLAG_IS_DARKEST)
            | (u32::from(spec.warp_mode == BurstGpuWarpMode::IdentityCopy)
                * BURST_GPU_FLAG_IDENTITY_WARP);
        let tf = &spec.warp.tile_flow;
        let half = tf.tile_quad_dim / 2;
        let stride = half.max(1);
        let rnm = spec
            .ref_noise
            .unwrap_or_else(|| DngNoiseModel::from_iso(DEFAULT_BURST_NOISE_ISO));
        let fnm = spec
            .frm_noise
            .unwrap_or_else(|| DngNoiseModel::from_iso(DEFAULT_BURST_NOISE_ISO));
        let h = spec.warp.homography.h;
        let eff_gain = if spec.mode.is_hdr() { spec.gain } else { 1.0 };
        Ok(Self {
            dims: [spec.dims.0, spec.dims.1, blk, flags],
            flow_dims: [
                spec.l0_dims.0,
                spec.l0_dims.1,
                checked_u32(tf.grid_cols, "grid_cols")?,
                checked_u32(tf.grid_rows, "grid_rows")?,
            ],
            flow_meta: [
                checked_u32(tf.tile_quad_dim, "tile_quad_dim")?,
                checked_u32(tf.superblock_dim.max(1), "superblock_dim")?,
                checked_u32(stride, "stride")?,
                checked_u32(half, "half")?,
            ],
            packed_cfa,
            h_row0: [
                f64_to_f32(h[0]),
                f64_to_f32(h[1]),
                f64_to_f32(h[2]),
                spec.gain,
            ],
            h_row1: [
                f64_to_f32(h[3]),
                f64_to_f32(h[4]),
                f64_to_f32(h[5]),
                eff_gain,
            ],
            h_row2: [f64_to_f32(h[6]), f64_to_f32(h[7]), f64_to_f32(h[8]), 0.0],
            ref_noise_a: pad_rgb(rnm.noise_a_rgb),
            ref_noise_b: pad_rgb(rnm.noise_b_rgb),
            frm_noise_a: pad_rgb(fnm.noise_a_rgb),
            frm_noise_b: pad_rgb(fnm.noise_b_rgb),
            ref_wb: pad_wb(spec.ref_wb),
            frm_wb: pad_wb(spec.frm_wb),
        })
    }
}

#[inline]
fn xtrans_color_idx(cfa: XTransCfaPattern, x: usize, y: usize) -> usize {
    match cfa.color_at(weights::mod_xtrans_u32(y), weights::mod_xtrans_u32(x)) {
        CfaColor::Red => 0,
        CfaColor::Green => 1,
        CfaColor::Blue => 2,
    }
}

#[inline]
fn clamp_isize(coord: isize, limit: usize) -> usize {
    if coord <= 0 {
        0
    } else {
        coord.cast_unsigned().min(limit - 1)
    }
}

#[inline]
fn catmull_kernel_1d(s_abs: f32) -> f32 {
    if s_abs < 1.0 {
        CATMULL_C15 * s_abs * s_abs * s_abs - CATMULL_C25 * s_abs * s_abs + 1.0
    } else if s_abs < CATMULL_C20 {
        -CATMULL_C05 * s_abs * s_abs * s_abs + CATMULL_C25 * s_abs * s_abs - CATMULL_C40 * s_abs
            + CATMULL_C20
    } else {
        0.0
    }
}

#[inline]
fn catmull_kernel_1d_simd(s_abs: f32x8) -> f32x8 {
    let s2 = s_abs * s_abs;
    let s3 = s2 * s_abs;
    let inner = f32x8::splat(CATMULL_C15) * s3 - f32x8::splat(CATMULL_C25) * s2 + f32x8::ONE;
    let outer = f32x8::splat(-CATMULL_C05) * s3 + f32x8::splat(CATMULL_C25) * s2
        - f32x8::splat(CATMULL_C40) * s_abs
        + f32x8::splat(CATMULL_C20);
    let lt1 = s_abs.simd_lt(f32x8::ONE);
    let lt2 = s_abs.simd_lt(f32x8::splat(CATMULL_C20));
    lt1.bitselect(inner, lt2.bitselect(outer, f32x8::ZERO))
}

pub(crate) fn sample_xtrans_catmull_same_color(
    src: &[f32],
    (w, h): (usize, usize),
    cfa: XTransCfaPattern,
    ch: usize,
    wx: f32,
    wy: f32,
) -> (f32, f32) {
    let uc = wx.clamp(0.0, usize_to_f32(w - 1));
    let vc = wy.clamp(0.0, usize_to_f32(h - 1));
    let (ix0, iy0) = (f32_round_isize(uc), f32_round_isize(vc));
    let (scale, rad) = if ch == 1 {
        (XTRANS_CATMULL_SCALE_G, XTRANS_GREEN_CR_RADIUS)
    } else {
        (XTRANS_CATMULL_SCALE_RB, XTRANS_RB_CR_RADIUS)
    };
    let inv_scale = 1.0 / scale;
    let (mut num, mut den, mut pos_num, mut pos_den) = (0.0_f32, 0.0, 0.0, 0.0);
    let (mut lo_in, mut hi_in) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut lo_all, mut hi_all) = (f32::INFINITY, f32::NEG_INFINITY);
    let mut has_inner = false;
    for dy in -rad..=rad {
        let ny = clamp_isize(iy0 + dy, h);
        let ry = (usize_to_f32(ny) - vc).abs();
        let wy_k = catmull_kernel_1d(ry * inv_scale);
        for dx in -rad..=rad {
            let nx = clamp_isize(ix0 + dx, w);
            if xtrans_color_idx(cfa, nx, ny) != ch {
                continue;
            }
            let rx = (usize_to_f32(nx) - uc).abs();
            let s = src[ny * w + nx];
            if rx <= EXACT_SAMPLE_EPS && ry <= EXACT_SAMPLE_EPS {
                return (s, s);
            }
            lo_all = lo_all.min(s);
            hi_all = hi_all.max(s);
            if rx <= scale && ry <= scale {
                lo_in = lo_in.min(s);
                hi_in = hi_in.max(s);
                has_inner = true;
            }
            let wt = catmull_kernel_1d(rx * inv_scale) * wy_k;
            num += wt * s;
            den += wt;
            let pw = 1.0 / (rx * rx + ry * ry + XTRANS_FALLBACK_IDW_EPS);
            pos_num += pw * s;
            pos_den += pw;
        }
    }
    let (lo, hi) = if has_inner {
        (lo_in, hi_in)
    } else {
        (lo_all, hi_all)
    };
    let est = if den > XTRANS_CATMULL_MIN_DEN {
        num / den
    } else if pos_den > FALLBACK_POS_DEN_EPS {
        pos_num / pos_den
    } else {
        0.0
    };
    (clamp_ordered_f32(est, lo, hi), hi)
}

fn sample_xtrans_catmull_same_color_simd8(
    src: &[f32],
    (w, h): (usize, usize),
    cfa: XTransCfaPattern,
    ch: usize,
    (wxs, wys): ([f32; SIMD_LANES], [f32; SIMD_LANES]),
) -> ([f32; SIMD_LANES], [f32; SIMD_LANES]) {
    let max_x = usize_to_f32(w - 1);
    let max_y = usize_to_f32(h - 1);
    let uc = f32x8::from(wxs).max(f32x8::ZERO).min(f32x8::splat(max_x));
    let vc = f32x8::from(wys).max(f32x8::ZERO).min(f32x8::splat(max_y));
    let clamped_u = uc.to_array();
    let clamped_v = vc.to_array();
    let center_cols = clamped_u.map(f32_round_isize);
    let center_rows = clamped_v.map(f32_round_isize);
    let (scale, rad) = if ch == 1 {
        (XTRANS_CATMULL_SCALE_G, XTRANS_GREEN_CR_RADIUS)
    } else {
        (XTRANS_CATMULL_SCALE_RB, XTRANS_RB_CR_RADIUS)
    };
    let scale_v = f32x8::splat(scale);
    let inv_scale_v = f32x8::splat(1.0 / scale);
    let exact_eps_v = f32x8::splat(EXACT_SAMPLE_EPS);
    let idw_eps_v = f32x8::splat(XTRANS_FALLBACK_IDW_EPS);

    let (mut num, mut den, mut pos_num, mut pos_den) =
        (f32x8::ZERO, f32x8::ZERO, f32x8::ZERO, f32x8::ZERO);
    let (mut lo_in, mut hi_in) = (f32x8::splat(f32::INFINITY), f32x8::splat(f32::NEG_INFINITY));
    let (mut lo_all, mut hi_all) = (f32x8::splat(f32::INFINITY), f32x8::splat(f32::NEG_INFINITY));
    let mut has_inner = f32x8::ZERO;
    let mut exact_hit = f32x8::ZERO;
    let mut exact_val = f32x8::ZERO;

    for dy in -rad..=rad {
        let nys: [usize; SIMD_LANES] = std::array::from_fn(|l| clamp_isize(center_rows[l] + dy, h));
        let ry = (f32x8::from(nys.map(usize_to_f32)) - vc).abs();
        let wy_k = catmull_kernel_1d_simd(ry * inv_scale_v);
        for dx in -rad..=rad {
            let mut match_arr = [0.0_f32; SIMD_LANES];
            let mut nx_f = [0.0_f32; SIMD_LANES];
            let mut s_arr = [0.0_f32; SIMD_LANES];
            let mut any_match = false;
            for l in 0..SIMD_LANES {
                let nx = clamp_isize(center_cols[l] + dx, w);
                if xtrans_color_idx(cfa, nx, nys[l]) == ch {
                    match_arr[l] = 1.0;
                    nx_f[l] = usize_to_f32(nx);
                    s_arr[l] = src[nys[l] * w + nx];
                    any_match = true;
                }
            }
            if !any_match {
                continue;
            }
            let mask = f32x8::from(match_arr).simd_gt(f32x8::ZERO);
            let rx = (f32x8::from(nx_f) - uc).abs();
            let s_v = f32x8::from(s_arr);
            let is_exact = mask & rx.simd_le(exact_eps_v) & ry.simd_le(exact_eps_v);
            exact_val = is_exact.bitselect(s_v, exact_val);
            exact_hit = is_exact.bitselect(f32x8::ONE, exact_hit);

            lo_all = mask.bitselect(lo_all.min(s_v), lo_all);
            hi_all = mask.bitselect(hi_all.max(s_v), hi_all);
            let is_inner = mask & rx.simd_le(scale_v) & ry.simd_le(scale_v);
            lo_in = is_inner.bitselect(lo_in.min(s_v), lo_in);
            hi_in = is_inner.bitselect(hi_in.max(s_v), hi_in);
            has_inner = is_inner.bitselect(f32x8::ONE, has_inner);

            let wt = mask.bitselect(catmull_kernel_1d_simd(rx * inv_scale_v) * wy_k, f32x8::ZERO);
            num += wt * s_v;
            den += wt;
            let pw = mask.bitselect(f32x8::ONE / (rx * rx + ry * ry + idw_eps_v), f32x8::ZERO);
            pos_num += pw * s_v;
            pos_den += pw;
        }
    }
    let use_inner = has_inner.simd_gt(f32x8::ZERO);
    let lo = use_inner.bitselect(lo_in, lo_all);
    let hi = use_inner.bitselect(hi_in, hi_all);
    let use_cr = den.simd_gt(f32x8::splat(XTRANS_CATMULL_MIN_DEN));
    let use_idw = pos_den.simd_gt(f32x8::splat(FALLBACK_POS_DEN_EPS));
    let cr_est = num / use_cr.bitselect(den, f32x8::ONE);
    let idw_est = pos_num / use_idw.bitselect(pos_den, f32x8::ONE);
    let est = use_cr.bitselect(cr_est, use_idw.bitselect(idw_est, f32x8::ZERO));
    let clamped = est.max(lo).min(hi);
    let hit_mask = exact_hit.simd_gt(f32x8::ZERO);
    (
        hit_mask.bitselect(exact_val, clamped).to_array(),
        hit_mask.bitselect(exact_val, hi).to_array(),
    )
}

type XTransWarpRowItem<'a> = (usize, ((&'a mut [f32], &'a mut [f32]), &'a mut [bool]));

/// Resamples a `6×6` Fujifilm X-Trans CFA frame onto the reference grid strictly within each
/// same-color channel using `wide::f32x8` SIMD monotone range-clamped separable Catmull-Rom
/// interpolation, matching `burst_align_merge.tmpl.wgsl` (`PASS_MODE = 1`) 1:1.
pub fn resample_same_color_xtrans_cfa_into(
    src_cfa: &[f32],
    width: u32,
    height: u32,
    cfa: XTransCfaPattern,
    warp: &BurstAlignmentWarp,
    out: &mut WarpedSameColorCfa,
) {
    let (w, h) = (width as usize, height as usize);
    let count = w * h;
    if warp.is_identity()
        || w < XTRANS_BURST_SUPERBLOCK_DIM
        || h < XTRANS_BURST_SUPERBLOCK_DIM
        || src_cfa.len() < count
    {
        let n = count.min(src_cfa.len());
        out.aligned.clear();
        out.aligned.extend_from_slice(&src_cfa[..n]);
        out.max_tap.clear();
        out.max_tap.extend_from_slice(&src_cfa[..n]);
        out.valid.clear();
        out.valid.resize(count, true);
        return;
    }
    out.aligned.resize(count, 0.0);
    out.max_tap.resize(count, 0.0);
    out.valid.clear();
    out.valid.resize(count, false);
    let (bw, bh) = (usize_to_f32(w) - 0.5, usize_to_f32(h) - 0.5);
    let run = |(y, ((dr, tr), vr)): XTransWarpRowItem<'_>| {
        let yf = usize_to_f32(y);
        for phase in 0..XTRANS_PERIOD.min(w) {
            let ch = xtrans_color_idx(cfa, phase, y);
            let mut x0 = phase;
            while x0 + (SIMD_LANES - 1) * XTRANS_PERIOD < w {
                let mut wxs = [0.0_f32; SIMD_LANES];
                let mut wys = [0.0_f32; SIMD_LANES];
                let mut in_bounds = [false; SIMD_LANES];
                for l in 0..SIMD_LANES {
                    let x = x0 + l * XTRANS_PERIOD;
                    let (wx, wy) = warp.warp_cfa(usize_to_f32(x), yf);
                    if wx >= -0.5 && wx <= bw && wy >= -0.5 && wy <= bh {
                        wxs[l] = wx;
                        wys[l] = wy;
                        in_bounds[l] = true;
                    }
                }
                if in_bounds.iter().any(|&ok| ok) {
                    let (vals, pks) = sample_xtrans_catmull_same_color_simd8(
                        src_cfa,
                        (w, h),
                        cfa,
                        ch,
                        (wxs, wys),
                    );
                    for l in 0..SIMD_LANES {
                        let x = x0 + l * XTRANS_PERIOD;
                        if in_bounds[l] {
                            (dr[x], tr[x], vr[x]) = (vals[l], pks[l], true);
                        } else {
                            (dr[x], tr[x], vr[x]) = (0.0, 0.0, false);
                        }
                    }
                } else {
                    for l in 0..SIMD_LANES {
                        let x = x0 + l * XTRANS_PERIOD;
                        (dr[x], tr[x], vr[x]) = (0.0, 0.0, false);
                    }
                }
                x0 += SIMD_LANES * XTRANS_PERIOD;
            }
            for x in (x0..w).step_by(XTRANS_PERIOD) {
                let (wx, wy) = warp.warp_cfa(usize_to_f32(x), yf);
                if wx < -0.5 || wx > bw || wy < -0.5 || wy > bh {
                    (dr[x], tr[x], vr[x]) = (0.0, 0.0, false);
                    continue;
                }
                let (interp, pk) =
                    sample_xtrans_catmull_same_color(src_cfa, (w, h), cfa, ch, wx, wy);
                (dr[x], tr[x], vr[x]) = (interp, pk, true);
            }
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    out.aligned
        .par_chunks_exact_mut(w)
        .zip(out.max_tap.par_chunks_exact_mut(w))
        .zip(out.valid.par_chunks_exact_mut(w))
        .enumerate()
        .for_each(run);
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    out.aligned
        .chunks_exact_mut(w)
        .zip(out.max_tap.chunks_exact_mut(w))
        .zip(out.valid.chunks_exact_mut(w))
        .enumerate()
        .for_each(run);
}

/// Allocating wrapper around [`resample_same_color_xtrans_cfa_into`].
#[must_use]
pub fn resample_same_color_xtrans_cfa(
    src_cfa: &[f32],
    width: u32,
    height: u32,
    cfa: XTransCfaPattern,
    warp: &BurstAlignmentWarp,
) -> WarpedSameColorCfa {
    let count = (width as usize).saturating_mul(height as usize);
    let mut out = WarpedSameColorCfa::with_capacity(count);
    resample_same_color_xtrans_cfa_into(src_cfa, width, height, cfa, warp, &mut out);
    out
}

/// Aligns a pair of linear `6×6` Fujifilm X-Trans CFA frames via 4-level `3×3` superblock
/// [`CfaLumaPyramid`], RANSAC planar homography, and dense subpixel tile flow.
#[must_use]
pub fn align_linear_xtrans_cfa_pair(
    ref_cfa: &[f32],
    tgt_cfa: &[f32],
    width: u32,
    height: u32,
    cfa: XTransCfaPattern,
    gain_to_ref: f32,
    is_hdr: bool,
) -> BurstAlignmentWarp {
    let (norm, scaled_cap) = pyramid_exposure_params(gain_to_ref, is_hdr);
    let Some(rp) = CfaLumaPyramid::from_linear_xtrans_cfa_with_exposure_scale(
        ref_cfa, width, height, cfa, norm, scaled_cap,
    ) else {
        return BurstAlignmentWarp::identity(width, height);
    };
    let Some(tp) = CfaLumaPyramid::from_linear_xtrans_cfa_with_exposure_scale(
        tgt_cfa,
        width,
        height,
        cfa,
        gain_to_ref * norm,
        scaled_cap,
    ) else {
        return BurstAlignmentWarp::identity(width, height);
    };
    let homography = estimate_ransac_homography(&rp, &tp);
    let tile_flow = refine_dense_tile_flow(&rp, &tp, &homography);
    BurstAlignmentWarp {
        homography,
        tile_flow,
    }
}

fn xtrans_superblock_reliability(
    max_tap: &[f32],
    (width, height): (usize, usize),
    (col, row): (usize, usize),
    cfa: XTransCfaPattern,
    wb: &[f32; 3],
) -> f32 {
    let blk = XTRANS_BURST_SUPERBLOCK_DIM;
    if width < blk || height < blk {
        return 1.0;
    }
    let (bx, by) = (
        ((col / blk) * blk).min(width - blk),
        ((row / blk) * blk).min(height - blk),
    );
    let mut r_max = 0.0_f32;
    for dy in 0..blk {
        for dx in 0..blk {
            let (px, py) = (bx + dx, by + dy);
            let ch = xtrans_color_idx(cfa, px, py);
            r_max = r_max.max(max_tap[py * width + px] / wb[ch].max(1.0));
        }
    }
    clip_reliability_from_rmax_scalar(r_max)
}

fn xtrans_superblock_reliability_simd8(
    buf: &[f32],
    (w, h): (usize, usize),
    (x0, y): (usize, usize),
    cfa: XTransCfaPattern,
    wb: &[f32; 3],
) -> f32x8 {
    let blk = XTRANS_BURST_SUPERBLOCK_DIM;
    let by = ((y / blk) * blk).min(h - blk);
    let bx0 = (x0 / blk) * blk;
    let inv_wb = [
        1.0 / wb[0].max(1.0),
        1.0 / wb[1].max(1.0),
        1.0 / wb[2].max(1.0),
    ];
    let mut r_max = f32x8::ZERO;
    for dy in 0..blk {
        let py = by + dy;
        let row = &buf[py * w..(py + 1) * w];
        for dx in 0..blk {
            let px0 = bx0 + dx;
            let inv_g = f32x8::splat(inv_wb[xtrans_color_idx(cfa, px0, py)]);
            let vals = f32x8::from(std::array::from_fn(|l| row[px0 + l * XTRANS_PERIOD]));
            r_max = r_max.max(vals * inv_g);
        }
    }
    clip_reliability_from_rmax_simd(r_max)
}

fn xtrans_same_color_diff_sq(
    aligned: &[f32],
    ref_cfa: &[f32],
    gain: f32,
    (width, height): (usize, usize),
    (col, row): (usize, usize),
    cfa: XTransCfaPattern,
) -> f32 {
    let ch = xtrans_color_idx(cfa, col, row);
    let (mut sum, mut cnt) = (0.0_f32, 0.0_f32);
    for dy in -XTRANS_DIFF_RADIUS_I..=XTRANS_DIFF_RADIUS_I {
        let ny = row.saturating_add_signed(dy).min(height - 1);
        for dx in -XTRANS_DIFF_RADIUS_I..=XTRANS_DIFF_RADIUS_I {
            let nx = col.saturating_add_signed(dx).min(width - 1);
            if xtrans_color_idx(cfa, nx, ny) == ch {
                let idx = ny * width + nx;
                sum += aligned[idx] * gain - ref_cfa[idx];
                cnt += 1.0;
            }
        }
    }
    let mean = sum / cnt.max(1.0);
    let blk = XTRANS_BURST_SUPERBLOCK_DIM;
    if width < blk || height < blk {
        let diff = aligned[row * width + col] * gain - ref_cfa[row * width + col];
        return (mean * mean).max(WIENER_GHOST_QUAD_POINT_WEIGHT * diff * diff);
    }
    let (bx, by) = (
        ((col / blk) * blk).min(width - blk),
        ((row / blk) * blk).min(height - blk),
    );
    let mut sbmse = 0.0_f32;
    for dy in 0..blk {
        for dx in 0..blk {
            let idx = (by + dy) * width + (bx + dx);
            let diff = aligned[idx] * gain - ref_cfa[idx];
            sbmse += diff * diff;
        }
    }
    (mean * mean).max(WIENER_GHOST_QUAD_POINT_WEIGHT * INV_NINE * sbmse)
}

fn xtrans_same_color_diff_sq_simd8(
    aligned: &[f32],
    ref_cfa: &[f32],
    gain: f32,
    (w, h): (usize, usize),
    (x0, y): (usize, usize),
    cfa: XTransCfaPattern,
) -> f32x8 {
    let ch = xtrans_color_idx(cfa, x0, y);
    let gain_v = f32x8::splat(gain);
    let (mut sum, mut cnt) = (f32x8::ZERO, 0.0_f32);
    for dy in -XTRANS_DIFF_RADIUS_I..=XTRANS_DIFF_RADIUS_I {
        let ny = y.saturating_add_signed(dy).min(h - 1);
        let a_row = &aligned[ny * w..(ny + 1) * w];
        let r_row = &ref_cfa[ny * w..(ny + 1) * w];
        for dx in -XTRANS_DIFF_RADIUS_I..=XTRANS_DIFF_RADIUS_I {
            let nx0 = x0.wrapping_add_signed(dx);
            if xtrans_color_idx(cfa, nx0, ny) == ch {
                let av = f32x8::from(std::array::from_fn(|l| a_row[nx0 + l * XTRANS_PERIOD]));
                let rv = f32x8::from(std::array::from_fn(|l| r_row[nx0 + l * XTRANS_PERIOD]));
                sum += av * gain_v - rv;
                cnt += 1.0;
            }
        }
    }
    let mean = sum * f32x8::splat(1.0 / cnt.max(1.0));
    let blk = XTRANS_BURST_SUPERBLOCK_DIM;
    let by = ((y / blk) * blk).min(h - blk);
    let bx0 = (x0 / blk) * blk;
    let mut sbmse = f32x8::ZERO;
    for dy in 0..blk {
        let py = by + dy;
        let a_row = &aligned[py * w..(py + 1) * w];
        let r_row = &ref_cfa[py * w..(py + 1) * w];
        for dx in 0..blk {
            let px0 = bx0 + dx;
            let av = f32x8::from(std::array::from_fn(|l| a_row[px0 + l * XTRANS_PERIOD]));
            let rv = f32x8::from(std::array::from_fn(|l| r_row[px0 + l * XTRANS_PERIOD]));
            let d = av * gain_v - rv;
            sbmse += d * d;
        }
    }
    (mean * mean).max(sbmse * f32x8::splat(WIENER_GHOST_QUAD_POINT_WEIGHT * INV_NINE))
}

#[derive(Copy, Clone)]
struct XTransAccCtx {
    dims: (usize, usize),
    cfa: XTransCfaPattern,
    spec: BurstAccumSpec,
    ref_na: [f32; 3],
    ref_nb: [f32; 3],
    frm_na: [f32; 3],
    frm_nb: [f32; 3],
    ref_wb: [f32; 3],
    frm_wb: [f32; 3],
}

#[inline]
fn eval_xtrans_pixel_weight(
    aligned: &[f32],
    max_tap: &[f32],
    ref_cfa: &[f32],
    (x, y): (usize, usize),
    ctx: XTransAccCtx,
) -> f32 {
    let (w, h) = ctx.dims;
    let idx = y * w + x;
    let ch = xtrans_color_idx(ctx.cfa, x, y);
    let hi_rel = if ctx.spec.mode.is_hdr() {
        xtrans_superblock_reliability(max_tap, (w, h), (x, y), ctx.cfa, &ctx.frm_wb)
    } else {
        1.0
    };
    let ref_rel = if ctx.spec.mode.is_hdr() && !ctx.spec.role.is_reference() {
        xtrans_superblock_reliability(ref_cfa, (w, h), (x, y), ctx.cfa, &ctx.ref_wb)
    } else {
        1.0
    };
    let diff_sq = if ctx.spec.role.is_reference() || (ctx.spec.mode.is_hdr() && ref_rel <= 0.0) {
        0.0
    } else {
        xtrans_same_color_diff_sq(
            aligned,
            ref_cfa,
            ctx.spec.effective_gain(),
            (w, h),
            (x, y),
            ctx.cfa,
        )
    };
    weights::eval_pixel_weight_scalar(
        aligned[idx],
        ref_cfa[idx],
        diff_sq,
        (hi_rel, ref_rel),
        (
            ctx.ref_na[ch],
            ctx.ref_nb[ch],
            ctx.frm_na[ch],
            ctx.frm_nb[ch],
        ),
        ctx.spec,
    )
}

fn accumulate_xtrans_scalar_site(
    (aligned, max_tap, valid): (&[f32], &[f32], Option<&[bool]>),
    ref_cfa: &[f32],
    ctx: XTransAccCtx,
    (x, y): (usize, usize),
    (sr, wr): (&mut [f32], &mut [f32]),
) {
    let idx = y * ctx.dims.0 + x;
    if valid.is_some_and(|v| !v[idx]) {
        return;
    }
    let wt = eval_xtrans_pixel_weight(aligned, max_tap, ref_cfa, (x, y), ctx);
    if wt > 0.0 {
        sr[x] += wt * aligned[idx] * ctx.spec.effective_gain();
        wr[x] += wt;
    }
}

fn accumulate_xtrans_row_simd(
    slices: (&[f32], &[f32], Option<&[bool]>),
    ref_cfa: &[f32],
    ctx: XTransAccCtx,
    (y, (sr, wr)): (usize, (&mut [f32], &mut [f32])),
) {
    let (aligned, max_tap, valid) = slices;
    let (w, h) = ctx.dims;
    let eff_gain = ctx.spec.effective_gain();
    let eff_gain_v = f32x8::splat(eff_gain);
    let simd_span = (SIMD_LANES - 1) * XTRANS_PERIOD + XTRANS_DIFF_RADIUS;
    if w <= XTRANS_DIFF_RADIUS + simd_span || h < XTRANS_BURST_SUPERBLOCK_DIM {
        for x in 0..w {
            accumulate_xtrans_scalar_site(slices, ref_cfa, ctx, (x, y), (sr, wr));
        }
        return;
    }
    let max_x0 = w - 1 - simd_span;
    for x in 0..XTRANS_DIFF_RADIUS {
        accumulate_xtrans_scalar_site(slices, ref_cfa, ctx, (x, y), (sr, wr));
    }
    let a_row = &aligned[y * w..(y + 1) * w];
    let r_row = &ref_cfa[y * w..(y + 1) * w];
    for phase in 0..XTRANS_PERIOD {
        let rem = (phase + XTRANS_PERIOD - (XTRANS_DIFF_RADIUS % XTRANS_PERIOD)) % XTRANS_PERIOD;
        let mut x0 = XTRANS_DIFF_RADIUS + rem;
        let ch = xtrans_color_idx(ctx.cfa, x0, y);
        let ref_shot_v = f32x8::splat(ctx.ref_na[ch]);
        let ref_read_v = f32x8::splat(ctx.ref_nb[ch]);
        let frm_shot_v = f32x8::splat(ctx.frm_na[ch]);
        let frm_read_v = f32x8::splat(ctx.frm_nb[ch]);
        while x0 <= max_x0 {
            let aligned_v = f32x8::from(std::array::from_fn(|l| a_row[x0 + l * XTRANS_PERIOD]));
            let ref_v = f32x8::from(std::array::from_fn(|l| r_row[x0 + l * XTRANS_PERIOD]));
            let valid_mask = match valid {
                Some(v) => f32x8::from(std::array::from_fn(|l| {
                    if v[y * w + x0 + l * XTRANS_PERIOD] {
                        1.0
                    } else {
                        0.0
                    }
                }))
                .simd_gt(f32x8::ZERO),
                None => f32x8::ONE.simd_gt(f32x8::ZERO),
            };
            let hi_rel = if ctx.spec.mode.is_hdr() {
                xtrans_superblock_reliability_simd8(max_tap, (w, h), (x0, y), ctx.cfa, &ctx.frm_wb)
            } else {
                f32x8::ONE
            };
            let ref_rel = if ctx.spec.mode.is_hdr() && !ctx.spec.role.is_reference() {
                xtrans_superblock_reliability_simd8(ref_cfa, (w, h), (x0, y), ctx.cfa, &ctx.ref_wb)
            } else {
                f32x8::ONE
            };
            let diff_sq = if ctx.spec.role.is_reference() {
                f32x8::ZERO
            } else {
                xtrans_same_color_diff_sq_simd8(
                    aligned,
                    ref_cfa,
                    eff_gain,
                    (w, h),
                    (x0, y),
                    ctx.cfa,
                )
            };
            let wv = eval_pixel_weight_simd(
                &BurstWeightSimdInput {
                    aligned: aligned_v,
                    ref_val: ref_v,
                    diff_sq,
                    hi_rel,
                    ref_rel,
                    ref_na: ref_shot_v,
                    ref_nb: ref_read_v,
                    frm_na: frm_shot_v,
                    frm_nb: frm_read_v,
                    valid_mask,
                },
                ctx.spec,
            );
            let add_s = (wv * aligned_v * eff_gain_v).to_array();
            let add_w = wv.to_array();
            for l in 0..SIMD_LANES {
                let x = x0 + l * XTRANS_PERIOD;
                sr[x] += add_s[l];
                wr[x] += add_w[l];
            }
            x0 += SIMD_LANES * XTRANS_PERIOD;
        }
        for x in (x0..w).step_by(XTRANS_PERIOD) {
            accumulate_xtrans_scalar_site(slices, ref_cfa, ctx, (x, y), (sr, wr));
        }
    }
}

fn accumulate_xtrans_frame(
    slices: (&[f32], &[f32], Option<&[bool]>),
    ref_cfa: &[f32],
    ctx: XTransAccCtx,
    frm_noise: Option<DngNoiseModel>,
    (wsum, wtot): (&mut [f32], &mut [f32]),
    vtrack: &mut VarianceTracker,
) {
    let width = ctx.dims.0;
    let run = |row_item| accumulate_xtrans_row_simd(slices, ref_cfa, ctx, row_item);
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    wsum.par_chunks_exact_mut(width)
        .zip(wtot.par_chunks_exact_mut(width))
        .enumerate()
        .for_each(run);
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    wsum.chunks_exact_mut(width)
        .zip(wtot.chunks_exact_mut(width))
        .enumerate()
        .for_each(run);

    let (aligned, max_tap, valid) = slices;
    vtrack.record_frame(ctx.dims, ctx.spec.effective_gain(), frm_noise, |px, py| {
        let idx = py * width + px;
        if valid.is_some_and(|v| !v[idx]) {
            return 0.0;
        }
        eval_xtrans_pixel_weight(aligned, max_tap, ref_cfa, (px, py), ctx)
    });
}

/// Vectorized `wide::f32x8` in-place burst finalization `wsum[i] = wtot[i] > 0 ? wsum[i]/wtot[i] : ref[i]`.
pub(crate) fn finalize_burst_normalize_simd(wsum: &mut [f32], wtot: &[f32], ref_cfa: &[f32]) {
    let n = wsum.len().min(wtot.len()).min(ref_cfa.len());
    let (sb, sr) = wsum[..n].as_chunks_mut::<SIMD_LANES>();
    let (wb, wr) = wtot[..n].as_chunks::<SIMD_LANES>();
    let (rb, rr) = ref_cfa[..n].as_chunks::<SIMD_LANES>();
    for ((sc, &wc), &rc) in sb.iter_mut().zip(wb).zip(rb) {
        let sv = f32x8::from(*sc);
        let wv = f32x8::from(wc);
        let rv = f32x8::from(rc);
        let active = wv.simd_gt(f32x8::ZERO);
        let safe_w = active.bitselect(wv, f32x8::ONE);
        *sc = active.bitselect(sv / safe_w, rv).to_array();
    }
    for ((s, &wt), &rf) in sr.iter_mut().zip(wr).zip(rr) {
        *s = if wt > 0.0 { *s / wt } else { rf };
    }
}

fn validate_xtrans_burst_inputs(
    frames: &[LinearBurstFrame<'_>],
    width: u32,
    height: u32,
) -> Result<(usize, usize, usize), RawDevelopError> {
    if frames.is_empty() {
        return Err(RawDevelopError::BurstMerge(
            "X-Trans burst requires non-empty frames".to_owned(),
        ));
    }
    if width == 0 || height == 0 {
        return Err(RawDevelopError::InvalidDimensions(format!(
            "X-Trans burst requires positive dimensions (got {width}x{height})"
        )));
    }
    let (w, h) = (width as usize, height as usize);
    let count = w
        .checked_mul(h)
        .ok_or_else(|| RawDevelopError::BufferOverflow("X-Trans burst dims overflow".to_owned()))?;
    for f in frames {
        if f.cfa_f32.len() < count {
            return Err(RawDevelopError::BufferTooShort {
                actual: f.cfa_f32.len(),
                expected: count,
            });
        }
    }
    Ok((w, h, count))
}

fn make_xtrans_acc_ctx(
    dims: (usize, usize),
    cfa: XTransCfaPattern,
    spec: BurstAccumSpec,
    ref_frame: &LinearBurstFrame<'_>,
    frm_frame: &LinearBurstFrame<'_>,
) -> XTransAccCtx {
    let rnm = ref_frame
        .noise_model
        .unwrap_or_else(|| DngNoiseModel::from_iso(DEFAULT_BURST_NOISE_ISO));
    let fnm = frm_frame
        .noise_model
        .unwrap_or_else(|| DngNoiseModel::from_iso(DEFAULT_BURST_NOISE_ISO));
    XTransAccCtx {
        dims,
        cfa,
        spec,
        ref_na: rnm.noise_a_rgb,
        ref_nb: rnm.noise_b_rgb,
        frm_na: fnm.noise_a_rgb,
        frm_nb: fnm.noise_b_rgb,
        ref_wb: ref_frame.wb_gains_rgb.map(|g| g.max(1.0)),
        frm_wb: frm_frame.wb_gains_rgb.map(|g| g.max(1.0)),
    }
}

/// Aligns and merges `1..=N` scene-linear `6×6` Fujifilm X-Trans CFA frames into a single
/// low-noise or extended-HDR mosaic via `3×3` superblock pyramids, RANSAC homography, dense tile
/// flow, same-color Catmull-Rom resampling, `wide::f32x8` Wiener ghost-rejected accumulation, and
/// exact variance-weighted noise propagation.
///
/// # Errors
///
/// Returns [`RawDevelopError`] if `frames` is empty, dimensions are zero/overflow, or any frame
/// buffer is short.
pub fn merge_linear_xtrans_cfa_burst(
    frames: &[LinearBurstFrame<'_>],
    width: u32,
    height: u32,
    cfa: XTransCfaPattern,
) -> Result<MergedLinearBurst, RawDevelopError> {
    let (w, h, count) = validate_xtrans_burst_inputs(frames, width, height)?;
    if frames.len() == 1 {
        return Ok(MergedLinearBurst {
            cfa_f32: frames[0].cfa_f32[..count].to_vec(),
            reference_index: 0,
            is_hdr_bracket: false,
            merged_noise: frames[0].noise_model,
        });
    }
    let exposures: Vec<_> = frames.iter().map(|f| f.exposure).collect();
    let schedule = plan_burst_exposure_schedule(&exposures);
    let mode = BurstMergeMode::from_is_hdr(schedule.is_hdr_bracket);
    let ref_frame = &frames[schedule.reference_index];
    let ref_cfa = &ref_frame.cfa_f32[..count];
    let mut wsum = vec![0.0_f32; count];
    let mut wtot = vec![0.0_f32; count];
    let mut vtrack = VarianceTracker::new(
        (w, h),
        RawCfaLayout::XTrans(cfa),
        mode,
        ref_frame.noise_model,
        MAX_VARIANCE_SAMPLE_BLOCKS,
    );
    if mode.is_hdr() {
        let ref_spec = BurstAccumSpec {
            gain: 1.0,
            mode,
            role: BurstFrameRole::Reference,
            safeguard: BurstHighlightSafeguard::from_is_darkest(
                schedule.reference_index == schedule.darkest_index,
            ),
        };
        let ref_ctx = make_xtrans_acc_ctx((w, h), cfa, ref_spec, ref_frame, ref_frame);
        accumulate_xtrans_frame(
            (ref_cfa, ref_cfa, None),
            ref_cfa,
            ref_ctx,
            ref_frame.noise_model,
            (&mut wsum, &mut wtot),
            &mut vtrack,
        );
    } else {
        wsum.copy_from_slice(ref_cfa);
        wtot.fill(1.0);
    }

    let mut scratch = WarpedSameColorCfa::with_capacity(count);
    let ref_scale = schedule.scales[schedule.reference_index];
    for (idx, frame) in frames.iter().enumerate() {
        if idx == schedule.reference_index {
            continue;
        }
        let gain = ref_scale / schedule.scales[idx].max(EXPOSURE_SCALE_FLOOR);
        let warp = align_linear_xtrans_cfa_pair(
            ref_cfa,
            &frame.cfa_f32[..count],
            width,
            height,
            cfa,
            gain,
            mode.is_hdr(),
        );
        resample_same_color_xtrans_cfa_into(
            &frame.cfa_f32[..count],
            width,
            height,
            cfa,
            &warp,
            &mut scratch,
        );
        let spec = BurstAccumSpec {
            gain,
            mode,
            role: BurstFrameRole::AlignedMember,
            safeguard: BurstHighlightSafeguard::from_is_darkest(idx == schedule.darkest_index),
        };
        let ctx = make_xtrans_acc_ctx((w, h), cfa, spec, ref_frame, frame);
        accumulate_xtrans_frame(
            (&scratch.aligned, &scratch.max_tap, Some(&scratch.valid)),
            ref_cfa,
            ctx,
            frame.noise_model,
            (&mut wsum, &mut wtot),
            &mut vtrack,
        );
    }
    let merged_noise = vtrack.resolve((w, h), Some(&wtot), ref_frame.noise_model);
    finalize_burst_normalize_simd(&mut wsum, &wtot, ref_cfa);
    Ok(MergedLinearBurst {
        cfa_f32: wsum,
        reference_index: schedule.reference_index,
        is_hdr_bracket: schedule.is_hdr_bracket,
        merged_noise,
    })
}
