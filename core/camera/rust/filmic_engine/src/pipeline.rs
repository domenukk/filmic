use crate::recipe::FilmRecipe;
use rayon::prelude::*;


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
    use image::codecs::jpeg::JpegEncoder;
    use image::ColorType;
    use std::io::Cursor;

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
    let expected_len = (width * height * 4) as usize;

    let mut raw_bytes = file_bytes;
    if raw_bytes.len() < expected_len {
        raw_bytes.resize(expected_len, 128); // Mock raw linear byte matrix
    }

    let mut buffer = RgbBuffer::new(width, height);

    // Mathematical LUT Generation Extracted to pure contexts
    let gamma_lut = build_gamma_lut(recipe.curves_midpoint);
    let leak_lut = build_light_leak_lut(width, recipe.light_leak_intensity);

    let awb_gains = if recipe.smart_awb {
        crate::color_science::awb::calculate_awb_gains(
            &raw_bytes,
            width,
            height,
            crate::color_science::awb::AwbMethod::GrayWorld,
            None,
            1.0,
        )
    } else {
        let offset_factor = recipe.temperature / 5500.0;
        crate::color_science::awb::AwbGains {
            r: (1.0f32 / offset_factor).clamp(0.5f32, 2.0f32),
            g: 1.0f32,
            b: offset_factor.clamp(0.5f32, 2.0f32),
        }
    };

    // Stage 1: Fast multi-threaded per-pixel mapping logic
    apply_per_pixel_transforms(
        &mut buffer.pixels,
        &raw_bytes,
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
    raw_bytes: &[u8],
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
                let in_idx = (y * width as usize + x) * 4;
                let mut r = raw_bytes[in_idx] as f32;
                let mut g = raw_bytes[in_idx + 1] as f32;
                let mut b = raw_bytes[in_idx + 2] as f32;

                // Apply AWB gains
                r *= awb_gains.r;
                g *= awb_gains.g;
                b *= awb_gains.b;

                // Luminance mapping
                let luminance = 0.299 * r + 0.587 * g + 0.114 * b;

                // High Dynamic Range Synthesis (HDR Tone Mapping)
                // Compress highs and compress lows based on the intensity scale
                if recipe.hdr_intensity > 0.0 {
                    let hdr_factor = recipe.hdr_intensity;
                    let mid_gray = 128.0;
                    let diff = luminance - mid_gray;
                    // Soft sigmoid contrast compression
                    let compressed =
                        mid_gray + (diff / (1.0 + diff.abs() * 0.01)) * (1.0 - hdr_factor * 0.5);
                    let ratio = compressed / (luminance.max(1.0));

                    r *= ratio;
                    g *= ratio;
                    b *= ratio;
                }

                let luminance = 0.299 * r + 0.587 * g + 0.114 * b;
                let luma_norm = luminance / 255.0; // Normalize to [0, 1]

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

                // Linear Tone Curve Pivot (LUT Cached 0-255 mapping)
                r = gamma_lut[r.clamp(0.0, 255.0) as usize] as f32;
                g = gamma_lut[g.clamp(0.0, 255.0) as usize] as f32;
                b = gamma_lut[b.clamp(0.0, 255.0) as usize] as f32;

                // Physical Lens Vignetting (Inverse Square Radiometer Masking)
                if recipe.vignette_amount > 0.0 {
                    let uv_x = x as f32 - cx;
                    let dist = (uv_x * uv_x + uv_y * uv_y).sqrt();
                    let falloff = (dist / max_dist).clamp(0.0, 1.0);

                    // Exponential light loss towards the edges
                    let mask = 1.0 - (falloff * falloff * recipe.vignette_amount);
                    r *= mask;
                    g *= mask;
                    b *= mask;
                }

                // Simulated Film Grain
                if recipe.grain_amount > 0.0 {
                    // Deterministic pseudo-random distribution mapped [-1.0, 1.0]
                    let noise = (((x * 137 + y * 149) % 255) as f32 / 127.5) - 1.0;
                    // High frequency luminance grain applied equally across all channels
                    let grain = noise * 40.0 * recipe.grain_amount;
                    r += grain;
                    g += grain;
                    b += grain;
                }

                // Nostalgic Light Leaks (Anamorphic edge flare emulation mapped securely via pre-computed spatial logic)
                if recipe.light_leak_intensity > 0.0 {
                    let leak_factor = leak_lut[x];
                    r += 250.0 * leak_factor * recipe.light_leak_intensity;
                    g += 80.0 * leak_factor * recipe.light_leak_intensity;
                }

                let out_idx = x * 3;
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
    let stride = (width * 3) as usize;
    let width_usize = width as usize;
    let height_usize = height as usize;

    // 1. Compute luminance
    let mut luma_orig = vec![0.0f32; width_usize * height_usize];
    luma_orig.par_chunks_mut(width_usize)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..width_usize {
                let idx = (y * width_usize + x) * 3;
                let r = rgb_data[idx] as f32;
                let g = rgb_data[idx + 1] as f32;
                let b = rgb_data[idx + 2] as f32;
                row[x] = 0.299 * r + 0.587 * g + 0.114 * b;
            }
        });

    // 5-tap Gaussian kernel (Linear-Phase FIR)
    let half_kernel = [6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];

    // 2. Horizontal blur pass
    let mut luma_horiz = vec![0.0f32; width_usize * height_usize];
    crate::filters::apply_linear_phase_fir_horizontal(&luma_orig, &mut luma_horiz, width_usize, height_usize, &half_kernel);

    // 3. Vertical blur pass
    let mut luma_blur = vec![0.0f32; width_usize * height_usize];
    crate::filters::apply_linear_phase_fir_vertical(&luma_horiz, &mut luma_blur, width_usize, height_usize, &half_kernel);

    // Clone base data to preserve edge boundaries that aren't evaluated spatially
    let mut spatial_data = rgb_data.clone();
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

                    let luma_c = luma_orig[y * width_usize + x];
                    let luma_b = luma_blur[y * width_usize + x];

                    let amount = recipe.clarity + recipe.sharpening;
                    if amount > 0.0 {
                        let detail = luma_c - luma_b;
                        let delta = amount * detail;
                        c_r += delta;
                        c_g += delta;
                        c_b += delta;
                    }

                    // Film Halation
                    if recipe.halation_amount > 0.0 {
                        if luma_b > 150.0 {
                            let bloom = (luma_b - 150.0) * recipe.halation_amount * 0.6;
                            c_r += bloom;
                        }
                    }

                    // Denoise chroma
                    if recipe.denoise_chroma > 0.0 {
                        let luma = 0.299 * c_r + 0.587 * c_g + 0.114 * c_b;
                        
                        let mut total_weight = 0.0;
                        let mut sum_r = 0.0;
                        let mut sum_g = 0.0;
                        let mut sum_b = 0.0;
                        
                        let luma_norm = luma / 255.0;
                        let sigma_r = (20.0 + 40.0 * (1.0 - luma_norm)) * recipe.denoise_chroma;
                        let sigma_r2 = sigma_r * sigma_r;
                        
                        for dy in -1..=1 {
                            for dx in -1..=1 {
                                let nx = x as i32 + dx;
                                let ny = y as i32 + dy;
                                let n_idx = (ny as usize * stride) + (nx as usize * 3);
                                
                                let n_r = rgb_data[n_idx] as f32;
                                let n_g = rgb_data[n_idx + 1] as f32;
                                let n_b = rgb_data[n_idx + 2] as f32;
                                
                                let n_luma = luma_orig[ny as usize * width_usize + nx as usize];
                                
                                // Spatial weight (Gaussian with sigma_s = 1.0)
                                let dist2 = (dx * dx + dy * dy) as f32;
                                let spatial_weight = (-dist2 / 2.0).exp();
                                
                                // Range weight (based on luminance difference)
                                let diff = luma - n_luma;
                                let range_weight = (-diff * diff / (2.0 * sigma_r2)).exp();
                                
                                let weight = spatial_weight * range_weight;
                                
                                sum_r += n_r * weight;
                                sum_g += n_g * weight;
                                sum_b += n_b * weight;
                                total_weight += weight;
                            }
                        }
                        
                        let smooth_r = sum_r / total_weight;
                        let smooth_g = sum_g / total_weight;
                        let smooth_b = sum_b / total_weight;
                        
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

    *rgb_data = spatial_data;
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn test_bilateral_chroma_denoise_preserves_edges() {
        let width = 5;
        let height = 5;
        let mut data = vec![0u8; (width * height * 3) as usize];
        
        for y in 0..height {
            for x in 0..width {
                let idx = ((y * width + x) * 3) as usize;
                if x < 2 {
                    data[idx] = 100;
                    data[idx + 1] = 100;
                    data[idx + 2] = 100;
                } else {
                    data[idx] = 200;
                    data[idx + 1] = 200;
                    data[idx + 2] = 200;
                }
            }
        }
        
        // Add pure chroma noise (luma preserved)
        // Pixel at (1, 2) is on dark side
        let noise_idx1 = ((2 * width + 1) * 3) as usize;
        data[noise_idx1] = 110; // R bump
        data[noise_idx1 + 2] = 74; // B drop to compensate luma
        
        // Pixel at (2, 2) is on bright side
        let noise_idx2 = ((2 * width + 2) * 3) as usize;
        data[noise_idx2] = 210; // R bump
        data[noise_idx2 + 2] = 174; // B drop to compensate luma
        
        let recipe = FilmRecipe {
            denoise_chroma: 1.0,
            ..Default::default()
        };
        
        apply_spatial_convolutions(&mut data, width, height, &recipe);
        
        let out_idx1 = ((2 * width + 1) * 3) as usize;
        let out_idx2 = ((2 * width + 2) * 3) as usize;
        
        // Check that edge is preserved (dark side stays dark, bright stays bright)
        assert!(data[out_idx1 + 1] < 120, "Dark pixel got too bright: {}", data[out_idx1 + 1]);
        assert!(data[out_idx2 + 1] > 180, "Bright pixel got too dark: {}", data[out_idx2 + 1]);
        
        // Check that chroma noise is reduced
        // R channel at (1,2) should be closer to 100 than 110
        assert!(data[out_idx1] < 110, "R noise not reduced: {}", data[out_idx1]);
        // R channel at (2,2) should be closer to 200 than 210
        assert!(data[out_idx2] < 210, "R noise not reduced: {}", data[out_idx2]);
    }

    #[test]
    fn test_gray_world_awb() {
        let width = 2;
        let height = 2;
        let data = vec![
            200, 50, 50, 255,
            200, 50, 50, 255,
            200, 50, 50, 255,
            200, 50, 50, 255,
        ];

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
    fn test_aces_curve_applies_correctly() {
        let width = 1;
        let height = 1;
        let raw_bytes = vec![100, 100, 100, 255]; // 1 pixel RGBA
        let mut rgb_data = vec![0, 0, 0];
        let recipe = FilmRecipe {
            curves_midpoint: 0.5,
            ..Default::default()
        };
        let gamma_lut = build_gamma_lut(recipe.curves_midpoint);
        let leak_lut = vec![0.0];
        let awb_gains = crate::color_science::awb::AwbGains { r: 1.0, g: 1.0, b: 1.0 };
        
        apply_per_pixel_transforms(
            &mut rgb_data,
            &raw_bytes,
            width,
            height,
            &recipe,
            &gamma_lut,
            &leak_lut,
            awb_gains,
        );
        
        assert!(rgb_data[0] > 100);
        assert!((rgb_data[0] as i32 - 136).abs() < 5);
    }

    #[test]
    fn test_sharpening_preserves_chroma() {
        let width = 3;
        let height = 3;
        let mut data = vec![
            50, 70, 90,  50, 70, 90,  50, 70, 90,
            50, 70, 90,  100, 120, 140,  50, 70, 90,
            50, 70, 90,  50, 70, 90,  50, 70, 90,
        ];
        
        let recipe = FilmRecipe {
            sharpening: 1.0,
            ..Default::default()
        };
        
        let center_idx = (4 * 3) as usize;
        let orig_r = data[center_idx] as f32;
        let orig_g = data[center_idx + 1] as f32;
        let orig_b = data[center_idx + 2] as f32;
        let orig_luma = 0.299 * orig_r + 0.587 * orig_g + 0.114 * orig_b;
        let orig_cr = orig_r - orig_luma;
        let orig_cb = orig_b - orig_luma;
        
        apply_spatial_convolutions(&mut data, width, height, &recipe);
        
        let new_r = data[center_idx] as f32;
        let new_g = data[center_idx + 1] as f32;
        let new_b = data[center_idx + 2] as f32;
        let new_luma = 0.299 * new_r + 0.587 * new_g + 0.114 * new_b;
        let new_cr = new_r - new_luma;
        let new_cb = new_b - new_luma;
        
        assert!((orig_cr - new_cr).abs() < 1.0, "Cr changed: {} -> {}", orig_cr, new_cr);
        assert!((orig_cb - new_cb).abs() < 1.0, "Cb changed: {} -> {}", orig_cb, new_cb);
        assert!(new_luma > orig_luma, "Center pixel not sharpened: {} <= {}", new_luma, orig_luma);
    }
}
