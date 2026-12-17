//! Color-chart camera input calibration CLI subcommand (`filmic calibrate-chart`).
//!
//! Fits our strictly exposure-invariant (`f(αx) = α f(x)`), neutral-preserving,
//! Tikhonov-regularized 2D chromaticity [`dng_io::SpectralRbfCalibration`] on top of an optimal
//! `3×3` linear matrix baseline from observed vs. reference linear RGB patches (e.g.,
//! `ColorChecker24`), reports before-vs-after RMS / max residual errors and scale-invariance check,
//! and serializes a strongly-typed calibration JSON document.

use std::{fs, path::Path};

use dng_io::{
    ColorReferencePatch, DEFAULT_RBF_RIDGE_LAMBDA, MAX_SPECTRAL_RBF_PATCHES, SpectralRbfCalibration,
};
use serde::{Deserialize, Serialize};

use crate::{
    cli::{args::CalibrateChartArgs, resolve_single_input_target, sanitize_error},
    constants::RGB_CHANNELS,
};

/// Canonical schema version string written to serialized chart calibration profiles.
pub const SPECTRAL_RBF_FORMAT_VERSION: &str = "filmic-spectral-rbf-v1";
/// Minimum number of valid non-black color patches required to fit a 3×3 matrix + 2D RBF cleanly.
pub const MIN_CALIBRATION_PATCHES: usize = 4;

const MATRIX_RIDGE_EPS_F64: f64 = 1.0e-8;
const PIVOT_EPS_F64: f64 = 1.0e-12;
const MIN_PATCH_CHANNEL_SUM: f32 = 1.0e-6;
const MIN_MAT3_ABS_DET_F64: f64 = 1.0e-9;
const SCALE_CHECK_FACTORS: [f32; 4] = [0.25, 0.5, 2.0, 4.0];
const SCALE_CHECK_MIN_SUM: f32 = 1.0e-4;
const IDENTITY_MAT3: [[f32; RGB_CHANNELS]; RGB_CHANNELS] =
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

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

/// Strongly-typed single color-chart patch entry in the input JSON file.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct ChartPatchInput {
    /// Optional human-readable patch label (e.g. `"Dark Skin"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Observed white-balanced linear camera RGB tristimulus.
    #[serde(alias = "camera_rgb")]
    pub observed: [f32; RGB_CHANNELS],
    /// Reference target scene-linear `Rec.2020 (D65)` RGB tristimulus.
    #[serde(alias = "target_rec2020")]
    pub reference: [f32; RGB_CHANNELS],
}

/// Strongly-typed input JSON document for `filmic calibrate-chart`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct ChartCalibrationInputFile {
    /// Optional camera profile title or sensor identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_name: Option<String>,
    /// Optional pre-fitted `3×3` `Camera -> Rec.2020` base matrix (fitted via least squares if omitted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_matrix: Option<[[f32; RGB_CHANNELS]; RGB_CHANNELS]>,
    /// Ordered observed-to-reference patch correspondences (`1..=64`).
    pub patches: Vec<ChartPatchInput>,
}

/// Residual accuracy and exposure scale-invariance metrics comparing the `3×3` matrix baseline
/// against the fitted 2D chromaticity [`SpectralRbfCalibration`].
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq)]
pub struct ChartCalibrationMetrics {
    /// Root-mean-square RGB residual error using only the `3×3` linear matrix baseline.
    pub matrix_rms_error: f64,
    /// Maximum single-channel absolute error using only the `3×3` linear matrix baseline.
    pub matrix_max_error: f64,
    /// Root-mean-square RGB residual error after fitting the 2D chromaticity RBF residual.
    pub rbf_rms_error: f64,
    /// Maximum single-channel absolute error after fitting the 2D chromaticity RBF residual.
    pub rbf_max_error: f64,
    /// Ratio `matrix_rms_error / rbf_rms_error` (`> 1.0` means RBF improved over `3×3` matrix).
    pub rms_improvement_ratio: f64,
    /// Maximum relative 1-homogeneity error `|f(αx)/α - f(x)|` across `α ∈ {0.25, 0.5, 2.0, 4.0}`.
    pub scale_invariance_max_error: f64,
}

/// Per-patch evaluation summary included in the serialized calibration document.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct ChartCalibratedPatchRecord {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub observed: [f32; RGB_CHANNELS],
    pub reference: [f32; RGB_CHANNELS],
    pub matrix_predicted: [f32; RGB_CHANNELS],
    pub rbf_predicted: [f32; RGB_CHANNELS],
}

/// Complete serialized output profile emitted by `filmic calibrate-chart`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct ChartCalibrationProfileDocument {
    pub format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_name: Option<String>,
    pub ridge_lambda: f64,
    pub patch_count: usize,
    pub base_matrix: [[f32; RGB_CHANNELS]; RGB_CHANNELS],
    pub metrics: ChartCalibrationMetrics,
    pub patches: Vec<ChartCalibratedPatchRecord>,
}

const fn u64_low_u32(val: u64) -> u32 {
    let [b0, b1, b2, b3, ..] = val.to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

fn f64_to_f32_checked(value: f64) -> Result<f32, String> {
    if !value.is_finite() {
        return Err("Non-finite matrix coefficient during least-squares fit".to_string());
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
        return Err("Matrix coefficient overflowed finite f32 range".to_string());
    }
    let packed = sign | (exp32 << IEEE_F32_EXP_SHIFT) | mant23;
    if (packed & IEEE_F32_INF_BITS) == IEEE_F32_INF_BITS {
        return Err("Matrix coefficient rounded to non-finite f32".to_string());
    }
    Ok(f32::from_bits(packed))
}

fn solve_3x3_system(
    mut a: [[f64; RGB_CHANNELS]; RGB_CHANNELS],
    mut b: [f64; RGB_CHANNELS],
) -> Result<[f64; RGB_CHANNELS], String> {
    for col in 0..RGB_CHANNELS {
        let mut pivot = col;
        let mut best = a[col][col].abs();
        for (row, a_row) in a.iter().enumerate().skip(col + 1) {
            let cand = a_row[col].abs();
            if cand > best {
                best = cand;
                pivot = row;
            }
        }
        if !best.is_finite() || best <= PIVOT_EPS_F64 {
            return Err("Degenerate 3x3 least-squares normal equations".to_string());
        }
        if pivot != col {
            a.swap(col, pivot);
            b.swap(col, pivot);
        }
        let inv_piv = 1.0 / a[col][col];
        for row in (col + 1)..RGB_CHANNELS {
            let factor = a[row][col] * inv_piv;
            for k in col..RGB_CHANNELS {
                a[row][k] -= factor * a[col][k];
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = [0.0_f64; RGB_CHANNELS];
    for row in (0..RGB_CHANNELS).rev() {
        let mut sum = b[row];
        for k in (row + 1)..RGB_CHANNELS {
            sum -= a[row][k] * x[k];
        }
        let val = sum / a[row][row];
        if !val.is_finite() {
            return Err("Non-finite 3x3 least-squares solution".to_string());
        }
        x[row] = val;
    }
    Ok(x)
}

/// Fits a regularized least-squares `3×3` matrix `M` minimizing `sum ||M * observed_i - reference_i||^2`.
fn fit_least_squares_base_matrix(
    patches: &[ColorReferencePatch],
) -> Result<[[f32; RGB_CHANNELS]; RGB_CHANNELS], String> {
    let mut xtx = [[0.0_f64; RGB_CHANNELS]; RGB_CHANNELS];
    let mut xty = [[0.0_f64; RGB_CHANNELS]; RGB_CHANNELS];
    for patch in patches {
        let x = patch.camera_rgb.map(f64::from);
        let y = patch.target_rec2020.map(f64::from);
        for i in 0..RGB_CHANNELS {
            for j in 0..RGB_CHANNELS {
                xtx[i][j] += x[i] * x[j];
                xty[j][i] += x[i] * y[j];
            }
        }
    }
    for (diag_idx, row) in xtx.iter_mut().enumerate() {
        row[diag_idx] += MATRIX_RIDGE_EPS_F64;
    }
    let mut mat = IDENTITY_MAT3;
    for (out_ch, mat_row) in mat.iter_mut().enumerate() {
        let solved = solve_3x3_system(xtx, xty[out_ch])?;
        for col in 0..RGB_CHANNELS {
            mat_row[col] = f64_to_f32_checked(solved[col])?;
        }
    }
    Ok(mat)
}

#[inline]
fn eval_mat3(
    m: &[[f32; RGB_CHANNELS]; RGB_CHANNELS],
    x: [f32; RGB_CHANNELS],
) -> [f32; RGB_CHANNELS] {
    [
        m[0][0] * x[0] + m[0][1] * x[1] + m[0][2] * x[2],
        m[1][0] * x[0] + m[1][1] * x[1] + m[1][2] * x[2],
        m[2][0] * x[0] + m[2][1] * x[1] + m[2][2] * x[2],
    ]
}

fn evaluate_scale_invariance_max_error(
    cal: &SpectralRbfCalibration,
    patches: &[ColorReferencePatch],
) -> f64 {
    let mut max_err = 0.0_f64;
    for patch in patches {
        let x = patch.camera_rgb;
        let sum = x[0] + x[1] + x[2];
        if !sum.is_finite() || sum <= SCALE_CHECK_MIN_SUM {
            continue;
        }
        let base_out = cal.eval_rgb(x);
        for &alpha in &SCALE_CHECK_FACTORS {
            let scaled_in = [x[0] * alpha, x[1] * alpha, x[2] * alpha];
            let scaled_out = cal.eval_rgb(scaled_in);
            let inv_alpha = 1.0_f64 / f64::from(alpha);
            for ch in 0..RGB_CHANNELS {
                let err = (f64::from(scaled_out[ch]) * inv_alpha - f64::from(base_out[ch])).abs();
                if err > max_err {
                    max_err = err;
                }
            }
        }
    }
    max_err
}

fn mat3_det_f64(mat: &[[f32; RGB_CHANNELS]; RGB_CHANNELS]) -> f64 {
    let m00 = f64::from(mat[0][0]);
    let m01 = f64::from(mat[0][1]);
    let m02 = f64::from(mat[0][2]);
    let m10 = f64::from(mat[1][0]);
    let m11 = f64::from(mat[1][1]);
    let m12 = f64::from(mat[1][2]);
    let m20 = f64::from(mat[2][0]);
    let m21 = f64::from(mat[2][1]);
    let m22 = f64::from(mat[2][2]);
    m00 * (m11 * m22 - m12 * m21) - m01 * (m10 * m22 - m12 * m20) + m02 * (m10 * m21 - m11 * m20)
}

fn validate_and_extract_patches(
    patches: &[ChartPatchInput],
) -> Result<Vec<ColorReferencePatch>, String> {
    if !(MIN_CALIBRATION_PATCHES..=MAX_SPECTRAL_RBF_PATCHES).contains(&patches.len()) {
        return Err(format!(
            "Calibration chart patch count {} outside {MIN_CALIBRATION_PATCHES}..={MAX_SPECTRAL_RBF_PATCHES} (at least {MIN_CALIBRATION_PATCHES} non-black patches are required)",
            patches.len()
        ));
    }
    let mut ref_patches = Vec::with_capacity(patches.len());
    for (idx, patch) in patches.iter().enumerate() {
        if !patch.observed.iter().all(|v| v.is_finite())
            || !patch.reference.iter().all(|v| v.is_finite())
        {
            return Err(format!("Patch {idx} contains non-finite RGB coordinates"));
        }
        if patch.observed.iter().any(|&v| v < 0.0) || patch.reference.iter().any(|&v| v < 0.0) {
            return Err(format!(
                "Patch {idx} contains negative RGB channel values (observed={:?}, reference={:?})",
                patch.observed, patch.reference
            ));
        }
        let obs_sum = patch.observed[0] + patch.observed[1] + patch.observed[2];
        let ref_sum = patch.reference[0] + patch.reference[1] + patch.reference[2];
        if obs_sum <= MIN_PATCH_CHANNEL_SUM || ref_sum <= MIN_PATCH_CHANNEL_SUM {
            return Err(format!(
                "Patch {idx} has zero or near-black RGB energy (observed_sum={obs_sum:.2e}, reference_sum={ref_sum:.2e})"
            ));
        }
        ref_patches.push(ColorReferencePatch {
            camera_rgb: patch.observed,
            target_rec2020: patch.reference,
        });
    }
    Ok(ref_patches)
}

/// Fits an exposure-invariant 2D chromaticity [`SpectralRbfCalibration`] from a strongly-typed
/// [`ChartCalibrationInputFile`] and returns the complete evaluated [`ChartCalibrationProfileDocument`].
///
/// # Errors
///
/// Returns a descriptive error string when `ridge_lambda`, patch count, matrix entries, or patch
/// tristimulus values are invalid.
pub fn calibrate_chart_document(
    input: &ChartCalibrationInputFile,
    ridge_lambda: f64,
) -> Result<ChartCalibrationProfileDocument, String> {
    if !ridge_lambda.is_finite() || ridge_lambda <= 0.0 {
        return Err(format!(
            "--lambda must be finite and > 0.0, got {ridge_lambda}"
        ));
    }
    let ref_patches = validate_and_extract_patches(&input.patches)?;
    let base_matrix = match input.base_matrix {
        Some(mat) => {
            if !mat.iter().all(|row| row.iter().all(|v| v.is_finite())) {
                return Err("Provided base_matrix contains non-finite entries".to_string());
            }
            mat
        }
        None => fit_least_squares_base_matrix(&ref_patches)?,
    };
    let det = mat3_det_f64(&base_matrix);
    if !det.is_finite() || det.abs() <= MIN_MAT3_ABS_DET_F64 {
        return Err(format!(
            "Degenerate 3x3 calibration base matrix (det={det:.3e}); provide >= {MIN_CALIBRATION_PATCHES} linearly independent color patches"
        ));
    }

    let calibration =
        SpectralRbfCalibration::fit_with_base_matrix(base_matrix, &ref_patches, ridge_lambda)
            .map_err(|err| format!("Spectral RBF fit failed: {}", sanitize_error(err)))?;

    let mut mat_sq_sum = 0.0_f64;
    let mut mat_max_err = 0.0_f64;
    let mut rbf_sq_sum = 0.0_f64;
    let mut rbf_max_err = 0.0_f64;
    let mut records = Vec::with_capacity(input.patches.len());

    for patch in &input.patches {
        let mat_pred = eval_mat3(&base_matrix, patch.observed);
        let rbf_pred = calibration.eval_rgb(patch.observed);
        for ch in 0..RGB_CHANNELS {
            let ref_v = f64::from(patch.reference[ch]);
            let mat_err = (f64::from(mat_pred[ch]) - ref_v).abs();
            let rbf_err = (f64::from(rbf_pred[ch]) - ref_v).abs();
            mat_sq_sum += mat_err * mat_err;
            rbf_sq_sum += rbf_err * rbf_err;
            if mat_err > mat_max_err {
                mat_max_err = mat_err;
            }
            if rbf_err > rbf_max_err {
                rbf_max_err = rbf_err;
            }
        }
        records.push(ChartCalibratedPatchRecord {
            name: patch.name.clone(),
            observed: patch.observed,
            reference: patch.reference,
            matrix_predicted: mat_pred,
            rbf_predicted: rbf_pred,
        });
    }

    let sample_count = u32::try_from(input.patches.len() * RGB_CHANNELS).unwrap_or(1);
    let denom = f64::from(sample_count);
    let matrix_rms_error = (mat_sq_sum / denom).sqrt();
    let rbf_rms_error = (rbf_sq_sum / denom).sqrt();
    let rms_improvement_ratio = if rbf_rms_error > PIVOT_EPS_F64 {
        matrix_rms_error / rbf_rms_error
    } else if matrix_rms_error > PIVOT_EPS_F64 {
        matrix_rms_error / PIVOT_EPS_F64
    } else {
        1.0
    };
    let scale_invariance_max_error =
        evaluate_scale_invariance_max_error(&calibration, &ref_patches);

    Ok(ChartCalibrationProfileDocument {
        format: SPECTRAL_RBF_FORMAT_VERSION.to_string(),
        camera_name: input.camera_name.clone(),
        ridge_lambda,
        patch_count: input.patches.len(),
        base_matrix,
        metrics: ChartCalibrationMetrics {
            matrix_rms_error,
            matrix_max_error: mat_max_err,
            rbf_rms_error,
            rbf_max_error: rbf_max_err,
            rms_improvement_ratio,
            scale_invariance_max_error,
        },
        patches: records,
    })
}

fn write_json_output(path: &Path, json: &str) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "Failed to create output directory '{}': {}",
                parent.display(),
                sanitize_error(err)
            )
        })?;
    }
    fs::write(path, json.as_bytes()).map_err(|err| {
        format!(
            "Failed to write calibration output '{}': {}",
            path.display(),
            sanitize_error(err)
        )
    })
}

/// CLI entrypoint for `filmic calibrate-chart`.
///
/// # Errors
///
/// Returns a descriptive error string when the input JSON is missing/malformed, fitting fails,
/// or writing the output JSON fails.
pub fn execute_calibrate_chart(args: &CalibrateChartArgs, as_json: bool) -> Result<(), String> {
    let input_path = resolve_single_input_target(
        args.input.clone(),
        args.input_flag.clone(),
        None,
        "calibrate-chart",
    )?;
    let raw_text = fs::read_to_string(&input_path).map_err(|err| {
        format!(
            "Failed to read chart patches JSON '{}': {}",
            input_path.display(),
            sanitize_error(err)
        )
    })?;
    let parsed: ChartCalibrationInputFile = serde_json::from_str(&raw_text).map_err(|err| {
        format!(
            "Invalid chart calibration JSON '{}': {}",
            input_path.display(),
            sanitize_error(err)
        )
    })?;
    let ridge_lambda = args.lambda.unwrap_or(DEFAULT_RBF_RIDGE_LAMBDA);
    let doc = calibrate_chart_document(&parsed, ridge_lambda)?;
    let pretty_json = serde_json::to_string_pretty(&doc)
        .map_err(|err| format!("Failed to serialize calibration JSON: {err}"))?;

    if let Some(ref out_path) = args.output {
        write_json_output(out_path, &pretty_json)?;
    }

    if as_json {
        println!("{pretty_json}");
    } else {
        println!("{}", crate::constants::BOX_DIVIDER);
        println!(
            "Filmic Spectral RBF Camera Calibration ({} patches, λ = {:.2e})",
            doc.patch_count, doc.ridge_lambda
        );
        println!("{}", crate::constants::BOX_DIVIDER);
        println!(
            "3x3 Matrix Baseline : RMS = {:.6}, Max = {:.6}",
            doc.metrics.matrix_rms_error, doc.metrics.matrix_max_error
        );
        println!(
            "2D Chromaticity RBF : RMS = {:.6}, Max = {:.6} ({:.2}x improvement)",
            doc.metrics.rbf_rms_error, doc.metrics.rbf_max_error, doc.metrics.rms_improvement_ratio
        );
        println!(
            "Scale Invariance    : Max |f(αx)/α - f(x)| = {:.2e}",
            doc.metrics.scale_invariance_max_error
        );
        if let Some(ref out_path) = args.output {
            println!("Output Profile      : {}", out_path.display());
        }
        println!("{}", crate::constants::BOX_DIVIDER);
    }
    Ok(())
}
