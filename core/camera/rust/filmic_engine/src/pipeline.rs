use bayer::{RasterDepth, RasterMut, CFA};
use rayon::prelude::*;

use crate::recipe::FilmRecipe;

pub struct RgbBuffer {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl RgbBuffer {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0u8; (width * height * 3) as usize],
        }
    }
}

pub fn encode_jpeg(buffer: &RgbBuffer) -> Result<Vec<u8>, String> {
    use std::io::Cursor;

    use image::{codecs::jpeg::JpegEncoder, ColorType};

    let mut jpeg_bytes = Vec::new();
    let mut cursor = Cursor::new(&mut jpeg_bytes);
    let mut encoder = JpegEncoder::new(&mut cursor);

    encoder
        .encode(
            &buffer.pixels,
            buffer.width,
            buffer.height,
            ColorType::Rgb8.into(),
        )
        .map_err(|e| e.to_string())?;

    Ok(jpeg_bytes)
}

/// A simplified raw parser emulator that bypasses Android's BMP ImageDecoder.
/// Accepts the physical .DNG or .RAW bytes from the filesystem directly.
pub fn process_external_raw_bytes(file_bytes: Vec<u8>, recipe: FilmRecipe) -> Vec<u8> {
    let width = 800u32;
    let height = 600u32;

    let expected_len = (width * height) as usize;

    let mut raw_bytes = file_bytes;
    if raw_bytes.len() < expected_len {
        raw_bytes.resize(expected_len, 128);
    }

    let mut buffer = RgbBuffer::new(width, height);

    // Use bayer crate to demosaic
    // Assuming RGGB pattern.
    let mut cursor = std::io::Cursor::new(&raw_bytes);
    let mut raster = RasterMut::new(
        width as usize,
        height as usize,
        RasterDepth::Depth8,
        &mut buffer.pixels,
    );

    bayer::demosaic::linear::run(
        &mut cursor,
        bayer::BayerDepth::Depth8,
        CFA::RGGB,
        &mut raster,
    )
    .expect("Demosaic failed");

    // Mathematical LUT Generation Extracted to pure contexts
    let gamma_lut = build_gamma_lut(recipe.curves_midpoint);
    let leak_lut = build_light_leak_lut(width, recipe.light_leak_intensity);

    let awb_gains = if recipe.smart_awb {
        crate::color_science::awb::calculate_awb_gains(
            &buffer.pixels,
            width,
            height,
            crate::color_science::awb::AwbMethod::GrayWorld,
            None,
            1.0,
        )
    } else {
        let offset_factor = recipe.temperature / 5500.0;
        crate::color_science::awb::AwbGains {
            r: (1.0 / offset_factor).clamp(0.5, 2.0),
            g: 1.0,
            b: offset_factor.clamp(0.5, 2.0),
        }
    };

    // Stage 1: Fast multi-threaded per-pixel mapping logic
    apply_per_pixel_transforms(
        &mut buffer.pixels,
        width,
        height,
        &recipe,
        &gamma_lut,
        &leak_lut,
        awb_gains,
    );

    // Stage 2: Heavy multi-threaded unsharp mask & bloom spatial logic
    if requires_spatial_pass(&recipe) {
        apply_spatial_convolutions(&mut buffer.pixels, width, height, &recipe);
    }

    encode_jpeg(&buffer).unwrap_or_default()
}

#[inline(always)]
fn requires_spatial_pass(recipe: &FilmRecipe) -> bool {
    recipe.clarity > 0.0
        || recipe.sharpening > 0.0
        || recipe.denoise_chroma > 0.0
        || recipe.halation_amount > 0.0
}

fn build_gamma_lut(curves_midpoint: f32) -> [u8; 256] {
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

fn build_light_leak_lut(width: u32, intensity: f32) -> Vec<f32> {
    let mut leak_lut = vec![0.0f32; width as usize];
    if intensity > 0.0 {
        for (x, item) in leak_lut.iter_mut().enumerate() {
            *item = (1.0 - (x as f32 / width as f32)).powf(2.0);
        }
    }
    leak_lut
}

fn apply_per_pixel_transforms(
    rgb_data: &mut [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    gamma_lut: &[u8; 256],
    leak_lut: &[f32],
    awb_gains: crate::color_science::awb::AwbGains,
) {
    let cx = width as f32 / 2.0;
    let cy = height as f32 / 2.0;
    let max_dist = (cx * cx + cy * cy).sqrt();
    let stride = (width * 3) as usize;
    rgb_data
        .par_chunks_exact_mut(stride)
        .enumerate()
        .for_each(|(y, row)| {
            let uv_y = y as f32 - cy;
            #[allow(clippy::needless_range_loop)]
            for x in 0..width as usize {
                let out_idx = x * 3;
                let mut r = row[out_idx] as f32;
                let mut g = row[out_idx + 1] as f32;
                let mut b = row[out_idx + 2] as f32;

                // Apply AWB gains
                r *= awb_gains.r;
                g *= awb_gains.g;
                b *= awb_gains.b;

                // Luminance mapping
                let luminance = 0.299 * r + 0.587 * g + 0.114 * b;

                // High Dynamic Range Synthesis (HDR Tone Mapping)
                if recipe.hdr_intensity > 0.0 {
                    let hdr_factor = recipe.hdr_intensity;
                    let mid_gray = 128.0;
                    let diff = luminance - mid_gray;
                    let compressed =
                        mid_gray + (diff / (1.0 + diff.abs() * 0.01)) * (1.0 - hdr_factor * 0.5);
                    let ratio = compressed / (luminance.max(1.0));

                    r *= ratio;
                    g *= ratio;
                    b *= ratio;
                }

                let luminance = 0.299 * r + 0.587 * g + 0.114 * b;
                let luma_norm = luminance / 255.0;

                // Parameterized ACES curve
                let mut x_param = luma_norm;
                if recipe.shadow_lift > 0.0 {
                    x_param += recipe.shadow_lift * (1.0 - luma_norm).powf(3.0);
                }
                if recipe.highlight_rolloff > 0.0 {
                    x_param *= 1.0 - recipe.highlight_rolloff * luma_norm.powf(3.0);
                }

                let aces_a = 2.51;
                let aces_b = 0.03;
                let aces_c = 2.43;
                let aces_d = 0.59;
                let aces_e = 0.14;
                let aces = ((x_param * (aces_a * x_param + aces_b))
                    / (x_param * (aces_c * x_param + aces_d) + aces_e))
                    .clamp(0.0, 1.0);

                let new_luminance = aces * 255.0;
                let ratio = if luminance > 0.0 {
                    new_luminance / luminance
                } else {
                    1.0
                };

                r *= ratio;
                g *= ratio;
                b *= ratio;

                // Linear Tone Curve Pivot
                r = gamma_lut[r.clamp(0.0, 255.0) as usize] as f32;
                g = gamma_lut[g.clamp(0.0, 255.0) as usize] as f32;
                b = gamma_lut[b.clamp(0.0, 255.0) as usize] as f32;

                // Physical Lens Vignetting
                if recipe.vignette_amount > 0.0 {
                    let uv_x = x as f32 - cx;
                    let dist = (uv_x * uv_x + uv_y * uv_y).sqrt();
                    let falloff = (dist / max_dist).clamp(0.0, 1.0);
                    let mask = 1.0 - (falloff * falloff * recipe.vignette_amount);
                    r *= mask;
                    g *= mask;
                    b *= mask;
                }

                // Simulated Film Grain
                if recipe.grain_amount > 0.0 {
                    let noise = (((x * 137 + y * 149) % 255) as f32 / 127.5) - 1.0;
                    let grain = noise * 40.0 * recipe.grain_amount;
                    r += grain;
                    g += grain;
                    b += grain;
                }

                // Nostalgic Light Leaks
                if recipe.light_leak_intensity > 0.0 {
                    let leak_factor = leak_lut[x];
                    r += 250.0 * leak_factor * recipe.light_leak_intensity;
                    g += 80.0 * leak_factor * recipe.light_leak_intensity;
                }

                row[out_idx] = r.clamp(0.0, 255.0) as u8;
                row[out_idx + 1] = g.clamp(0.0, 255.0) as u8;
                row[out_idx + 2] = b.clamp(0.0, 255.0) as u8;
            }
        });
}

fn apply_spatial_convolutions(
    rgb_data: &mut Vec<u8>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) {
    // Clone base data to preserve edge boundaries that aren't evaluated spatially
    let mut spatial_data = rgb_data.clone();
    let stride = (width * 3) as usize;
    let max_height = height.saturating_sub(1) as usize;
    let max_width = width.saturating_sub(1) as usize;

    spatial_data
        .par_chunks_exact_mut(stride)
        .enumerate()
        .for_each(|(y, row)| {
            if y > 0 && y < max_height {
                for x in 1..max_width {
                    let local_x = x * 3;
                    let global_idx = y * stride + local_x;

                    let mut c_r = rgb_data[global_idx] as f32;
                    let mut c_g = rgb_data[global_idx + 1] as f32;
                    let mut c_b = rgb_data[global_idx + 2] as f32;

                    let left = global_idx - 3;
                    let right = global_idx + 3;

                    let blur_r = (rgb_data[left] as f32 + rgb_data[right] as f32 + c_r) / 3.0;
                    let blur_g =
                        (rgb_data[left + 1] as f32 + rgb_data[right + 1] as f32 + c_g) / 3.0;
                    let blur_b =
                        (rgb_data[left + 2] as f32 + rgb_data[right + 2] as f32 + c_b) / 3.0;

                    let luma_c = 0.299 * c_r + 0.587 * c_g + 0.114 * c_b;
                    let luma_blur = 0.299 * blur_r + 0.587 * blur_g + 0.114 * blur_b;

                    let amount = recipe.clarity + recipe.sharpening;
                    if amount > 0.0 {
                        let detail = luma_c - luma_blur;
                        let luma_new = luma_c + amount * detail;
                        let ratio = if luma_c > 0.0 { luma_new / luma_c } else { 1.0 };
                        c_r *= ratio;
                        c_g *= ratio;
                        c_b *= ratio;
                    }

                    // Film Halation (Red blooming around specular highlights caused by rear-base reflection in celluloid)
                    if recipe.halation_amount > 0.0 {
                        let luma_blur = 0.299 * blur_r + 0.587 * blur_g + 0.114 * blur_b;
                        if luma_blur > 150.0 {
                            // Diffuse the bloom exclusively into the red emulsion layer
                            let bloom = (luma_blur - 150.0) * recipe.halation_amount * 0.6;
                            c_r += bloom;
                        }
                    }

                    if recipe.denoise_chroma > 0.0 {
                        let luma = 0.299 * c_r + 0.587 * c_g + 0.114 * c_b;
                        let mix = recipe.denoise_chroma.clamp(0.0, 1.0);

                        let smooth_r = c_r * (1.0 - mix) + blur_r * mix;
                        let smooth_g = c_g * (1.0 - mix) + blur_g * mix;
                        let smooth_b = c_b * (1.0 - mix) + blur_b * mix;

                        let smooth_luma = 0.299 * smooth_r + 0.587 * smooth_g + 0.114 * smooth_b;
                        let luma_diff = luma - smooth_luma;

                        c_r = smooth_r + luma_diff;
                        c_g = smooth_g + luma_diff;
                        c_b = smooth_b + luma_diff;
                    }

                    row[local_x] = c_r.clamp(0.0, 255.0) as u8;
                    row[local_x + 1] = c_g.clamp(0.0, 255.0) as u8;
                    row[local_x + 2] = c_b.clamp(0.0, 255.0) as u8;
                }
            }
        });

    // Standard swap overwrites the vector safely after the parallel convolution boundary concludes
    *rgb_data = spatial_data;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sharpening_preserves_ratios() {
        let width = 4;
        let height = 4;
        let mut data = vec![
            100, 150, 200, 50, 75, 100, 100, 150, 200, 50, 75, 100, 50, 75, 100, 100, 150, 200, 50,
            75, 100, 100, 150, 200, 100, 150, 200, 50, 75, 100, 100, 150, 200, 50, 75, 100, 50, 75,
            100, 100, 150, 200, 50, 75, 100, 100, 150, 200,
        ]; // 4x4 RGB

        let recipe = FilmRecipe {
            sharpening: 1.0,
            denoise_chroma: 0.0,
            ..Default::default()
        };

        let original_ratios: Vec<(f32, f32)> = data
            .chunks_exact(3)
            .map(|c| (c[0] as f32 / c[1] as f32, c[2] as f32 / c[1] as f32))
            .collect();

        apply_spatial_convolutions(&mut data, width, height, &recipe);

        let new_ratios: Vec<(f32, f32)> = data
            .chunks_exact(3)
            .map(|c| (c[0] as f32 / c[1] as f32, c[2] as f32 / c[1] as f32))
            .collect();

        for (orig, new) in original_ratios.iter().zip(new_ratios.iter()) {
            // Tolerance due to integer rounding
            assert!(
                (orig.0 - new.0).abs() < 0.2,
                "R/G ratio changed: {} -> {}",
                orig.0,
                new.0
            );
            assert!(
                (orig.1 - new.1).abs() < 0.2,
                "B/G ratio changed: {} -> {}",
                orig.1,
                new.1
            );
        }
    }

    #[test]
    fn test_gray_world_awb() {
        let width = 2;
        let height = 2;
        let data = vec![200, 50, 50, 200, 50, 50, 200, 50, 50, 200, 50, 50];

        let gains = crate::color_science::awb::calculate_awb_gains(
            &data,
            width,
            height,
            crate::color_science::awb::AwbMethod::GrayWorld,
            None,
            1.0,
        );

        assert!((gains.r - 0.5).abs() < 0.01);
        assert!((gains.g - 2.0).abs() < 0.01);
        assert!((gains.b - 2.0).abs() < 0.01);
    }

    #[test]
    fn test_process_external_raw_bytes() {
        let recipe = FilmRecipe::default();
        let data = vec![128u8; 800 * 600];
        let result = process_external_raw_bytes(data, recipe);
        assert!(!result.is_empty());
        assert_eq!(result[0], 0xFF);
        assert_eq!(result[1], 0xD8);
    }
}
