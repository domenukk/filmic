use rayon::prelude::*;

use super::{LUMA_B, LUMA_G, LUMA_R, LUMINANCE_MAX};
use crate::recipe::FilmRecipe;

const ACES_A: f32 = 2.51;
const ACES_B: f32 = 0.03;
const ACES_C: f32 = 2.43;
const ACES_D: f32 = 0.59;
const ACES_E: f32 = 0.14;

const CHROME_SAT: f32 = 0.7;
const CHROME_LUMA: f32 = 0.3;
const SHADOW_LIFT_POW: f32 = 3.0;
const CONTRAST_PIVOT: f32 = 128.0;
const GRAIN_PRNG_PRIME_1: usize = 137;
const GRAIN_PRNG_PRIME_2: usize = 149;
const GRAIN_PRNG_MOD: usize = 255;
const GRAIN_PRNG_NORM: f32 = 127.5;
const GRAIN_SCALE: f32 = 40.0;
const LEAK_R_INTENSITY: f32 = 250.0;
const LEAK_G_INTENSITY: f32 = 80.0;
const RGB_MAX: f32 = 255.0;

const MID_GRAY: f32 = 128.0;
const SHOULDER_START: f32 = 0.8;

#[derive(Debug)]
pub struct TransformContext<'a> {
    pub recipe: &'a FilmRecipe,
    pub gamma_lut: &'a [u8; 256],
    pub leak_lut: &'a [f32],
    pub awb_gains: crate::color_science::awb::AwbGains,
    pub width: u32,
    pub height: u32,
}

pub fn build_gamma_lut(curves_midpoint: f32) -> [u8; 256] {
    let mut lut = [0u8; 256];
    let curve = curves_midpoint * 2.0;
    if (curves_midpoint - 0.5).abs() > 0.01 {
        for (i, item) in lut.iter_mut().enumerate() {
            *item = (255.0 * (i as f32 / 255.0).powf(1.0 / curve)).clamp(0.0, 255.0) as u8;
        }
    } else {
        for (i, item) in lut.iter_mut().enumerate() {
            *item = i as u8;
        }
    }
    lut
}

pub fn build_light_leak_lut(width: u32, intensity: f32) -> Vec<f32> {
    let mut leak_lut = vec![0.0f32; width as usize];
    if intensity > 0.0 {
        for (x, item) in leak_lut.iter_mut().enumerate() {
            *item = (1.0 - (x as f32 / width as f32)).powf(2.0);
        }
    }
    leak_lut
}

pub fn apply_per_pixel_transforms(rgb_data: &mut [u8], ctx: TransformContext) {
    let cx = ctx.width as f32 / 2.0;
    let cy = ctx.height as f32 / 2.0;
    let max_dist = (cx * cx + cy * cy).sqrt();
    let stride = (ctx.width * 3) as usize;
    rgb_data
        .par_chunks_exact_mut(stride)
        .enumerate()
        .for_each(|(y, row)| {
            let uv_y = y as f32 - cy;
            for (x, pixel) in row.chunks_exact_mut(3).enumerate() {
                let mut r = f32::from(pixel[0]);
                let mut g = f32::from(pixel[1]);
                let mut b = f32::from(pixel[2]);
                // Apply Exposure Compensation
                if ctx.recipe.exposure_compensation.abs() > 0.01 {
                    let ev_mult = 2.0f32.powf(ctx.recipe.exposure_compensation);
                    r *= ev_mult;
                    g *= ev_mult;
                    b *= ev_mult;
                }

                // Apply AWB gains
                r *= ctx.awb_gains.r;
                g *= ctx.awb_gains.g;
                b *= ctx.awb_gains.b;

                // --- FILM STOCK SIMULATION & COLOR GRADING PROFILES ---
                match ctx.recipe.film_stock.to_lowercase().as_str() {
                    "chrome 64" => {
                        let luma = LUMA_R * r + LUMA_G * g + LUMA_B * b;

                        r = r * CHROME_SAT + luma * CHROME_LUMA;
                        g = g * CHROME_SAT + luma * CHROME_LUMA;
                        b = b * CHROME_SAT + luma * CHROME_LUMA;

                        let new_r = r * 1.02 + g * 0.02 - b * 0.04;
                        let new_g = -r * 0.02 + g * 1.04 - b * 0.02;
                        let new_b = -r * 0.05 - g * 0.05 + b * 1.10;
                        r = new_r;
                        g = new_g;
                        b = new_b;
                    }
                    "portra soft" | "portra 400" => {
                        let new_r = r * 1.05 + g * 0.01;
                        let new_g = r * 0.02 + g * 1.01 + b * 0.01;
                        let new_b = -r * 0.02 + g * 0.02 + b * 0.98;
                        r = new_r;
                        g = new_g;
                        b = new_b;
                    }
                    "m-monochrome" | "monochrome" | "b&w" => {
                        let luma = LUMA_R * r + LUMA_G * g + LUMA_B * b;
                        r = luma;
                        g = luma;
                        b = luma;
                    }
                    "velvia" | "fujifilm velvia" => {
                        let new_r = r * 1.08 - g * 0.04 - b * 0.04;
                        let new_g = -r * 0.05 + g * 1.15 - b * 0.05;
                        let new_b = -r * 0.05 - g * 0.05 + b * 1.12;
                        r = new_r;
                        g = new_g;
                        b = new_b;
                    }
                    "cinestill 800t" | "cinestill" => {
                        let new_r = r * 0.90 + b * 0.05;
                        let new_g = g * 0.95 + b * 0.05;
                        let new_b = r * 0.05 + g * 0.05 + b * 1.15;
                        r = new_r;
                        g = new_g;
                        b = new_b;
                    }
                    _ => {}
                }
                // ------------------------------------------------------

                // Luminance mapping
                let luminance = LUMA_R * r + LUMA_G * g + LUMA_B * b;

                if ctx.recipe.hdr_intensity > 0.0 {
                    let hdr_factor = ctx.recipe.hdr_intensity;
                    let diff = luminance - MID_GRAY;
                    let compressed =
                        MID_GRAY + (diff / (1.0 + diff.abs() * 0.01)) * (1.0 - hdr_factor * 0.5);
                    let ratio = compressed / (luminance.max(1.0));

                    r *= ratio;
                    g *= ratio;
                    b *= ratio;
                }

                let luminance = LUMA_R * r + LUMA_G * g + LUMA_B * b;
                let luma_norm = luminance / LUMINANCE_MAX;

                let mut x_param = luma_norm;
                if ctx.recipe.shadow_lift > 0.0 {
                    x_param += ctx.recipe.shadow_lift * (1.0 - luma_norm).powf(SHADOW_LIFT_POW);
                }
                if ctx.recipe.highlight_rolloff > 0.0 {
                    let rolloff = ctx.recipe.highlight_rolloff;
                    x_param /= 1.0 + rolloff * luma_norm.powf(2.0);
                }

                let mut aces = ((x_param * (ACES_A * x_param + ACES_B))
                    / (x_param * (ACES_C * x_param + ACES_D) + ACES_E))
                    .clamp(0.0, 1.0);

                if ctx.recipe.highlight_rolloff > 0.0 && aces > SHOULDER_START {
                    let excess = aces - SHOULDER_START;
                    let roll_off = 1.0 - (-excess * ctx.recipe.highlight_rolloff).exp();
                    aces = SHOULDER_START + roll_off * (1.0 - SHOULDER_START);
                }

                let new_luminance = aces * LUMINANCE_MAX;
                let ratio = if luminance > 0.0 {
                    new_luminance / luminance
                } else {
                    1.0
                };

                r *= ratio;
                g *= ratio;
                b *= ratio;

                // Contrast Adjustment
                if (ctx.recipe.contrast - 1.0).abs() > 0.01 {
                    r = (r - CONTRAST_PIVOT) * ctx.recipe.contrast + CONTRAST_PIVOT;
                    g = (g - CONTRAST_PIVOT) * ctx.recipe.contrast + CONTRAST_PIVOT;
                    b = (b - CONTRAST_PIVOT) * ctx.recipe.contrast + CONTRAST_PIVOT;
                }

                // Saturation Adjustment
                if (ctx.recipe.saturation - 1.0).abs() > 0.01 {
                    let final_luma = LUMA_R * r + LUMA_G * g + LUMA_B * b;
                    r = final_luma + (r - final_luma) * ctx.recipe.saturation;
                    g = final_luma + (g - final_luma) * ctx.recipe.saturation;
                    b = final_luma + (b - final_luma) * ctx.recipe.saturation;
                }

                // Linear Tone Curve Pivot
                r = f32::from(ctx.gamma_lut[r.clamp(0.0, 255.0) as usize]);
                g = f32::from(ctx.gamma_lut[g.clamp(0.0, 255.0) as usize]);
                b = f32::from(ctx.gamma_lut[b.clamp(0.0, 255.0) as usize]);

                // Physical Lens Vignetting
                if ctx.recipe.vignette_amount > 0.0 {
                    let uv_x = x as f32 - cx;
                    let dist = (uv_x * uv_x + uv_y * uv_y).sqrt();
                    let falloff = (dist / max_dist).clamp(0.0, 1.0);
                    let mask = 1.0 - (falloff * falloff * ctx.recipe.vignette_amount);
                    r *= mask;
                    g *= mask;
                    b *= mask;
                }

                // Simulated Film Grain
                if ctx.recipe.grain_amount > 0.0 {
                    let noise = (((x * GRAIN_PRNG_PRIME_1 + y * GRAIN_PRNG_PRIME_2)
                        % GRAIN_PRNG_MOD) as f32
                        / GRAIN_PRNG_NORM)
                        - 1.0;
                    let grain = noise * GRAIN_SCALE * ctx.recipe.grain_amount;
                    r += grain;
                    g += grain;
                    b += grain;
                }

                // Nostalgic Light Leaks
                if ctx.recipe.light_leak_intensity > 0.0 {
                    let leak_factor = ctx.leak_lut[x];
                    r += LEAK_R_INTENSITY * leak_factor * ctx.recipe.light_leak_intensity;
                    g += LEAK_G_INTENSITY * leak_factor * ctx.recipe.light_leak_intensity;
                }

                pixel[0] = r.clamp(0.0, RGB_MAX) as u8;
                pixel[1] = g.clamp(0.0, RGB_MAX) as u8;
                pixel[2] = b.clamp(0.0, RGB_MAX) as u8;
            }
        });
}
