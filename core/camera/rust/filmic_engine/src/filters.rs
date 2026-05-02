use rayon::prelude::*;

pub fn apply_linear_phase_fir_horizontal(
    src: &[f32],
    dst: &mut [f32],
    width: usize,
    height: usize,
    half_kernel: &[f32],
) {
    assert_eq!(dst.len(), width * height);
    assert_eq!(src.len(), width * height);
    let kernel_radius = half_kernel.len() - 1;
    let stride = width;

    dst.par_chunks_exact_mut(stride)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..width {
                let mut sum = src[y * stride + x] * half_kernel[0];
                for k in 1..=kernel_radius {
                    let nx1 = (x as i32 - k as i32).clamp(0, width as i32 - 1) as usize;
                    let nx2 = (x as i32 + k as i32).clamp(0, width as i32 - 1) as usize;
                    sum += (src[y * stride + nx1] + src[y * stride + nx2]) * half_kernel[k];
                }
                row[x] = sum;
            }
        });
}

pub fn apply_linear_phase_fir_vertical(
    src: &[f32],
    dst: &mut [f32],
    width: usize,
    height: usize,
    half_kernel: &[f32],
) {
    assert_eq!(dst.len(), width * height);
    assert_eq!(src.len(), width * height);
    let kernel_radius = half_kernel.len() - 1;
    let stride = width;

    dst.par_chunks_exact_mut(stride)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..width {
                let mut sum = src[y * stride + x] * half_kernel[0];
                for k in 1..=kernel_radius {
                    let ny1 = (y as i32 - k as i32).clamp(0, height as i32 - 1) as usize;
                    let ny2 = (y as i32 + k as i32).clamp(0, height as i32 - 1) as usize;
                    sum += (src[ny1 * stride + x] + src[ny2 * stride + x]) * half_kernel[k];
                }
                row[x] = sum;
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_horizontal_fir() {
        let width = 5;
        let height = 1;
        let src = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        let mut dst = vec![0.0; width * height];
        // 3-tap box filter [1, 1, 1] / 3 -> half_kernel [1/3, 1/3]
        let half_kernel = vec![1.0 / 3.0, 1.0 / 3.0];

        apply_linear_phase_fir_horizontal(&src, &mut dst, width, height, &half_kernel);

        // Edge clamping expected
        // x=0: (1+1+2)/3 = 1.333
        // x=1: (1+2+3)/3 = 2.0
        // x=2: (2+3+4)/3 = 3.0
        // x=3: (3+4+5)/3 = 4.0
        // x=4: (4+5+5)/3 = 4.666

        assert!((dst[0] - 1.3333).abs() < 0.001);
        assert!((dst[1] - 2.0).abs() < 0.001);
        assert!((dst[2] - 3.0).abs() < 0.001);
        assert!((dst[3] - 4.0).abs() < 0.001);
        assert!((dst[4] - 4.6666).abs() < 0.001);
    }

    #[test]
    fn test_vertical_fir() {
        let width = 1;
        let height = 5;
        let src = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        let mut dst = vec![0.0; width * height];
        let half_kernel = vec![1.0 / 3.0, 1.0 / 3.0];

        apply_linear_phase_fir_vertical(&src, &mut dst, width, height, &half_kernel);

        assert!((dst[0] - 1.3333).abs() < 0.001);
        assert!((dst[1] - 2.0).abs() < 0.001);
        assert!((dst[2] - 3.0).abs() < 0.001);
        assert!((dst[3] - 4.0).abs() < 0.001);
        assert!((dst[4] - 4.6666).abs() < 0.001);
    }
}
