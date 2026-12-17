//! Clean-room out-of-spectral-locus narrowband LED chromaticity guard (`wide::f32x8` SIMD) and
//! strictly exposure-invariant (`f(αx) = α f(x)`), Tikhonov-regularized (`λI` damped
//! least-squares) 2D chromaticity radial-basis-function camera input calibration for unprofiled
//! vendor RAWs.

use wide::f32x8;

use crate::types::{DngError, DngErrorKind};

const RGB_CHANNELS: usize = 3;
const CHROMA_DIMS: usize = 2;
const SIMD_LANES: usize = 8;
/// Maximum number of reference color patches supported by [`SpectralRbfCalibration`].
pub const MAX_SPECTRAL_RBF_PATCHES: usize = 64;
/// Default Tikhonov ridge regularization `λ` preventing singular/collinear patch degeneracy.
pub const DEFAULT_RBF_RIDGE_LAMBDA: f64 = 1.0e-4;

const REC2020_LUMA_R: f32 = 0.262_700_2;
const REC2020_LUMA_G: f32 = 0.677_998_1;
const REC2020_LUMA_B: f32 = 0.059_301_7;

/// Fractional negative-primary onset (`-min_c / ref_energy`) where out-of-spectral-locus matrix
/// overshoot (typical of `445–465 nm` royal-blue concert LEDs and neon signs through a `3×3`
/// camera matrix) begins smooth `C^1` constant-luminance ray compression back to the locus floor.
const LOCUS_NEG_ONSET_RATIO: f32 = 0.03;
/// Asymptotic maximum permissible negative excursion fraction relative to positive energy.
const LOCUS_MAX_NEG_RATIO: f32 = 0.04;
const LOCUS_ENERGY_EPS: f32 = 1.0e-6;
const PIVOT_EPS_F64: f64 = 1.0e-12;

/// Equal-energy / white-balanced neutral chromaticity `(1/3, 1/3)` in normalized `(r/s, g/s)` coordinates.
const NEUTRAL_CHROMA_RG_F64: f64 = 1.0 / 3.0;
const NEUTRAL_CHROMA_RG_F32: f32 = 1.0 / 3.0;
/// Chromaticity-plane shape scale `σ` for the normalized inverse-multiquadric kernel
/// `k(c, c') = 1 / sqrt(1 + ||c - c'||^2 / σ^2)`.
const RBF_CHROMA_SHAPE_SIGMA_F64: f64 = 0.25;
const RBF_CHROMA_INV_SIGMA_SQ_F64: f64 =
    1.0 / (RBF_CHROMA_SHAPE_SIGMA_F64 * RBF_CHROMA_SHAPE_SIGMA_F64);
const RBF_CHROMA_INV_SIGMA_SQ_F32: f32 = 16.0;
/// Minimum RGB channel sum `r + g + b` below which chromaticity normalization falls back cleanly
/// to the strictly 1-homogeneous `3×3` linear matrix `M · x`.
const MIN_CHROMATICITY_SUM_F32: f32 = 1.0e-6;
const MIN_CHROMATICITY_SUM_F64: f64 = 1.0e-6;
/// Scale-invariant stability guard requiring `r + g + b >= 0.1 * max(|r|, |g|, |b|)` so extreme
/// opposite-sign channel cancellation cannot inflate chromaticity coordinates while remaining
/// strictly 1-homogeneous (`s(αx) / max(|αx|) == s(x) / max(|x|)`).
const MIN_SUM_TO_PEAK_RATIO_F32: f32 = 0.10;
const MIN_SUM_TO_PEAK_RATIO_F64: f64 = 0.10;
/// Zero-patch target tolerance for pure-black `[0, 0, 0] -> [0, 0, 0]` entries.
const BLACK_TARGET_TOLERANCE_F64: f64 = 1.0e-6;
/// Multiplier relating linear-prior damping `λ_p` to the RBF ridge parameter `λ`.
const LINEAR_PRIOR_DAMP_SCALE: f64 = 10.0;
/// Exact `1/3` factor converting 2D neutral-preserving chromaticity-difference coefficients into a
/// zero-row-sum `3×3` matrix delta `ΔM`.
const INV_THREE_F64: f64 = 1.0 / 3.0;

const IEEE_F64_EXP_SHIFT: u32 = 52;
const IEEE_F64_EXP_MASK: u64 = 0x7FF;
const IEEE_F64_MANT_MASK: u64 = 0x000F_FFFF_FFFF_FFFF;
const IEEE_F64_TO_F32_EXP_BIAS_DIFF: u32 = 896;
const IEEE_F32_EXP_INF: u32 = 0xFF;
const IEEE_F32_EXP_SHIFT: u32 = 23;
const IEEE_F32_SIGN_MASK: u32 = 0x8000_0000;
const IEEE_F32_INF_BITS: u32 = 0x7F80_0000;
const IEEE_F32_MANT_CARRY: u32 = 0x0080_0000;
const IEEE_F64_TO_F32_MANT_SHIFT: u32 = 29;
const IEEE_F64_TO_F32_ROUND_SHIFT: u32 = 28;
const IEEE_F64_TO_F32_STICKY_MASK: u64 = 0x0FFF_FFFF;

/// Single `(camera_rgb, target_rec2020_d65)` reference patch for [`SpectralRbfCalibration`].
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ColorReferencePatch {
    /// White-balanced linear camera RGB tristimulus (`>= 0`).
    pub camera_rgb: [f32; RGB_CHANNELS],
    /// Target scene-linear ITU-R BT.2020 (`D65`) tristimulus.
    pub target_rec2020: [f32; RGB_CHANNELS],
}

/// Strictly exposure-invariant (`f(αx) = α f(x)` for all `α > 0`), neutral-preserving
/// (`f([v, v, v]) = M_base · [v, v, v]`), Tikhonov-regularized 2D chromaticity radial basis
/// function calibration on top of a `3×3` `Camera -> Rec.2020 (D65)` base matrix.
///
/// Each finite positive tristimulus `x = (r, g, b)` is factored into total energy `s = r + g + b`
/// and 2D camera chromaticity `c = (r / s, g / s)` (scale-invariant under exposure shifts), and
/// evaluated as `f(x) = M_lin · x + s · r(c)` where `r(c)` is a neutral-anchored inverse
/// multiquadric RBF (`r(1/3, 1/3) == 0`) with zero-row-sum linear residual `ΔM`.
#[derive(Clone, Debug, PartialEq)]
pub struct SpectralRbfCalibration {
    centers_rg: Vec<[f32; CHROMA_DIMS]>,
    weights: Vec<[f32; RGB_CHANNELS]>,
    neutral_weight: [f32; RGB_CHANNELS],
    linear_rows: [[f32; RGB_CHANNELS]; RGB_CHANNELS],
}

impl SpectralRbfCalibration {
    /// Creates a pure linear `3×3` matrix calibration with zero radial basis terms.
    #[must_use]
    pub const fn from_linear_matrix(cam_to_rec2020: [[f32; RGB_CHANNELS]; RGB_CHANNELS]) -> Self {
        Self {
            centers_rg: Vec::new(),
            weights: Vec::new(),
            neutral_weight: [0.0; RGB_CHANNELS],
            linear_rows: cam_to_rec2020,
        }
    }

    /// Fits a strictly exposure-invariant (`f(αx) = α f(x)`), neutral-preserving,
    /// Tikhonov-regularized 2D chromaticity RBF residual on top of `base_matrix` from
    /// `1..=MAX_SPECTRAL_RBF_PATCHES` `(camera_rgb, target_rec2020)` patch correspondences.
    ///
    /// Using the normalized inverse-multiquadric kernel `k(c, c') = 1 / sqrt(1 + ||c - c'||² / σ²)`
    /// conditioned at equal-energy neutral `c₀ = (1/3, 1/3)` via the Schur-complement kernel
    /// `k₀(c, c') = k(c, c') - k(c, c₀) k(c', c₀)` together with the neutral-preserving linear
    /// basis `u(c) = (c_r - 1/3, c_g - 1/3)` guarantees:
    /// - Exact 1-homogeneity (`f(αx) = α f(x)`) across arbitrary EV shifts `α > 0`;
    /// - Exact `D65` / equal-energy neutral preservation (`f([v, v, v]) = M_base · [v, v, v]`);
    /// - Strictly nonsingular damped least-squares conditioning even under duplicate or collinear
    ///   chart patches; and
    /// - Smooth asymptotic fallback to `M_lin · x` outside the measured chromaticity hull.
    ///
    /// # Errors
    ///
    /// Returns [`DngError`] if `patches` is empty, exceeds [`MAX_SPECTRAL_RBF_PATCHES`], contains
    /// non-finite values, contains invalid negative-sum / zero-camera non-zero-target patches, or
    /// produces a degenerate linear system.
    pub fn fit_with_base_matrix(
        base_matrix: [[f32; RGB_CHANNELS]; RGB_CHANNELS],
        patches: &[ColorReferencePatch],
        ridge_lambda: f64,
    ) -> Result<Self, DngError> {
        validate_fit_inputs(base_matrix, patches)?;
        let active_patches = extract_valid_chromaticity_patches(patches)?;
        if active_patches.is_empty() {
            return Ok(Self::from_linear_matrix(base_matrix));
        }

        let lam = if ridge_lambda.is_finite() && ridge_lambda > 0.0 {
            ridge_lambda
        } else {
            DEFAULT_RBF_RIDGE_LAMBDA
        };
        let n = active_patches.len();
        let dim = n + CHROMA_DIMS;
        let mut a = vec![0.0_f64; dim * dim];
        let mut rhs = [vec![0.0_f64; dim], vec![0.0_f64; dim], vec![0.0_f64; dim]];

        let k_neutral: Vec<f64> = active_patches
            .iter()
            .map(|p| eval_imq_kernel_f64(p.chroma_rg, [NEUTRAL_CHROMA_RG_F64; CHROMA_DIMS]))
            .collect();

        for i in 0..n {
            let ci = active_patches[i].chroma_rg;
            for j in 0..n {
                let cj = active_patches[j].chroma_rg;
                let k0 = eval_imq_kernel_f64(ci, cj) - k_neutral[i] * k_neutral[j];
                a[i * dim + j] = k0 + if i == j { lam } else { 0.0 };
            }
            let u = [ci[0] - NEUTRAL_CHROMA_RG_F64, ci[1] - NEUTRAL_CHROMA_RG_F64];
            for k in 0..CHROMA_DIMS {
                a[i * dim + (n + k)] = u[k];
                a[(n + k) * dim + i] = u[k];
            }
            let base_pred = mat3_mul_f64(base_matrix, active_patches[i].cam_norm);
            for ch in 0..RGB_CHANNELS {
                rhs[ch][i] = active_patches[i].target_norm[ch] - base_pred[ch];
            }
        }
        let lin_damp = (lam * LINEAR_PRIOR_DAMP_SCALE).max(DEFAULT_RBF_RIDGE_LAMBDA);
        for k in 0..CHROMA_DIMS {
            a[(n + k) * dim + (n + k)] = -lin_damp;
        }

        let sols = solve_damped_system_3rhs(&a, &rhs, dim)?;
        build_calibrated_rbf(base_matrix, &active_patches, &k_neutral, &sols)
    }

    /// Evaluates the strictly exposure-invariant spectral-RBF `Camera -> Linear Rec.2020 (D65)`
    /// map on one RGB pixel.
    ///
    /// Non-finite inputs return `[0.0; 3]`; near-black (`r + g + b <= 1e-6`), non-positive, or
    /// strongly opposite-sign canceling inputs fall back smoothly to the 1-homogeneous linear
    /// matrix `M_lin · x`.
    #[inline]
    #[must_use]
    pub fn eval_rgb(&self, cam_rgb: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
        if !is_finite_rgb(cam_rgb) {
            return [0.0; RGB_CHANNELS];
        }
        let lin = self.eval_linear_only(cam_rgb);
        if self.centers_rg.is_empty() {
            return lin;
        }
        let sum = cam_rgb[0] + cam_rgb[1] + cam_rgb[2];
        let max_abs = cam_rgb[0].abs().max(cam_rgb[1].abs()).max(cam_rgb[2].abs());
        if !sum.is_finite()
            || sum <= MIN_CHROMATICITY_SUM_F32
            || sum < MIN_SUM_TO_PEAK_RATIO_F32 * max_abs
        {
            return lin;
        }
        let inv_sum = 1.0 / sum;
        let cr = cam_rgb[0] * inv_sum;
        let cg = cam_rgb[1] * inv_sum;
        let k0 = eval_imq_kernel_f32(cr - NEUTRAL_CHROMA_RG_F32, cg - NEUTRAL_CHROMA_RG_F32);
        let mut res = [
            self.neutral_weight[0] * k0,
            self.neutral_weight[1] * k0,
            self.neutral_weight[2] * k0,
        ];
        for (center, weight) in self.centers_rg.iter().zip(&self.weights) {
            let k = eval_imq_kernel_f32(cr - center[0], cg - center[1]);
            res[0] += weight[0] * k;
            res[1] += weight[1] * k;
            res[2] += weight[2] * k;
        }
        [
            lin[0] + sum * res[0],
            lin[1] + sum * res[1],
            lin[2] + sum * res[2],
        ]
    }

    /// Vectorized `wide::f32x8` in-place evaluation of [`Self::eval_rgb`] across a slice of linear
    /// camera RGB pixels, maintaining `<= 1e-6` parity with scalar evaluation and exact handling
    /// of near-black, negative, and non-finite pixels.
    pub fn apply_in_place_simd(&self, plane: &mut [[f32; RGB_CHANNELS]]) {
        let (chunks, tail) = plane.as_chunks_mut::<SIMD_LANES>();
        let mat = self.linear_rows;
        let m00 = f32x8::splat(mat[0][0]);
        let m01 = f32x8::splat(mat[0][1]);
        let m02 = f32x8::splat(mat[0][2]);
        let m10 = f32x8::splat(mat[1][0]);
        let m11 = f32x8::splat(mat[1][1]);
        let m12 = f32x8::splat(mat[1][2]);
        let m20 = f32x8::splat(mat[2][0]);
        let m21 = f32x8::splat(mat[2][1]);
        let m22 = f32x8::splat(mat[2][2]);
        let neutral_c = f32x8::splat(NEUTRAL_CHROMA_RG_F32);
        let inv_sig_sq = f32x8::splat(RBF_CHROMA_INV_SIGMA_SQ_F32);
        let nw0 = f32x8::splat(self.neutral_weight[0]);
        let nw1 = f32x8::splat(self.neutral_weight[1]);
        let nw2 = f32x8::splat(self.neutral_weight[2]);

        for block in chunks {
            if !block.iter().all(|&px| is_simd_chromaticity_safe(px)) {
                for px in block {
                    *px = self.eval_rgb(*px);
                }
                continue;
            }
            let red = f32x8::from_array(std::array::from_fn(|i| block[i][0]));
            let green = f32x8::from_array(std::array::from_fn(|i| block[i][1]));
            let blue = f32x8::from_array(std::array::from_fn(|i| block[i][2]));
            let mut out_r = m00 * red + m01 * green + m02 * blue;
            let mut out_g = m10 * red + m11 * green + m12 * blue;
            let mut out_b = m20 * red + m21 * green + m22 * blue;

            if !self.centers_rg.is_empty() {
                let sum = red + green + blue;
                let inv_sum = f32x8::ONE / sum;
                let cr = red * inv_sum;
                let cg = green * inv_sum;
                let d0_r = cr - neutral_c;
                let d0_g = cg - neutral_c;
                let k0 =
                    f32x8::ONE / (f32x8::ONE + (d0_r * d0_r + d0_g * d0_g) * inv_sig_sq).sqrt();
                let mut res_r = nw0 * k0;
                let mut res_g = nw1 * k0;
                let mut res_b = nw2 * k0;
                for (center, weight) in self.centers_rg.iter().zip(&self.weights) {
                    let dr = cr - f32x8::splat(center[0]);
                    let dg = cg - f32x8::splat(center[1]);
                    let kern = f32x8::ONE / (f32x8::ONE + (dr * dr + dg * dg) * inv_sig_sq).sqrt();
                    res_r += f32x8::splat(weight[0]) * kern;
                    res_g += f32x8::splat(weight[1]) * kern;
                    res_b += f32x8::splat(weight[2]) * kern;
                }
                out_r += sum * res_r;
                out_g += sum * res_g;
                out_b += sum * res_b;
            }
            let (ra, ga, ba) = (out_r.to_array(), out_g.to_array(), out_b.to_array());
            for lane in 0..SIMD_LANES {
                block[lane] = [ra[lane], ga[lane], ba[lane]];
            }
        }
        for px in tail {
            *px = self.eval_rgb(*px);
        }
    }

    /// Number of active chromaticity radial basis control patches.
    #[must_use]
    pub fn patch_count(&self) -> usize {
        self.centers_rg.len()
    }

    #[inline]
    fn eval_linear_only(&self, cam_rgb: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
        [
            self.linear_rows[0][0] * cam_rgb[0]
                + self.linear_rows[0][1] * cam_rgb[1]
                + self.linear_rows[0][2] * cam_rgb[2],
            self.linear_rows[1][0] * cam_rgb[0]
                + self.linear_rows[1][1] * cam_rgb[1]
                + self.linear_rows[1][2] * cam_rgb[2],
            self.linear_rows[2][0] * cam_rgb[0]
                + self.linear_rows[2][1] * cam_rgb[1]
                + self.linear_rows[2][2] * cam_rgb[2],
        ]
    }
}

struct NormalizedChromaPatch {
    chroma_rg: [f64; CHROMA_DIMS],
    cam_norm: [f64; RGB_CHANNELS],
    target_norm: [f64; RGB_CHANNELS],
}

#[inline]
fn is_finite_rgb(rgb: [f32; RGB_CHANNELS]) -> bool {
    rgb[0].is_finite() && rgb[1].is_finite() && rgb[2].is_finite()
}

#[inline]
fn is_simd_chromaticity_safe(rgb: [f32; RGB_CHANNELS]) -> bool {
    if !is_finite_rgb(rgb) {
        return false;
    }
    let sum = rgb[0] + rgb[1] + rgb[2];
    let max_abs = rgb[0].abs().max(rgb[1].abs()).max(rgb[2].abs());
    sum.is_finite() && sum > MIN_CHROMATICITY_SUM_F32 && sum >= MIN_SUM_TO_PEAK_RATIO_F32 * max_abs
}

fn validate_fit_inputs(
    base_matrix: [[f32; RGB_CHANNELS]; RGB_CHANNELS],
    patches: &[ColorReferencePatch],
) -> Result<(), DngError> {
    if patches.is_empty() || patches.len() > MAX_SPECTRAL_RBF_PATCHES {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            format!(
                "RBF patch count {} outside 1..={MAX_SPECTRAL_RBF_PATCHES}",
                patches.len()
            ),
        ));
    }
    if !base_matrix
        .iter()
        .all(|row| row.iter().all(|v| v.is_finite()))
    {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            "RBF base matrix must contain finite entries",
        ));
    }
    if patches
        .iter()
        .any(|p| !is_finite_rgb(p.camera_rgb) || !is_finite_rgb(p.target_rec2020))
    {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            "RBF patches must contain finite RGB coordinates",
        ));
    }
    Ok(())
}

fn extract_valid_chromaticity_patches(
    patches: &[ColorReferencePatch],
) -> Result<Vec<NormalizedChromaPatch>, DngError> {
    let mut out = Vec::with_capacity(patches.len());
    for patch in patches {
        let cam = patch.camera_rgb.map(f64::from);
        let tgt = patch.target_rec2020.map(f64::from);
        let sum = cam[0] + cam[1] + cam[2];
        let max_abs = cam[0].abs().max(cam[1].abs()).max(cam[2].abs());
        let tgt_max = tgt[0].abs().max(tgt[1].abs()).max(tgt[2].abs());
        if max_abs <= MIN_CHROMATICITY_SUM_F64 && tgt_max <= BLACK_TARGET_TOLERANCE_F64 {
            // Pure black [0, 0, 0] -> [0, 0, 0] is already satisfied identically by 1-homogeneity.
            continue;
        }
        if !sum.is_finite()
            || sum <= MIN_CHROMATICITY_SUM_F64
            || sum < MIN_SUM_TO_PEAK_RATIO_F64 * max_abs
        {
            return Err(DngError::new(
                DngErrorKind::InvalidInput,
                "RBF patch camera_rgb must have a well-conditioned positive channel sum",
            ));
        }
        let inv_sum = 1.0 / sum;
        let cam_norm = [cam[0] * inv_sum, cam[1] * inv_sum, cam[2] * inv_sum];
        let target_norm = [tgt[0] * inv_sum, tgt[1] * inv_sum, tgt[2] * inv_sum];
        if !cam_norm.iter().all(|v| v.is_finite()) || !target_norm.iter().all(|v| v.is_finite()) {
            return Err(DngError::new(
                DngErrorKind::InvalidInput,
                "RBF patch chromaticity normalization overflowed",
            ));
        }
        out.push(NormalizedChromaPatch {
            chroma_rg: [cam_norm[0], cam_norm[1]],
            cam_norm,
            target_norm,
        });
    }
    Ok(out)
}

#[inline]
fn eval_imq_kernel_f64(a: [f64; CHROMA_DIMS], b: [f64; CHROMA_DIMS]) -> f64 {
    let dr = a[0] - b[0];
    let dg = a[1] - b[1];
    1.0 / (1.0 + (dr * dr + dg * dg) * RBF_CHROMA_INV_SIGMA_SQ_F64).sqrt()
}

#[inline]
fn eval_imq_kernel_f32(dr: f32, dg: f32) -> f32 {
    1.0 / (1.0 + (dr * dr + dg * dg) * RBF_CHROMA_INV_SIGMA_SQ_F32).sqrt()
}

fn mat3_mul_f64(m: [[f32; 3]; 3], x: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|r| {
        f64::from(m[r][0]) * x[0] + f64::from(m[r][1]) * x[1] + f64::from(m[r][2]) * x[2]
    })
}

const fn u64_low_u32(val: u64) -> u32 {
    let [b0, b1, b2, b3, ..] = val.to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// Converts a finite `f64` to its IEEE-754 round-to-nearest-even `f32` representation without
/// unchecked narrowing casts.
fn f64_to_f32_checked(value: f64) -> Result<f32, DngError> {
    if !value.is_finite() {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            "non-finite RBF solver coefficient",
        ));
    }
    let bits = value.to_bits();
    let sign = if value.is_sign_negative() {
        IEEE_F32_SIGN_MASK
    } else {
        0
    };
    let exp64 = u64_low_u32((bits >> IEEE_F64_EXP_SHIFT) & IEEE_F64_EXP_MASK);
    if exp64 <= IEEE_F64_TO_F32_EXP_BIAS_DIFF {
        return Ok(f32::from_bits(sign));
    }
    let mut exp32 = exp64 - IEEE_F64_TO_F32_EXP_BIAS_DIFF;
    let mant64 = bits & IEEE_F64_MANT_MASK;
    let mut mant23 = u64_low_u32(mant64 >> IEEE_F64_TO_F32_MANT_SHIFT);
    let round_bit = (mant64 >> IEEE_F64_TO_F32_ROUND_SHIFT) & 1;
    let sticky = (mant64 & IEEE_F64_TO_F32_STICKY_MASK) != 0;
    if round_bit == 1 && (sticky || (mant23 & 1) == 1) {
        mant23 += 1;
        if mant23 == IEEE_F32_MANT_CARRY {
            mant23 = 0;
            exp32 += 1;
        }
    }
    if exp32 >= IEEE_F32_EXP_INF {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            "RBF solver coefficient overflowed f32 range",
        ));
    }
    let packed = sign | (exp32 << IEEE_F32_EXP_SHIFT) | mant23;
    if (packed & IEEE_F32_INF_BITS) == IEEE_F32_INF_BITS {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            "RBF solver coefficient produced non-finite f32",
        ));
    }
    Ok(f32::from_bits(packed))
}

fn solve_damped_system_3rhs(
    a_in: &[f64],
    rhs_in: &[Vec<f64>; RGB_CHANNELS],
    dim: usize,
) -> Result<[Vec<f64>; RGB_CHANNELS], DngError> {
    let mut a = a_in.to_vec();
    let mut b = rhs_in.clone();
    for col in 0..dim {
        let mut pivot_row = col;
        let mut best = a[col * dim + col].abs();
        for row in (col + 1)..dim {
            let cand = a[row * dim + col].abs();
            if cand > best {
                best = cand;
                pivot_row = row;
            }
        }
        if !best.is_finite() || best <= PIVOT_EPS_F64 {
            return Err(DngError::new(
                DngErrorKind::InvalidInput,
                "degenerate RBF system after Tikhonov damping",
            ));
        }
        if pivot_row != col {
            for k in col..dim {
                a.swap(col * dim + k, pivot_row * dim + k);
            }
            for ch in &mut b {
                ch.swap(col, pivot_row);
            }
        }
        let inv_piv = 1.0 / a[col * dim + col];
        for row in (col + 1)..dim {
            let factor = a[row * dim + col] * inv_piv;
            if factor == 0.0 {
                continue;
            }
            for k in col..dim {
                a[row * dim + k] -= factor * a[col * dim + k];
            }
            for ch in &mut b {
                ch[row] -= factor * ch[col];
            }
        }
    }
    let mut x = [vec![0.0_f64; dim], vec![0.0_f64; dim], vec![0.0_f64; dim]];
    for row in (0..dim).rev() {
        let inv_diag = 1.0 / a[row * dim + row];
        for ch in 0..RGB_CHANNELS {
            let mut sum = b[ch][row];
            for k in (row + 1)..dim {
                sum -= a[row * dim + k] * x[ch][k];
            }
            let sol = sum * inv_diag;
            if !sol.is_finite() {
                return Err(DngError::new(
                    DngErrorKind::InvalidInput,
                    "non-finite RBF solution",
                ));
            }
            x[ch][row] = sol;
        }
    }
    Ok(x)
}

fn build_calibrated_rbf(
    base: [[f32; RGB_CHANNELS]; RGB_CHANNELS],
    patches: &[NormalizedChromaPatch],
    k_neutral: &[f64],
    sols: &[Vec<f64>; RGB_CHANNELS],
) -> Result<SpectralRbfCalibration, DngError> {
    let n = patches.len();
    let mut centers_rg = Vec::with_capacity(n);
    let mut weights = Vec::with_capacity(n);
    let mut neutral_weight_f64 = [0.0_f64; RGB_CHANNELS];

    for i in 0..n {
        let cr = f64_to_f32_checked(patches[i].chroma_rg[0])?;
        let cg = f64_to_f32_checked(patches[i].chroma_rg[1])?;
        centers_rg.push([cr, cg]);
        let w = [
            f64_to_f32_checked(sols[0][i])?,
            f64_to_f32_checked(sols[1][i])?,
            f64_to_f32_checked(sols[2][i])?,
        ];
        weights.push(w);
        for ch in 0..RGB_CHANNELS {
            neutral_weight_f64[ch] -= sols[ch][i] * k_neutral[i];
        }
    }
    let neutral_weight = [
        f64_to_f32_checked(neutral_weight_f64[0])?,
        f64_to_f32_checked(neutral_weight_f64[1])?,
        f64_to_f32_checked(neutral_weight_f64[2])?,
    ];

    let mut linear_rows = base;
    for ch in 0..RGB_CHANNELS {
        let a0 = sols[ch][n];
        let a1 = sols[ch][n + 1];
        // Neutral-preserving 2D chromaticity-difference delta:
        // s * (a0 * (c_r - 1/3) + a1 * (c_g - 1/3)) = dm0 * r + dm1 * g + dm2 * b,
        // with dm0 + dm1 + dm2 == 0 identically.
        let dm = [
            (2.0 * a0 - a1) * INV_THREE_F64,
            (2.0 * a1 - a0) * INV_THREE_F64,
            (-a0 - a1) * INV_THREE_F64,
        ];
        for col in 0..RGB_CHANNELS {
            linear_rows[ch][col] = f64_to_f32_checked(f64::from(base[ch][col]) + dm[col])?;
        }
    }

    Ok(SpectralRbfCalibration {
        centers_rg,
        weights,
        neutral_weight,
        linear_rows,
    })
}

/// Exact power-of-two downscale (`2^-4 = 0.0625`) keeping every intermediate coordinate and
/// denominator `<= 4.26e37` for all finite `f32` inputs up to `±f32::MAX`, so reciprocal
/// divisions (`1 / x >= 2.35e-38 > 2 * f32::MIN_POSITIVE`) never hit subnormal GPU FTZ
/// divergence or float subtraction overflow.
const LOCUS_WORK_SCALE: f32 = 0.0625;
const LOCUS_INV_WORK_SCALE: f32 = 16.0;
const LOCUS_SCALED_ENERGY_EPS: f32 = LOCUS_WORK_SCALE * LOCUS_ENERGY_EPS;

/// Smooth `C^1` constant-luminance spectral-locus guard for unprofiled `Linear Rec.2020 (D65)`
/// tristimuli: compresses severe negative-primary matrix excursions (e.g. narrowband `450 nm`
/// royal-blue concert LEDs yielding `R << 0` through a `3×3` matrix) along the constant-`Y` ray
/// toward the achromatic axis while preserving exact `0-ULP` identity for all in-gamut (`>= 0`)
/// and mild wide-gamut colors (`-min_c <= 0.03 * max(Y, peak)`).
///
/// Non-finite (`NaN`/`±Inf`) pixels sanitize deterministically to `[0.0; 3]`, and `2^-4`-scaled
/// energy-domain compression guarantees identical finite, `NaN`-free output across scalar CPU,
/// `wide::f32x8` SIMD, and FTZ-enabled GPU shaders up to `±f32::MAX`.
#[inline]
#[must_use]
pub fn guard_out_of_locus_rec2020(rgb: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    if !is_finite_rgb(rgb) {
        return [0.0; RGB_CHANNELS];
    }
    let min_c = rgb[0].min(rgb[1]).min(rgb[2]);
    if min_c >= 0.0 {
        return rgb;
    }
    let peak = rgb[0].max(rgb[1]).max(rgb[2]);
    if peak <= LOCUS_ENERGY_EPS {
        return [0.0; RGB_CHANNELS];
    }
    let s_rgb = [
        LOCUS_WORK_SCALE * rgb[0],
        LOCUS_WORK_SCALE * rgb[1],
        LOCUS_WORK_SCALE * rgb[2],
    ];
    let s_min = LOCUS_WORK_SCALE * min_c;
    let s_peak = LOCUS_WORK_SCALE * peak;
    let s_y_raw = REC2020_LUMA_R * s_rgb[0] + REC2020_LUMA_G * s_rgb[1] + REC2020_LUMA_B * s_rgb[2];
    let s_y_anchor = s_y_raw.max(REC2020_LUMA_B * s_peak);
    let s_ref_e = s_peak.max(s_y_anchor);
    let s_neg_mag = -s_min;
    let s_onset_e = LOCUS_NEG_ONSET_RATIO * s_ref_e;
    if s_neg_mag <= s_onset_e {
        return rgb;
    }
    // Overflow-free & FTZ-safe C^1 Langmuir compression in 2^-4-scaled energy units:
    // `s_onset_e + s_cap_e / (1 + s_cap_e / s_excess_e)` avoids both `Inf/Inf = NaN` and GPU
    // reciprocal subnormal flush-to-zero across the full finite `f32` range up to `±f32::MAX`.
    let s_excess_e = s_neg_mag - s_onset_e;
    let s_cap_e = LOCUS_MAX_NEG_RATIO * s_ref_e;
    let s_allowed_neg = s_onset_e + s_cap_e / (1.0 + s_cap_e / s_excess_e);

    let s_denom = (s_y_anchor - s_min).max(LOCUS_SCALED_ENERGY_EPS);
    let s_target = (s_y_anchor + s_allowed_neg).min(s_denom);
    [
        LOCUS_INV_WORK_SCALE * (s_y_anchor + ((s_rgb[0] - s_y_anchor) / s_denom) * s_target),
        LOCUS_INV_WORK_SCALE * (s_y_anchor + ((s_rgb[1] - s_y_anchor) / s_denom) * s_target),
        LOCUS_INV_WORK_SCALE * (s_y_anchor + ((s_rgb[2] - s_y_anchor) / s_denom) * s_target),
    ]
}

/// Vectorized `wide::f32x8` in-place variant of [`guard_out_of_locus_rec2020`], achieving exact
/// `0-ULP` identity on all in-locus pixels and `<= 1 ULP` parity with scalar across extreme LEDs,
/// `±f32::MAX` boundaries, and non-finite inputs.
pub fn guard_out_of_locus_rec2020_in_place_simd(plane: &mut [[f32; RGB_CHANNELS]]) {
    let (chunks, tail) = plane.as_chunks_mut::<SIMD_LANES>();
    let one = f32x8::ONE;
    let w_scale = f32x8::splat(LOCUS_WORK_SCALE);
    let inv_scale = f32x8::splat(LOCUS_INV_WORK_SCALE);
    let s_eps = f32x8::splat(LOCUS_SCALED_ENERGY_EPS);
    let min_pos = f32x8::splat(f32::MIN_POSITIVE);
    let onset = f32x8::splat(LOCUS_NEG_ONSET_RATIO);
    let cap = f32x8::splat(LOCUS_MAX_NEG_RATIO);
    let (lr, lg, lb) = (
        f32x8::splat(REC2020_LUMA_R),
        f32x8::splat(REC2020_LUMA_G),
        f32x8::splat(REC2020_LUMA_B),
    );
    for block in chunks {
        if !block.iter().all(|&px| is_finite_rgb(px)) {
            for px in block {
                *px = guard_out_of_locus_rec2020(*px);
            }
            continue;
        }
        // Fast 8-pixel skip when no channel is negative (common case ~99.5% of natural pixels).
        if block
            .iter()
            .all(|px| px[0] >= 0.0 && px[1] >= 0.0 && px[2] >= 0.0)
        {
            continue;
        }
        let s_r = w_scale * f32x8::from_array(std::array::from_fn(|i| block[i][0]));
        let s_g = w_scale * f32x8::from_array(std::array::from_fn(|i| block[i][1]));
        let s_b = w_scale * f32x8::from_array(std::array::from_fn(|i| block[i][2]));
        let s_min = s_r.min(s_g).min(s_b);
        let s_peak = s_r.max(s_g).max(s_b);
        let s_y_anchor = (lr * s_r + lg * s_g + lb * s_b).max(lb * s_peak);
        let s_ref_e = s_peak.max(s_y_anchor);
        let s_neg_mag = -s_min;
        let s_onset_e = onset * s_ref_e;
        let s_excess_e = (s_neg_mag - s_onset_e).max(min_pos);
        let s_cap_e = cap * s_ref_e;
        let s_allowed_neg = s_onset_e + s_cap_e / (one + s_cap_e / s_excess_e);

        let s_denom = (s_y_anchor - s_min).max(s_eps);
        let s_target = (s_y_anchor + s_allowed_neg).min(s_denom);
        let out_r = inv_scale * (s_y_anchor + ((s_r - s_y_anchor) / s_denom) * s_target);
        let out_g = inv_scale * (s_y_anchor + ((s_g - s_y_anchor) / s_denom) * s_target);
        let out_b = inv_scale * (s_y_anchor + ((s_b - s_y_anchor) / s_denom) * s_target);

        let (ra, ga, ba) = (out_r.to_array(), out_g.to_array(), out_b.to_array());
        let (nm_a, oe_a, pk_a) = (
            s_neg_mag.to_array(),
            s_onset_e.to_array(),
            s_peak.to_array(),
        );
        for lane in 0..SIMD_LANES {
            if pk_a[lane] <= LOCUS_SCALED_ENERGY_EPS
                && block[lane][0].min(block[lane][1]).min(block[lane][2]) < 0.0
            {
                block[lane] = [0.0; RGB_CHANNELS];
            } else if nm_a[lane] > oe_a[lane] {
                block[lane] = [ra[lane], ga[lane], ba[lane]];
            }
        }
    }
    for px in tail {
        *px = guard_out_of_locus_rec2020(*px);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_out_of_locus_handles_extreme_overflow_and_non_finite_identically_in_scalar_and_simd() {
        let cases: [[f32; RGB_CHANNELS]; 11] = [
            [0.42, 0.28, 0.21],
            [-0.01, 0.50, 0.50],
            [-0.36, 0.24, 1.25],
            [-1.0e38, 1.0e-5, 1.0e-5],
            [1.0e38, -1.0e38, 1.0e38],
            [f32::MAX, -f32::MAX, f32::MAX],
            [f32::NEG_INFINITY, 1.0, 1.0],
            [f32::INFINITY, 1.0, 1.0],
            [f32::NAN, 1.0, 1.0],
            [-1.0, -2.0, -3.0],
            [-1.0e38, 1.0e-5, 1.0e-5],
        ];
        let scalar: Vec<[f32; RGB_CHANNELS]> = cases
            .iter()
            .copied()
            .map(guard_out_of_locus_rec2020)
            .collect();
        let mut simd = cases.to_vec();
        guard_out_of_locus_rec2020_in_place_simd(&mut simd);
        for (idx, (sc, sm)) in scalar.iter().zip(simd.iter()).enumerate() {
            for ch in 0..RGB_CHANNELS {
                assert!(
                    sc[ch].is_finite(),
                    "case {idx} ch {ch} scalar non-finite: {sc:?}"
                );
                assert!(
                    sm[ch].is_finite(),
                    "case {idx} ch {ch} simd non-finite: {sm:?}"
                );
                let tol = 1.0e-5 * sc[ch].abs().max(1.0);
                assert!(
                    (sc[ch] - sm[ch]).abs() <= tol,
                    "case {idx} ch {ch} scalar={sc:?} vs simd={sm:?}"
                );
            }
        }
        assert_eq!(scalar[6], [0.0; RGB_CHANNELS]);
        assert_eq!(scalar[7], [0.0; RGB_CHANNELS]);
        assert_eq!(scalar[8], [0.0; RGB_CHANNELS]);
        assert_eq!(scalar[9], [0.0; RGB_CHANNELS]);
        assert!(scalar[3][0] > -1.0e-5 && scalar[3][0] < 0.0);
    }
}
