use rayon::prelude::*;

use super::{LUMA_B, LUMA_G, LUMA_R, LUMINANCE_MAX};
use crate::recipe::FilmRecipe;

const KERNEL_W1: f32 = 6.0 / 16.0;
const KERNEL_W2: f32 = 4.0 / 16.0;
const KERNEL_W3: f32 = 1.0 / 16.0;

const HALATION_THRESHOLD: f32 = 160.0;
const HALATION_SCALE: f32 = 0.7;
const WARM_TINT_G: f32 = 0.25;
const SIGMA_BASE: f32 = 20.0;
const SIGMA_SCALE: f32 = 40.0;
const SIGMA_MIN: f32 = 0.001;

pub fn apply_spatial_convolutions(
    rgb_data: &mut Vec<u8>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) {
    let width_usize = width as usize;
    let height_usize = height as usize;

    let luma_orig = compute_luminance(rgb_data, width_usize, height_usize);
    let luma_blur = apply_blur_passes(&luma_orig, width_usize, height_usize);

    apply_spatial_effects(
        rgb_data,
        &luma_orig,
        &luma_blur,
        width_usize,
        height_usize,
        recipe,
    );
}

fn compute_luminance(rgb_data: &[u8], width: usize, height: usize) -> Vec<f32> {
    let mut luma_orig = vec![0.0f32; width * height];
    luma_orig
        .par_chunks_mut(width)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, luma) in row.iter_mut().enumerate() {
                let idx = (y * width + x) * 3;
                let r = f32::from(rgb_data[idx]);
                let g = f32::from(rgb_data[idx + 1]);
                let b = f32::from(rgb_data[idx + 2]);

                *luma = LUMA_R * r + LUMA_G * g + LUMA_B * b;
            }
        });
    luma_orig
}

fn apply_blur_passes(luma_orig: &[f32], width: usize, height: usize) -> Vec<f32> {
    let half_kernel = [KERNEL_W1, KERNEL_W2, KERNEL_W3];

    let mut luma_horiz = vec![0.0f32; width * height];
    crate::filters::apply_linear_phase_fir_horizontal(
        luma_orig,
        &mut luma_horiz,
        width,
        height,
        &half_kernel,
    );

    let mut luma_blur = vec![0.0f32; width * height];
    crate::filters::apply_linear_phase_fir_vertical(
        &luma_horiz,
        &mut luma_blur,
        width,
        height,
        &half_kernel,
    );

    luma_blur
}

fn apply_spatial_effects(
    rgb_data: &mut Vec<u8>,
    luma_orig: &[f32],
    luma_blur: &[f32],
    width: usize,
    height: usize,
    recipe: &FilmRecipe,
) {
    let stride = width * 3;
    let mut spatial_data = rgb_data.clone();

    spatial_data
        .par_chunks_exact_mut(stride)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..width {
                let local_x = x * 3;
                let global_idx = y * stride + local_x;

                let mut c_r = f32::from(rgb_data[global_idx]);
                let mut c_g = f32::from(rgb_data[global_idx + 1]);
                let mut c_b = f32::from(rgb_data[global_idx + 2]);

                let luma_c = luma_orig[y * width + x];
                let luma_b = luma_blur[y * width + x];

                let amount = recipe.clarity + recipe.sharpening;
                if amount > 0.0 {
                    let detail = luma_c - luma_b;
                    let delta = amount * detail;
                    c_r += delta;
                    c_g += delta;
                    c_b += delta;
                }

                if recipe.halation_amount > 0.0 && luma_b > HALATION_THRESHOLD {
                    let bloom =
                        (luma_b - HALATION_THRESHOLD) * recipe.halation_amount * HALATION_SCALE;
                    c_r += bloom;
                    c_g += bloom * WARM_TINT_G;
                }

                if recipe.denoise_chroma > 0.0 || recipe.denoise_luma > 0.0 {
                    let luma = LUMA_R * c_r + LUMA_G * c_g + LUMA_B * c_b;
                    let luma_norm = luma / LUMINANCE_MAX;

                    let mut total_weight_c = 0.0;
                    let mut sum_r_c = 0.0;
                    let mut sum_g_c = 0.0;
                    let mut sum_b_c = 0.0;

                    let mut total_weight_l = 0.0;
                    let mut sum_l = 0.0;

                    let sigma_c = (SIGMA_BASE + SIGMA_SCALE * (1.0 - luma_norm))
                        * recipe.denoise_chroma.max(SIGMA_MIN);
                    let sigma_c2 = sigma_c * sigma_c;

                    let sigma_l = (SIGMA_BASE + SIGMA_SCALE * (1.0 - luma_norm))
                        * recipe.denoise_luma.max(SIGMA_MIN);
                    let sigma_l2 = sigma_l * sigma_l;

                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let nx = (x as i32 + dx).clamp(0, (width - 1) as i32) as usize;
                            let ny = (y as i32 + dy).clamp(0, (height - 1) as i32) as usize;
                            let n_idx = (ny * stride) + (nx * 3);

                            let n_r = f32::from(rgb_data[n_idx]);
                            let n_g = f32::from(rgb_data[n_idx + 1]);
                            let n_b = f32::from(rgb_data[n_idx + 2]);

                            let n_luma = luma_orig[ny * width + nx];

                            let dist2 = (dx * dx + dy * dy) as f32;
                            let spatial_weight = (-dist2 / 2.0).exp();

                            let diff = luma - n_luma;

                            if recipe.denoise_chroma > 0.0 {
                                let range_weight = (-diff * diff / (2.0 * sigma_c2)).exp();
                                let weight = spatial_weight * range_weight;
                                sum_r_c += n_r * weight;
                                sum_g_c += n_g * weight;
                                sum_b_c += n_b * weight;
                                total_weight_c += weight;
                            }

                            if recipe.denoise_luma > 0.0 {
                                let range_weight = (-diff * diff / (2.0 * sigma_l2)).exp();
                                let weight = spatial_weight * range_weight;
                                sum_l += n_luma * weight;
                                total_weight_l += weight;
                            }
                        }
                    }

                    let mut final_r = c_r;
                    let mut final_g = c_g;
                    let mut final_b = c_b;

                    if recipe.denoise_chroma > 0.0 {
                        let smooth_r = sum_r_c / total_weight_c;
                        let smooth_g = sum_g_c / total_weight_c;
                        let smooth_b = sum_b_c / total_weight_c;
                        let smooth_luma = LUMA_R * smooth_r + LUMA_G * smooth_g + LUMA_B * smooth_b;
                        let luma_diff = luma - smooth_luma;
                        final_r = smooth_r + luma_diff;
                        final_g = smooth_g + luma_diff;
                        final_b = smooth_b + luma_diff;
                    }

                    if recipe.denoise_luma > 0.0 {
                        let smooth_l = sum_l / total_weight_l;
                        let current_luma = LUMA_R * final_r + LUMA_G * final_g + LUMA_B * final_b;
                        if current_luma > 0.0 {
                            let ratio = smooth_l / current_luma;
                            final_r *= ratio;
                            final_g *= ratio;
                            final_b *= ratio;
                        } else {
                            final_r = smooth_l;
                            final_g = smooth_l;
                            final_b = smooth_l;
                        }
                    }

                    c_r = final_r;
                    c_g = final_g;
                    c_b = final_b;
                }

                row[local_x] = c_r.clamp(0.0, 255.0) as u8;
                row[local_x + 1] = c_g.clamp(0.0, 255.0) as u8;
                row[local_x + 2] = c_b.clamp(0.0, 255.0) as u8;
            }
        });

    *rgb_data = spatial_data;
}
