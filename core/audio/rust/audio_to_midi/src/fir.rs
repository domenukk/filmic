pub fn apply_linear_phase_fir(
    src: &[f32],
    half_kernel: &[f32],
) -> Vec<f32> {
    let n = src.len();
    let kernel_radius = half_kernel.len() - 1;
    let mut dst = vec![0.0; n];

    for i in 0..n {
        let mut sum = src[i] * half_kernel[0];
        for (k, &coeff) in half_kernel.iter().enumerate().skip(1) {
            let idx1 = (i as i32 - k as i32).clamp(0, n as i32 - 1) as usize;
            let idx2 = (i as i32 + k as i32).clamp(0, n as i32 - 1) as usize;
            sum += (src[idx1] + src[idx2]) * coeff;
        }
        dst[i] = sum;
    }
    dst
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fir_filter() {
        let src = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        // 3-tap box filter [1, 1, 1] / 3 -> half_kernel [1/3, 1/3]
        let half_kernel = vec![1.0 / 3.0, 1.0 / 3.0];

        let dst = apply_linear_phase_fir(&src, &half_kernel);

        // Edge clamping expected
        // i=0: (1+1+2)/3 = 1.333
        // i=1: (1+2+3)/3 = 2.0
        // i=2: (2+3+4)/3 = 3.0
        // i=3: (3+4+5)/3 = 4.0
        // i=4: (4+5+5)/3 = 4.666

        assert!((dst[0] - 1.3333).abs() < 0.001);
        assert!((dst[1] - 2.0).abs() < 0.001);
        assert!((dst[2] - 3.0).abs() < 0.001);
        assert!((dst[3] - 4.0).abs() < 0.001);
        assert!((dst[4] - 4.6666).abs() < 0.001);
    }
}
