//! CPU-side verification of Gaussian blur kernel math.
//!
//! The GPU shader applies a separable Gaussian blur using a half-kernel
//! approach. These tests verify the mathematical properties that the shader
//! relies on — no GPU or Vulkan instance required.

const NORMALIZATION_TOLERANCE: f32 = 1e-6;

/// Compute a normalized half-kernel for a 1-D Gaussian with given `sigma` and
/// `radius`. Returns `radius + 1` weights where index 0 is the center tap.
///
/// The full kernel is symmetric, so the total sum is:
///   `weights[0] + 2 * sum(weights[1..])`.
fn gaussian_half_kernel(sigma: f32, radius: usize) -> Vec<f32> {
    assert!(sigma > 0.0, "sigma must be positive");
    let two_sigma_sq = 2.0 * sigma * sigma;

    let mut weights: Vec<f32> = (0..=radius)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let dist_sq = (i * i) as f32;
            (-dist_sq / two_sigma_sq).exp()
        })
        .collect();

    // Normalize so the full (symmetric) kernel sums to 1.0.
    let total: f32 = weights[0] + 2.0 * weights[1..].iter().sum::<f32>();
    for w in &mut weights {
        *w /= total;
    }
    weights
}

/// Reconstruct the full symmetric kernel sum from a half-kernel.
fn full_kernel_sum(half: &[f32]) -> f32 {
    half[0] + 2.0 * half[1..].iter().sum::<f32>()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn test_blur_kernel_weights_sum_to_one() {
    // Several (sigma, radius) combinations used in different shader variants.
    let cases: &[(f32, usize)] = &[(1.0, 3), (2.0, 4), (3.5, 7), (0.5, 2)];

    for &(sigma, radius) in cases {
        let kernel = gaussian_half_kernel(sigma, radius);
        let total = full_kernel_sum(&kernel);
        assert!(
            (total - 1.0).abs() < NORMALIZATION_TOLERANCE,
            "Kernel weights must sum to 1.0 for sigma={sigma}, radius={radius}; got {total}",
        );
    }
}

#[test]
fn test_blur_kernel_monotonically_decreasing() {
    let kernel = gaussian_half_kernel(2.0, 6);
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
    let kernel = gaussian_half_kernel(1.5, 4);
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
    // Convolve a delta spike (impulse) with the full kernel and verify the
    // output is perfectly symmetric around the spike position.
    let sigma = 2.0;
    let radius = 4;
    let half = gaussian_half_kernel(sigma, radius);

    // Build a signal with a single impulse in the middle.
    let signal_len = 2 * radius + 1 + 2 * radius; // enough room
    let center = signal_len / 2;
    let mut signal = vec![0.0f32; signal_len];
    signal[center] = 1.0;

    // Convolve (1-D, separable style: half-kernel both directions).
    let mut output = vec![0.0f32; signal_len];
    for i in radius..signal_len - radius {
        let mut acc = signal[i] * half[0];
        for k in 1..=radius {
            acc += signal[i - k] * half[k];
            acc += signal[i + k] * half[k];
        }
        output[i] = acc;
    }

    // Check symmetry around the impulse center.
    for d in 1..=radius {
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
    // A very small sigma should place almost all weight on the center tap.
    let kernel = gaussian_half_kernel(0.3, 3);
    assert!(
        kernel[0] > 0.9,
        "Narrow sigma should concentrate weight at center: w[0]={}",
        kernel[0],
    );
}
