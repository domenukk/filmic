//! Shared strongly-typed burst merge modes, `wide::f32x8` SIMD Wiener + HDR pixel weight
//! evaluation, and generalized Bayer/X-Trans [`VarianceTracker`] noise propagation.

use dng_io::{CfaColor, DngNoiseModel, RawCfaLayout};
use wide::f32x8;

use super::resample::{wiener_ghost_rejection_weight, wiener_ghost_rejection_weight_simd};
use crate::constants::{
    BAYER_BURST_SUPERBLOCK_DIM, HDR_CLIP_HARD_EXCLUDE_FRAC, HDR_CLIP_SMOOTH_ONSET_FRAC,
    WIENER_NOISE_EPSILON, XTRANS_BURST_SUPERBLOCK_DIM, f64_to_f32,
};

pub(crate) const DEFAULT_BURST_NOISE_ISO: u32 = 100;
pub(super) const HDR_DARKEST_MIN_HI: f32 = 1.0e-4;
pub(super) const SMOOTHSTEP_THREE: f32 = 3.0;
pub(super) const SMOOTHSTEP_TWO: f32 = 2.0;
pub(super) const XTRANS_PERIOD: usize = 6;
pub(crate) const MAX_VARIANCE_SAMPLE_BLOCKS: usize = 65_536;
#[cfg(feature = "gpu")]
pub(crate) const GPU_VARIANCE_SAMPLE_BLOCKS: usize = 1_024;
const NOISE_GREEN_MATCH_REL_TOL: f32 = 1.0e-6;
const RGB_CHANNEL_COUNT_F32: f32 = 3.0;

/// Burst radiometric accumulation mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BurstMergeMode {
    /// Equal-EV low-light Poisson-Gaussian Wiener noise-reduction burst.
    EqualEvDenoise,
    /// Radiometric `ISO * t / N^2` exposure-bracket HDR fusion.
    HdrBracket,
}

impl BurstMergeMode {
    /// Converts a boolean HDR-bracket indicator into a strongly-typed [`BurstMergeMode`].
    #[inline]
    #[must_use]
    pub const fn from_is_hdr(is_hdr: bool) -> Self {
        if is_hdr {
            Self::HdrBracket
        } else {
            Self::EqualEvDenoise
        }
    }

    /// Returns `true` when radiometric HDR weighting is active.
    #[inline]
    #[must_use]
    pub const fn is_hdr(self) -> bool {
        matches!(self, Self::HdrBracket)
    }
}

/// Role of a frame within a multi-frame burst accumulation pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BurstFrameRole {
    /// Selected reference anchor frame.
    Reference,
    /// Non-reference frame warped onto the reference CFA grid.
    AlignedMember,
}

impl BurstFrameRole {
    /// Returns `true` for the reference anchor frame.
    #[inline]
    #[must_use]
    pub const fn is_reference(self) -> bool {
        matches!(self, Self::Reference)
    }
}

/// Shortest-exposure highlight safeguard policy for a burst frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BurstHighlightSafeguard {
    /// Standard highlight clip smoothstep exclusion.
    Standard,
    /// Shortest-exposure frame retaining a non-zero weight floor for extreme highlights.
    DarkestFrame,
}

impl BurstHighlightSafeguard {
    /// Converts a boolean darkest-frame indicator into [`BurstHighlightSafeguard`].
    #[inline]
    #[must_use]
    pub const fn from_is_darkest(is_darkest: bool) -> Self {
        if is_darkest {
            Self::DarkestFrame
        } else {
            Self::Standard
        }
    }

    /// Returns `true` when this frame carries the darkest-frame highlight floor.
    #[inline]
    #[must_use]
    pub const fn is_darkest(self) -> bool {
        matches!(self, Self::DarkestFrame)
    }
}

/// Strongly-typed per-frame burst accumulation parameters replacing bare `(f32, bool, bool, bool)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BurstAccumSpec {
    pub(crate) gain: f32,
    pub(crate) mode: BurstMergeMode,
    pub(crate) role: BurstFrameRole,
    pub(crate) safeguard: BurstHighlightSafeguard,
}

impl BurstAccumSpec {
    #[inline]
    #[must_use]
    pub(crate) const fn effective_gain(self) -> f32 {
        match self.mode {
            BurstMergeMode::HdrBracket => self.gain,
            BurstMergeMode::EqualEvDenoise => 1.0,
        }
    }
}

/// Vectorized 8-lane inputs for [`eval_pixel_weight_simd`].
#[derive(Clone, Copy)]
pub(crate) struct BurstWeightSimdInput {
    pub(crate) aligned: f32x8,
    pub(crate) ref_val: f32x8,
    pub(crate) diff_sq: f32x8,
    pub(crate) hi_rel: f32x8,
    pub(crate) ref_rel: f32x8,
    pub(crate) ref_na: f32x8,
    pub(crate) ref_nb: f32x8,
    pub(crate) frm_na: f32x8,
    pub(crate) frm_nb: f32x8,
    pub(crate) valid_mask: f32x8,
}

#[inline]
pub(crate) const fn mod_xtrans_u32(coord: usize) -> u32 {
    match coord % XTRANS_PERIOD {
        0 => 0,
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 4,
        _ => 5,
    }
}

#[inline]
pub(crate) const fn color_channel_index(c: CfaColor) -> usize {
    match c {
        CfaColor::Red => 0,
        CfaColor::Green => 1,
        CfaColor::Blue => 2,
    }
}

#[inline]
pub(crate) fn cfa_layout_channel(layout: RawCfaLayout, x: usize, y: usize) -> usize {
    match layout {
        RawCfaLayout::Bayer(b) => color_channel_index(b.cell()[((y & 1) << 1) | (x & 1)]),
        RawCfaLayout::XTrans(xt) => {
            color_channel_index(xt.color_at(mod_xtrans_u32(y), mod_xtrans_u32(x)))
        }
    }
}

/// Smoothstep highlight clip reliability curve shared across Bayer & X-Trans SIMD paths.
#[inline]
#[must_use]
pub(crate) fn clip_reliability_from_rmax_simd(r_max: f32x8) -> f32x8 {
    let onset = f32x8::splat(HDR_CLIP_SMOOTH_ONSET_FRAC);
    let hard = f32x8::splat(HDR_CLIP_HARD_EXCLUDE_FRAC);
    let inv_span = f32x8::splat(1.0 / (HDR_CLIP_HARD_EXCLUDE_FRAC - HDR_CLIP_SMOOTH_ONSET_FRAC));
    let t = ((r_max - onset) * inv_span)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    let smooth =
        f32x8::ONE - t * t * (f32x8::splat(SMOOTHSTEP_THREE) - f32x8::splat(SMOOTHSTEP_TWO) * t);
    let below_onset = r_max.simd_le(onset);
    let above_hard = r_max.simd_ge(hard);
    below_onset.bitselect(f32x8::ONE, above_hard.bitselect(f32x8::ZERO, smooth))
}

/// Smoothstep highlight clip reliability curve (scalar reference).
#[inline]
#[must_use]
pub(crate) fn clip_reliability_from_rmax_scalar(r_max: f32) -> f32 {
    if r_max <= HDR_CLIP_SMOOTH_ONSET_FRAC {
        1.0
    } else if r_max >= HDR_CLIP_HARD_EXCLUDE_FRAC {
        0.0
    } else {
        let t = (r_max - HDR_CLIP_SMOOTH_ONSET_FRAC)
            / (HDR_CLIP_HARD_EXCLUDE_FRAC - HDR_CLIP_SMOOTH_ONSET_FRAC);
        1.0 - t * t * (SMOOTHSTEP_THREE - SMOOTHSTEP_TWO * t)
    }
}

/// Shared `wide::f32x8` SIMD Wiener ghost-rejection + radiometric HDR weight evaluator used by
/// both Bayer (`burst_merge/mod.rs`) and X-Trans (`burst_merge/xtrans.rs`) accumulation loops.
#[inline]
#[must_use]
pub(crate) fn eval_pixel_weight_simd(input: &BurstWeightSimdInput, spec: BurstAccumSpec) -> f32x8 {
    let wt = match spec.mode {
        BurstMergeMode::EqualEvDenoise => {
            if spec.role.is_reference() {
                f32x8::ONE
            } else {
                let sigma_sq = input.ref_na * input.ref_val.max(f32x8::ZERO) + input.ref_nb;
                wiener_ghost_rejection_weight_simd(input.diff_sq, sigma_sq)
            }
        }
        BurstMergeMode::HdrBracket => {
            let hi = if spec.safeguard.is_darkest() {
                input.hi_rel.max(f32x8::splat(HDR_DARKEST_MIN_HI))
            } else {
                input.hi_rel
            };
            let hi_pos = hi.simd_gt(f32x8::ZERO);
            let g2 = f32x8::splat(spec.gain * spec.gain);
            let vm = g2 * (input.frm_na * input.aligned.max(f32x8::ZERO) + input.frm_nb)
                + f32x8::splat(WIENER_NOISE_EPSILON);
            let wg = if spec.role.is_reference() {
                f32x8::ONE
            } else {
                let vr = input.ref_na * input.ref_val.max(f32x8::ZERO) + input.ref_nb;
                let w_wiener = wiener_ghost_rejection_weight_simd(input.diff_sq, vr + vm);
                let blended = f32x8::ONE - input.ref_rel * (f32x8::ONE - w_wiener);
                input
                    .ref_rel
                    .simd_gt(f32x8::ZERO)
                    .bitselect(blended, f32x8::ONE)
            };
            hi_pos.bitselect((hi * wg) / vm, f32x8::ZERO)
        }
    };
    input.valid_mask.bitselect(wt, f32x8::ZERO)
}

/// Scalar Wiener + HDR pixel weight helper matching [`eval_pixel_weight_simd`] 1:1.
#[inline]
#[must_use]
pub(crate) fn eval_pixel_weight_scalar(
    aligned: f32,
    ref_val: f32,
    diff_sq: f32,
    (hi_rel, ref_rel): (f32, f32),
    (ref_shot, ref_read, frm_shot, frm_read): (f32, f32, f32, f32),
    spec: BurstAccumSpec,
) -> f32 {
    match spec.mode {
        BurstMergeMode::EqualEvDenoise => {
            if spec.role.is_reference() {
                1.0
            } else {
                wiener_ghost_rejection_weight(diff_sq, ref_shot * ref_val.max(0.0) + ref_read)
            }
        }
        BurstMergeMode::HdrBracket => {
            let hi = if spec.safeguard.is_darkest() {
                hi_rel.max(HDR_DARKEST_MIN_HI)
            } else {
                hi_rel
            };
            if hi <= 0.0 {
                return 0.0;
            }
            let g2 = spec.gain * spec.gain;
            let vm = g2 * (frm_shot * aligned.max(0.0) + frm_read) + WIENER_NOISE_EPSILON;
            let wg = if spec.role.is_reference() || ref_rel <= 0.0 {
                1.0
            } else {
                let vr = ref_shot * ref_val.max(0.0) + ref_read;
                1.0 - ref_rel * (1.0 - wiener_ghost_rejection_weight(diff_sq, vr + vm))
            };
            (hi * wg) / vm
        }
    }
}

/// Generalized variance-weighted Poisson-Gaussian noise tracker shared across Bayer CPU,
/// X-Trans CPU, and Bayer/X-Trans GPU burst merges.
pub(crate) struct VarianceTracker {
    layout: RawCfaLayout,
    block_dim: usize,
    block_stride: usize,
    grid_cols: usize,
    grid_rows: usize,
    sites_per_block: usize,
    var_a: Vec<f32>,
    var_b: Vec<f32>,
    wtot: Vec<f32>,
}

impl VarianceTracker {
    #[must_use]
    pub(crate) fn new(
        (w, h): (usize, usize),
        layout: RawCfaLayout,
        mode: BurstMergeMode,
        ref_noise: Option<DngNoiseModel>,
        max_blocks: usize,
    ) -> Self {
        let block_dim = match layout {
            RawCfaLayout::Bayer(_) => BAYER_BURST_SUPERBLOCK_DIM,
            RawCfaLayout::XTrans(_) => XTRANS_BURST_SUPERBLOCK_DIM,
        };
        let sites_per_block = block_dim * block_dim;
        let (bw, bh) = ((w / block_dim).max(1), (h / block_dim).max(1));
        let total_blocks = bw.saturating_mul(bh);
        let cap = max_blocks.max(1);
        let block_stride = if total_blocks <= cap {
            1
        } else {
            total_blocks.div_ceil(cap).isqrt().max(1)
        };
        let (grid_cols, grid_rows) = (bw.div_ceil(block_stride), bh.div_ceil(block_stride));
        let len = grid_cols * grid_rows * sites_per_block;
        let mut var_a = vec![0.0_f32; len];
        let mut var_b = vec![0.0_f32; len];
        let mut wtot = vec![0.0_f32; len];
        if !mode.is_hdr() {
            let nm = ref_noise.unwrap_or_else(|| DngNoiseModel::from_iso(DEFAULT_BURST_NOISE_ISO));
            for sy in 0..grid_rows {
                let by = sy * block_stride * block_dim;
                for sx in 0..grid_cols {
                    let bx = sx * block_stride * block_dim;
                    let base = (sy * grid_cols + sx) * sites_per_block;
                    for dy in 0..block_dim {
                        for dx in 0..block_dim {
                            let s = dy * block_dim + dx;
                            let (px, py) = (bx + dx, by + dy);
                            if py < h && px < w {
                                let ch = cfa_layout_channel(layout, px, py);
                                var_a[base + s] = nm.noise_a_rgb[ch];
                                var_b[base + s] = nm.noise_b_rgb[ch];
                                wtot[base + s] = 1.0;
                            }
                        }
                    }
                }
            }
        }
        Self {
            layout,
            block_dim,
            block_stride,
            grid_cols,
            grid_rows,
            sites_per_block,
            var_a,
            var_b,
            wtot,
        }
    }

    pub(crate) fn record_frame<F>(
        &mut self,
        (w, h): (usize, usize),
        eff_gain: f32,
        frm_noise: Option<DngNoiseModel>,
        mut weight_at: F,
    ) where
        F: FnMut(usize, usize) -> f32,
    {
        let nm = frm_noise.unwrap_or_else(|| DngNoiseModel::from_iso(DEFAULT_BURST_NOISE_ISO));
        let eff_g2 = eff_gain * eff_gain;
        let shot_scaled = nm.noise_a_rgb.map(|a| eff_gain * a);
        let read_scaled = nm.noise_b_rgb.map(|b| eff_g2 * b);
        for sy in 0..self.grid_rows {
            let by = sy * self.block_stride * self.block_dim;
            for sx in 0..self.grid_cols {
                let bx = sx * self.block_stride * self.block_dim;
                let base = (sy * self.grid_cols + sx) * self.sites_per_block;
                for dy in 0..self.block_dim {
                    let py = by + dy;
                    if py >= h {
                        continue;
                    }
                    for dx in 0..self.block_dim {
                        let px = bx + dx;
                        if px >= w {
                            continue;
                        }
                        let wt = weight_at(px, py);
                        if wt > 0.0 {
                            let s = dy * self.block_dim + dx;
                            let ch = cfa_layout_channel(self.layout, px, py);
                            let wt2 = wt * wt;
                            self.var_a[base + s] += wt2 * shot_scaled[ch];
                            self.var_b[base + s] += wt2 * read_scaled[ch];
                            self.wtot[base + s] += wt;
                        }
                    }
                }
            }
        }
    }

    #[must_use]
    pub(crate) fn resolve(
        &self,
        (w, h): (usize, usize),
        external_wtot: Option<&[f32]>,
        ref_noise: Option<DngNoiseModel>,
    ) -> Option<DngNoiseModel> {
        let mut base = ref_noise?;
        let (mut sum_a, mut sum_b, mut cnt) = ([0.0_f64; 3], [0.0_f64; 3], [0_u32; 3]);
        for sy in 0..self.grid_rows {
            let by = sy * self.block_stride * self.block_dim;
            for sx in 0..self.grid_cols {
                let bx = sx * self.block_stride * self.block_dim;
                let base_idx = (sy * self.grid_cols + sx) * self.sites_per_block;
                for dy in 0..self.block_dim {
                    let py = by + dy;
                    if py >= h {
                        continue;
                    }
                    for dx in 0..self.block_dim {
                        let px = bx + dx;
                        if px >= w {
                            continue;
                        }
                        let s = dy * self.block_dim + dx;
                        let wt_f32 = external_wtot
                            .map_or(self.wtot[base_idx + s], |wt_slice| wt_slice[py * w + px]);
                        let wt = f64::from(wt_f32);
                        if wt <= 0.0 {
                            continue;
                        }
                        let inv_wt2 = 1.0 / (wt * wt);
                        let ch = cfa_layout_channel(self.layout, px, py);
                        sum_a[ch] += f64::from(self.var_a[base_idx + s]) * inv_wt2;
                        sum_b[ch] += f64::from(self.var_b[base_idx + s]) * inv_wt2;
                        cnt[ch] = cnt[ch].saturating_add(1);
                    }
                }
            }
        }
        if cnt.iter().all(|&c| c == 0) {
            return Some(base);
        }
        let mean_ch = |sums: &[f64; 3], fallback: &[f32; 3]| -> [f32; 3] {
            std::array::from_fn(|c| {
                if cnt[c] > 0 {
                    f64_to_f32((sums[c] / f64::from(cnt[c])).max(0.0))
                } else {
                    fallback[c]
                }
            })
        };
        let prev_shot_g = base.noise_a_rgb[1];
        let prev_read_g = base.noise_b_rgb[1];
        base.noise_a_rgb = mean_ch(&sum_a, &base.noise_a_rgb);
        base.noise_b_rgb = mean_ch(&sum_b, &base.noise_b_rgb);
        base.noise_a = if prev_shot_g > 0.0
            && (base.noise_a - prev_shot_g).abs() <= NOISE_GREEN_MATCH_REL_TOL * prev_shot_g
        {
            base.noise_a_rgb[1]
        } else {
            (base.noise_a_rgb[0] + base.noise_a_rgb[1] + base.noise_a_rgb[2])
                / RGB_CHANNEL_COUNT_F32
        };
        base.noise_b = if prev_read_g > 0.0
            && (base.noise_b - prev_read_g).abs() <= NOISE_GREEN_MATCH_REL_TOL * prev_read_g
        {
            base.noise_b_rgb[1]
        } else {
            (base.noise_b_rgb[0] + base.noise_b_rgb[1] + base.noise_b_rgb[2])
                / RGB_CHANNEL_COUNT_F32
        };
        Some(base)
    }
}
