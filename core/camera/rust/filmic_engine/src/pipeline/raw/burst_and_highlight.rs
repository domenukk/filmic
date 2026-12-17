//! Pre-tonemap clipped-highlight neutral fallback and temporal burst averaging helpers.

use std::borrow::Cow;

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use wide::f32x8;

#[cfg(not(target_arch = "wasm32"))]
use super::MIN_PARALLEL_WB_PIXELS;
use super::{
    POST_WB_CLIP_CEILING, POST_WB_GAMUT_DESAT_SLOPE, POST_WB_NEUTRAL_MAX_END,
    POST_WB_NEUTRAL_MIN_END, POST_WB_NEUTRAL_MIN_START, RAW_HIGHLIGHT_RECON_START,
    RAW_SENSOR_CLIP_THRESHOLD, RawWhiteBalance, SINGLE_FRAME,
    demosaic_bayer_u16_le_f32_with_recipe, demosaic_bayer_u16_le_with_recipe,
    maybe_denoise_bayer_u16_le_cpu, normalize_bayer_input_to_u16_le,
};
use crate::{
    constants::{
        BYTES_PER_U16, LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS, RGBA_CHANNELS, TIFF_BE_HEADER,
        TIFF_LE_HEADER, WB_EQUALITY_EPSILON,
    },
    pipeline::{RgbBuffer, cfa::BayerCfa},
    tone_curves::smoothstep_scalar,
};

/// Reconstructs clipped sensor channels and smoothly blends saturated or post-WB-clipped
/// highlights toward neutral white-balanced luminance prior to `AgX` / filmic tonemapping.
#[inline]
#[must_use]
pub fn neutral_highlight_blend(
    raw_rgb: [f32; RGB_CHANNELS],
    wb_gains: [f32; RGB_CHANNELS],
) -> [f32; RGB_CHANNELS] {
    let sanitized_raw = raw_rgb.map(|c| c.clamp(0.0, 1.0));
    let sanitized_wb = wb_gains.map(|g| g.max(0.0));
    let wb_rgb = [
        sanitized_raw[0] * sanitized_wb[0],
        sanitized_raw[1] * sanitized_wb[1],
        sanitized_raw[2] * sanitized_wb[2],
    ];
    let min_gain = sanitized_wb[0].min(sanitized_wb[1]).min(sanitized_wb[2]);
    let max_gain = sanitized_wb[0].max(sanitized_wb[1]).max(sanitized_wb[2]);
    let max_wb = wb_rgb[0].max(wb_rgb[1]).max(wb_rgb[2]);
    if (max_gain - min_gain) <= WB_EQUALITY_EPSILON && max_wb <= POST_WB_CLIP_CEILING {
        return wb_rgb;
    }

    let max_raw = sanitized_raw[0].max(sanitized_raw[1]).max(sanitized_raw[2]);
    if max_raw <= RAW_HIGHLIGHT_RECON_START && max_wb <= POST_WB_CLIP_CEILING {
        return wb_rgb;
    }

    let rec_rgb: [f32; RGB_CHANNELS] = std::array::from_fn(|ch| {
        let clip_t = smoothstep_scalar(
            RAW_HIGHLIGHT_RECON_START,
            RAW_SENSOR_CLIP_THRESHOLD,
            sanitized_raw[ch],
        );
        wb_rgb[ch] + (max_wb - wb_rgb[ch]).max(0.0) * clip_t
    });

    let min_rec = rec_rgb[0].min(rec_rgb[1]).min(rec_rgb[2]);
    let max_rec = rec_rgb[0].max(rec_rgb[1]).max(rec_rgb[2]);
    let neutral_luma = LUMA_R * rec_rgb[0] + LUMA_G * rec_rgb[1] + LUMA_B * rec_rgb[2];

    let min_raw = sanitized_raw[0].min(sanitized_raw[1]).min(sanitized_raw[2]);
    let raw_all_clip_blend = smoothstep_scalar(
        RAW_HIGHLIGHT_RECON_START,
        RAW_SENSOR_CLIP_THRESHOLD,
        min_raw,
    );
    let raw_peak_clip = smoothstep_scalar(
        RAW_HIGHLIGHT_RECON_START,
        RAW_SENSOR_CLIP_THRESHOLD,
        max_raw,
    );
    let highlight_floor_blend =
        smoothstep_scalar(POST_WB_NEUTRAL_MIN_START, POST_WB_NEUTRAL_MIN_END, min_rec);
    let post_wb_peak_blend =
        smoothstep_scalar(POST_WB_CLIP_CEILING, POST_WB_NEUTRAL_MAX_END, max_rec);
    let clipped_highlight_blend = highlight_floor_blend * raw_peak_clip.max(post_wb_peak_blend);

    let excess = (max_rec - POST_WB_CLIP_CEILING).max(0.0);
    let gamut_rolloff = (excess / (POST_WB_GAMUT_DESAT_SLOPE + excess)) * highlight_floor_blend;

    let blend = raw_all_clip_blend
        .max(clipped_highlight_blend)
        .max(gamut_rolloff)
        .clamp(0.0, 1.0);
    rec_rgb.map(|ch| ch + (neutral_luma - ch) * blend)
}

const WB_SIMD_LANES: usize = 8;
#[cfg(not(target_arch = "wasm32"))]
const WB_PARALLEL_CHUNK_PIXELS: usize = 4_096;

#[inline]
fn smoothstep_simd(edge0: f32, edge1: f32, x: f32x8) -> f32x8 {
    let inv_span = 1.0 / (edge1 - edge0);
    let t = ((x - f32x8::splat(edge0)) * f32x8::splat(inv_span))
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    t * t * (f32x8::splat(3.0) - f32x8::splat(2.0) * t)
}

#[inline]
fn reconstruct_clipped_block_simd(
    raw: [f32x8; RGB_CHANNELS],
    wb: [f32x8; RGB_CHANNELS],
    max_raw: f32x8,
    max_wb: f32x8,
    uniform_wb: bool,
) -> [f32x8; RGB_CHANNELS] {
    let ct_r = smoothstep_simd(RAW_HIGHLIGHT_RECON_START, RAW_SENSOR_CLIP_THRESHOLD, raw[0]);
    let ct_g = smoothstep_simd(RAW_HIGHLIGHT_RECON_START, RAW_SENSOR_CLIP_THRESHOLD, raw[1]);
    let ct_b = smoothstep_simd(RAW_HIGHLIGHT_RECON_START, RAW_SENSOR_CLIP_THRESHOLD, raw[2]);
    let rec_r = wb[0] + (max_wb - wb[0]).max(f32x8::ZERO) * ct_r;
    let rec_g = wb[1] + (max_wb - wb[1]).max(f32x8::ZERO) * ct_g;
    let rec_b = wb[2] + (max_wb - wb[2]).max(f32x8::ZERO) * ct_b;

    let min_rec = rec_r.min(rec_g).min(rec_b);
    let max_rec = rec_r.max(rec_g).max(rec_b);
    let neutral_luma =
        f32x8::splat(LUMA_R) * rec_r + f32x8::splat(LUMA_G) * rec_g + f32x8::splat(LUMA_B) * rec_b;
    let min_raw = raw[0].min(raw[1]).min(raw[2]);

    let raw_all = smoothstep_simd(
        RAW_HIGHLIGHT_RECON_START,
        RAW_SENSOR_CLIP_THRESHOLD,
        min_raw,
    );
    let raw_peak = smoothstep_simd(
        RAW_HIGHLIGHT_RECON_START,
        RAW_SENSOR_CLIP_THRESHOLD,
        max_raw,
    );
    let hi_floor = smoothstep_simd(POST_WB_NEUTRAL_MIN_START, POST_WB_NEUTRAL_MIN_END, min_rec);
    let wb_peak = smoothstep_simd(POST_WB_CLIP_CEILING, POST_WB_NEUTRAL_MAX_END, max_rec);
    let clipped_blend = hi_floor * raw_peak.max(wb_peak);

    let clip_ceil = f32x8::splat(POST_WB_CLIP_CEILING);
    let excess = (max_rec - clip_ceil).max(f32x8::ZERO);
    let gamut_rolloff = (excess / (f32x8::splat(POST_WB_GAMUT_DESAT_SLOPE) + excess)) * hi_floor;
    let blend = raw_all
        .max(clipped_blend)
        .max(gamut_rolloff)
        .max(f32x8::ZERO)
        .min(f32x8::ONE);

    let active_mask = if uniform_wb {
        max_wb.simd_gt(clip_ceil)
    } else {
        max_raw.simd_gt(f32x8::splat(RAW_HIGHLIGHT_RECON_START)) | max_wb.simd_gt(clip_ceil)
    };
    [
        active_mask.bitselect(rec_r + (neutral_luma - rec_r) * blend, wb[0]),
        active_mask.bitselect(rec_g + (neutral_luma - rec_g) * blend, wb[1]),
        active_mask.bitselect(rec_b + (neutral_luma - rec_b) * blend, wb[2]),
    ]
}

#[inline]
fn apply_wb_and_highlight_reconstruction_slice_simd(
    plane: &mut [[f32; RGB_CHANNELS]],
    wb_gains: [f32; RGB_CHANNELS],
) {
    let wg0 = wb_gains[0].max(0.0);
    let wg1 = wb_gains[1].max(0.0);
    let wg2 = wb_gains[2].max(0.0);
    let uniform_wb = (wg0.max(wg1).max(wg2) - wg0.min(wg1).min(wg2)) <= WB_EQUALITY_EPSILON;
    let g0 = f32x8::splat(wg0);
    let g1 = f32x8::splat(wg1);
    let g2 = f32x8::splat(wg2);

    let full = (plane.len() / WB_SIMD_LANES) * WB_SIMD_LANES;
    for base in (0..full).step_by(WB_SIMD_LANES) {
        let chunk = &mut plane[base..base + WB_SIMD_LANES];
        let r_raw = f32x8::from(std::array::from_fn(|k| chunk[k][0]))
            .max(f32x8::ZERO)
            .min(f32x8::ONE);
        let g_raw = f32x8::from(std::array::from_fn(|k| chunk[k][1]))
            .max(f32x8::ZERO)
            .min(f32x8::ONE);
        let b_raw = f32x8::from(std::array::from_fn(|k| chunk[k][2]))
            .max(f32x8::ZERO)
            .min(f32x8::ONE);
        let wb = [r_raw * g0, g_raw * g1, b_raw * g2];
        let max_wb = wb[0].max(wb[1]).max(wb[2]);
        let max_raw = r_raw.max(g_raw).max(b_raw);

        let needs_recon = if uniform_wb {
            max_wb.to_array().iter().any(|&v| v > POST_WB_CLIP_CEILING)
        } else {
            max_raw
                .to_array()
                .iter()
                .zip(max_wb.to_array())
                .any(|(&mr, mw)| mr > RAW_HIGHLIGHT_RECON_START || mw > POST_WB_CLIP_CEILING)
        };
        let out = if needs_recon {
            reconstruct_clipped_block_simd([r_raw, g_raw, b_raw], wb, max_raw, max_wb, uniform_wb)
        } else {
            wb
        };
        let (o0, o1, o2) = (out[0].to_array(), out[1].to_array(), out[2].to_array());
        for k in 0..WB_SIMD_LANES {
            chunk[k] = [o0[k], o1[k], o2[k]];
        }
    }
    for px in &mut plane[full..] {
        *px = neutral_highlight_blend(*px, wb_gains);
    }
}

fn apply_wb_and_highlight_reconstruction_in_place(
    plane: &mut [[f32; RGB_CHANNELS]],
    wb_gains: [f32; RGB_CHANNELS],
) {
    #[cfg(not(target_arch = "wasm32"))]
    if plane.len() >= MIN_PARALLEL_WB_PIXELS {
        plane
            .par_chunks_mut(WB_PARALLEL_CHUNK_PIXELS)
            .for_each(|chunk| apply_wb_and_highlight_reconstruction_slice_simd(chunk, wb_gains));
        return;
    }
    apply_wb_and_highlight_reconstruction_slice_simd(plane, wb_gains);
}

fn grade_scene_referred_float_plane(
    plane: Vec<[f32; RGB_CHANNELS]>,
    width: u32,
    height: u32,
    raw_recipe: &crate::recipe::FilmRecipe,
    dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
) -> Vec<u8> {
    let stock_id = raw_recipe.film_stock;
    let lut_arc = crate::presets::resolve_active_lut(stock_id).map(|l| l.floats);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);
    crate::pipeline::grading::grade_float_plane_owned_with_noise_or_fallback(
        plane, width, height, raw_recipe, lut_slice, stock_id, dng_noise,
    )
    .0
}

pub(crate) fn finish_white_balanced_raw_rgb_with_noise(
    mut float_plane: Vec<[f32; RGB_CHANNELS]>,
    width: u32,
    height: u32,
    white_balance: RawWhiteBalance,
    sanitized: &crate::recipe::FilmRecipe,
    dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
) -> RgbBuffer {
    if !white_balance.is_identity() {
        let wb_gains = [
            white_balance.gain(0),
            white_balance.gain(1),
            white_balance.gain(2),
        ];
        apply_wb_and_highlight_reconstruction_in_place(&mut float_plane, wb_gains);
    }
    let pixels = grade_scene_referred_float_plane(
        float_plane,
        width,
        height,
        &sanitized.for_raw_input(),
        dng_noise,
    );
    RgbBuffer {
        width,
        height,
        pixels,
    }
}

/// Develops a 16-bit (or 8-bit / DNG) Bayer RAW sensor buffer with explicit per-channel
/// [`RawWhiteBalance`] gains and [`FilmRecipe`](crate::recipe::FilmRecipe) grading into an 8-bit [`RgbBuffer`].
///
/// # Errors
///
/// Returns an error if `width` or `height` is zero, or if `raw_bytes` cannot be decoded.
pub fn develop_raw_to_rgb(
    raw_bytes: &[u8],
    width: u32,
    height: u32,
    cfa: BayerCfa,
    white_balance: RawWhiteBalance,
    recipe: &crate::recipe::FilmRecipe,
) -> Result<RgbBuffer, Box<dyn std::error::Error>> {
    if width == 0 || height == 0 {
        return Err("RAW dimensions must be positive".into());
    }
    let sanitized = crate::recipe::sanitize_recipe(recipe.clone());
    if let Some(dng_res) =
        crate::pipeline::negative::try_develop_dng_raw_to_rgb(raw_bytes, white_balance, &sanitized)
    {
        return dng_res;
    }
    let bayer_16_cow = normalize_bayer_input_to_u16_le(raw_bytes, width, height)?;
    let denoised_cow =
        maybe_denoise_bayer_u16_le_cpu(&bayer_16_cow, width, height, &sanitized, None)?;
    let float_plane = demosaic_bayer_u16_le_f32_with_recipe(
        &denoised_cow,
        width,
        height,
        cfa,
        sanitized.black_level,
        sanitized.dpc_threshold,
        sanitized.gic_threshold,
    )?;
    Ok(finish_white_balanced_raw_rgb_with_noise(
        float_plane,
        width,
        height,
        white_balance,
        &sanitized,
        None,
    ))
}

pub(crate) fn demosaic_bayer_u16_le(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    bayer_cfa: BayerCfa,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    demosaic_bayer_u16_le_with_recipe(u16_le_bytes, width, height, bayer_cfa, 0.0, 0.0, 0.0)
}

/// Merges multiple RGBA or Bayer RAW frames into a single high-SNR frame via temporal averaging.
///
/// # Errors
///
/// Returns an error if any frame is shorter than the expected dimensions.
pub fn merge_burst_frames<'a>(
    burst: &[&'a [u8]],
    width: u32,
    height: u32,
) -> Result<Cow<'a, [u8]>, Box<dyn std::error::Error>> {
    if burst.is_empty() {
        return Ok(Cow::Owned(Vec::new()));
    }
    if burst[0].starts_with(TIFF_LE_HEADER) || burst[0].starts_with(TIFF_BE_HEADER) {
        return crate::pipeline::negative::merge_dng_burst_to_rggb_le_bytes(burst, width, height)
            .map(Cow::Owned);
    }
    if burst.len() == SINGLE_FRAME {
        return Ok(Cow::Borrowed(burst[0]));
    }
    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or("Buffer size overflow")?;
    let expected_16bit = pixel_count
        .checked_mul(BYTES_PER_U16)
        .ok_or("Buffer size overflow")?;
    let base_len = burst[0].len();
    if base_len == expected_16bit && burst.iter().all(|f| f.len() == expected_16bit) {
        return Ok(Cow::Owned(merge_bayer_16bit_burst(
            burst,
            pixel_count,
            expected_16bit,
        )));
    }
    if base_len == pixel_count && burst.iter().all(|f| f.len() == pixel_count) {
        return Ok(Cow::Owned(merge_bayer_8bit_burst(burst, pixel_count)));
    }
    merge_aligned_rgba_burst(burst, width, height).map(Cow::Owned)
}

fn merge_bayer_16bit_burst(burst: &[&[u8]], pixel_count: usize, expected_16bit: usize) -> Vec<u8> {
    let count = u32::try_from(burst.len()).unwrap_or(1).max(1);
    let mut accum = vec![0u32; pixel_count];
    for frame in burst {
        for (acc, chunk) in accum.iter_mut().zip(frame.as_chunks::<BYTES_PER_U16>().0) {
            *acc += u32::from(u16::from_le_bytes([chunk[0], chunk[1]]));
        }
    }
    let mut merged = Vec::with_capacity(expected_16bit);
    for sum in accum {
        let avg = u16::try_from((sum / count).min(u32::from(u16::MAX))).unwrap_or(u16::MAX);
        merged.extend_from_slice(&avg.to_le_bytes());
    }
    merged
}

fn merge_bayer_8bit_burst(burst: &[&[u8]], pixel_count: usize) -> Vec<u8> {
    let count = u32::try_from(burst.len()).unwrap_or(1).max(1);
    let mut accum = vec![0u32; pixel_count];
    for frame in burst {
        for (acc, &val) in accum.iter_mut().zip(frame.iter()) {
            *acc += u32::from(val);
        }
    }
    accum
        .into_iter()
        .map(|sum| u8::try_from((sum / count).min(u32::from(u8::MAX))).unwrap_or(u8::MAX))
        .collect()
}

#[inline]
fn checked_shifted_coord(coord: usize, delta: i32, limit: usize) -> Option<usize> {
    let Ok(coord_i32) = i32::try_from(coord) else {
        return None;
    };
    let Ok(target) = usize::try_from(coord_i32 + delta) else {
        return None;
    };
    (target < limit).then_some(target)
}

fn accumulate_rgba_burst_frame(
    accumulator: &mut [u32],
    coverage: &mut [u32],
    base_frame: &[u8],
    target_frame: &[u8],
    (width, height): (u32, u32),
) {
    let offset = crate::alignment::calculate_alignment(base_frame, target_frame, width, height);
    let (width_usize, height_usize) = (width as usize, height as usize);
    let chunk_size = width_usize * RGBA_CHANNELS;
    let process_row = |(y, (row, cov_row)): (usize, (&mut [u32], &mut [u32]))| {
        let Some(target_row) = checked_shifted_coord(y, offset.dy, height_usize) else {
            return;
        };
        for (x, cov_cell) in cov_row.iter_mut().enumerate() {
            let Some(target_col) = checked_shifted_coord(x, offset.dx, width_usize) else {
                continue;
            };
            let idx = x * RGBA_CHANNELS;
            let target_idx = (target_row * width_usize + target_col) * RGBA_CHANNELS;
            for c in 0..RGBA_CHANNELS {
                row[idx + c] += u32::from(target_frame[target_idx + c]);
            }
            *cov_cell += 1;
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    accumulator
        .par_chunks_exact_mut(chunk_size)
        .zip(coverage.par_chunks_exact_mut(width_usize))
        .enumerate()
        .for_each(process_row);
    #[cfg(target_arch = "wasm32")]
    accumulator
        .chunks_exact_mut(chunk_size)
        .zip(coverage.chunks_exact_mut(width_usize))
        .enumerate()
        .for_each(process_row);
}

fn finalize_rgba_coverage_blend(accumulator: &[u32], coverage: &[u32]) -> Vec<u8> {
    let blend_pixel = |(channels, &cov): (&[u32], &u32)| -> [u8; RGBA_CHANNELS] {
        let divisor = u32::max(cov, 1);
        let max_u8 = u32::from(u8::MAX);
        std::array::from_fn(|c| {
            u8::try_from((channels[c] / divisor).min(max_u8)).unwrap_or(u8::MAX)
        })
    };
    #[cfg(not(target_arch = "wasm32"))]
    return accumulator
        .par_chunks_exact(RGBA_CHANNELS)
        .zip(coverage.par_iter())
        .flat_map(blend_pixel)
        .collect();
    #[cfg(target_arch = "wasm32")]
    accumulator
        .as_chunks::<RGBA_CHANNELS>()
        .0
        .iter()
        .map(<[u32; RGBA_CHANNELS]>::as_slice)
        .zip(coverage.iter())
        .flat_map(blend_pixel)
        .collect()
}

fn merge_aligned_rgba_burst(
    burst: &[&[u8]],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let width_usize = usize::try_from(width).map_err(|_| "Width overflow")?;
    let height_usize = usize::try_from(height).map_err(|_| "Height overflow")?;
    let total_pixels = width_usize
        .checked_mul(height_usize)
        .ok_or("Buffer size overflow")?;
    let expected_rgba = total_pixels
        .checked_mul(RGBA_CHANNELS)
        .ok_or("Buffer size overflow")?;
    for (idx, frame) in burst.iter().enumerate() {
        if frame.len() < expected_rgba {
            return Err(format!(
                "Burst frame at index {idx} length {} is shorter than expected bounds {expected_rgba}",
                frame.len()
            )
            .into());
        }
    }
    let base_frame = burst[0];
    let mut accumulator: Vec<u32> = base_frame[..expected_rgba]
        .iter()
        .map(|&v| u32::from(v))
        .collect();
    let mut coverage = vec![1_u32; total_pixels];
    for target_frame in burst.iter().skip(SINGLE_FRAME) {
        accumulate_rgba_burst_frame(
            &mut accumulator,
            &mut coverage,
            base_frame,
            target_frame,
            (width, height),
        );
    }
    Ok(finalize_rgba_coverage_blend(&accumulator, &coverage))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simd_wb_and_highlight_reconstruction_matches_scalar_across_regimes() {
        let mut samples = Vec::new();
        for i in 0..35_u32 {
            #[expect(clippy::cast_precision_loss, reason = "small test index fits in f32")]
            let t = i as f32 / 34.0;
            samples.push([
                t,
                (t * 0.85 + 0.1).min(1.0),
                (1.0 - t * 0.5).clamp(0.0, 1.0),
            ]);
        }
        samples.push([0.99, 0.99, 0.99]);
        samples.push([1.0, 0.2, 0.1]);
        for wb in [[1.0_f32, 1.0, 1.0], [1.85, 1.0, 1.42], [2.2, 1.0, 0.9]] {
            let mut simd = samples.clone();
            apply_wb_and_highlight_reconstruction_in_place(&mut simd, wb);
            for (idx, (&got, &src)) in simd.iter().zip(&samples).enumerate() {
                let expected = neutral_highlight_blend(src, wb);
                for ch in 0..RGB_CHANNELS {
                    assert!(
                        (got[ch] - expected[ch]).abs() < 1.0e-6,
                        "WB SIMD mismatch wb={wb:?} px={idx} ch={ch}: got={} expected={}",
                        got[ch],
                        expected[ch]
                    );
                }
            }
        }
    }
}
