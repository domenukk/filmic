//! CPU-side verification of Gaussian blur kernel math.
//!
//! The GPU shader applies a separable Gaussian blur using a half-kernel
//! approach. These tests verify the mathematical properties that the shader
//! relies on — no GPU or Vulkan instance required.

const NORMALIZATION_TOLERANCE: f32 = 1e-6;
const SYMMETRIC_TAIL_FACTOR: f32 = 2.0;
const UNIT_SUM: f32 = 1.0;
const BLUR_CASES: &[(f32, u16)] = &[(1.0, 3), (2.0, 4), (3.5, 7), (0.5, 2)];
const MONOTONIC_SIGMA: f32 = 2.0;
const MONOTONIC_RADIUS: u16 = 6;
const CENTER_TAP_SIGMA: f32 = 1.5;
const CENTER_TAP_RADIUS: u16 = 4;
const CONV_SIGMA: f32 = 2.0;
const CONV_RADIUS_U16: u16 = 4;
const CONV_RADIUS: usize = 4;
const CONV_MARGIN_FACTOR: usize = 2;
const NARROW_SIGMA: f32 = 0.3;
const NARROW_RADIUS: u16 = 3;
const NARROW_CENTER_MIN_WEIGHT: f32 = 0.9;

/// Compute a normalized half-kernel for a 1-D Gaussian with given `sigma` and
/// `radius`. Returns `radius + 1` weights where index 0 is the center tap.
///
/// The full kernel is symmetric, so the total sum is:
///   `weights[0] + 2 * sum(weights[1..])`.
fn gaussian_half_kernel(sigma: f32, radius: u16) -> Vec<f32> {
    assert!(sigma > 0.0, "sigma must be positive");
    let two_sigma_sq = SYMMETRIC_TAIL_FACTOR * sigma * sigma;

    let mut weights: Vec<f32> = (0..=radius)
        .map(|i| {
            let dist_sq = f32::from(i * i);
            (-dist_sq / two_sigma_sq).exp()
        })
        .collect();

    let total: f32 = weights[0] + SYMMETRIC_TAIL_FACTOR * weights[1..].iter().sum::<f32>();
    for w in &mut weights {
        *w /= total;
    }
    weights
}

/// Reconstruct the full symmetric kernel sum from a half-kernel.
fn full_kernel_sum(half: &[f32]) -> f32 {
    half[0] + SYMMETRIC_TAIL_FACTOR * half[1..].iter().sum::<f32>()
}

#[test]
fn test_blur_kernel_weights_sum_to_one() {
    for &(sigma, radius) in BLUR_CASES {
        let kernel = gaussian_half_kernel(sigma, radius);
        let total = full_kernel_sum(&kernel);
        assert!(
            (total - UNIT_SUM).abs() < NORMALIZATION_TOLERANCE,
            "Kernel weights must sum to 1.0 for sigma={sigma}, radius={radius}; got {total}",
        );
    }
}

#[test]
fn test_blur_kernel_monotonically_decreasing() {
    let kernel = gaussian_half_kernel(MONOTONIC_SIGMA, MONOTONIC_RADIUS);
    for i in 1..kernel.len() {
        assert!(
            kernel[i] <= kernel[i - 1],
            "Weights must decrease from center: w[{}]={} > w[{}]={}",
            i,
            kernel[i],
            i - 1,
            kernel[i - 1],
        );
    }
}

#[test]
fn test_blur_kernel_center_tap_is_largest() {
    let kernel = gaussian_half_kernel(CENTER_TAP_SIGMA, CENTER_TAP_RADIUS);
    for (i, &w) in kernel.iter().enumerate().skip(1) {
        assert!(
            w < kernel[0],
            "Center tap must be largest: w[0]={} but w[{i}]={w}",
            kernel[0],
        );
    }
}

#[test]
fn test_blur_kernel_symmetry_via_convolution() {
    let half = gaussian_half_kernel(CONV_SIGMA, CONV_RADIUS_U16);

    let signal_len = CONV_MARGIN_FACTOR * CONV_RADIUS + 1 + CONV_MARGIN_FACTOR * CONV_RADIUS;
    let center = signal_len / CONV_MARGIN_FACTOR;
    let mut signal = vec![0.0f32; signal_len];
    signal[center] = UNIT_SUM;

    let mut output = vec![0.0f32; signal_len];
    for i in CONV_RADIUS..signal_len - CONV_RADIUS {
        let mut acc = signal[i] * half[0];
        for k in 1..=CONV_RADIUS {
            acc += signal[i - k] * half[k];
            acc += signal[i + k] * half[k];
        }
        output[i] = acc;
    }

    for d in 1..=CONV_RADIUS {
        let left = output[center - d];
        let right = output[center + d];
        assert!(
            (left - right).abs() < NORMALIZATION_TOLERANCE,
            "Convolution result must be symmetric: output[center-{d}]={left} != output[center+{d}]={right}",
        );
    }
}

#[test]
fn test_blur_kernel_narrow_sigma_concentrates_weight() {
    let kernel = gaussian_half_kernel(NARROW_SIGMA, NARROW_RADIUS);
    assert!(
        kernel[0] > NARROW_CENTER_MIN_WEIGHT,
        "Narrow sigma should concentrate weight at center: w[0]={}",
        kernel[0],
    );
}
