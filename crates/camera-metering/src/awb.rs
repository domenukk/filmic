//! Auto white balance illuminant estimation (`GrayWorld`, `WeightedGrayWorld`, `WhitePatch`) with
//! optional ROI/face bounding-box weighting, `wide::f32x8` SIMD inner loops, and Rayon parallel
//! reduction.

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use wide::f32x8;

pub(crate) const LUMA_R: f32 = 0.2126;
pub(crate) const LUMA_G: f32 = 0.7152;
pub(crate) const LUMA_B: f32 = 0.0722;
pub(crate) const DAYLIGHT_REFERENCE_K: f32 = 5500.0;

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PIXELS_PER_TASK: usize = 16_384;
const SIMD_LANES: usize = 8;
const SIMD_FLUSH_BLOCKS: usize = 64;
const MIN_WB_CHANNEL: f32 = 0.1;
const MIN_ESTIMATED_TEMP_K: f32 = 2000.0;
const MAX_ESTIMATED_TEMP_K: f32 = 12_000.0;
const MAX_TINT_ABS: f32 = 100.0;
const WEIGHTED_LUMA_MIN: f32 = 10.0;
const WEIGHTED_LUMA_MAX: f32 = 245.0;
const WEIGHTED_SAT_MAX: f32 = 0.5;
const RGB_CHANNEL_COUNT_F64: f64 = 3.0;

/// Auto white balance illuminant estimation algorithm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AwbMethod {
    /// Uniform Gray-World average across all pixels.
    GrayWorld,
    /// Weighted Gray-World excluding clipped (`< 10`, `> 245`) and high-saturation (`> 0.5`) pixels.
    #[default]
    WeightedGrayWorld,
    /// White-Patch per-channel peak normalization.
    WhitePatch,
}

/// Per-channel multiplicative white balance gains.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AwbGains {
    /// Red channel gain multiplier.
    pub r: f32,
    /// Green channel gain multiplier.
    pub g: f32,
    /// Blue channel gain multiplier.
    pub b: f32,
}

/// Pixel bounding box boosted during face/subject-weighted auto white balance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundingBox {
    /// Inclusive left pixel column.
    pub x_min: u32,
    /// Inclusive top pixel row.
    pub y_min: u32,
    /// Inclusive right pixel column.
    pub x_max: u32,
    /// Inclusive bottom pixel row.
    pub y_max: u32,
}

/// Auto white balance gains paired with estimated correlated color temperature (`K`) and tint.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AwbEstimate {
    /// Red channel gain multiplier.
    pub r_gain: f32,
    /// Green channel gain multiplier.
    pub g_gain: f32,
    /// Blue channel gain multiplier.
    pub b_gain: f32,
    /// Estimated scene correlated color temperature in Kelvin (`2000.0..=12000.0`).
    pub estimated_temperature_k: f32,
    /// Estimated green/magenta tint (`-100.0..=100.0`).
    pub estimated_tint: f32,
}

const UNITY_GAINS: AwbGains = AwbGains {
    r: 1.0,
    g: 1.0,
    b: 1.0,
};

#[derive(Clone, Copy, Default)]
struct RgbWeightSums {
    r: f64,
    g: f64,
    b: f64,
    w: f64,
}

impl RgbWeightSums {
    #[inline]
    const fn add(self, other: Self) -> Self {
        Self {
            r: self.r + other.r,
            g: self.g + other.g,
            b: self.b + other.b,
            w: self.w + other.w,
        }
    }
}

#[inline]
fn face_weight_at(idx: usize, width: u32, bbox: &BoundingBox, weight: f32) -> f64 {
    let i = u32::try_from(idx).unwrap_or(0);
    let (x, y) = (i % width, i / width);
    if x >= bbox.x_min && x <= bbox.x_max && y >= bbox.y_min && y <= bbox.y_max {
        f64::from(weight)
    } else {
        1.0
    }
}

#[inline]
fn face_weights_simd(start_idx: usize, width: u32, bbox: &BoundingBox, weight: f32) -> f32x8 {
    let start = u32::try_from(start_idx).unwrap_or(0);
    let y0 = start / width;
    let x0 = start % width;
    let lanes_u32 = u32::try_from(SIMD_LANES).unwrap_or(8);
    if x0.saturating_add(lanes_u32) <= width {
        if y0 < bbox.y_min
            || y0 > bbox.y_max
            || x0.saturating_add(lanes_u32) <= bbox.x_min
            || x0 > bbox.x_max
        {
            return f32x8::ONE;
        }
        if x0 >= bbox.x_min && x0 + lanes_u32 - 1 <= bbox.x_max {
            return f32x8::splat(weight);
        }
    }
    f32x8::from(std::array::from_fn(|lane| {
        let i = start.wrapping_add(u32::try_from(lane).unwrap_or(0));
        let (x, y) = (i % width, i / width);
        if x >= bbox.x_min && x <= bbox.x_max && y >= bbox.y_min && y <= bbox.y_max {
            weight
        } else {
            1.0
        }
    }))
}

fn gains_from_averages(avg_r: f64, avg_g: f64, avg_b: f64) -> AwbGains {
    let gray = (avg_r + avg_g + avg_b) / RGB_CHANNEL_COUNT_F64;
    let g = |avg: f64| -> f32 {
        if avg > 0.0 {
            #[expect(clippy::cast_possible_truncation, reason = "AWB gain ratio fits f32")]
            {
                (gray / avg) as f32
            }
        } else {
            1.0
        }
    };
    AwbGains {
        r: g(avg_r),
        g: g(avg_g),
        b: g(avg_b),
    }
}

fn gains_from_sums(sums: RgbWeightSums) -> AwbGains {
    if sums.w < 1.0 {
        UNITY_GAINS
    } else {
        gains_from_averages(sums.r / sums.w, sums.g / sums.w, sums.b / sums.w)
    }
}

#[inline]
fn load_rgb_lanes(blk: &[[u8; 3]; SIMD_LANES]) -> (f32x8, f32x8, f32x8) {
    (
        f32x8::from(blk.map(|p| f32::from(p[0]))),
        f32x8::from(blk.map(|p| f32::from(p[1]))),
        f32x8::from(blk.map(|p| f32::from(p[2]))),
    )
}

#[inline]
fn flush_simd_accumulators(
    sums: &mut RgbWeightSums,
    acc_r: &mut f32x8,
    acc_g: &mut f32x8,
    acc_b: &mut f32x8,
    acc_w: &mut f32x8,
) {
    sums.r += f64::from(acc_r.reduce_add());
    sums.g += f64::from(acc_g.reduce_add());
    sums.b += f64::from(acc_b.reduce_add());
    sums.w += f64::from(acc_w.reduce_add());
    *acc_r = f32x8::ZERO;
    *acc_g = f32x8::ZERO;
    *acc_b = f32x8::ZERO;
    *acc_w = f32x8::ZERO;
}

fn gray_world_slice_simd(
    pixels: &[[u8; 3]],
    base_idx: usize,
    width: u32,
    face: Option<(&BoundingBox, f32)>,
) -> RgbWeightSums {
    let (blocks, tail) = pixels.as_chunks::<SIMD_LANES>();
    let mut sums = RgbWeightSums::default();
    let (mut acc_r, mut acc_g, mut acc_b, mut acc_w) =
        (f32x8::ZERO, f32x8::ZERO, f32x8::ZERO, f32x8::ZERO);

    for (blk_idx, blk) in blocks.iter().enumerate() {
        let (r_v, g_v, b_v) = load_rgb_lanes(blk);
        if let Some((bbox, weight)) = face {
            let wt_v = face_weights_simd(base_idx + blk_idx * SIMD_LANES, width, bbox, weight);
            acc_r += r_v * wt_v;
            acc_g += g_v * wt_v;
            acc_b += b_v * wt_v;
            acc_w += wt_v;
        } else {
            acc_r += r_v;
            acc_g += g_v;
            acc_b += b_v;
            acc_w += f32x8::ONE;
        }
        if (blk_idx + 1).is_multiple_of(SIMD_FLUSH_BLOCKS) {
            flush_simd_accumulators(&mut sums, &mut acc_r, &mut acc_g, &mut acc_b, &mut acc_w);
        }
    }
    flush_simd_accumulators(&mut sums, &mut acc_r, &mut acc_g, &mut acc_b, &mut acc_w);

    let tail_base = base_idx + blocks.len() * SIMD_LANES;
    for (offset, px) in tail.iter().enumerate() {
        let wt = face.map_or(1.0, |(b, w)| {
            face_weight_at(tail_base + offset, width, b, w)
        });
        sums.r += f64::from(px[0]) * wt;
        sums.g += f64::from(px[1]) * wt;
        sums.b += f64::from(px[2]) * wt;
        sums.w += wt;
    }
    sums
}

#[inline]
fn weighted_pixel_term_scalar(
    idx: usize,
    px: [u8; 3],
    width: u32,
    bbox: Option<(&BoundingBox, f32)>,
) -> RgbWeightSums {
    let (red, green, blue) = (f32::from(px[0]), f32::from(px[1]), f32::from(px[2]));
    let luma = LUMA_R * red + LUMA_G * green + LUMA_B * blue;
    if !(WEIGHTED_LUMA_MIN..=WEIGHTED_LUMA_MAX).contains(&luma) {
        return RgbWeightSums::default();
    }
    let max_ch = red.max(green).max(blue);
    let min_ch = red.min(green).min(blue);
    let sat = if max_ch > 0.0 {
        (max_ch - min_ch) / max_ch
    } else {
        0.0
    };
    if sat > WEIGHTED_SAT_MAX {
        return RgbWeightSums::default();
    }
    let fw = bbox.map_or(1.0, |(b, w)| face_weight_at(idx, width, b, w));
    let wt = f64::from(1.0 - sat) * fw;
    RgbWeightSums {
        r: f64::from(red) * wt,
        g: f64::from(green) * wt,
        b: f64::from(blue) * wt,
        w: wt,
    }
}

fn weighted_gray_world_slice_simd(
    pixels: &[[u8; 3]],
    base_idx: usize,
    width: u32,
    face: Option<(&BoundingBox, f32)>,
) -> RgbWeightSums {
    let (blocks, tail) = pixels.as_chunks::<SIMD_LANES>();
    let red_w = f32x8::splat(LUMA_R);
    let green_w = f32x8::splat(LUMA_G);
    let blue_w = f32x8::splat(LUMA_B);
    let luma_min_v = f32x8::splat(WEIGHTED_LUMA_MIN);
    let luma_max_v = f32x8::splat(WEIGHTED_LUMA_MAX);
    let sat_max_v = f32x8::splat(WEIGHTED_SAT_MAX);
    let zero_v = f32x8::ZERO;
    let one_v = f32x8::ONE;

    let mut sums = RgbWeightSums::default();
    let (mut acc_r, mut acc_g, mut acc_b, mut acc_w) = (zero_v, zero_v, zero_v, zero_v);

    for (blk_idx, blk) in blocks.iter().enumerate() {
        let (r_v, g_v, b_v) = load_rgb_lanes(blk);
        let luma_v = red_w * r_v + green_w * g_v + blue_w * b_v;
        let max_v = r_v.max(g_v).max(b_v);
        let min_v = r_v.min(g_v).min(b_v);
        let has_pos_max = max_v.simd_gt(zero_v);
        let safe_max = has_pos_max.select(max_v, one_v);
        let sat_v = has_pos_max.select((max_v - min_v) / safe_max, zero_v);
        let active =
            luma_v.simd_ge(luma_min_v) & luma_v.simd_le(luma_max_v) & sat_v.simd_le(sat_max_v);
        let fw_v = face.map_or(one_v, |(b, w)| {
            face_weights_simd(base_idx + blk_idx * SIMD_LANES, width, b, w)
        });
        let wt_v = active.select((one_v - sat_v) * fw_v, zero_v);
        acc_r += r_v * wt_v;
        acc_g += g_v * wt_v;
        acc_b += b_v * wt_v;
        acc_w += wt_v;
        if (blk_idx + 1).is_multiple_of(SIMD_FLUSH_BLOCKS) {
            flush_simd_accumulators(&mut sums, &mut acc_r, &mut acc_g, &mut acc_b, &mut acc_w);
        }
    }
    flush_simd_accumulators(&mut sums, &mut acc_r, &mut acc_g, &mut acc_b, &mut acc_w);

    let tail_base = base_idx + blocks.len() * SIMD_LANES;
    for (offset, &px) in tail.iter().enumerate() {
        sums = sums.add(weighted_pixel_term_scalar(
            tail_base + offset,
            px,
            width,
            face,
        ));
    }
    sums
}

fn white_patch_slice_simd(pixels: &[[u8; 3]]) -> (f32, f32, f32) {
    let (blocks, tail) = pixels.as_chunks::<SIMD_LANES>();
    let (mut peak_red, mut peak_green, mut peak_blue) = (f32x8::ZERO, f32x8::ZERO, f32x8::ZERO);
    for blk in blocks {
        let (r_v, g_v, b_v) = load_rgb_lanes(blk);
        peak_red = peak_red.max(r_v);
        peak_green = peak_green.max(g_v);
        peak_blue = peak_blue.max(b_v);
    }
    let mut mr = peak_red.to_array().into_iter().fold(0.0_f32, f32::max);
    let mut mg = peak_green.to_array().into_iter().fold(0.0_f32, f32::max);
    let mut mb = peak_blue.to_array().into_iter().fold(0.0_f32, f32::max);
    for px in tail {
        mr = mr.max(f32::from(px[0]));
        mg = mg.max(f32::from(px[1]));
        mb = mb.max(f32::from(px[2]));
    }
    (mr, mg, mb)
}

fn reduce_sums_over_pixels(
    pixels: &[[u8; 3]],
    slice_fn: impl Fn(&[[u8; 3]], usize) -> RgbWeightSums + Sync,
) -> RgbWeightSums {
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if pixels.len() >= MIN_PIXELS_PER_TASK * 2 {
        return pixels
            .par_chunks(MIN_PIXELS_PER_TASK)
            .enumerate()
            .map(|(chunk_idx, chunk)| slice_fn(chunk, chunk_idx * MIN_PIXELS_PER_TASK))
            .reduce(RgbWeightSums::default, RgbWeightSums::add);
    }
    slice_fn(pixels, 0)
}

/// Computes per-channel [`AwbGains`] for a packed `RGB8` image buffer.
#[must_use]
pub fn calculate_awb_gains(
    raw_buffer: &[u8],
    width: u32,
    method: AwbMethod,
    face_bounds: Option<BoundingBox>,
    face_weight: f32,
) -> AwbGains {
    let safe_w = width.max(1);
    let pixels = raw_buffer.as_chunks::<3>().0;
    if pixels.is_empty() {
        return UNITY_GAINS;
    }
    let face = face_bounds.as_ref().map(|b| (b, face_weight));
    match method {
        AwbMethod::GrayWorld => {
            let sums = reduce_sums_over_pixels(pixels, |chunk, base| {
                gray_world_slice_simd(chunk, base, safe_w, face)
            });
            gains_from_sums(sums)
        }
        AwbMethod::WeightedGrayWorld => {
            let sums = reduce_sums_over_pixels(pixels, |chunk, base| {
                weighted_gray_world_slice_simd(chunk, base, safe_w, face)
            });
            gains_from_sums(sums)
        }
        AwbMethod::WhitePatch => white_patch_gains(pixels),
    }
}

fn white_patch_gains(pixels: &[[u8; 3]]) -> AwbGains {
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    let (mr, mg, mb) = if pixels.len() >= MIN_PIXELS_PER_TASK * 2 {
        pixels
            .par_chunks(MIN_PIXELS_PER_TASK)
            .map(white_patch_slice_simd)
            .reduce(
                || (0.0, 0.0, 0.0),
                |a, c| (a.0.max(c.0), a.1.max(c.1), a.2.max(c.2)),
            )
    } else {
        white_patch_slice_simd(pixels)
    };
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    let (mr, mg, mb) = white_patch_slice_simd(pixels);
    let (sr, sg, sb) = (
        if mr <= 0.0 { 1.0 } else { mr },
        if mg <= 0.0 { 1.0 } else { mg },
        if mb <= 0.0 { 1.0 } else { mb },
    );
    let peak = sr.max(sg).max(sb);
    AwbGains {
        r: peak / sr,
        g: peak / sg,
        b: peak / sb,
    }
}

/// Computes [`AwbEstimate`] (gains + estimated `2000..=12000 K` CCT and `-100..=100` tint).
#[must_use]
pub fn estimate_awb_kelvin_and_tint(
    rgb_bytes: &[u8],
    width: u32,
    method: AwbMethod,
) -> AwbEstimate {
    let gains = calculate_awb_gains(rgb_bytes, width.max(1), method, None, 1.0);
    let estimated_temperature_k = (DAYLIGHT_REFERENCE_K
        * (gains.b / gains.r.max(MIN_WB_CHANNEL)).sqrt())
    .clamp(MIN_ESTIMATED_TEMP_K, MAX_ESTIMATED_TEMP_K);
    let estimated_tint = ((1.0 - gains.g) * MAX_TINT_ABS).clamp(-MAX_TINT_ABS, MAX_TINT_ABS);
    AwbEstimate {
        r_gain: gains.r,
        g_gain: gains.g,
        b_gain: gains.b,
        estimated_temperature_k,
        estimated_tint,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARITY_EPS: f32 = 1e-5;
    const TEST_FACE_WEIGHT: f32 = 4.5;
    const HASH_MULT_R: usize = 37;
    const HASH_MULT_G: usize = 73;
    const HASH_MULT_B: usize = 137;
    const U8_MOD: usize = 256;

    fn scalar_reference_gains(
        rgb: &[u8],
        width: u32,
        method: AwbMethod,
        face_bounds: Option<BoundingBox>,
        face_weight: f32,
    ) -> AwbGains {
        let safe_w = width.max(1);
        let pixels = rgb.as_chunks::<3>().0;
        if pixels.is_empty() {
            return UNITY_GAINS;
        }
        let face = face_bounds.as_ref().map(|b| (b, face_weight));
        match method {
            AwbMethod::GrayWorld => {
                let mut sums = RgbWeightSums::default();
                for (i, px) in pixels.iter().enumerate() {
                    let wt = face.map_or(1.0, |(b, w)| face_weight_at(i, safe_w, b, w));
                    sums.r += f64::from(px[0]) * wt;
                    sums.g += f64::from(px[1]) * wt;
                    sums.b += f64::from(px[2]) * wt;
                    sums.w += wt;
                }
                gains_from_sums(sums)
            }
            AwbMethod::WeightedGrayWorld => {
                let mut sums = RgbWeightSums::default();
                for (i, &px) in pixels.iter().enumerate() {
                    sums = sums.add(weighted_pixel_term_scalar(i, px, safe_w, face));
                }
                gains_from_sums(sums)
            }
            AwbMethod::WhitePatch => {
                let (mut mr, mut mg, mut mb) = (0.0_f32, 0.0_f32, 0.0_f32);
                for px in pixels {
                    mr = mr.max(f32::from(px[0]));
                    mg = mg.max(f32::from(px[1]));
                    mb = mb.max(f32::from(px[2]));
                }
                let (sr, sg, sb) = (
                    if mr <= 0.0 { 1.0 } else { mr },
                    if mg <= 0.0 { 1.0 } else { mg },
                    if mb <= 0.0 { 1.0 } else { mb },
                );
                let peak = sr.max(sg).max(sb);
                AwbGains {
                    r: peak / sr,
                    g: peak / sg,
                    b: peak / sb,
                }
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "modulo 256 byte values fit in u8"
    )]
    fn build_varied_rgb(width: u32, height: u32) -> Vec<u8> {
        let count = (width as usize) * (height as usize);
        let mut out = Vec::with_capacity(count * 3);
        for idx in 0..count {
            let r = ((idx.wrapping_mul(HASH_MULT_R) + 19) % U8_MOD) as u8;
            let g = ((idx.wrapping_mul(HASH_MULT_G) + 91) % U8_MOD) as u8;
            let b = ((idx.wrapping_mul(HASH_MULT_B) + 53) % U8_MOD) as u8;
            out.extend_from_slice(&[r, g, b]);
        }
        out
    }

    #[test]
    fn awb_simd_matches_scalar_reference_across_methods_and_odd_dimensions() {
        let shapes: [(u32, u32); 6] = [(1, 1), (7, 3), (8, 2), (9, 5), (67, 41), (257, 145)];
        for (w, h) in shapes {
            let rgb = build_varied_rgb(w, h);
            let bbox = BoundingBox {
                x_min: w / 4,
                y_min: h / 4,
                x_max: (w * 3) / 4,
                y_max: (h * 3) / 4,
            };
            for method in [
                AwbMethod::GrayWorld,
                AwbMethod::WeightedGrayWorld,
                AwbMethod::WhitePatch,
            ] {
                for face_opt in [None, Some(bbox)] {
                    let actual = calculate_awb_gains(&rgb, w, method, face_opt, TEST_FACE_WEIGHT);
                    let expected =
                        scalar_reference_gains(&rgb, w, method, face_opt, TEST_FACE_WEIGHT);
                    assert!(
                        (actual.r - expected.r).abs() <= PARITY_EPS
                            && (actual.g - expected.g).abs() <= PARITY_EPS
                            && (actual.b - expected.b).abs() <= PARITY_EPS,
                        "SIMD/scalar AWB mismatch for {w}x{h} {method:?} face={face_opt:?}: actual={actual:?}, expected={expected:?}"
                    );
                }
            }
        }
    }
}
