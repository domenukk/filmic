//! `O(N)` He–Sun–Tang Guided Image Filter and Fast Guided Upsampler (`a * I + b`).
//!
//! Uses `#[repr(C)]` [`bytemuck::Pod`] types ([`GuideGridDims`], [`GuideVec3`], [`SymmetricMat3`],
//! [`GuidedAffine1D`], [`ColorGuidedAffine`], [`GuidedSample`]) whose memory layouts map 1:1 to
//! WGSL structs (`vec2<f32>` / `vec4<f32>`) for `wgsl-tmpl` GPU compute shaders.

use bytemuck::{Pod, Zeroable};
use gpu_compute::layout::ShaderType;

const MIN_REGULARIZATION_EPS: f32 = 1.0e-6;
const SINGULAR_DET_EPS: f32 = 1.0e-12;
const MIN_UNIT_ALPHA: f32 = 0.0;
const MAX_UNIT_ALPHA: f32 = 1.0;

/// Coarse guide grid dimensions `(width, height)` (`#[repr(C)]` `u32` pair matching WGSL).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Pod, Zeroable)]
pub struct GuideGridDims {
    /// Grid width in cells (`>= 2`).
    pub width: u32,
    /// Grid height in cells (`>= 2`).
    pub height: u32,
}

impl GuideGridDims {
    /// Constructs typed grid dimensions from `(width, height)`.
    #[inline]
    #[must_use]
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// Constructs typed grid dimensions from `usize` extents, saturating cleanly at `u32::MAX`.
    #[inline]
    #[must_use]
    pub fn from_usize(width: usize, height: usize) -> Self {
        Self {
            width: u32::try_from(width).unwrap_or(u32::MAX),
            height: u32::try_from(height).unwrap_or(u32::MAX),
        }
    }

    /// Width as `usize`.
    #[inline]
    #[must_use]
    pub const fn width_usize(self) -> usize {
        self.width as usize
    }

    /// Height as `usize`.
    #[inline]
    #[must_use]
    pub const fn height_usize(self) -> usize {
        self.height as usize
    }

    /// Total cell count (`width * height`) with saturating multiplication.
    #[inline]
    #[must_use]
    pub const fn cell_count(self) -> usize {
        (self.width as usize).saturating_mul(self.height as usize)
    }
}

/// 3-channel perceptual guide vector `(l, a_scaled, b_scaled)` for Color Guided Filtering.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, Pod, Zeroable)]
pub struct GuideVec3 {
    /// Perceptual lightness channel (`OKLab L` clamped to `[0, 1]`).
    pub l: f32,
    /// Scaled green–red opponent channel (`s * a_ok`).
    pub a_scaled: f32,
    /// Scaled blue–yellow opponent channel (`s * b_ok`).
    pub b_scaled: f32,
}

impl GuideVec3 {
    /// Constructs a 3-channel guide vector.
    #[inline]
    #[must_use]
    pub const fn new(l: f32, a_scaled: f32, b_scaled: f32) -> Self {
        Self {
            l,
            a_scaled,
            b_scaled,
        }
    }

    /// Euclidean dot product with `other`.
    #[inline]
    #[must_use]
    pub fn dot(self, other: Self) -> f32 {
        self.l * other.l + self.a_scaled * other.a_scaled + self.b_scaled * other.b_scaled
    }
}

/// Upper-triangular `3x3` symmetric positive-definite matrix (`[m00, m01, m02; m01, m11, m12; m02, m12, m22]`)
/// with `#[repr(C)]` layout shared between Rust CPU and `wgsl-tmpl` shaders.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, Pod, Zeroable)]
pub struct SymmetricMat3 {
    /// Entry `(0, 0)` (`Var(L) + eps`).
    pub m00: f32,
    /// Entry `(0, 1)` (`Cov(L, a)`).
    pub m01: f32,
    /// Entry `(0, 2)` (`Cov(L, b)`).
    pub m02: f32,
    /// Entry `(1, 1)` (`Var(a) + eps`).
    pub m11: f32,
    /// Entry `(1, 2)` (`Cov(a, b)`).
    pub m12: f32,
    /// Entry `(2, 2)` (`Var(b) + eps`).
    pub m22: f32,
}

impl SymmetricMat3 {
    /// Builds `Cov(I) + eps * Identity` from second-moment expectations `corr` and window `mean`.
    #[inline]
    #[must_use]
    pub fn regularized_covariance(corr: Self, mean: GuideVec3, eps: f32) -> Self {
        let reg = eps.max(MIN_REGULARIZATION_EPS);
        Self {
            m00: (corr.m00 - mean.l * mean.l).max(0.0) + reg,
            m01: corr.m01 - mean.l * mean.a_scaled,
            m02: corr.m02 - mean.l * mean.b_scaled,
            m11: (corr.m11 - mean.a_scaled * mean.a_scaled).max(0.0) + reg,
            m12: corr.m12 - mean.a_scaled * mean.b_scaled,
            m22: (corr.m22 - mean.b_scaled * mean.b_scaled).max(0.0) + reg,
        }
    }

    /// Solves `self * x = rhs` analytically via symmetric cofactors, returning zero on singular/NaN inputs.
    #[inline]
    #[must_use]
    pub fn solve_spd(self, rhs: GuideVec3) -> GuideVec3 {
        let cof00 = self.m11 * self.m22 - self.m12 * self.m12;
        let cof01 = self.m02 * self.m12 - self.m01 * self.m22;
        let cof02 = self.m01 * self.m12 - self.m02 * self.m11;
        let cof11 = self.m00 * self.m22 - self.m02 * self.m02;
        let cof12 = self.m01 * self.m02 - self.m00 * self.m12;
        let cof22 = self.m00 * self.m11 - self.m01 * self.m01;
        let det = self.m00 * cof00 + self.m01 * cof01 + self.m02 * cof02;
        if !det.is_finite() || det.abs() <= SINGULAR_DET_EPS {
            return GuideVec3::default();
        }
        let inv_det = 1.0 / det;
        GuideVec3 {
            l: (cof00 * rhs.l + cof01 * rhs.a_scaled + cof02 * rhs.b_scaled) * inv_det,
            a_scaled: (cof01 * rhs.l + cof11 * rhs.a_scaled + cof12 * rhs.b_scaled) * inv_det,
            b_scaled: (cof02 * rhs.l + cof12 * rhs.a_scaled + cof22 * rhs.b_scaled) * inv_det,
        }
    }
}

/// 8-byte (`vec2<f32>`-aligned) 1-channel affine guided-filter coefficients (`slope * I + intercept`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, Pod, Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct GuidedAffine1D {
    /// Linear luminance slope `a`.
    pub slope: f32,
    /// Scalar intercept `b`.
    pub intercept: f32,
}

impl GuidedAffine1D {
    #[inline]
    fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            slope: self.slope + (other.slope - self.slope) * t,
            intercept: self.intercept + (other.intercept - self.intercept) * t,
        }
    }

    /// Evaluates clamped `[0, 1]` alpha at `full_luma`.
    #[inline]
    #[must_use]
    pub fn evaluate_alpha(self, full_luma: f32) -> f32 {
        (self.slope * full_luma + self.intercept).clamp(MIN_UNIT_ALPHA, MAX_UNIT_ALPHA)
    }
}

/// 16-byte (`vec4<f32>`-aligned) 3-channel affine guided-filter model (`dot(slope, guide) + intercept`),
/// directly uploadable to WGSL `rgba32float` / `rgba16float` textures or `array<vec4<f32>>` storage buffers.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, Pod, Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct ColorGuidedAffine {
    /// Linear slope along `GuideVec3::l`.
    pub slope_l: f32,
    /// Linear slope along `GuideVec3::a_scaled`.
    pub slope_a: f32,
    /// Linear slope along `GuideVec3::b_scaled`.
    pub slope_b: f32,
    /// Scalar intercept `b`.
    pub intercept: f32,
}

const _: () = assert!(size_of::<GuidedAffine1D>() == 8);
const _: () = assert!(size_of::<ColorGuidedAffine>() == 16);

impl ColorGuidedAffine {
    #[inline]
    fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            slope_l: self.slope_l + (other.slope_l - self.slope_l) * t,
            slope_a: self.slope_a + (other.slope_a - self.slope_a) * t,
            slope_b: self.slope_b + (other.slope_b - self.slope_b) * t,
            intercept: self.intercept + (other.intercept - self.intercept) * t,
        }
    }

    /// Evaluates clamped `[0, 1]` alpha at `full_guide`.
    #[inline]
    #[must_use]
    pub fn evaluate_alpha(self, full_guide: GuideVec3) -> f32 {
        (self.slope_l * full_guide.l
            + self.slope_a * full_guide.a_scaled
            + self.slope_b * full_guide.b_scaled
            + self.intercept)
            .clamp(MIN_UNIT_ALPHA, MAX_UNIT_ALPHA)
    }
}

/// Evaluated edge-snapped mask alpha (`[0, 1]`) and smooth base luminance at one pixel.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, Pod, Zeroable)]
pub struct GuidedSample {
    /// Edge-snapped mask alpha weight in `[0.0, 1.0]`.
    pub mask_alpha: f32,
    /// Smooth local base luminance (`mean_I`) for halo-free local `Clarity`.
    pub base_luma: f32,
}

struct BilinearTap {
    idx00: usize,
    idx10: usize,
    idx01: usize,
    idx11: usize,
    tx: f32,
    ty: f32,
}

impl BilinearTap {
    #[inline]
    fn resolve(dims: GuideGridDims, norm_x: f32, norm_y: f32) -> Self {
        let gw = dims.width_usize();
        let gh = dims.height_usize();
        let max_x = usize_to_f32(gw.saturating_sub(1));
        let max_y = usize_to_f32(gh.saturating_sub(1));
        let fx = norm_x.clamp(MIN_UNIT_ALPHA, MAX_UNIT_ALPHA) * max_x;
        let fy = norm_y.clamp(MIN_UNIT_ALPHA, MAX_UNIT_ALPHA) * max_y;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped grid coordinates fit cleanly in usize"
        )]
        let x0 = fx.floor() as usize;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped grid coordinates fit cleanly in usize"
        )]
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(gw.saturating_sub(1));
        let y1 = (y0 + 1).min(gh.saturating_sub(1));
        Self {
            idx00: y0 * gw + x0,
            idx10: y0 * gw + x1,
            idx01: y1 * gw + x0,
            idx11: y1 * gw + x1,
            tx: fx - usize_to_f32(x0),
            ty: fy - usize_to_f32(y0),
        }
    }

    #[inline]
    fn sample_f32(&self, grid: &[f32]) -> f32 {
        let top = grid[self.idx00] + (grid[self.idx10] - grid[self.idx00]) * self.tx;
        let bot = grid[self.idx01] + (grid[self.idx11] - grid[self.idx01]) * self.tx;
        top + (bot - top) * self.ty
    }

    #[inline]
    fn sample_affine_1d(&self, grid: &[GuidedAffine1D]) -> GuidedAffine1D {
        let top = grid[self.idx00].lerp(grid[self.idx10], self.tx);
        let bot = grid[self.idx01].lerp(grid[self.idx11], self.tx);
        top.lerp(bot, self.ty)
    }

    #[inline]
    fn sample_color_affine(&self, grid: &[ColorGuidedAffine]) -> ColorGuidedAffine {
        let top = grid[self.idx00].lerp(grid[self.idx10], self.tx);
        let bot = grid[self.idx01].lerp(grid[self.idx11], self.tx);
        top.lerp(bot, self.ty)
    }
}

/// Precomputed 1-channel `O(N)` Guided Filter coefficient grids on [`GuideGridDims`].
#[derive(Debug, Clone)]
pub struct GuidedFilterCoeffs {
    /// Coarse guide grid dimensions (`width >= 2, height >= 2`).
    pub dims: GuideGridDims,
    /// Smoothed 1-channel affine `(slope, intercept)` per grid cell.
    pub affine: Vec<GuidedAffine1D>,
    /// Smoothed guide luminance `mean_I` per grid cell (reused for zero-cost local `Clarity`).
    pub mean_i: Vec<f32>,
}

/// Precomputed 3-channel `O(N)` Color Guided Filter coefficients (`He–Sun–Tang TPAMI 2013`,
/// Eq. 14–16) over [`GuideVec3`] so equal-luminance chromatic boundaries (e.g. white stucco wall
/// against blue sky of identical brightness) snap cleanly without halos.
#[derive(Debug, Clone)]
pub struct ColorGuidedFilterCoeffs {
    /// Coarse guide grid dimensions (`width >= 2, height >= 2`).
    pub dims: GuideGridDims,
    /// Packed `vec4<f32>`-aligned `(slope_l, slope_a, slope_b, intercept)` per grid cell.
    pub affine: Vec<ColorGuidedAffine>,
    /// Smoothed guide lightness `mean_I0` per grid cell (reused for zero-cost local `Clarity`).
    pub mean_luma: Vec<f32>,
}

#[inline]
fn usize_to_f32(val: usize) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "bounded image and grid dimensions fit cleanly in f32"
    )]
    {
        val as f32
    }
}

/// Reusable scratch buffers for [`box_mean_2d_into`] avoiding repeated heap allocations across
/// multi-channel guided-filter and multiscale `DoG` calls.
#[derive(Debug, Default)]
pub struct BoxMeanScratch {
    horiz: Vec<f32>,
    prefix: Vec<f64>,
    col_sum: Vec<f64>,
}

fn box_mean_horizontal_rows(
    src: &[f32],
    width: usize,
    height: usize,
    radius: usize,
    inv_full: f64,
    scratch: &mut BoxMeanScratch,
) {
    let interior_x_start = radius.min(width);
    let interior_x_end = width.saturating_sub(radius).max(interior_x_start);
    for y in 0..height {
        let row_off = y * width;
        let src_row = &src[row_off..row_off + width];
        let horiz_row = &mut scratch.horiz[row_off..row_off + width];
        let mut run = 0.0_f64;
        scratch.prefix[0] = 0.0;
        for (x, &v) in src_row.iter().enumerate() {
            run += f64::from(v);
            scratch.prefix[x + 1] = run;
        }
        for (x, dst_cell) in horiz_row[..interior_x_start].iter_mut().enumerate() {
            let x0 = x.saturating_sub(radius);
            let x1 = (x + radius + 1).min(width);
            let count = f64::from(u32::try_from((x1 - x0).max(1)).unwrap_or(1));
            #[expect(
                clippy::cast_possible_truncation,
                reason = "bounded box average fits cleanly in f32"
            )]
            {
                *dst_cell = ((scratch.prefix[x1] - scratch.prefix[x0]) / count) as f32;
            }
        }
        for x in interior_x_start..interior_x_end {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "bounded box average fits cleanly in f32"
            )]
            {
                horiz_row[x] = ((scratch.prefix[x + radius + 1] - scratch.prefix[x - radius])
                    * inv_full) as f32;
            }
        }
        for (offset, dst_cell) in horiz_row[interior_x_end..width].iter_mut().enumerate() {
            let x = interior_x_end + offset;
            let x0 = x.saturating_sub(radius);
            let x1 = (x + radius + 1).min(width);
            let count = f64::from(u32::try_from((x1 - x0).max(1)).unwrap_or(1));
            #[expect(
                clippy::cast_possible_truncation,
                reason = "bounded box average fits cleanly in f32"
            )]
            {
                *dst_cell = ((scratch.prefix[x1] - scratch.prefix[x0]) / count) as f32;
            }
        }
    }
}

/// Computes `O(N)` 2D separable box-filter mean over `src` (`dims.width * dims.height`) into `out`,
/// using a row-major `wide::f64x4` sliding vertical column accumulator for sequential cache access.
pub fn box_mean_2d_into(
    src: &[f32],
    dims: GuideGridDims,
    radius: usize,
    scratch: &mut BoxMeanScratch,
    out: &mut Vec<f32>,
) {
    let width = dims.width_usize();
    let height = dims.height_usize();
    let total = dims.cell_count();
    if width == 0 || height == 0 || src.len() < total {
        out.clear();
        return;
    }
    out.resize(total, 0.0);
    if radius == 0 {
        out.copy_from_slice(&src[..total]);
        return;
    }
    scratch.horiz.resize(total, 0.0);
    scratch.prefix.resize(width + 1, 0.0);
    scratch.col_sum.resize(width, 0.0);
    scratch.col_sum[..width].fill(0.0);

    let full_span = 2 * radius + 1;
    let inv_full = 1.0 / f64::from(u32::try_from(full_span).unwrap_or(1));
    box_mean_horizontal_rows(src, width, height, radius, inv_full, scratch);
    box_mean_vertical_sliding(
        &scratch.horiz,
        width,
        height,
        radius,
        inv_full,
        &mut scratch.col_sum[..width],
        out,
    );
}

fn accumulate_row_delta_f64x4(col_sum: &mut [f64], add_row: &[f32], rem_row: &[f32]) {
    use wide::f64x4;

    let width = col_sum.len();
    let simd_end = width & !3;
    let mut x = 0;
    while x < simd_end {
        let cur = f64x4::from_array([col_sum[x], col_sum[x + 1], col_sum[x + 2], col_sum[x + 3]]);
        let delta = f64x4::from_array([
            f64::from(add_row[x]) - f64::from(rem_row[x]),
            f64::from(add_row[x + 1]) - f64::from(rem_row[x + 1]),
            f64::from(add_row[x + 2]) - f64::from(rem_row[x + 2]),
            f64::from(add_row[x + 3]) - f64::from(rem_row[x + 3]),
        ]);
        col_sum[x..x + 4].copy_from_slice(&(cur + delta).to_array());
        x += 4;
    }
    for x_tail in simd_end..width {
        col_sum[x_tail] += f64::from(add_row[x_tail]) - f64::from(rem_row[x_tail]);
    }
}

fn box_mean_vertical_sliding(
    horiz: &[f32],
    width: usize,
    height: usize,
    radius: usize,
    inv_full: f64,
    col_sum: &mut [f64],
    out: &mut [f32],
) {
    use wide::f64x4;

    let full_span = 2 * radius + 1;
    let init_end = (radius + 1).min(height);
    let simd_end = width & !3;
    for y in 0..init_end {
        for (dst, &v) in col_sum
            .iter_mut()
            .zip(horiz[y * width..(y + 1) * width].iter())
        {
            *dst += f64::from(v);
        }
    }
    for y in 0..height {
        let y0 = y.saturating_sub(radius);
        let y1 = (y + radius + 1).min(height);
        let inv_y = if y1 - y0 == full_span {
            inv_full
        } else {
            1.0 / f64::from(u32::try_from((y1 - y0).max(1)).unwrap_or(1))
        };
        let inv_vec = f64x4::splat(inv_y);
        let out_row = &mut out[y * width..(y + 1) * width];
        let mut x = 0;
        while x < simd_end {
            let s = f64x4::from_array([col_sum[x], col_sum[x + 1], col_sum[x + 2], col_sum[x + 3]]);
            let scaled = (s * inv_vec).to_array();
            #[expect(
                clippy::cast_possible_truncation,
                reason = "bounded box average fits cleanly in f32"
            )]
            {
                out_row[x] = scaled[0] as f32;
                out_row[x + 1] = scaled[1] as f32;
                out_row[x + 2] = scaled[2] as f32;
                out_row[x + 3] = scaled[3] as f32;
            }
            x += 4;
        }
        for (dst, &s) in out_row[simd_end..width]
            .iter_mut()
            .zip(col_sum[simd_end..width].iter())
        {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "bounded box average fits cleanly in f32"
            )]
            {
                *dst = (s * inv_y) as f32;
            }
        }
        let rem_row_idx = (y >= radius).then(|| y - radius);
        let add_row_idx = (y + radius + 1 < height).then(|| y + radius + 1);
        match (rem_row_idx, add_row_idx) {
            (Some(ry), Some(ay)) => accumulate_row_delta_f64x4(
                col_sum,
                &horiz[ay * width..(ay + 1) * width],
                &horiz[ry * width..(ry + 1) * width],
            ),
            (Some(ry), None) => {
                for (dst, &v) in col_sum
                    .iter_mut()
                    .zip(horiz[ry * width..(ry + 1) * width].iter())
                {
                    *dst -= f64::from(v);
                }
            }
            (None, Some(ay)) => {
                for (dst, &v) in col_sum
                    .iter_mut()
                    .zip(horiz[ay * width..(ay + 1) * width].iter())
                {
                    *dst += f64::from(v);
                }
            }
            (None, None) => {}
        }
    }
}

/// Computes `O(N)` 2D separable box-filter mean over `src` (`dims.width * dims.height`) with
/// window `(2 * radius + 1)^2` clamped at image boundaries.
#[must_use]
pub fn box_mean_2d(src: &[f32], dims: GuideGridDims, radius: usize) -> Vec<f32> {
    let mut scratch = BoxMeanScratch::default();
    let mut out = Vec::new();
    box_mean_2d_into(src, dims, radius, &mut scratch, &mut out);
    out
}

/// Computes `O(N)` 1-channel Guided Image Filter coefficients on `dims`.
#[must_use]
pub fn compute_guided_filter_coeffs(
    guide_luma: &[f32],
    coarse_mask: &[f32],
    dims: GuideGridDims,
    radius: usize,
    eps: f32,
) -> GuidedFilterCoeffs {
    let gw = dims.width_usize();
    let gh = dims.height_usize();
    let total = dims.cell_count();
    let r_eff = radius.clamp(1, gw.min(gh).saturating_sub(1).max(1));
    let reg = eps.max(MIN_REGULARIZATION_EPS);

    let mean_i = box_mean_2d(guide_luma, dims, r_eff);
    let mean_p = box_mean_2d(coarse_mask, dims, r_eff);

    let mut guide_sq = Vec::with_capacity(total);
    let mut guide_mask_cross = Vec::with_capacity(total);
    for idx in 0..total {
        let g = guide_luma[idx];
        guide_sq.push(g * g);
        guide_mask_cross.push(g * coarse_mask[idx]);
    }
    let corr_i = box_mean_2d(&guide_sq, dims, r_eff);
    let corr_ip = box_mean_2d(&guide_mask_cross, dims, r_eff);

    let mut raw_slope = Vec::with_capacity(total);
    let mut raw_intercept = Vec::with_capacity(total);
    for idx in 0..total {
        let mi = mean_i[idx];
        let mp = mean_p[idx];
        let var_i = (corr_i[idx] - mi * mi).max(0.0);
        let cov_ip = corr_ip[idx] - mi * mp;
        let slope = cov_ip / (var_i + reg);
        raw_slope.push(slope);
        raw_intercept.push(mp - slope * mi);
    }

    let mean_slope = box_mean_2d(&raw_slope, dims, r_eff);
    let mean_intercept = box_mean_2d(&raw_intercept, dims, r_eff);
    let affine = (0..total)
        .map(|idx| GuidedAffine1D {
            slope: mean_slope[idx],
            intercept: mean_intercept[idx],
        })
        .collect();
    GuidedFilterCoeffs {
        dims,
        affine,
        mean_i,
    }
}

impl GuidedFilterCoeffs {
    /// Constructs a base-luminance-only [`GuidedFilterCoeffs`] with zeroed mask slopes/intercepts.
    #[must_use]
    pub fn base_luma_only(dims: GuideGridDims, mean_i: Vec<f32>) -> Self {
        let total = dims.cell_count();
        Self {
            dims,
            affine: vec![GuidedAffine1D::default(); total],
            mean_i,
        }
    }

    /// Evaluates edge-snapped alpha and smooth base luminance at normalized `(norm_x, norm_y)`.
    #[inline]
    #[must_use]
    pub fn sample_mask_and_base(&self, norm_x: f32, norm_y: f32, full_luma: f32) -> GuidedSample {
        let tap = BilinearTap::resolve(self.dims, norm_x, norm_y);
        let aff = tap.sample_affine_1d(&self.affine);
        GuidedSample {
            mask_alpha: aff.evaluate_alpha(full_luma),
            base_luma: tap.sample_f32(&self.mean_i),
        }
    }

    /// Evaluates only the smooth base luminance `mean_I(x,y)` at normalized `(norm_x, norm_y)`.
    #[inline]
    #[must_use]
    pub fn sample_base_only(&self, norm_x: f32, norm_y: f32) -> f32 {
        BilinearTap::resolve(self.dims, norm_x, norm_y).sample_f32(&self.mean_i)
    }
}

struct GuideMoments {
    ch_l: Vec<f32>,
    ch_a: Vec<f32>,
    ch_b: Vec<f32>,
    prod_ll: Vec<f32>,
    prod_la: Vec<f32>,
    prod_lb: Vec<f32>,
    prod_aa: Vec<f32>,
    prod_ab: Vec<f32>,
    prod_bb: Vec<f32>,
    cross_l: Vec<f32>,
    cross_a: Vec<f32>,
    cross_b: Vec<f32>,
}

impl GuideMoments {
    fn collect(guide_vec: &[GuideVec3], coarse_mask: &[f32], total: usize) -> Self {
        let mut moments = Self {
            ch_l: Vec::with_capacity(total),
            ch_a: Vec::with_capacity(total),
            ch_b: Vec::with_capacity(total),
            prod_ll: Vec::with_capacity(total),
            prod_la: Vec::with_capacity(total),
            prod_lb: Vec::with_capacity(total),
            prod_aa: Vec::with_capacity(total),
            prod_ab: Vec::with_capacity(total),
            prod_bb: Vec::with_capacity(total),
            cross_l: Vec::with_capacity(total),
            cross_a: Vec::with_capacity(total),
            cross_b: Vec::with_capacity(total),
        };
        for idx in 0..total {
            let g = guide_vec[idx];
            let mask_val = coarse_mask[idx];
            moments.ch_l.push(g.l);
            moments.ch_a.push(g.a_scaled);
            moments.ch_b.push(g.b_scaled);
            moments.prod_ll.push(g.l * g.l);
            moments.prod_la.push(g.l * g.a_scaled);
            moments.prod_lb.push(g.l * g.b_scaled);
            moments.prod_aa.push(g.a_scaled * g.a_scaled);
            moments.prod_ab.push(g.a_scaled * g.b_scaled);
            moments.prod_bb.push(g.b_scaled * g.b_scaled);
            moments.cross_l.push(g.l * mask_val);
            moments.cross_a.push(g.a_scaled * mask_val);
            moments.cross_b.push(g.b_scaled * mask_val);
        }
        moments
    }
}

fn filter_planes_batch<const N: usize>(
    inputs: &[&[f32]; N],
    dims: GuideGridDims,
    r_eff: usize,
) -> [Vec<f32>; N] {
    let mut outputs: [Vec<f32>; N] = std::array::from_fn(|_| Vec::new());
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        inputs.par_iter().zip(outputs.par_iter_mut()).for_each_init(
            BoxMeanScratch::default,
            |scratch, (&src, dst)| {
                box_mean_2d_into(src, dims, r_eff, scratch, dst);
            },
        );
    }
    #[cfg(target_arch = "wasm32")]
    {
        let mut scratch = BoxMeanScratch::default();
        for (&src, dst) in inputs.iter().zip(outputs.iter_mut()) {
            box_mean_2d_into(src, dims, r_eff, &mut scratch, dst);
        }
    }
    outputs
}

type SlopeChunkTuple<'a> = (
    ((&'a mut [f32], &'a mut [f32]), &'a mut [f32]),
    &'a mut [f32],
);

fn solve_color_guided_raw_slopes(
    moment_means: &[Vec<f32>; 13],
    gw: usize,
    total: usize,
    eps: f32,
) -> [Vec<f32>; 4] {
    let [
        mean_l,
        mean_a,
        mean_b,
        mean_p,
        c00,
        c01,
        c02,
        c11,
        c12,
        c22,
        cip_l,
        cip_a,
        cip_b,
    ] = moment_means;
    let mut raw_slope_l = vec![0.0_f32; total];
    let mut raw_slope_a = vec![0.0_f32; total];
    let mut raw_slope_b = vec![0.0_f32; total];
    let mut raw_intercept = vec![0.0_f32; total];
    let chunk_size = gw.max(1) * 8;
    let solve_chunk = |(chunk_idx, (((sl, sa), sb), si)): (usize, SlopeChunkTuple<'_>)| {
        let base = chunk_idx * chunk_size;
        for local in 0..sl.len() {
            let idx = base + local;
            let mean_vec = GuideVec3::new(mean_l[idx], mean_a[idx], mean_b[idx]);
            let mp = mean_p[idx];
            let cov = SymmetricMat3::regularized_covariance(
                SymmetricMat3 {
                    m00: c00[idx],
                    m01: c01[idx],
                    m02: c02[idx],
                    m11: c11[idx],
                    m12: c12[idx],
                    m22: c22[idx],
                },
                mean_vec,
                eps,
            );
            let rhs = GuideVec3::new(
                cip_l[idx] - mean_vec.l * mp,
                cip_a[idx] - mean_vec.a_scaled * mp,
                cip_b[idx] - mean_vec.b_scaled * mp,
            );
            let sol = cov.solve_spd(rhs);
            sl[local] = sol.l;
            sa[local] = sol.a_scaled;
            sb[local] = sol.b_scaled;
            si[local] = mp - sol.dot(mean_vec);
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        raw_slope_l
            .par_chunks_mut(chunk_size)
            .zip(raw_slope_a.par_chunks_mut(chunk_size))
            .zip(raw_slope_b.par_chunks_mut(chunk_size))
            .zip(raw_intercept.par_chunks_mut(chunk_size))
            .enumerate()
            .for_each(solve_chunk);
    }
    #[cfg(target_arch = "wasm32")]
    raw_slope_l
        .chunks_mut(chunk_size)
        .zip(raw_slope_a.chunks_mut(chunk_size))
        .zip(raw_slope_b.chunks_mut(chunk_size))
        .zip(raw_intercept.chunks_mut(chunk_size))
        .enumerate()
        .for_each(solve_chunk);
    [raw_slope_l, raw_slope_a, raw_slope_b, raw_intercept]
}

/// Computes `O(N)` 3-channel Color Guided Image Filter coefficients over `guide_vec` (`dims`),
/// filtering moment planes across `rayon` threads on native targets with row-major `wide::f64x4`
/// scratch reuse.
#[must_use]
pub fn compute_color_guided_filter_coeffs(
    guide_vec: &[GuideVec3],
    coarse_mask: &[f32],
    dims: GuideGridDims,
    radius: usize,
    eps: f32,
) -> ColorGuidedFilterCoeffs {
    let gw = dims.width_usize();
    let gh = dims.height_usize();
    let total = dims.cell_count();
    let r_eff = radius.clamp(1, gw.min(gh).saturating_sub(1).max(1));

    let moments = GuideMoments::collect(guide_vec, coarse_mask, total);
    let moment_inputs: [&[f32]; 13] = [
        &moments.ch_l,
        &moments.ch_a,
        &moments.ch_b,
        coarse_mask,
        &moments.prod_ll,
        &moments.prod_la,
        &moments.prod_lb,
        &moments.prod_aa,
        &moments.prod_ab,
        &moments.prod_bb,
        &moments.cross_l,
        &moments.cross_a,
        &moments.cross_b,
    ];
    let moment_means = filter_planes_batch(&moment_inputs, dims, r_eff);
    drop(moments);
    let raw_slopes = solve_color_guided_raw_slopes(&moment_means, gw, total, eps);
    let [mean_l, ..] = moment_means;
    let [raw_slope_l, raw_slope_a, raw_slope_b, raw_intercept] = raw_slopes;

    let slope_inputs: [&[f32]; 4] = [&raw_slope_l, &raw_slope_a, &raw_slope_b, &raw_intercept];
    let [smooth_l, smooth_a, smooth_b, smooth_int] =
        filter_planes_batch(&slope_inputs, dims, r_eff);
    let build_affine = |idx| ColorGuidedAffine {
        slope_l: smooth_l[idx],
        slope_a: smooth_a[idx],
        slope_b: smooth_b[idx],
        intercept: smooth_int[idx],
    };
    #[cfg(not(target_arch = "wasm32"))]
    let affine: Vec<ColorGuidedAffine> = {
        use rayon::prelude::*;
        (0..total).into_par_iter().map(build_affine).collect()
    };
    #[cfg(target_arch = "wasm32")]
    let affine: Vec<ColorGuidedAffine> = (0..total).map(build_affine).collect();

    ColorGuidedFilterCoeffs {
        dims,
        affine,
        mean_luma: mean_l,
    }
}

impl ColorGuidedFilterCoeffs {
    /// Returns the packed `vec4<f32>`-compatible slice of affine coefficients for GPU upload.
    #[inline]
    #[must_use]
    pub fn as_gpu_affine_slice(&self) -> &[ColorGuidedAffine] {
        &self.affine
    }

    /// Evaluates the 3-channel edge-snapped full-resolution alpha weight and smooth base lightness
    /// in a single bilinear tap over [`ColorGuidedAffine`].
    #[inline]
    #[must_use]
    pub fn sample_mask_and_base(
        &self,
        norm_x: f32,
        norm_y: f32,
        full_guide: GuideVec3,
    ) -> GuidedSample {
        let tap = BilinearTap::resolve(self.dims, norm_x, norm_y);
        let aff = tap.sample_color_affine(&self.affine);
        GuidedSample {
            mask_alpha: aff.evaluate_alpha(full_guide),
            base_luma: tap.sample_f32(&self.mean_luma),
        }
    }
}
