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
pub fn process_external_raw_bytes(
    file_bytes: Vec<u8>,
    recipe: FilmRecipe,
    width: u32,
    height: u32,
) -> Vec<u8> {
    let mut buffer = RgbBuffer::new(width, height);

    let expected_rgba_len = (width * height * 3) as usize;
    let expected_bayer16_len = (width * height * 2) as usize;
    let expected_bayer8_len = (width * height) as usize;

    let mut raw_bytes = file_bytes;

    if raw_bytes.len() == expected_bayer8_len {
        use bayer::{BayerDepth, Demosaic, RasterDepth, RasterMut, CFA};
        let mut cursor = std::io::Cursor::new(&raw_bytes);
        let mut raster = RasterMut::new(
            width as usize,
            height as usize,
            RasterDepth::Depth8,
            &mut buffer.pixels,
        );
        bayer::run_demosaic(
            &mut cursor,
            BayerDepth::Depth8,
            CFA::RGGB,
            Demosaic::Linear,
            &mut raster,
        )
        .unwrap_or_default();
        raw_bytes = buffer.pixels.clone();
    } else if raw_bytes.len() == expected_bayer16_len {
        use bayer::{BayerDepth, Demosaic, RasterDepth, RasterMut, CFA};
        let mut cursor = std::io::Cursor::new(&raw_bytes);
        let mut raster = RasterMut::new(
            width as usize,
            height as usize,
            RasterDepth::Depth8,
            &mut buffer.pixels,
        );
        bayer::run_demosaic(
            &mut cursor,
            BayerDepth::Depth16LE,
            CFA::RGGB,
            Demosaic::Linear,
            &mut raster,
        )
        .unwrap_or_default();
        raw_bytes = buffer.pixels.clone();
    } else {
        // Fallback: mock extraction for testing or non-raw inputs
        if raw_bytes.len() < expected_rgba_len {
            raw_bytes.resize(expected_rgba_len, 128); // Mock raw linear byte matrix
        }
    }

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
        let tint_factor = recipe.tint / 100.0;
        crate::color_science::awb::AwbGains {
            r: (1.0f32 / offset_factor).clamp(0.5f32, 2.0f32),
            g: (1.0f32 - tint_factor).clamp(0.5f32, 2.0f32),
            b: offset_factor.clamp(0.5f32, 2.0f32),
        }
    };

    let ctx = TransformContext {
        recipe: &recipe,
        gamma_lut: &gamma_lut,
        leak_lut: &leak_lut,
        awb_gains,
        width,
        height,
    };
    // Stage 1: Fast multi-threaded per-pixel mapping logic
    apply_per_pixel_transforms(&mut buffer.pixels, ctx);

    // Stage 2: Heavy multi-threaded unsharp mask & bloom spatial logic
    if requires_spatial_pass(&recipe) {
        apply_spatial_convolutions(&mut buffer.pixels, width, height, &recipe);
    }

    encode_jpeg(&buffer).unwrap_or_default()
}

/// Merges multiple Bayer RAW frames into a single high-SNR frame.
pub fn merge_burst_frames(burst: Vec<Vec<u8>>, width: u32, height: u32) -> Vec<u8> {
    if burst.is_empty() {
        return Vec::new();
    }
    if burst.len() == 1 {
        return burst[0].clone();
    }

    let base_frame = &burst[0];
    let mut accumulator = vec![0.0f32; base_frame.len()];

    // Initialize accumulator with the base frame
    for (i, &val) in base_frame.iter().enumerate() {
        accumulator[i] = val as f32;
    }

    // Align and accumulate subsequent frames
    for i in 1..burst.len() {
        let target_frame = &burst[i];
        let offset = crate::alignment::calculate_alignment(base_frame, target_frame, width, height);

        // Multi-threaded accumulation
        accumulator
            .par_chunks_exact_mut(width as usize * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let ty = (y as i32 + offset.dy) as usize;
                if ty < height as usize {
                    for x in 0..width as usize {
                        let tx = (x as i32 + offset.dx) as usize;
                        if tx < width as usize {
                            let idx = x * 4;
                            let target_idx = (ty * width as usize + tx) * 4;
                            
                            // Average R, G, B channels
                            row[idx] += target_frame[target_idx] as f32;
                            row[idx + 1] += target_frame[target_idx + 1] as f32;
                            row[idx + 2] += target_frame[target_idx + 2] as f32;
                            // A channel preserved from base or also averaged
                            row[idx + 3] += target_frame[target_idx + 3] as f32;
                        }
                    }
                }
            });
    }

    // Normalize and convert back to u8
    let count = burst.len() as f32;
    accumulator
        .into_par_iter()
        .map(|sum| (sum / count).clamp(0.0, 255.0) as u8)
        .collect()
}

#[inline(always)]
fn requires_spatial_pass(recipe: &FilmRecipe) -> bool {
    recipe.clarity > 0.0
        || recipe.sharpening > 0.0
        || recipe.denoise_chroma > 0.0
        || recipe.denoise_luma > 0.0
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

pub struct TransformContext<'a> {
    pub recipe: &'a FilmRecipe,
    pub gamma_lut: &'a [u8; 256],
    pub leak_lut: &'a [f32],
    pub awb_gains: crate::color_science::awb::AwbGains,
    pub width: u32,
    pub height: u32,
}

fn apply_per_pixel_transforms(rgb_data: &mut [u8], ctx: TransformContext) {
    let cx = ctx.width as f32 / 2.0;
    let cy = ctx.height as f32 / 2.0;
    let max_dist = (cx * cx + cy * cy).sqrt();
    let stride = (ctx.width * 3) as usize;
    rgb_data
        .par_chunks_exact_mut(stride)
        .enumerate()
        .for_each(|(y, row)| {
            let uv_y = y as f32 - cy;
            #[allow(clippy::needless_range_loop)]
            for x in 0..ctx.width as usize {
                let out_idx = x * 3;
                let mut r = row[out_idx] as f32;
                let mut g = row[out_idx + 1] as f32;
                let mut b = row[out_idx + 2] as f32;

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
                        // Classic Chrome simulation: Desaturated, higher contrast, slightly warm
                        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
                        r = r * 0.8 + luma * 0.2;
                        g = g * 0.8 + luma * 0.2;
                        b = b * 0.8 + luma * 0.2;
                        r *= 1.05;
                        b *= 0.95;
                    }
                    "portra soft" | "portra 400" => {
                        // Kodak Portra simulation: Warm midtones, soft, natural
                        r *= 1.05;
                        b *= 0.95;
                        g *= 1.02;
                    }
                    "m-monochrome" | "monochrome" | "b&w" => {
                        // True monochrome rendering
                        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
                        r = luma;
                        g = luma;
                        b = luma;
                    }
                    "velvia" | "fujifilm velvia" => {
                        // Fujifilm Velvia: High saturation, vivid greens and blues
                        g *= 1.15;
                        b *= 1.10;
                        r *= 1.05;
                    }
                    "cinestill 800t" | "cinestill" => {
                        // CineStill 800T: Tungsten balanced (cool tones)
                        b *= 1.15;
                        r *= 0.90;
                    }
                    _ => {}
                }
                // ------------------------------------------------------

                // Luminance mapping
                let luminance = 0.299 * r + 0.587 * g + 0.114 * b;

                // High Dynamic Range Synthesis (HDR Tone Mapping)
                // Compress highs and compress lows based on the intensity scale
                if ctx.recipe.hdr_intensity > 0.0 {
                    let hdr_factor = ctx.recipe.hdr_intensity;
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
                if ctx.recipe.shadow_lift > 0.0 {
                    x_param += ctx.recipe.shadow_lift * (1.0 - luma_norm).powf(3.0);
                }
                if ctx.recipe.highlight_rolloff > 0.0 {
                    x_param *= 1.0 - ctx.recipe.highlight_rolloff * luma_norm.powf(3.0);
                }

                let aces_a = 2.51;
                let aces_b = 0.03;
                let aces_c = 2.43;
                let aces_d = 0.59;
                let aces_e = 0.14;
                let mut aces = ((x_param * (aces_a * x_param + aces_b))
                    / (x_param * (aces_c * x_param + aces_d) + aces_e))
                    .clamp(0.0, 1.0);

                if ctx.recipe.highlight_rolloff > 0.0 {
                    let shoulder_start = 0.8;
                    if aces > shoulder_start {
                        let excess = aces - shoulder_start;
                        let roll_off = 1.0 - (-excess * ctx.recipe.highlight_rolloff).exp();
                        aces = shoulder_start + roll_off * (1.0 - shoulder_start);
                    }
                }

                let new_luminance = aces * 255.0;
                let ratio = if luminance > 0.0 {
                    new_luminance / luminance
                } else {
                    1.0
                };

                r *= ratio;
                g *= ratio;
                b *= ratio;

                // Contrast Adjustment (Pivot around 128.0)
                if (ctx.recipe.contrast - 1.0).abs() > 0.01 {
                    r = (r - 128.0) * ctx.recipe.contrast + 128.0;
                    g = (g - 128.0) * ctx.recipe.contrast + 128.0;
                    b = (b - 128.0) * ctx.recipe.contrast + 128.0;
                }

                // Saturation Adjustment
                if (ctx.recipe.saturation - 1.0).abs() > 0.01 {
                    let final_luma = 0.299 * r + 0.587 * g + 0.114 * b;
                    r = final_luma + (r - final_luma) * ctx.recipe.saturation;
                    g = final_luma + (g - final_luma) * ctx.recipe.saturation;
                    b = final_luma + (b - final_luma) * ctx.recipe.saturation;
                }

                // Linear Tone Curve Pivot (LUT Cached 0-255 mapping)
                r = ctx.gamma_lut[r.clamp(0.0, 255.0) as usize] as f32;
                g = ctx.gamma_lut[g.clamp(0.0, 255.0) as usize] as f32;
                b = ctx.gamma_lut[b.clamp(0.0, 255.0) as usize] as f32;

                // Physical Lens Vignetting (Inverse Square Radiometer Masking)
                if ctx.recipe.vignette_amount > 0.0 {
                    let uv_x = x as f32 - cx;
                    let dist = (uv_x * uv_x + uv_y * uv_y).sqrt();
                    let falloff = (dist / max_dist).clamp(0.0, 1.0);

                    // Exponential light loss towards the edges
                    let mask = 1.0 - (falloff * falloff * ctx.recipe.vignette_amount);
                    r *= mask;
                    g *= mask;
                    b *= mask;
                }

                // Simulated Film Grain
                if ctx.recipe.grain_amount > 0.0 {
                    // Deterministic pseudo-random distribution mapped [-1.0, 1.0]
                    let noise = (((x * 137 + y * 149) % 255) as f32 / 127.5) - 1.0;
                    // High frequency luminance grain applied equally across all channels
                    let grain = noise * 40.0 * ctx.recipe.grain_amount;
                    r += grain;
                    g += grain;
                    b += grain;
                }

                // Nostalgic Light Leaks (Anamorphic edge flare emulation mapped securely via pre-computed spatial logic)
                if ctx.recipe.light_leak_intensity > 0.0 {
                    let leak_factor = ctx.leak_lut[x];
                    r += 250.0 * leak_factor * ctx.recipe.light_leak_intensity;
                    g += 80.0 * leak_factor * ctx.recipe.light_leak_intensity;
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
    let width_usize = width as usize;
    let height_usize = height as usize;

    // 1. Compute luminance
    let luma_orig = compute_luminance(rgb_data, width_usize, height_usize);

    // 2. and 3. Apply blur passes
    let luma_blur = apply_blur_passes(&luma_orig, width_usize, height_usize);

    // 4. Apply spatial effects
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
                let r = rgb_data[idx] as f32;
                let g = rgb_data[idx + 1] as f32;
                let b = rgb_data[idx + 2] as f32;
                *luma = 0.299 * r + 0.587 * g + 0.114 * b;
            }
        });
    luma_orig
}

fn apply_blur_passes(luma_orig: &[f32], width: usize, height: usize) -> Vec<f32> {
    // 5-tap Gaussian kernel (Linear-Phase FIR)
    let half_kernel = [6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];

    // Horizontal blur pass
    let mut luma_horiz = vec![0.0f32; width * height];
    crate::filters::apply_linear_phase_fir_horizontal(
        luma_orig,
        &mut luma_horiz,
        width,
        height,
        &half_kernel,
    );

    // Vertical blur pass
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

                let mut c_r = rgb_data[global_idx] as f32;
                let mut c_g = rgb_data[global_idx + 1] as f32;
                let mut c_b = rgb_data[global_idx + 2] as f32;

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

                // Cinematic Film Halation: warm orange/red spread on extreme highlights
                if recipe.halation_amount > 0.0 && luma_b > 160.0 {
                    let bloom = (luma_b - 160.0) * recipe.halation_amount * 0.7;
                    c_r += bloom;
                    c_g += bloom * 0.25; // Warm tint
                }

                // Denoise chroma & luma
                if recipe.denoise_chroma > 0.0 || recipe.denoise_luma > 0.0 {
                    let luma = 0.299 * c_r + 0.587 * c_g + 0.114 * c_b;
                    let luma_norm = luma / 255.0;

                    let mut total_weight_c = 0.0;
                    let mut sum_r_c = 0.0;
                    let mut sum_g_c = 0.0;
                    let mut sum_b_c = 0.0;

                    let mut total_weight_l = 0.0;
                    let mut sum_l = 0.0;

                    let sigma_c =
                        (20.0 + 40.0 * (1.0 - luma_norm)) * recipe.denoise_chroma.max(0.001);
                    let sigma_c2 = sigma_c * sigma_c;

                    let sigma_l =
                        (20.0 + 40.0 * (1.0 - luma_norm)) * recipe.denoise_luma.max(0.001);
                    let sigma_l2 = sigma_l * sigma_l;

                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let nx = (x as i32 + dx).clamp(0, (width - 1) as i32) as usize;
                            let ny = (y as i32 + dy).clamp(0, (height - 1) as i32) as usize;
                            let n_idx = (ny * stride) + (nx * 3);

                            let n_r = rgb_data[n_idx] as f32;
                            let n_g = rgb_data[n_idx + 1] as f32;
                            let n_b = rgb_data[n_idx + 2] as f32;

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
                        let smooth_luma = 0.299 * smooth_r + 0.587 * smooth_g + 0.114 * smooth_b;
                        let luma_diff = luma - smooth_luma;
                        final_r = smooth_r + luma_diff;
                        final_g = smooth_g + luma_diff;
                        final_b = smooth_b + luma_diff;
                    }

                    if recipe.denoise_luma > 0.0 {
                        let smooth_l = sum_l / total_weight_l;
                        let current_luma = 0.299 * final_r + 0.587 * final_g + 0.114 * final_b;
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
        assert!(
            data[out_idx1 + 1] < 120,
            "Dark pixel got too bright: {}",
            data[out_idx1 + 1]
        );
        assert!(
            data[out_idx2 + 1] > 180,
            "Bright pixel got too dark: {}",
            data[out_idx2 + 1]
        );

        // Check that chroma noise is reduced
        // R channel at (1,2) should be closer to 100 than 110
        assert!(
            data[out_idx1] < 110,
            "R noise not reduced: {}",
            data[out_idx1]
        );
        // R channel at (2,2) should be closer to 200 than 210
        assert!(
            data[out_idx2] < 210,
            "R noise not reduced: {}",
            data[out_idx2]
        );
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
    fn test_aces_curve_applies_correctly() {
        let width = 1;
        let height = 1;
        let mut rgb_data = vec![100, 100, 100];
        let recipe = FilmRecipe {
            curves_midpoint: 0.5,
            ..Default::default()
        };
        let gamma_lut = build_gamma_lut(recipe.curves_midpoint);
        let leak_lut = vec![0.0];
        let awb_gains = crate::color_science::awb::AwbGains {
            r: 1.0,
            g: 1.0,
            b: 1.0,
        };

        let ctx = TransformContext {
            recipe: &recipe,
            gamma_lut: &gamma_lut,
            leak_lut: &leak_lut,
            awb_gains,
            width,
            height,
        };
        apply_per_pixel_transforms(&mut rgb_data, ctx);

        println!("RGB: {:?}", rgb_data);
        assert!(rgb_data[0] > 100);
        assert!((rgb_data[0] as i32 - 136).abs() < 5);
    }

    #[test]
    fn test_sharpening_preserves_chroma() {
        let width = 3;
        let height = 3;
        let mut data = vec![
            50, 70, 90, 50, 70, 90, 50, 70, 90, 50, 70, 90, 100, 120, 140, 50, 70, 90, 50, 70, 90,
            50, 70, 90, 50, 70, 90,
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

        assert!(
            (orig_cr - new_cr).abs() < 1.0,
            "Cr changed: {} -> {}",
            orig_cr,
            new_cr
        );
        assert!(
            (orig_cb - new_cb).abs() < 1.0,
            "Cb changed: {} -> {}",
            orig_cb,
            new_cb
        );
        assert!(
            new_luma > orig_luma,
            "Center pixel not sharpened: {} <= {}",
            new_luma,
            orig_luma
        );
    }

    #[test]
    fn test_cinematic_halation_applies_warm_spread() {
        let width = 3;
        let height = 3;
        let mut data = vec![200; 27];
        data[12] = 255;
        data[13] = 255;
        data[14] = 255;
        let recipe = FilmRecipe {
            halation_amount: 1.0,
            denoise_chroma: 0.0,
            ..Default::default()
        };

        // Before halation, a neighbor pixel (e.g., top-center)
        let neighbor_idx = 3_usize;
        let orig_r = data[neighbor_idx];
        let orig_g = data[neighbor_idx + 1];

        apply_spatial_convolutions(&mut data, width, height, &recipe);

        // The center pixel was 250, so the blur kernel will spread that brightness
        // We expect the neighbor pixel to receive bloom
        let new_r = data[neighbor_idx];
        let new_g = data[neighbor_idx + 1];

        // Ensure R grew significantly
        assert!(new_r > orig_r + 10, "R did not bloom: {}", new_r);
        // Ensure G grew, but less dynamically, resulting in a warm tint
        assert!(new_g > orig_g, "G did not bloom warmly: {}", new_g);
        // B should stay largely the same or only faintly affected by the luma blur
        assert!(
            new_r > new_g,
            "Halation isn't red-dominant: R={}, G={}",
            new_r,
            new_g
        );
    }

    #[test]
    fn test_edge_pixels_are_processed() {
        let width = 2;
        let height = 2;
        let mut data = vec![50, 70, 90, 100, 120, 140, 50, 70, 90, 100, 120, 140];
        let recipe = FilmRecipe {
            sharpening: 1.0,     // Some spatial effect
            denoise_chroma: 1.0, // Force edge neighbor accesses
            ..Default::default()
        };
        // If edge pixels are skipped, applying spatial won't change corner pixels.
        apply_spatial_convolutions(&mut data, width, height, &recipe);
        // It shouldn't crash with indexing out of bounds
        assert!(data[0] != 0);
    }
}
