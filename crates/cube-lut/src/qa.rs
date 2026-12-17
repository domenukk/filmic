//! Numerical quality-assurance diagnostics for 3D `.cube` Lookup Tables.
//!
//! Evaluates lattice finiteness, output bounds, neutral-axis luminance monotonicity, 3×3
//! forward-difference Jacobian fold-back (`det(J) < 0`) and Frobenius conditioning, discrete
//! second-difference smoothness/ripple, tetrahedral-vs-trilinear off-grid divergence, and exact
//! off-grid CIE ΔE₀₀ (Sharma, Wu, Dalal 2005) round-trip accuracy against a continuous oracle.

use crate::{
    aces::iec_61966_2_1_eotf,
    cube::{CubeLut3D, LUT_TEXEL_COMPONENTS},
};

const REC709_LUMA_R: f32 = 0.2126;
const REC709_LUMA_G: f32 = 0.7152;
const REC709_LUMA_B: f32 = 0.0722;

const DEFAULT_MONO_EPS: f32 = 1.0e-4;
const DEFAULT_FOLD_DET_EPS: f32 = -1.0e-3;
const DEFAULT_MAX_SECOND_DIFF: f32 = 0.25;
const DEFAULT_RANGE_TOL: f32 = 1.0e-4;
const SINGULAR_DET_EPS: f64 = 1.0e-9;
const FROBENIUS_NORM_DIVISOR: f64 = 3.0;
const HALF_CELL_OFFSET: f32 = 0.5;
// Incommensurate fractional offsets inside each sampled cell avoid landing on exact lattice nodes
// for power-of-two + 1 dimensions (e.g. 17^3, 33^3, 65^3).
const OFF_GRID_FRAC_R: f32 = 0.37;
const OFF_GRID_FRAC_G: f32 = 0.61;
const OFF_GRID_FRAC_B: f32 = 0.23;
const OFF_GRID_MAX_PER_AXIS: usize = 8;

// CIE D65 reference white tristimulus values (IEC 61966-2-1 sRGB matrix row sums).
const D65_WHITE_X: f64 = 0.950_455_927_051_671_6;
const D65_WHITE_Y: f64 = 1.0;
const D65_WHITE_Z: f64 = 1.089_057_750_759_878_4;

// IEC 61966-2-1 linear sRGB -> CIE XYZ (D65) row-major matrix.
const SRGB_TO_XYZ_R: [f64; 3] = [0.412_456_4, 0.357_576_1, 0.180_437_5];
const SRGB_TO_XYZ_G: [f64; 3] = [0.212_672_9, 0.715_152_2, 0.072_175_0];
const SRGB_TO_XYZ_B: [f64; 3] = [0.019_333_9, 0.119_192_0, 0.950_304_1];

// CIE 1976 L*a*b* transfer constants.
const LAB_DELTA: f64 = 6.0 / 29.0;
const LAB_EPSILON: f64 = LAB_DELTA * LAB_DELTA * LAB_DELTA;
const LAB_KAPPA_INV_SCALE: f64 = 1.0 / (3.0 * LAB_DELTA * LAB_DELTA);
const LAB_OFFSET: f64 = 4.0 / 29.0;

// CIEDE2000 (Sharma, Wu, Dalal 2005) constants (`k_L = k_C = k_H = 1.0`).
const POW25_7: f64 = 6_103_515_625.0; // 25^7
const DE00_RAD_TO_DEG: f64 = 180.0 / std::f64::consts::PI;
const DE00_DEG_TO_RAD: f64 = std::f64::consts::PI / 180.0;
const DE00_FULL_CIRCLE_DEG: f64 = 360.0;
const DE00_HALF_CIRCLE_DEG: f64 = 180.0;
const DE00_CHROMA_ZERO_EPS: f64 = 1.0e-12;
const P99_QUANTILE_NUM: usize = 99;
const P99_QUANTILE_DEN: usize = 100;

/// Threshold configuration for strict 3D LUT structural QA checks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubeLutQaThresholds {
    /// Allowed negative luminance step along the neutral diagonal before counting a reversal.
    pub neutral_mono_epsilon: f32,
    /// Negative determinant ceiling below which a 3×3 lattice cell is counted as a fold-back.
    pub fold_det_threshold: f32,
    /// Maximum tolerated discrete 2nd finite difference across adjacent lattice nodes.
    pub max_second_diff: f32,
    /// Unit-range `[0, 1]` boundary tolerance for out-of-range node detection.
    pub unit_range_tolerance: f32,
}

impl Default for CubeLutQaThresholds {
    fn default() -> Self {
        Self {
            neutral_mono_epsilon: DEFAULT_MONO_EPS,
            fold_det_threshold: DEFAULT_FOLD_DET_EPS,
            max_second_diff: DEFAULT_MAX_SECOND_DIFF,
            unit_range_tolerance: DEFAULT_RANGE_TOL,
        }
    }
}

/// Strongly-typed structural QA failure emitted when a 3D LUT breaches [`CubeLutQaThresholds`].
#[derive(Debug, Clone, PartialEq)]
pub enum CubeLutQaIssue {
    /// One or more lattice entries are `NaN` or `±Inf`.
    NonFiniteEntries {
        /// Number of non-finite scalar channel entries.
        count: usize,
    },
    /// Neutral diagonal `(i, i, i)` decreased in Rec.709 luminance beyond tolerance.
    NeutralDiagonalReversal {
        /// Number of non-monotone steps along the neutral diagonal.
        count: usize,
        /// Minimum observed luminance step `Y[i+1] - Y[i]`.
        min_step: f32,
    },
    /// One or more interior lattice cells inverted orientation (`det(J) < fold_det_threshold`).
    NegativeJacobianFold {
        /// Number of inverted cells.
        count: usize,
        /// Minimum observed normalized Jacobian determinant.
        min_det: f32,
    },
    /// Discrete second finite difference exceeded `max_second_diff` (kink/ripple/quantization).
    ExcessiveRipple {
        /// Peak observed `|f(i+1) - 2*f(i) + f(i-1)|`.
        max_second_diff: f32,
        /// Configured ceiling.
        limit: f32,
    },
    /// One or more lattice entries fell outside `[0.0, 1.0]` beyond `unit_range_tolerance`.
    OutOfUnitRange {
        /// Number of out-of-range scalar channel entries.
        count: usize,
    },
}

/// Numerical structural QA metrics computed over a parsed [`CubeLut3D`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubeLutQaReport {
    /// Cubic lattice dimension `N` (`N^3` total nodes).
    pub dimension: usize,
    /// Count of non-finite (`NaN` / `±Inf`) scalar RGB channel entries.
    pub non_finite_count: usize,
    /// Count of scalar RGB channel entries outside `[-tol, 1.0 + tol]`.
    pub out_of_unit_range_count: usize,
    /// Component-wise minimum finite lattice output `[R, G, B]`.
    pub min_output: [f32; 3],
    /// Component-wise maximum finite lattice output `[R, G, B]`.
    pub max_output: [f32; 3],
    /// Count of strict Rec.709 luminance reversals along the neutral diagonal `(i, i, i)`.
    pub neutral_diagonal_reversals: usize,
    /// Minimum observed Rec.709 luminance delta `Y[i+1] - Y[i]` along the neutral diagonal.
    pub neutral_min_luma_step: f32,
    /// Mean channel spread `max(R,G,B) - min(R,G,B)` along the neutral diagonal.
    pub mean_neutral_chroma: f32,
    /// Maximum channel spread `max(R,G,B) - min(R,G,B)` along the neutral diagonal.
    pub max_neutral_chroma: f32,
    /// Number of interior cells with normalized Jacobian `det(J) < fold_det_threshold`.
    pub negative_jacobian_cells: usize,
    /// Minimum normalized 3×3 Jacobian determinant across all interior `(N-1)^3` cells.
    pub min_jacobian_det: f32,
    /// Maximum finite Frobenius condition proxy `||J||_F * ||J^-1||_F / 3` on invertible cells.
    pub max_jacobian_cond: f32,
    /// Peak discrete second finite difference `|f(i+1) - 2*f(i) + f(i-1)|` along any axis.
    pub max_second_diff: f32,
    /// Root-mean-square discrete second finite difference across all interior 1D stencils.
    pub rms_second_diff: f32,
    /// Maximum channel delta between tetrahedral and trilinear interpolation at cell centers.
    pub tetra_vs_trilinear_max_delta: f32,
}

impl CubeLutQaReport {
    /// Evaluates every structural QA threshold and returns all triggered [`CubeLutQaIssue`]s.
    #[must_use]
    pub fn issues(&self, thresholds: &CubeLutQaThresholds) -> Vec<CubeLutQaIssue> {
        let mut out = Vec::new();
        if self.non_finite_count > 0 {
            out.push(CubeLutQaIssue::NonFiniteEntries {
                count: self.non_finite_count,
            });
        }
        if self.neutral_diagonal_reversals > 0 {
            out.push(CubeLutQaIssue::NeutralDiagonalReversal {
                count: self.neutral_diagonal_reversals,
                min_step: self.neutral_min_luma_step,
            });
        }
        if self.negative_jacobian_cells > 0 {
            out.push(CubeLutQaIssue::NegativeJacobianFold {
                count: self.negative_jacobian_cells,
                min_det: self.min_jacobian_det,
            });
        }
        if self.max_second_diff > thresholds.max_second_diff {
            out.push(CubeLutQaIssue::ExcessiveRipple {
                max_second_diff: self.max_second_diff,
                limit: thresholds.max_second_diff,
            });
        }
        if self.out_of_unit_range_count > 0 {
            out.push(CubeLutQaIssue::OutOfUnitRange {
                count: self.out_of_unit_range_count,
            });
        }
        out
    }

    /// Returns `true` when the LUT contains only finite values, no neutral-diagonal reversals,
    /// and no negative-Jacobian gamut fold-backs.
    #[must_use]
    pub const fn passes_structural_integrity(&self) -> bool {
        self.non_finite_count == 0
            && self.neutral_diagonal_reversals == 0
            && self.negative_jacobian_cells == 0
    }
}

/// Off-grid CIE ΔE₀₀ round-trip accuracy summary comparing an interpolated LUT against an oracle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubeLutRoundTripQa {
    /// Number of off-grid test coordinates evaluated.
    pub sample_count: usize,
    /// Arithmetic mean CIE ΔE₀₀ across all evaluated samples.
    pub mean_de00: f32,
    /// 99th-percentile CIE ΔE₀₀ across all evaluated samples.
    pub p99_de00: f32,
    /// Worst-case CIE ΔE₀₀ across all evaluated samples.
    pub max_de00: f32,
}

#[inline]
fn node_rgb(lut: &CubeLut3D, r: usize, g: usize, b: usize) -> [f32; 3] {
    let dim = lut.dimension;
    let base = ((b * dim + g) * dim + r) * LUT_TEXEL_COMPONENTS;
    [
        lut.rgba_floats[base],
        lut.rgba_floats[base + 1],
        lut.rgba_floats[base + 2],
    ]
}

#[inline]
fn rec709_luma(rgb: [f32; 3]) -> f32 {
    REC709_LUMA_R * rgb[0] + REC709_LUMA_G * rgb[1] + REC709_LUMA_B * rgb[2]
}

#[inline]
fn sub3_f64(a: [f32; 3], b: [f32; 3], scale: f64) -> [f64; 3] {
    [
        (f64::from(a[0]) - f64::from(b[0])) * scale,
        (f64::from(a[1]) - f64::from(b[1])) * scale,
        (f64::from(a[2]) - f64::from(b[2])) * scale,
    ]
}

/// Computes `(det(J), frobenius_cond_proxy)` for column vectors `c0, c1, c2`.
fn jacobian_det_and_cond(c0: [f64; 3], c1: [f64; 3], c2: [f64; 3]) -> (f64, Option<f64>) {
    let cof0 = [
        c1[1] * c2[2] - c1[2] * c2[1],
        c1[2] * c2[0] - c1[0] * c2[2],
        c1[0] * c2[1] - c1[1] * c2[0],
    ];
    let det = c0[0] * cof0[0] + c0[1] * cof0[1] + c0[2] * cof0[2];
    if !det.is_finite() || det.abs() <= SINGULAR_DET_EPS {
        return (det, None);
    }
    let cof1 = [
        c2[1] * c0[2] - c2[2] * c0[1],
        c2[2] * c0[0] - c2[0] * c0[2],
        c2[0] * c0[1] - c2[1] * c0[0],
    ];
    let cof2 = [
        c0[1] * c1[2] - c0[2] * c1[1],
        c0[2] * c1[0] - c0[0] * c1[2],
        c0[0] * c1[1] - c0[1] * c1[0],
    ];
    let norm_sq = |v: [f64; 3]| v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    let j_frob = (norm_sq(c0) + norm_sq(c1) + norm_sq(c2)).sqrt();
    let adj_frob = (norm_sq(cof0) + norm_sq(cof1) + norm_sq(cof2)).sqrt();
    let cond = (j_frob * (adj_frob / det.abs())) / FROBENIUS_NORM_DIVISOR;
    (det, cond.is_finite().then_some(cond))
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded 3D LUT indices fit losslessly in f32/usize"
)]
fn sample_trilinear(lut: &CubeLut3D, coord: [f32; 3]) -> [f32; 3] {
    let dim = lut.dimension;
    let max_idx = (dim - 1) as f32;
    let axis = |v: f32| -> (usize, usize, f32) {
        let scaled = v.clamp(0.0, 1.0) * max_idx;
        let i0 = (scaled.floor() as usize).min(dim - 1);
        let i1 = (i0 + 1).min(dim - 1);
        (i0, i1, scaled - (i0 as f32))
    };
    let (r0, r1, fr) = axis(coord[0]);
    let (g0, g1, fg) = axis(coord[1]);
    let (b0, b1, fb) = axis(coord[2]);

    let lerp3 = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    };
    let c00 = lerp3(node_rgb(lut, r0, g0, b0), node_rgb(lut, r1, g0, b0), fr);
    let c10 = lerp3(node_rgb(lut, r0, g1, b0), node_rgb(lut, r1, g1, b0), fr);
    let c01 = lerp3(node_rgb(lut, r0, g0, b1), node_rgb(lut, r1, g0, b1), fr);
    let c11 = lerp3(node_rgb(lut, r0, g1, b1), node_rgb(lut, r1, g1, b1), fr);
    lerp3(lerp3(c00, c10, fg), lerp3(c01, c11, fg), fb)
}

struct BoundsStats {
    non_finite_count: usize,
    out_of_unit_range_count: usize,
    min_output: [f32; 3],
    max_output: [f32; 3],
}

fn scan_lattice_bounds(lut: &CubeLut3D, unit_range_tol: f32) -> BoundsStats {
    let dim = lut.dimension;
    let total_nodes = dim.saturating_mul(dim).saturating_mul(dim);
    let mut non_finite_count = 0_usize;
    let mut out_of_unit_range_count = 0_usize;
    let mut min_output = [f32::INFINITY; 3];
    let mut max_output = [f32::NEG_INFINITY; 3];
    let lo_bound = -unit_range_tol;
    let hi_bound = 1.0 + unit_range_tol;

    for idx in 0..total_nodes {
        let base = idx * LUT_TEXEL_COMPONENTS;
        for ch in 0..3 {
            let val = lut.rgba_floats[base + ch];
            if !val.is_finite() {
                non_finite_count += 1;
                continue;
            }
            min_output[ch] = min_output[ch].min(val);
            max_output[ch] = max_output[ch].max(val);
            if val < lo_bound || val > hi_bound {
                out_of_unit_range_count += 1;
            }
        }
    }
    for ch in 0..3 {
        if !min_output[ch].is_finite() {
            min_output[ch] = 0.0;
        }
        if !max_output[ch].is_finite() {
            max_output[ch] = 0.0;
        }
    }
    BoundsStats {
        non_finite_count,
        out_of_unit_range_count,
        min_output,
        max_output,
    }
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "summary diagonal chroma fits cleanly in f32"
)]
fn scan_neutral_diagonal(lut: &CubeLut3D, mono_eps: f32) -> (usize, f32, f32, f32) {
    let dim = lut.dimension;
    let mut reversals = 0_usize;
    let mut min_luma_step = f32::INFINITY;
    let mut chroma_sum = 0.0_f64;
    let mut max_chroma = 0.0_f32;
    let mut prev_luma: Option<f32> = None;
    for idx in 0..dim {
        let rgb = node_rgb(lut, idx, idx, idx);
        let spread = rgb[0].max(rgb[1]).max(rgb[2]) - rgb[0].min(rgb[1]).min(rgb[2]);
        if spread.is_finite() {
            chroma_sum += f64::from(spread);
            max_chroma = max_chroma.max(spread);
        }
        let luma = rec709_luma(rgb);
        if let Some(prev) = prev_luma {
            let step = luma - prev;
            if step.is_finite() {
                min_luma_step = min_luma_step.min(step);
                if step < -mono_eps {
                    reversals += 1;
                }
            }
        }
        prev_luma = Some(luma);
    }
    if !min_luma_step.is_finite() {
        min_luma_step = 0.0;
    }
    let mean_chroma = if dim > 0 {
        (chroma_sum / (dim as f64)) as f32
    } else {
        0.0
    };
    (reversals, min_luma_step, mean_chroma, max_chroma)
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "summary Jacobian aggregates fit cleanly in f32"
)]
fn scan_jacobian_cells(lut: &CubeLut3D, fold_det_threshold: f32) -> (usize, f32, f32) {
    let dim = lut.dimension;
    let mut negative_cells = 0_usize;
    let mut min_det = f64::INFINITY;
    let mut max_cond = 0.0_f64;
    if dim >= 2 {
        let scale = (dim - 1) as f64;
        let fold_limit = f64::from(fold_det_threshold);
        for bi in 0..(dim - 1) {
            for gi in 0..(dim - 1) {
                for ri in 0..(dim - 1) {
                    let origin = node_rgb(lut, ri, gi, bi);
                    let dr = sub3_f64(node_rgb(lut, ri + 1, gi, bi), origin, scale);
                    let dg = sub3_f64(node_rgb(lut, ri, gi + 1, bi), origin, scale);
                    let db = sub3_f64(node_rgb(lut, ri, gi, bi + 1), origin, scale);
                    let (det, cond_opt) = jacobian_det_and_cond(dr, dg, db);
                    if det.is_finite() {
                        min_det = min_det.min(det);
                        if det < fold_limit {
                            negative_cells += 1;
                        }
                    }
                    if let Some(cond) = cond_opt {
                        max_cond = max_cond.max(cond);
                    }
                }
            }
        }
    }
    if !min_det.is_finite() {
        min_det = 0.0;
    }
    (negative_cells, min_det as f32, max_cond as f32)
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "summary ripple RMS fits cleanly in f32"
)]
fn scan_second_differences(lut: &CubeLut3D) -> (f32, f32) {
    let dim = lut.dimension;
    if dim < 3 {
        return (0.0, 0.0);
    }
    let mut max_d2 = 0.0_f32;
    let mut sum_sq = 0.0_f64;
    let mut count = 0_u64;
    let mut accum = |prev: [f32; 3], mid: [f32; 3], next: [f32; 3]| {
        for ch in 0..3 {
            let d2 = (prev[ch] - 2.0 * mid[ch] + next[ch]).abs();
            if d2.is_finite() {
                max_d2 = max_d2.max(d2);
                sum_sq += f64::from(d2) * f64::from(d2);
                count += 1;
            }
        }
    };
    for bi in 0..dim {
        for gi in 0..dim {
            for ri in 1..(dim - 1) {
                accum(
                    node_rgb(lut, ri - 1, gi, bi),
                    node_rgb(lut, ri, gi, bi),
                    node_rgb(lut, ri + 1, gi, bi),
                );
            }
        }
    }
    for bi in 0..dim {
        for ri in 0..dim {
            for gi in 1..(dim - 1) {
                accum(
                    node_rgb(lut, ri, gi - 1, bi),
                    node_rgb(lut, ri, gi, bi),
                    node_rgb(lut, ri, gi + 1, bi),
                );
            }
        }
    }
    for gi in 0..dim {
        for ri in 0..dim {
            for bi in 1..(dim - 1) {
                accum(
                    node_rgb(lut, ri, gi, bi - 1),
                    node_rgb(lut, ri, gi, bi),
                    node_rgb(lut, ri, gi, bi + 1),
                );
            }
        }
    }
    let rms_d2 = if count > 0 {
        (sum_sq / (count as f64)).sqrt() as f32
    } else {
        0.0
    };
    (max_d2, rms_d2)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "bounded 3D LUT dimension fits losslessly in f32"
)]
fn scan_tetra_vs_trilinear_delta(lut: &CubeLut3D) -> f32 {
    let dim = lut.dimension;
    if dim < 2 {
        return 0.0;
    }
    let mut max_delta = 0.0_f32;
    let cells = dim - 1;
    let samples = cells.min(OFF_GRID_MAX_PER_AXIS);
    let inv_cells = 1.0_f32 / (cells as f32);
    let cell_coord = |idx: usize, frac: f32| -> f32 {
        let cell_idx = (idx * cells) / samples;
        (((cell_idx as f32) + frac) * inv_cells).clamp(0.0, 1.0)
    };
    for bz in 0..samples {
        let coord_b = cell_coord(bz, OFF_GRID_FRAC_B);
        for gy in 0..samples {
            let coord_g = cell_coord(gy, OFF_GRID_FRAC_G);
            for rx in 0..samples {
                let coord = [cell_coord(rx, OFF_GRID_FRAC_R), coord_g, coord_b];
                let tet = lut.sample_tetrahedral(coord);
                let tri = sample_trilinear(lut, coord);
                for ch in 0..3 {
                    let diff = (tet[ch] - tri[ch]).abs();
                    if diff.is_finite() {
                        max_delta = max_delta.max(diff);
                    }
                }
            }
        }
    }
    max_delta
}

/// Computes comprehensive structural QA metrics for a parsed [`CubeLut3D`].
#[must_use]
pub fn analyze_cube_lut_qa(lut: &CubeLut3D, thresholds: &CubeLutQaThresholds) -> CubeLutQaReport {
    let bounds = scan_lattice_bounds(lut, thresholds.unit_range_tolerance);
    let (
        neutral_diagonal_reversals,
        neutral_min_luma_step,
        mean_neutral_chroma,
        max_neutral_chroma,
    ) = scan_neutral_diagonal(lut, thresholds.neutral_mono_epsilon);
    let (negative_jacobian_cells, min_jacobian_det, max_jacobian_cond) =
        scan_jacobian_cells(lut, thresholds.fold_det_threshold);
    let (max_second_diff, rms_second_diff) = scan_second_differences(lut);
    let tetra_vs_trilinear_max_delta = scan_tetra_vs_trilinear_delta(lut);

    CubeLutQaReport {
        dimension: lut.dimension,
        non_finite_count: bounds.non_finite_count,
        out_of_unit_range_count: bounds.out_of_unit_range_count,
        min_output: bounds.min_output,
        max_output: bounds.max_output,
        neutral_diagonal_reversals,
        neutral_min_luma_step,
        mean_neutral_chroma,
        max_neutral_chroma,
        negative_jacobian_cells,
        min_jacobian_det,
        max_jacobian_cond,
        max_second_diff,
        rms_second_diff,
        tetra_vs_trilinear_max_delta,
    }
}

#[inline]
fn lab_f(t: f64) -> f64 {
    if t > LAB_EPSILON {
        t.cbrt()
    } else {
        LAB_KAPPA_INV_SCALE * t + LAB_OFFSET
    }
}

fn srgb_to_cielab_d65(srgb: [f32; 3]) -> [f64; 3] {
    let lin_r = f64::from(iec_61966_2_1_eotf(srgb[0].clamp(0.0, 1.0)));
    let lin_g = f64::from(iec_61966_2_1_eotf(srgb[1].clamp(0.0, 1.0)));
    let lin_b = f64::from(iec_61966_2_1_eotf(srgb[2].clamp(0.0, 1.0)));
    let cie_x = SRGB_TO_XYZ_R[0] * lin_r + SRGB_TO_XYZ_R[1] * lin_g + SRGB_TO_XYZ_R[2] * lin_b;
    let cie_y = SRGB_TO_XYZ_G[0] * lin_r + SRGB_TO_XYZ_G[1] * lin_g + SRGB_TO_XYZ_G[2] * lin_b;
    let cie_z = SRGB_TO_XYZ_B[0] * lin_r + SRGB_TO_XYZ_B[1] * lin_g + SRGB_TO_XYZ_B[2] * lin_b;
    let fx = lab_f(cie_x / D65_WHITE_X);
    let fy = lab_f(cie_y / D65_WHITE_Y);
    let fz = lab_f(cie_z / D65_WHITE_Z);
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// Computes exact CIE ΔE₀₀ (Sharma, Wu, Dalal 2005, `k_L = k_C = k_H = 1`) between two display
/// `sRGB` `[0.0, 1.0]` triplets under `D65`.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "perceptual delta-E fits cleanly in f32"
)]
pub fn ciede2000_srgb(lhs: [f32; 3], rhs: [f32; 3]) -> f32 {
    let [l1, a1, b1] = srgb_to_cielab_d65(lhs);
    let [l2, a2, b2] = srgb_to_cielab_d65(rhs);

    let c1 = a1.hypot(b1);
    let c2 = a2.hypot(b2);
    let c_bar = f64::midpoint(c1, c2);
    let c_bar7 = c_bar.powi(7);
    let g_factor = 0.5 * (1.0 - (c_bar7 / (c_bar7 + POW25_7)).sqrt());
    let a1_p = (1.0 + g_factor) * a1;
    let a2_p = (1.0 + g_factor) * a2;
    let c1_p = a1_p.hypot(b1);
    let c2_p = a2_p.hypot(b2);

    let hue_deg = |ap: f64, b_val: f64| -> f64 {
        if ap.abs() <= DE00_CHROMA_ZERO_EPS && b_val.abs() <= DE00_CHROMA_ZERO_EPS {
            0.0
        } else {
            let deg = b_val.atan2(ap) * DE00_RAD_TO_DEG;
            if deg < 0.0 {
                deg + DE00_FULL_CIRCLE_DEG
            } else {
                deg
            }
        }
    };
    let h1_p = hue_deg(a1_p, b1);
    let h2_p = hue_deg(a2_p, b2);

    let delta_lightness = l2 - l1;
    let delta_chroma = c2_p - c1_p;
    let prod_c = c1_p * c2_p;
    let delta_hue_deg = if prod_c <= DE00_CHROMA_ZERO_EPS {
        0.0
    } else {
        let diff = h2_p - h1_p;
        if diff.abs() <= DE00_HALF_CIRCLE_DEG {
            diff
        } else if diff > DE00_HALF_CIRCLE_DEG {
            diff - DE00_FULL_CIRCLE_DEG
        } else {
            diff + DE00_FULL_CIRCLE_DEG
        }
    };
    let delta_big_hue = 2.0 * prod_c.sqrt() * (0.5 * delta_hue_deg * DE00_DEG_TO_RAD).sin();

    let mean_lightness = f64::midpoint(l1, l2);
    let mean_chroma = f64::midpoint(c1_p, c2_p);
    let mean_hue = if prod_c <= DE00_CHROMA_ZERO_EPS {
        h1_p + h2_p
    } else if (h1_p - h2_p).abs() <= DE00_HALF_CIRCLE_DEG {
        f64::midpoint(h1_p, h2_p)
    } else if h1_p + h2_p < DE00_FULL_CIRCLE_DEG {
        0.5 * (h1_p + h2_p + DE00_FULL_CIRCLE_DEG)
    } else {
        0.5 * (h1_p + h2_p - DE00_FULL_CIRCLE_DEG)
    };

    let t_factor = 1.0 - 0.17 * ((mean_hue - 30.0) * DE00_DEG_TO_RAD).cos()
        + 0.24 * ((2.0 * mean_hue) * DE00_DEG_TO_RAD).cos()
        + 0.32 * ((3.0 * mean_hue + 6.0) * DE00_DEG_TO_RAD).cos()
        - 0.20 * ((4.0 * mean_hue - 63.0) * DE00_DEG_TO_RAD).cos();
    let d_theta = 30.0 * (-((mean_hue - 275.0) / 25.0).powi(2)).exp();
    let mean_c7 = mean_chroma.powi(7);
    let r_c = 2.0 * (mean_c7 / (mean_c7 + POW25_7)).sqrt();
    let lm50_sq = (mean_lightness - 50.0).powi(2);
    let s_l = 1.0 + (0.015 * lm50_sq) / (20.0 + lm50_sq).sqrt();
    let s_c = 1.0 + 0.045 * mean_chroma;
    let s_h = 1.0 + 0.015 * mean_chroma * t_factor;
    let r_t = -(2.0 * d_theta * DE00_DEG_TO_RAD).sin() * r_c;

    let term_l = delta_lightness / s_l;
    let term_c = delta_chroma / s_c;
    let term_h = delta_big_hue / s_h;
    (term_l * term_l + term_c * term_c + term_h * term_h + r_t * term_c * term_h)
        .max(0.0)
        .sqrt() as f32
}

/// Evaluates off-grid tetrahedral round-trip CIE ΔE₀₀ accuracy between `lut` and a continuous
/// batched reference `oracle` on `samples_per_axis^3` cell-centered points in `(0, 1)^3`.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "off-grid grid dimensions and delta-E aggregates fit cleanly in f32"
)]
pub fn evaluate_lut_round_trip_de00<F>(
    lut: &CubeLut3D,
    samples_per_axis: usize,
    oracle: F,
) -> CubeLutRoundTripQa
where
    F: FnOnce(&[[f32; 3]]) -> Vec<[f32; 3]>,
{
    if samples_per_axis == 0 {
        return CubeLutRoundTripQa {
            sample_count: 0,
            mean_de00: 0.0,
            p99_de00: 0.0,
            max_de00: 0.0,
        };
    }
    let count = samples_per_axis * samples_per_axis * samples_per_axis;
    let inv = 1.0_f32 / (samples_per_axis as f32);
    let mut coords = Vec::with_capacity(count);
    for b in 0..samples_per_axis {
        let bf = ((b as f32) + HALF_CELL_OFFSET) * inv;
        for g in 0..samples_per_axis {
            let gf = ((g as f32) + HALF_CELL_OFFSET) * inv;
            for r in 0..samples_per_axis {
                coords.push([((r as f32) + HALF_CELL_OFFSET) * inv, gf, bf]);
            }
        }
    }
    let expected = oracle(&coords);
    let mut errors = Vec::with_capacity(expected.len().min(coords.len()));
    let mut sum = 0.0_f64;
    for (&coord, &ref_rgb) in coords.iter().zip(expected.iter()) {
        let got = lut.sample_tetrahedral(coord);
        let de = ciede2000_srgb(got, ref_rgb);
        sum += f64::from(de);
        errors.push(de);
    }
    if errors.is_empty() {
        return CubeLutRoundTripQa {
            sample_count: 0,
            mean_de00: 0.0,
            p99_de00: 0.0,
            max_de00: 0.0,
        };
    }
    errors.sort_by(f32::total_cmp);
    let n = errors.len();
    let p99_idx = ((n - 1) * P99_QUANTILE_NUM) / P99_QUANTILE_DEN;
    CubeLutRoundTripQa {
        sample_count: n,
        mean_de00: (sum / (n as f64)) as f32,
        p99_de00: errors[p99_idx],
        max_de00: errors[n - 1],
    }
}
