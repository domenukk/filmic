//! Phase-aware `3×3` Bayer demosaicing (`width >= 1, height >= 1`), `u16` black/DPC/GIC
//! preprocessing, and CPU Bayer denoising wrappers across all four [`BayerCfa`] patterns.

use std::borrow::Cow;

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use super::resolve_bayer_noise_ab_for_recipe;
use crate::{
    constants::{BITS_PER_BYTE, BYTES_PER_U16, RGB_CHANNELS},
    pipeline::{
        cfa::{BayerCfa, CfaColor},
        dng_opcode::DngNoiseModel,
    },
    recipe::FilmRecipe,
};

#[inline]
fn quantize_unit_f32_to_u16(val: f32) -> u16 {
    const U16_MAX_F32: f32 = 65535.0;
    const IEEE754_F32_INT_BIAS: f32 = 8_388_608.0;
    const LOW_16_MASK: u32 = 0xFFFF;
    let biased = val
        .clamp(0.0, 1.0)
        .mul_add(U16_MAX_F32, IEEE754_F32_INT_BIAS);
    u16::try_from(biased.to_bits() & LOW_16_MASK).unwrap_or(0)
}

pub(crate) fn maybe_denoise_bayer_u16_le_cpu<'a>(
    u16_le_bytes: &'a [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
) -> Result<Cow<'a, [u8]>, Box<dyn std::error::Error>> {
    const INV_U16_MAX_F32: f32 = 1.0 / 65535.0;
    if recipe.denoise_luma <= 0.0 && recipe.denoise_chroma <= 0.0 {
        return Ok(Cow::Borrowed(u16_le_bytes));
    }
    let w = usize::try_from(width).map_err(|_| "Width overflow")?;
    let h = usize::try_from(height).map_err(|_| "Height overflow")?;
    let pixel_count = w.checked_mul(h).ok_or("Buffer size overflow")?;
    let required_bytes = pixel_count
        .checked_mul(BYTES_PER_U16)
        .ok_or("Buffer size overflow")?;
    if u16_le_bytes.len() < required_bytes {
        return Err(format!(
            "Bayer source buffer too short: {} bytes for {w}x{h} 16-bit mosaic (need {required_bytes})",
            u16_le_bytes.len()
        )
        .into());
    }
    let samples_f32: Vec<f32> = u16_le_bytes[..required_bytes]
        .as_chunks::<BYTES_PER_U16>()
        .0
        .iter()
        .map(|pair| f32::from(u16::from_le_bytes(*pair)) * INV_U16_MAX_F32)
        .collect();
    let (noise_a, noise_b) = resolve_bayer_noise_ab_for_recipe(recipe, dng_noise);
    let denoised_f32 = crate::cpu_reference::spatial_denoise::denoise_bayer_plane_cpu(
        &samples_f32,
        w,
        h,
        recipe,
        noise_a,
        noise_b,
    );
    let mut out_bytes = vec![0_u8; required_bytes];
    for (dst_pair, &val) in out_bytes
        .as_chunks_mut::<BYTES_PER_U16>()
        .0
        .iter_mut()
        .zip(denoised_f32.iter())
    {
        *dst_pair = quantize_unit_f32_to_u16(val).to_le_bytes();
    }
    Ok(Cow::Owned(out_bytes))
}

/// Phase-aware bilinear/nearest Bayer demosaicing preceded by CPU Bayer denoising when active in `recipe`.
pub(crate) fn demosaic_bayer_u16_phase_aware_f32_for_recipe(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    bayer_cfa: BayerCfa,
    recipe: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
) -> Result<Vec<[f32; RGB_CHANNELS]>, Box<dyn std::error::Error>> {
    let denoised = maybe_denoise_bayer_u16_le_cpu(u16_le_bytes, width, height, recipe, dng_noise)?;
    demosaic_bayer_u16_phase_aware_f32_with_recipe(
        &denoised,
        width,
        height,
        bayer_cfa,
        recipe.black_level,
        recipe.dpc_threshold,
        recipe.gic_threshold,
    )
}

#[inline]
fn filter_bayer_sample(
    norm_samples: &[f32],
    (w, h): (usize, usize),
    cfa: BayerCfa,
    (dpc_threshold, gic_threshold): (f32, f32),
    (x, y): (usize, usize),
) -> f32 {
    let mut val = norm_samples[y * w + x];
    if dpc_threshold > 0.0 {
        let yn = if y >= 2 { y - 2 } else { y };
        let ys = if y + 2 < h { y + 2 } else { y };
        let xw = if x >= 2 { x - 2 } else { x };
        let xe = if x + 2 < w { x + 2 } else { x };
        let neighbors = [
            norm_samples[yn * w + xw],
            norm_samples[yn * w + x],
            norm_samples[yn * w + xe],
            norm_samples[y * w + xw],
            norm_samples[y * w + xe],
            norm_samples[ys * w + xw],
            norm_samples[ys * w + x],
            norm_samples[ys * w + xe],
        ];
        let max_n = neighbors.into_iter().fold(neighbors[0], f32::max);
        let min_n = neighbors.into_iter().fold(neighbors[0], f32::min);
        if val > max_n + dpc_threshold {
            val = max_n;
        } else if val < min_n - dpc_threshold {
            val = min_n;
        }
    }
    let is_green = |cx: usize, cy: usize| {
        matches!(
            cfa.color_at(
                u32::try_from(cy).unwrap_or(0),
                u32::try_from(cx).unwrap_or(0)
            ),
            CfaColor::Green
        )
    };
    if gic_threshold > 0.0 && is_green(x, y) {
        let py = if y + 1 < h {
            y + 1
        } else {
            y.saturating_sub(1)
        };
        let px = if x + 1 < w {
            x + 1
        } else {
            x.saturating_sub(1)
        };
        if is_green(px, py) {
            let peer = norm_samples[py * w + px];
            if (val - peer).abs() < gic_threshold {
                val = f32::midpoint(val, peer);
            }
        }
    }
    val
}

// SAFETY-OF-CAST: 16-bit Bayer sample values and dimensions are clamped to [0.0, 65535.0].
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "16-bit Bayer sample values and dimensions are clamped to [0.0, 65535.0]"
)]
fn preprocess_bayer_u16_le(
    u16_le_bytes: &[u8],
    w: usize,
    h: usize,
    cfa: BayerCfa,
    black_level: f32,
    dpc_threshold: f32,
    gic_threshold: f32,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    const U16_MAX_F32: f32 = 65535.0;
    let required_bytes = w
        .checked_mul(h)
        .and_then(|n| n.checked_mul(BYTES_PER_U16))
        .ok_or("Buffer size overflow")?;
    if u16_le_bytes.len() < required_bytes {
        return Err(format!(
            "Bayer source buffer too short: {} bytes for {w}x{h} 16-bit mosaic (need {required_bytes})",
            u16_le_bytes.len()
        )
        .into());
    }
    let bl = black_level.clamp(0.0, 0.99);
    if bl == 0.0 && dpc_threshold <= 0.0 && gic_threshold <= 0.0 {
        return Ok(u16_le_bytes[..required_bytes].to_vec());
    }
    let inv_span = 1.0 / (1.0 - bl).max(1e-3);
    let norm_samples: Vec<f32> = u16_le_bytes[..required_bytes]
        .as_chunks::<BYTES_PER_U16>()
        .0
        .iter()
        .map(|pair| {
            (((f32::from(u16::from_le_bytes(*pair)) / U16_MAX_F32) - bl).max(0.0) * inv_span)
                .clamp(0.0, 1.0)
        })
        .collect();
    let mut out = vec![0_u8; required_bytes];
    let row_byte_stride = w * BYTES_PER_U16;
    let process_row = |(y, out_row): (usize, &mut [u8])| {
        for (x, dst_pair) in out_row
            .as_chunks_mut::<BYTES_PER_U16>()
            .0
            .iter_mut()
            .enumerate()
        {
            let val = filter_bayer_sample(
                &norm_samples,
                (w, h),
                cfa,
                (dpc_threshold, gic_threshold),
                (x, y),
            );
            *dst_pair = ((val * U16_MAX_F32).round().clamp(0.0, U16_MAX_F32) as u16).to_le_bytes();
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    out.par_chunks_exact_mut(row_byte_stride)
        .enumerate()
        .for_each(process_row);
    #[cfg(target_arch = "wasm32")]
    out.chunks_exact_mut(row_byte_stride)
        .enumerate()
        .for_each(process_row);
    Ok(out)
}

fn prepare_phase_aware_bayer_bytes(
    u16_le_bytes: &[u8],
    (w, h): (usize, usize),
    bayer_cfa: BayerCfa,
    (black_level, dpc_threshold, gic_threshold): (f32, f32, f32),
) -> Result<Cow<'_, [u8]>, Box<dyn std::error::Error>> {
    if w == 0 || h == 0 {
        return Err("Bayer mosaic dimensions must be > 0".into());
    }
    if black_level > 0.0 || dpc_threshold > 0.0 || gic_threshold > 0.0 {
        return Ok(Cow::Owned(preprocess_bayer_u16_le(
            u16_le_bytes,
            w,
            h,
            bayer_cfa,
            black_level,
            dpc_threshold,
            gic_threshold,
        )?));
    }
    let required = w
        .checked_mul(h)
        .and_then(|n| n.checked_mul(BYTES_PER_U16))
        .ok_or("Buffer size overflow")?;
    if u16_le_bytes.len() < required {
        return Err(format!(
            "Bayer source buffer too short: {} bytes for {w}x{h} 16-bit mosaic (need {required})",
            u16_le_bytes.len()
        )
        .into());
    }
    Ok(Cow::Borrowed(&u16_le_bytes[..required]))
}

fn sample_phase_aware_3x3(
    preprocessed: &[u8],
    (w, h): (usize, usize),
    (x, y): (usize, usize),
    bayer_cfa: BayerCfa,
) -> ([u32; RGB_CHANNELS], [f32; RGB_CHANNELS]) {
    const INV_U16_MAX_F32: f32 = 1.0 / 65535.0;
    let sample_at = |sx: usize, sy: usize| -> u16 {
        let idx = (sy * w + sx) * BYTES_PER_U16;
        u16::from_le_bytes([preprocessed[idx], preprocessed[idx + 1]])
    };
    let mut int_totals = [0_u32; RGB_CHANNELS];
    let mut float_accum = [0.0_f32; RGB_CHANNELS];
    let mut counts = [0_u8; RGB_CHANNELS];
    for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
        let row_u32 = u32::try_from(ny).unwrap_or(0);
        for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
            let col_u32 = u32::try_from(nx).unwrap_or(0);
            let ch = usize::from(bayer_cfa.color_at(row_u32, col_u32).dng_code());
            let sample = sample_at(nx, ny);
            int_totals[ch] += u32::from(sample);
            float_accum[ch] += f32::from(sample);
            counts[ch] = counts[ch].saturating_add(1);
        }
    }
    let center = sample_at(x, y);
    let center_ch = usize::from(
        bayer_cfa
            .color_at(u32::try_from(y).unwrap_or(0), u32::try_from(x).unwrap_or(0))
            .dng_code(),
    );
    let raw_center = u32::from(center);
    let unit_center = (f32::from(center) * INV_U16_MAX_F32).clamp(0.0, 1.0);
    let mut quantized: [u32; RGB_CHANNELS] = std::array::from_fn(|c| {
        int_totals[c]
            .checked_div(u32::from(counts[c]))
            .unwrap_or(raw_center)
    });
    let mut unit_rgb: [f32; RGB_CHANNELS] = std::array::from_fn(|c| {
        let cnt = counts[c];
        if cnt > 0 {
            ((float_accum[c] / f32::from(cnt)) * INV_U16_MAX_F32).clamp(0.0, 1.0)
        } else {
            unit_center
        }
    });
    quantized[center_ch] = raw_center;
    unit_rgb[center_ch] = unit_center;
    (quantized, unit_rgb)
}

/// Phase-aware bilinear/nearest Bayer demosaicing directly into unquantized 32-bit float
/// `[f32; 3]` pixels (`[0.0, 1.0]`) supporting any `width >= 1, height >= 1` across all four
/// [`BayerCfa`] patterns.
///
/// # Errors
///
/// Returns an error if `u16_le_bytes` is shorter than `width * height * 2` bytes or dimensions are zero.
pub fn demosaic_bayer_u16_phase_aware_f32_with_recipe(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    bayer_cfa: BayerCfa,
    black_level: f32,
    dpc_threshold: f32,
    gic_threshold: f32,
) -> Result<Vec<[f32; RGB_CHANNELS]>, Box<dyn std::error::Error>> {
    let w = usize::try_from(width).map_err(|_| "Width overflow")?;
    let h = usize::try_from(height).map_err(|_| "Height overflow")?;
    let preprocessed = prepare_phase_aware_bayer_bytes(
        u16_le_bytes,
        (w, h),
        bayer_cfa,
        (black_level, dpc_threshold, gic_threshold),
    )?;
    let mut rgb_f32 = vec![[0.0_f32; RGB_CHANNELS]; w * h];
    for y in 0..h {
        for x in 0..w {
            rgb_f32[y * w + x] = sample_phase_aware_3x3(&preprocessed, (w, h), (x, y), bayer_cfa).1;
        }
    }
    Ok(rgb_f32)
}

/// Phase-aware bilinear/nearest Bayer demosaicing that supports any `width >= 1, height >= 1`
/// (including `1x1`, `2x2`, `3x3`, and odd×odd dimensions) across all four [`BayerCfa`] patterns.
///
/// # Errors
///
/// Returns an error if `u16_le_bytes` is shorter than `width * height * 2` bytes or dimensions are zero.
pub fn demosaic_bayer_u16_phase_aware_with_recipe(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    bayer_cfa: BayerCfa,
    black_level: f32,
    dpc_threshold: f32,
    gic_threshold: f32,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    const MAX_U8_U32: u32 = u8::MAX as u32;
    let w = width as usize;
    let h = height as usize;
    let preprocessed = prepare_phase_aware_bayer_bytes(
        u16_le_bytes,
        (w, h),
        bayer_cfa,
        (black_level, dpc_threshold, gic_threshold),
    )?;
    let mut rgb8 = vec![0u8; w * h * RGB_CHANNELS];
    for y in 0..h {
        for x in 0..w {
            let (quantized, _) = sample_phase_aware_3x3(&preprocessed, (w, h), (x, y), bayer_cfa);
            let out_idx = (y * w + x) * RGB_CHANNELS;
            rgb8[out_idx..out_idx + RGB_CHANNELS]
                .copy_from_slice(&quantized.map(|v| {
                    u8::try_from((v >> BITS_PER_BYTE).min(MAX_U8_U32)).unwrap_or(u8::MAX)
                }));
        }
    }
    Ok(rgb8)
}

/// Demosaics tiny `< 4` unbounded `f32` Bayer mosaics (`1x1..3x3`) via phase-aware `3x3` averaging.
#[must_use]
pub(super) fn demosaic_tiny_scene_linear_cfa_3x3(
    active_cfa: &[f32],
    (w, h): (usize, usize),
    cfa: BayerCfa,
    black_level: f32,
) -> Vec<[f32; RGB_CHANNELS]> {
    let mut out = vec![[0.0_f32; RGB_CHANNELS]; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut sums = [0.0_f32; RGB_CHANNELS];
            let mut counts = [0_u8; RGB_CHANNELS];
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                let row_u32 = u32::try_from(ny).unwrap_or(0);
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let col_u32 = u32::try_from(nx).unwrap_or(0);
                    let ch = usize::from(cfa.color_at(row_u32, col_u32).dng_code());
                    sums[ch] += active_cfa[ny * w + nx] - black_level;
                    counts[ch] += 1;
                }
            }
            let center_val = active_cfa[y * w + x] - black_level;
            let center_ch = usize::from(
                cfa.color_at(u32::try_from(y).unwrap_or(0), u32::try_from(x).unwrap_or(0))
                    .dng_code(),
            );
            let mut rgb = std::array::from_fn(|c| {
                if counts[c] > 0 {
                    sums[c] / f32::from(counts[c])
                } else {
                    center_val
                }
            });
            rgb[center_ch] = center_val;
            out[y * w + x] = rgb;
        }
    }
    out
}
