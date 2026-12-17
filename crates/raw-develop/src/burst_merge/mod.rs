//! Linear-CFA same-color Catmull-Rom subgrid resampling, cached-pyramid streaming alignment,
//! calibrated Poisson-Gaussian Wiener ghost rejection, exact variance-weighted noise propagation,
//! and multi-frame low-light & radiometric `ISO * t / N^2` exposure-bracket HDR fusion.

mod resample;
mod weights;
mod xtrans;

use dng_io::{BayerCfa, DngNoiseModel, RawCfaLayout};
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
#[cfg(feature = "gpu")]
pub(crate) use resample::sample_bayer_catmull_point;
pub use resample::{
    resample_same_color_cfa_subgrid, resample_same_color_cfa_subgrid_into,
    wiener_ghost_rejection_weight, wiener_ghost_rejection_weight_simd,
};
#[cfg(feature = "gpu")]
pub(crate) use weights::GPU_VARIANCE_SAMPLE_BLOCKS;
pub(crate) use weights::{
    BurstAccumSpec, BurstWeightSimdInput, DEFAULT_BURST_NOISE_ISO, MAX_VARIANCE_SAMPLE_BLOCKS,
    VarianceTracker, clip_reliability_from_rmax_scalar, clip_reliability_from_rmax_simd,
    color_channel_index, eval_pixel_weight_scalar, eval_pixel_weight_simd,
};
pub use weights::{BurstFrameRole, BurstHighlightSafeguard, BurstMergeMode};
use wide::f32x8;
#[cfg(feature = "gpu")]
pub(crate) use xtrans::sample_xtrans_catmull_same_color;
pub use xtrans::{
    BURST_GPU_FLAG_IDENTITY_WARP, BURST_GPU_FLAG_IS_DARKEST, BURST_GPU_FLAG_IS_HDR,
    BURST_GPU_FLAG_IS_REF, BurstGpuFrameSpec, BurstGpuUniforms, BurstGpuWarpMode,
    align_linear_xtrans_cfa_pair, merge_linear_xtrans_cfa_burst, resample_same_color_xtrans_cfa,
    resample_same_color_xtrans_cfa_into,
};

use crate::{
    RawDevelopError,
    alignment::{
        BurstAlignmentWarp, CfaLumaPyramid, estimate_ransac_homography, refine_dense_tile_flow,
    },
    constants::{
        CFA_PYRAMID_DEFAULT_LUMA_CAP, DEFAULT_RADIOMETRIC_EXPOSURE_S, DEFAULT_RADIOMETRIC_F_NUMBER,
        DEFAULT_RADIOMETRIC_ISO, HDR_BRACKET_MIN_EXPOSURE_RATIO, WIENER_GHOST_QUAD_POINT_WEIGHT,
    },
};

const SIMD_LANES: usize = 8;
const BAYER_INTERIOR_MARGIN: usize = 2;
const HDR_PYRAMID_CLIP_CAP: f32 = 0.95;
const HDR_PYRAMID_MIN_CAP: f32 = 1.0e-4;
const EXPOSURE_SCALE_FLOOR: f32 = 1.0e-12;
const INV_NINE: f32 = 1.0 / 9.0;
const QUAD_INV_AREA: f32 = 0.25;

/// Per-frame radiometric acquisition exposure (`E = ISO * t / (N^2 * G_base)`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameRadiometricExposure {
    /// Sensor ISO sensitivity.
    pub iso: f32,
    /// Shutter integration time in seconds.
    pub exposure_time_s: f32,
    /// Lens aperture f-number.
    pub f_number: f32,
    /// Linear `2^BaselineExposure` multiplier (`1.0` when neutral).
    pub baseline_exposure_gain: f32,
}

impl Default for FrameRadiometricExposure {
    fn default() -> Self {
        Self {
            iso: DEFAULT_RADIOMETRIC_ISO,
            exposure_time_s: DEFAULT_RADIOMETRIC_EXPOSURE_S,
            f_number: DEFAULT_RADIOMETRIC_F_NUMBER,
            baseline_exposure_gain: 1.0,
        }
    }
}

impl FrameRadiometricExposure {
    /// Physical raw-domain exposure scale `E = (ISO * t) / (N^2 * G_base)`.
    #[inline]
    #[must_use]
    pub fn exposure_value_scale(self) -> f32 {
        let pos = |v: f32, d: f32| if v.is_finite() && v > 0.0 { v } else { d };
        let iso = pos(self.iso, DEFAULT_RADIOMETRIC_ISO);
        let t = pos(self.exposure_time_s, DEFAULT_RADIOMETRIC_EXPOSURE_S);
        let f = pos(self.f_number, DEFAULT_RADIOMETRIC_F_NUMBER);
        let g = pos(self.baseline_exposure_gain, 1.0);
        (iso * t) / (f * f * g).max(EXPOSURE_SCALE_FLOOR)
    }
}

/// Same-color CFA subgrid warped frame (`aligned`, `max_tap`, and in-bounds `valid` mask).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WarpedSameColorCfa {
    /// Warped linear `f32` CFA plane aligned to the reference grid.
    pub aligned: Vec<f32>,
    /// Maximum of the inner `2×2` source taps per site (for partial highlight clip detection).
    pub max_tap: Vec<f32>,
    /// Per-site in-bounds validity flag.
    pub valid: Vec<bool>,
}

impl WarpedSameColorCfa {
    /// Pre-allocates a reusable warp scratch buffer for `sample_count` CFA sites.
    #[must_use]
    pub fn with_capacity(sample_count: usize) -> Self {
        Self {
            aligned: Vec::with_capacity(sample_count),
            max_tap: Vec::with_capacity(sample_count),
            valid: Vec::with_capacity(sample_count),
        }
    }
}

/// Single linear Bayer or X-Trans CFA frame entering burst merge.
#[derive(Debug, Clone)]
pub struct LinearBurstFrame<'a> {
    /// Unbounded scene-linear `f32` CFA buffer (`width * height`).
    pub cfa_f32: &'a [f32],
    /// Per-channel `[w_R, w_G, w_B]` WB multipliers (defining highlight clip ceilings).
    pub wb_gains_rgb: [f32; 3],
    /// Optional calibrated Poisson-Gaussian noise model (defaults to ISO 100).
    pub noise_model: Option<DngNoiseModel>,
    /// Radiometric acquisition exposure parameters.
    pub exposure: FrameRadiometricExposure,
}

/// Output of [`merge_linear_cfa_burst`], [`merge_linear_xtrans_cfa_burst`], and
/// [`StreamingLinearBurstMerger::finish`].
#[derive(Debug, Clone, PartialEq)]
pub struct MergedLinearBurst {
    /// Merged unbounded scene-linear `f32` CFA buffer anchored to `frames[reference_index]`.
    pub cfa_f32: Vec<f32>,
    /// Index of the selected middle-exposure reference frame.
    pub reference_index: usize,
    /// `true` when radiometric exposure-bracket HDR weighting was activated.
    pub is_hdr_bracket: bool,
    /// Variance-weighted Poisson-Gaussian noise model `sum(w_i^2 * sigma_i^2) / (sum w_i)^2`
    /// accounting for per-frame EV exposure gains (`g_i` shot, `g_i^2` read) and ghost weights.
    pub merged_noise: Option<DngNoiseModel>,
}

/// Pre-merge frame ordering and reference-frame selection computed from radiometric exposures alone
/// (before decoding any frame pixels).
#[derive(Debug, Clone, PartialEq)]
pub struct BurstExposureSchedule {
    /// Per-frame physical exposure scale `E_i`.
    pub scales: Vec<f32>,
    /// Selected reference frame index (`0` for equal-EV bursts, median EV for HDR brackets).
    pub reference_index: usize,
    /// Index of the darkest (shortest-exposure) frame safeguarding extreme highlights.
    pub darkest_index: usize,
    /// `true` when `max(E_i) / min(E_i) >= HDR_BRACKET_MIN_EXPOSURE_RATIO`.
    pub is_hdr_bracket: bool,
}

/// Plans reference selection and HDR-bracket detection from per-frame [`FrameRadiometricExposure`]s.
#[must_use]
pub fn plan_burst_exposure_schedule(
    exposures: &[FrameRadiometricExposure],
) -> BurstExposureSchedule {
    if exposures.is_empty() {
        return BurstExposureSchedule {
            scales: Vec::new(),
            reference_index: 0,
            darkest_index: 0,
            is_hdr_bracket: false,
        };
    }
    let scales: Vec<f32> = exposures.iter().map(|e| e.exposure_value_scale()).collect();
    let mut order: Vec<usize> = (0..scales.len()).collect();
    order.sort_by(|&a, &b| scales[a].total_cmp(&scales[b]));
    let (darkest_index, brightest) = (order[0], order[order.len() - 1]);
    let is_hdr_bracket = exposures.len() > 1
        && scales[brightest] / scales[darkest_index].max(EXPOSURE_SCALE_FLOOR)
            >= HDR_BRACKET_MIN_EXPOSURE_RATIO;
    let reference_index = if is_hdr_bracket {
        order[order.len() / 2]
    } else {
        0
    };
    BurstExposureSchedule {
        scales,
        reference_index,
        darkest_index,
        is_hdr_bracket,
    }
}

#[derive(Clone, Copy)]
struct PhaseStats {
    na: [f32; 4],
    nb: [f32; 4],
    wb: [f32; 4],
}

impl PhaseStats {
    fn of(cfa: BayerCfa, wb_gains_rgb: [f32; 3], noise_model: Option<DngNoiseModel>) -> Self {
        let nm = noise_model.unwrap_or_else(|| DngNoiseModel::from_iso(DEFAULT_BURST_NOISE_ISO));
        let cell = cfa.cell();
        Self {
            na: std::array::from_fn(|s| nm.noise_a_rgb[color_channel_index(cell[s])]),
            nb: std::array::from_fn(|s| nm.noise_b_rgb[color_channel_index(cell[s])]),
            wb: std::array::from_fn(|s| wb_gains_rgb[color_channel_index(cell[s])].max(1.0)),
        }
    }

    #[inline]
    fn row_vec8(vals: &[f32; 4], row_parity: usize) -> f32x8 {
        let s0 = vals[row_parity << 1];
        let s1 = vals[(row_parity << 1) | 1];
        f32x8::from([s0, s1, s0, s1, s0, s1, s0, s1])
    }
}

fn quad_reliability(
    max_tap: &[f32],
    (w, h): (usize, usize),
    (qx, qy): (usize, usize),
    wb: &[f32; 4],
) -> f32 {
    if w < 2 || h < 2 {
        return 1.0;
    }
    let (bx, by) = ((2 * qx).min(w - 2), (2 * qy).min(h - 2));
    let mut r_max = 0.0_f32;
    for dy in 0..2 {
        for dx in 0..2 {
            r_max = r_max.max(max_tap[(by + dy) * w + bx + dx] / wb[(dy << 1) | dx]);
        }
    }
    clip_reliability_from_rmax_scalar(r_max)
}

fn quad_reliability_simd8(
    buf: &[f32],
    (w, h): (usize, usize),
    (x0, y): (usize, usize),
    wb: &[f32; 4],
) -> f32x8 {
    let by = (y & !1).min(h - 2);
    let r0 = &buf[by * w + x0..by * w + x0 + SIMD_LANES];
    let r1 = &buf[(by + 1) * w + x0..(by + 1) * w + x0 + SIMD_LANES];
    let inv0 = [1.0 / wb[0], 1.0 / wb[1]];
    let inv1 = [1.0 / wb[2], 1.0 / wb[3]];
    let mut rm = [0.0_f32; SIMD_LANES];
    for q in 0..(SIMD_LANES / 2) {
        let i0 = 2 * q;
        let i1 = i0 + 1;
        let v = (r0[i0] * inv0[0])
            .max(r0[i1] * inv0[1])
            .max(r1[i0] * inv1[0])
            .max(r1[i1] * inv1[1]);
        rm[i0] = v;
        rm[i1] = v;
    }
    clip_reliability_from_rmax_simd(f32x8::from(rm))
}

fn same_color_diff_sq(
    aligned: &[f32],
    ref_cfa: &[f32],
    gain: f32,
    (w, h): (usize, usize),
    (col, row): (usize, usize),
) -> f32 {
    let clamp_p = |c: usize, st: isize, lim: usize| {
        if lim <= 2 {
            return c.min(lim.saturating_sub(1));
        }
        let p = c & 1;
        c.checked_add_signed(2 * st)
            .map_or(p, |v| v.min(((lim - 1 - p) & !1) + p))
    };
    let mut sum = 0.0_f32;
    for dv in -1_isize..=1 {
        let ny = clamp_p(row, dv, h);
        for du in -1_isize..=1 {
            let i = ny * w + clamp_p(col, du, w);
            sum += aligned[i] * gain - ref_cfa[i];
        }
    }
    let mean = sum * INV_NINE;
    if w < 2 || h < 2 {
        let d = aligned[row * w + col] * gain - ref_cfa[row * w + col];
        return (mean * mean).max(WIENER_GHOST_QUAD_POINT_WEIGHT * d * d);
    }
    let (bx, by) = ((col & !1).min(w - 2), (row & !1).min(h - 2));
    let mut qmse = 0.0_f32;
    for dy in 0..2 {
        for dx in 0..2 {
            let i = (by + dy) * w + bx + dx;
            let d = aligned[i] * gain - ref_cfa[i];
            qmse += d * d;
        }
    }
    (mean * mean).max(WIENER_GHOST_QUAD_POINT_WEIGHT * QUAD_INV_AREA * qmse)
}

#[inline]
fn load_f32x8(slice: &[f32], off: usize) -> f32x8 {
    let mut arr = [0.0_f32; SIMD_LANES];
    arr.copy_from_slice(&slice[off..off + SIMD_LANES]);
    f32x8::from(arr)
}

fn same_color_diff_sq_bayer_simd8(
    aligned: &[f32],
    ref_cfa: &[f32],
    gain: f32,
    (w, h): (usize, usize),
    (x0, y): (usize, usize),
) -> f32x8 {
    let clamp_p = |c: usize, st: isize, lim: usize| {
        let p = c & 1;
        c.checked_add_signed(2 * st)
            .map_or(p, |v| v.min(((lim - 1 - p) & !1) + p))
    };
    let gain_v = f32x8::splat(gain);
    let mut sum = f32x8::ZERO;
    for dv in -1_isize..=1 {
        let ny = clamp_p(y, dv, h);
        let row_off = ny * w;
        for du in -1_isize..=1 {
            let off = row_off + x0.wrapping_add_signed(2 * du);
            sum += load_f32x8(aligned, off) * gain_v - load_f32x8(ref_cfa, off);
        }
    }
    let mean = sum * f32x8::splat(INV_NINE);
    let by = (y & !1).min(h - 2);
    let d0 =
        (load_f32x8(aligned, by * w + x0) * gain_v - load_f32x8(ref_cfa, by * w + x0)).to_array();
    let d1 = (load_f32x8(aligned, (by + 1) * w + x0) * gain_v
        - load_f32x8(ref_cfa, (by + 1) * w + x0))
    .to_array();
    let mut qmse = [0.0_f32; SIMD_LANES];
    for q in 0..(SIMD_LANES / 2) {
        let i0 = 2 * q;
        let i1 = i0 + 1;
        let sq = d0[i0] * d0[i0] + d0[i1] * d0[i1] + d1[i0] * d1[i0] + d1[i1] * d1[i1];
        qmse[i0] = sq;
        qmse[i1] = sq;
    }
    let pt_v = f32x8::from(qmse) * f32x8::splat(WIENER_GHOST_QUAD_POINT_WEIGHT * QUAD_INV_AREA);
    (mean * mean).max(pt_v)
}

#[inline]
pub(crate) fn pyramid_exposure_params(gain_to_ref: f32, is_hdr: bool) -> (f32, f32) {
    let cap = if is_hdr {
        HDR_PYRAMID_CLIP_CAP * gain_to_ref.min(1.0)
    } else {
        CFA_PYRAMID_DEFAULT_LUMA_CAP
    };
    let norm = if is_hdr && cap < 1.0 {
        1.0 / cap.max(HDR_PYRAMID_MIN_CAP)
    } else {
        1.0
    };
    (norm, cap * norm)
}

fn align_with_cached_ref_pyramid(
    ref_cfa: &[f32],
    cached_base_pyr: Option<&CfaLumaPyramid>,
    tgt_cfa: &[f32],
    (width, height): (u32, u32),
    gain_to_ref: f32,
    is_hdr: bool,
) -> BurstAlignmentWarp {
    let (norm, scaled_cap) = pyramid_exposure_params(gain_to_ref, is_hdr);
    let reuse_cached = !is_hdr || gain_to_ref >= 1.0;
    let owned_rp = if reuse_cached && cached_base_pyr.is_some() {
        None
    } else {
        CfaLumaPyramid::from_linear_cfa_with_exposure_scale(
            ref_cfa, width, height, norm, scaled_cap,
        )
    };
    let Some(rp) = (if reuse_cached {
        cached_base_pyr.or(owned_rp.as_ref())
    } else {
        owned_rp.as_ref()
    }) else {
        return BurstAlignmentWarp::identity(width, height);
    };
    let Some(tp) = CfaLumaPyramid::from_linear_cfa_with_exposure_scale(
        tgt_cfa,
        width,
        height,
        gain_to_ref * norm,
        scaled_cap,
    ) else {
        return BurstAlignmentWarp::identity(width, height);
    };
    let homography = estimate_ransac_homography(rp, &tp);
    let tile_flow = refine_dense_tile_flow(rp, &tp, &homography);
    BurstAlignmentWarp {
        homography,
        tile_flow,
    }
}

/// Aligns a pair of linear CFA frames across exposure difference `gain_to_ref` via 4-level
/// [`CfaLumaPyramid`], RANSAC planar homography, and dense subpixel tile flow.
#[must_use]
pub fn align_linear_cfa_pair(
    ref_cfa: &[f32],
    tgt_cfa: &[f32],
    width: u32,
    height: u32,
    gain_to_ref: f32,
    is_hdr: bool,
) -> BurstAlignmentWarp {
    align_with_cached_ref_pyramid(ref_cfa, None, tgt_cfa, (width, height), gain_to_ref, is_hdr)
}

#[inline]
fn eval_bayer_pixel_weight(
    aligned: &[f32],
    max_tap: &[f32],
    ref_cfa: &[f32],
    (w, h): (usize, usize),
    (x, y): (usize, usize),
    spec: BurstAccumSpec,
    (ref_st, frm_st): (&PhaseStats, &PhaseStats),
) -> f32 {
    let idx = y * w + x;
    let slot = ((y & 1) << 1) | (x & 1);
    let (qx, qy) = (x / 2, y / 2);
    let hi_rel = if spec.mode.is_hdr() {
        quad_reliability(max_tap, (w, h), (qx, qy), &frm_st.wb)
    } else {
        1.0
    };
    let ref_rel = if spec.mode.is_hdr() && !spec.role.is_reference() {
        quad_reliability(ref_cfa, (w, h), (qx, qy), &ref_st.wb)
    } else {
        1.0
    };
    let diff_sq = if spec.role.is_reference() || (spec.mode.is_hdr() && ref_rel <= 0.0) {
        0.0
    } else {
        same_color_diff_sq(aligned, ref_cfa, spec.effective_gain(), (w, h), (x, y))
    };
    eval_pixel_weight_scalar(
        aligned[idx],
        ref_cfa[idx],
        diff_sq,
        (hi_rel, ref_rel),
        (
            ref_st.na[slot],
            ref_st.nb[slot],
            frm_st.na[slot],
            frm_st.nb[slot],
        ),
        spec,
    )
}

fn accumulate_bayer_row_simd(
    (aligned, max_tap, valid): (&[f32], &[f32], Option<&[bool]>),
    ref_cfa: &[f32],
    (w, h): (usize, usize),
    spec: BurstAccumSpec,
    (ref_st, frm_st): (&PhaseStats, &PhaseStats),
    (y, (sr, wr)): (usize, (&mut [f32], &mut [f32])),
) {
    let eff_gain = spec.effective_gain();
    let eff_gain_v = f32x8::splat(eff_gain);
    let rp = y & 1;
    let ref_shot_v = PhaseStats::row_vec8(&ref_st.na, rp);
    let ref_read_v = PhaseStats::row_vec8(&ref_st.nb, rp);
    let frm_shot_v = PhaseStats::row_vec8(&frm_st.na, rp);
    let frm_read_v = PhaseStats::row_vec8(&frm_st.nb, rp);

    let mut x0 = 0_usize;
    if w >= 2 * BAYER_INTERIOR_MARGIN + SIMD_LANES && h >= 2 {
        for x in 0..BAYER_INTERIOR_MARGIN {
            let idx = y * w + x;
            if valid.is_none_or(|v| v[idx]) {
                let wt = eval_bayer_pixel_weight(
                    aligned,
                    max_tap,
                    ref_cfa,
                    (w, h),
                    (x, y),
                    spec,
                    (ref_st, frm_st),
                );
                if wt > 0.0 {
                    sr[x] += wt * aligned[idx] * eff_gain;
                    wr[x] += wt;
                }
            }
        }
        x0 = BAYER_INTERIOR_MARGIN;
        while x0 + SIMD_LANES + BAYER_INTERIOR_MARGIN <= w {
            let off = y * w + x0;
            let aligned_v = load_f32x8(aligned, off);
            let ref_v = load_f32x8(ref_cfa, off);
            let valid_mask = match valid {
                Some(v) => f32x8::from(std::array::from_fn(|l| if v[off + l] { 1.0 } else { 0.0 }))
                    .simd_gt(f32x8::ZERO),
                None => f32x8::ONE.simd_gt(f32x8::ZERO),
            };
            let hi_rel = if spec.mode.is_hdr() {
                quad_reliability_simd8(max_tap, (w, h), (x0, y), &frm_st.wb)
            } else {
                f32x8::ONE
            };
            let ref_rel = if spec.mode.is_hdr() && !spec.role.is_reference() {
                quad_reliability_simd8(ref_cfa, (w, h), (x0, y), &ref_st.wb)
            } else {
                f32x8::ONE
            };
            let diff_sq = if spec.role.is_reference() {
                f32x8::ZERO
            } else {
                same_color_diff_sq_bayer_simd8(aligned, ref_cfa, eff_gain, (w, h), (x0, y))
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
                spec,
            );
            let cur_s = load_f32x8(sr, x0);
            let cur_w = load_f32x8(wr, x0);
            sr[x0..x0 + SIMD_LANES]
                .copy_from_slice(&(cur_s + wv * aligned_v * eff_gain_v).to_array());
            wr[x0..x0 + SIMD_LANES].copy_from_slice(&(cur_w + wv).to_array());
            x0 += SIMD_LANES;
        }
    }
    for x in x0..w {
        let idx = y * w + x;
        if valid.is_some_and(|v| !v[idx]) {
            continue;
        }
        let wt = eval_bayer_pixel_weight(
            aligned,
            max_tap,
            ref_cfa,
            (w, h),
            (x, y),
            spec,
            (ref_st, frm_st),
        );
        if wt > 0.0 {
            sr[x] += wt * aligned[idx] * eff_gain;
            wr[x] += wt;
        }
    }
}

fn accumulate_slices(
    slices: (&[f32], &[f32], Option<&[bool]>),
    ref_cfa: &[f32],
    dims: (usize, usize),
    spec: BurstAccumSpec,
    (stats, frm_noise): ((&PhaseStats, &PhaseStats), Option<DngNoiseModel>),
    (wsum, wtot): (&mut [f32], &mut [f32]),
    vtrack: &mut VarianceTracker,
) {
    let width = dims.0;
    let run = |row_item| accumulate_bayer_row_simd(slices, ref_cfa, dims, spec, stats, row_item);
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
    vtrack.record_frame(dims, spec.effective_gain(), frm_noise, |px, py| {
        let idx = py * width + px;
        if valid.is_some_and(|v| !v[idx]) {
            return 0.0;
        }
        eval_bayer_pixel_weight(aligned, max_tap, ref_cfa, dims, (px, py), spec, stats)
    });
}

/// Constant-scratch streaming multi-frame linear CFA aligner & merger caching the reference
/// [`CfaLumaPyramid`] and reusing a single [`WarpedSameColorCfa`] buffer across all frames.
pub struct StreamingLinearBurstMerger {
    width: u32,
    height: u32,
    cfa: BayerCfa,
    schedule: BurstExposureSchedule,
    ref_cfa: Vec<f32>,
    ref_stats: PhaseStats,
    ref_noise: Option<DngNoiseModel>,
    ref_pyr: Option<CfaLumaPyramid>,
    scratch: WarpedSameColorCfa,
    wsum: Vec<f32>,
    wtot: Vec<f32>,
    vtrack: VarianceTracker,
}

impl std::fmt::Debug for StreamingLinearBurstMerger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StreamingLinearBurstMerger")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("cfa", &self.cfa)
            .field("reference_index", &self.schedule.reference_index)
            .field("is_hdr_bracket", &self.schedule.is_hdr_bracket)
            .finish_non_exhaustive()
    }
}

impl StreamingLinearBurstMerger {
    /// Initializes a streaming merger anchored to the already-decoded reference frame, caching its
    /// 4-level alignment pyramid once and accumulating the reference contribution without copying.
    ///
    /// # Errors
    ///
    /// Returns [`RawDevelopError`] if dimensions are zero/overflow, `schedule` is empty, or
    /// `ref_cfa` is shorter than `width * height`.
    pub fn new(
        width: u32,
        height: u32,
        cfa: BayerCfa,
        schedule: BurstExposureSchedule,
        ref_cfa: Vec<f32>,
        ref_wb_gains: [f32; 3],
        ref_noise: Option<DngNoiseModel>,
    ) -> Result<Self, RawDevelopError> {
        if width == 0 || height == 0 {
            return Err(RawDevelopError::InvalidDimensions(format!(
                "streaming burst requires positive dimensions (got {width}x{height})"
            )));
        }
        if schedule.scales.is_empty() {
            return Err(RawDevelopError::BurstMerge(
                "streaming burst requires non-empty schedule".to_owned(),
            ));
        }
        let (w, h) = (width as usize, height as usize);
        let count = w.checked_mul(h).ok_or_else(|| {
            RawDevelopError::BufferOverflow("burst dimensions overflow".to_owned())
        })?;
        if ref_cfa.len() < count {
            return Err(RawDevelopError::BufferTooShort {
                actual: ref_cfa.len(),
                expected: count,
            });
        }
        let ref_stats = PhaseStats::of(cfa, ref_wb_gains, ref_noise);
        let mode = BurstMergeMode::from_is_hdr(schedule.is_hdr_bracket);
        let (base_norm, base_cap) = pyramid_exposure_params(1.0, mode.is_hdr());
        let ref_pyr = if schedule.scales.len() > 1 {
            CfaLumaPyramid::from_linear_cfa_with_exposure_scale(
                &ref_cfa[..count],
                width,
                height,
                base_norm,
                base_cap,
            )
        } else {
            None
        };
        let mut vtrack = VarianceTracker::new(
            (w, h),
            RawCfaLayout::Bayer(cfa),
            mode,
            ref_noise,
            MAX_VARIANCE_SAMPLE_BLOCKS,
        );
        let (mut wsum, mut wtot) = (vec![0.0_f32; count], vec![0.0_f32; count]);
        if mode.is_hdr() {
            let ref_spec = BurstAccumSpec {
                gain: 1.0,
                mode,
                role: BurstFrameRole::Reference,
                safeguard: BurstHighlightSafeguard::from_is_darkest(
                    schedule.reference_index == schedule.darkest_index,
                ),
            };
            accumulate_slices(
                (&ref_cfa[..count], &ref_cfa[..count], None),
                &ref_cfa[..count],
                (w, h),
                ref_spec,
                ((&ref_stats, &ref_stats), ref_noise),
                (&mut wsum, &mut wtot),
                &mut vtrack,
            );
        } else {
            wsum.copy_from_slice(&ref_cfa[..count]);
            wtot.fill(1.0);
        }
        let scratch =
            WarpedSameColorCfa::with_capacity(if schedule.scales.len() > 1 { count } else { 0 });
        Ok(Self {
            width,
            height,
            cfa,
            schedule,
            ref_cfa,
            ref_stats,
            ref_noise,
            ref_pyr,
            scratch,
            wsum,
            wtot,
            vtrack,
        })
    }

    /// Aligns, resamples (into the single internal reusable [`WarpedSameColorCfa`]), and accumulates
    /// non-reference frame `frame_index`; safe to drop `frame.cfa_f32` immediately after return.
    ///
    /// # Errors
    ///
    /// Returns [`RawDevelopError`] if `frame_index` is out of range or `frame.cfa_f32` is too
    /// short.
    pub fn push_frame(
        &mut self,
        frame_index: usize,
        frame: &LinearBurstFrame<'_>,
    ) -> Result<(), RawDevelopError> {
        if frame_index == self.schedule.reference_index {
            return Ok(());
        }
        let &frm_scale = self.schedule.scales.get(frame_index).ok_or_else(|| {
            RawDevelopError::BurstMerge(format!("burst frame index {frame_index} out of bounds"))
        })?;
        let (w, h) = (self.width as usize, self.height as usize);
        let count = w * h;
        if frame.cfa_f32.len() < count {
            return Err(RawDevelopError::BufferTooShort {
                actual: frame.cfa_f32.len(),
                expected: count,
            });
        }
        let ref_scale = self.schedule.scales[self.schedule.reference_index];
        let gain = ref_scale / frm_scale.max(EXPOSURE_SCALE_FLOOR);
        let mode = BurstMergeMode::from_is_hdr(self.schedule.is_hdr_bracket);
        let warp = align_with_cached_ref_pyramid(
            &self.ref_cfa[..count],
            self.ref_pyr.as_ref(),
            &frame.cfa_f32[..count],
            (self.width, self.height),
            gain,
            mode.is_hdr(),
        );
        resample_same_color_cfa_subgrid_into(
            &frame.cfa_f32[..count],
            self.width,
            self.height,
            &warp,
            &mut self.scratch,
        );
        let frm_stats = PhaseStats::of(self.cfa, frame.wb_gains_rgb, frame.noise_model);
        let spec = BurstAccumSpec {
            gain,
            mode,
            role: BurstFrameRole::AlignedMember,
            safeguard: BurstHighlightSafeguard::from_is_darkest(
                frame_index == self.schedule.darkest_index,
            ),
        };
        accumulate_slices(
            (
                &self.scratch.aligned,
                &self.scratch.max_tap,
                Some(&self.scratch.valid),
            ),
            &self.ref_cfa[..count],
            (w, h),
            spec,
            ((&self.ref_stats, &frm_stats), frame.noise_model),
            (&mut self.wsum, &mut self.wtot),
            &mut self.vtrack,
        );
        Ok(())
    }

    /// Finalizes the normalized scene-linear CFA plane and variance-weighted [`DngNoiseModel`].
    #[must_use]
    pub fn finish(mut self) -> MergedLinearBurst {
        self.scratch = WarpedSameColorCfa::default();
        self.ref_pyr = None;
        let (w, h) = (self.width as usize, self.height as usize);
        let count = w * h;
        if self.schedule.scales.len() == 1 {
            self.ref_cfa.truncate(count);
            return MergedLinearBurst {
                cfa_f32: self.ref_cfa,
                reference_index: 0,
                is_hdr_bracket: false,
                merged_noise: self.ref_noise,
            };
        }
        let merged_noise = self
            .vtrack
            .resolve((w, h), Some(&self.wtot), self.ref_noise);
        xtrans::finalize_burst_normalize_simd(&mut self.wsum, &self.wtot, &self.ref_cfa);
        MergedLinearBurst {
            cfa_f32: self.wsum,
            reference_index: self.schedule.reference_index,
            is_hdr_bracket: self.schedule.is_hdr_bracket,
            merged_noise,
        }
    }
}

/// Aligns and merges `1..=N` scene-linear Bayer CFA frames into a single low-noise or extended-HDR
/// mosaic using cached 4-level pyramid RANSAC homography, dense subpixel tile flow, single-buffer
/// monotone Catmull-Rom resampling, Wiener ghost rejection, and exact variance-weighted noise.
///
/// # Errors
///
/// Returns [`RawDevelopError`] if `frames` is empty, dimensions are zero/overflow, or any frame
/// buffer is short.
pub fn merge_linear_cfa_burst(
    frames: &[LinearBurstFrame<'_>],
    width: u32,
    height: u32,
    cfa: BayerCfa,
) -> Result<MergedLinearBurst, RawDevelopError> {
    if frames.is_empty() {
        return Err(RawDevelopError::BurstMerge(
            "burst requires non-empty frames".to_owned(),
        ));
    }
    if width == 0 || height == 0 {
        return Err(RawDevelopError::InvalidDimensions(format!(
            "burst requires positive dimensions (got {width}x{height})"
        )));
    }
    let count = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| RawDevelopError::BufferOverflow("burst dimensions overflow".to_owned()))?;
    for f in frames {
        if f.cfa_f32.len() < count {
            return Err(RawDevelopError::BufferTooShort {
                actual: f.cfa_f32.len(),
                expected: count,
            });
        }
    }
    if frames.len() == 1 {
        return Ok(MergedLinearBurst {
            cfa_f32: frames[0].cfa_f32[..count].to_vec(),
            reference_index: 0,
            is_hdr_bracket: false,
            merged_noise: frames[0].noise_model,
        });
    }
    let exposures: Vec<FrameRadiometricExposure> = frames.iter().map(|f| f.exposure).collect();
    let schedule = plan_burst_exposure_schedule(&exposures);
    let ref_idx = schedule.reference_index;
    let ref_frm = &frames[ref_idx];
    let mut merger = StreamingLinearBurstMerger::new(
        width,
        height,
        cfa,
        schedule,
        ref_frm.cfa_f32[..count].to_vec(),
        ref_frm.wb_gains_rgb,
        ref_frm.noise_model,
    )?;
    for (idx, frm) in frames.iter().enumerate() {
        if idx != ref_idx {
            merger.push_frame(idx, frm)?;
        }
    }
    Ok(merger.finish())
}
