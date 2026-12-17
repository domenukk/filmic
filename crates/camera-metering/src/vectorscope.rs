//! Deterministic `wide::f32x8` SIMD 2D Ottosson `OKab` polar chromaticity vectorscope (`64×64`)
//! and 2D logarithmic RGB parade (`3×64×64`), bit-matched to `scopes_accumulate.tmpl.wgsl`.

use wide::f32x8;

/// Edge dimension (`64`) of the square 2D `OKab` vectorscope grid (`4,096` bins).
pub const VECTORSCOPE_GRID_DIM: usize = 64;
/// Total bin count (`4,096`) in the 2D `OKab` vectorscope grid.
pub const VECTORSCOPE_BIN_COUNT: usize = VECTORSCOPE_GRID_DIM * VECTORSCOPE_GRID_DIM;
/// Zero-saturation neutral grey center coordinate (`32`) inside `0..64`.
pub const VECTORSCOPE_CENTER_COORD: usize = VECTORSCOPE_GRID_DIM / 2;

/// Channel lane count (`3`: Red, Green, Blue) in the 2D RGB parade.
pub const RGB_PARADE_LANE_COUNT: usize = 3;
/// Horizontal column count (`64`) per channel lane in the 2D RGB parade.
pub const RGB_PARADE_COLS: usize = 64;
/// Vertical IRE rows (`64`, `0` = `0 IRE`, `63` = `100 IRE`) per parade column.
pub const RGB_PARADE_ROWS: usize = 64;
/// Bins per channel lane (`4,096`) in the 2D RGB parade.
pub const RGB_PARADE_PLANE_BINS: usize = RGB_PARADE_COLS * RGB_PARADE_ROWS;
/// Total bin count (`12,288`) in the 2D RGB parade.
pub const RGB_PARADE_BIN_COUNT: usize = RGB_PARADE_LANE_COUNT * RGB_PARADE_PLANE_BINS;
/// Logarithmic density gain `g` in `ln(1 + g * count / max_count) / ln(1 + g)`.
pub const SCOPE_LOG_DENSITY_GAIN: f32 = 15.0;

const SIMD_LANES: usize = 8;
const INV_U8_MAX: f32 = 1.0 / 255.0;
const SRGB_CUTOFF: u8 = 10;
const POLY: [f32; 6] = [
    0.071_182_1,
    -0.298_127_94,
    0.758_879,
    0.494_334_5,
    -0.027_306_11,
    0.001_038_47,
];
const CBRT_FLOOR: f32 = 1.0e-12;
const CBRT_MAGIC: u32 = 0x2A51_37A0;
const ONE_THIRD: f32 = 0.333_333_34;
const OKAB_ROT_COS: f32 = 0.270_600_44;
const OKAB_ROT_SIN: f32 = 0.962_691_8;
const OKAB_DISC_SCALE: f32 = 2.40;
const OKAB_MAX_DISC_R: f32 = 0.96;
const ACHROMATIC_EPS_SQ: f32 = 1.0e-12;
const CENTER_BIN: usize =
    VECTORSCOPE_CENTER_COORD * VECTORSCOPE_GRID_DIM + VECTORSCOPE_CENTER_COORD;

/// Raw integer `u32` histogram counts prior to logarithmic `[0.0..=1.0]` normalization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawScopes2dCounts {
    /// `64 × 64 = 4,096` `OKab` polar vectorscope pixel counts (`gy * 64 + gx`).
    pub vectorscope_counts: Vec<u32>,
    /// `3 × 64 × 64 = 12,288` RGB parade pixel counts (`(lane * 64 + cx) * 64 + ry`).
    pub rgb_parade_counts: Vec<u32>,
}

/// Normalized `[0.0..=1.0]` logarithmic 2D scope density grids.
#[derive(Debug, Clone, PartialEq)]
pub struct NormalizedScopes2dBins {
    /// `64 × 64 = 4,096` normalized `[0.0..=1.0]` `OKab` vectorscope density bins.
    pub vectorscope_bins: Vec<f32>,
    /// `3 × 64 × 64 = 12,288` normalized `[0.0..=1.0]` RGB parade density bins.
    pub rgb_parade_bins: Vec<f32>,
}

#[inline]
fn srgb_u8_to_lin_scalar(v: u8) -> f32 {
    let c = f32::from(v) * INV_U8_MAX;
    if v <= SRGB_CUTOFF {
        return c * (1.0 / 12.92);
    }
    let u = (c + 0.055) * (1.0 / 1.055);
    ((((POLY[0] * u + POLY[1]) * u + POLY[2]) * u + POLY[3]) * u + POLY[4]) * u + POLY[5]
}

#[inline]
fn srgb_u8_lanes_to_lin_simd(lanes: [u8; SIMD_LANES]) -> f32x8 {
    let c = f32x8::from(lanes.map(f32::from)) * f32x8::splat(INV_U8_MAX);
    let u = (c + f32x8::splat(0.055)) * f32x8::splat(1.0 / 1.055);
    let poly =
        (((((f32x8::splat(POLY[0]) * u + f32x8::splat(POLY[1])) * u + f32x8::splat(POLY[2])) * u
            + f32x8::splat(POLY[3]))
            * u
            + f32x8::splat(POLY[4]))
            * u
            + f32x8::splat(POLY[5]))
        .to_array();
    let lo = (c * f32x8::splat(1.0 / 12.92)).to_array();
    f32x8::from(std::array::from_fn(|i| {
        if lanes[i] <= SRGB_CUTOFF {
            lo[i]
        } else {
            poly[i]
        }
    }))
}

#[inline]
fn cbrt_scalar(x: f32) -> f32 {
    if x <= CBRT_FLOOR {
        return 0.0;
    }
    let mut y = f32::from_bits((x.to_bits() / 3).wrapping_add(CBRT_MAGIC));
    for _ in 0..3 {
        y = ONE_THIRD * (2.0 * y + x / (y * y));
    }
    y
}

#[inline]
fn cbrt_simd(x: f32x8) -> f32x8 {
    let arr = x.to_array();
    let mut y = f32x8::from(std::array::from_fn(|i| {
        if arr[i] <= CBRT_FLOOR {
            1.0
        } else {
            f32::from_bits((arr[i].to_bits() / 3).wrapping_add(CBRT_MAGIC))
        }
    }));
    for _ in 0..3 {
        y = f32x8::splat(ONE_THIRD) * (f32x8::splat(2.0) * y + x / (y * y));
    }
    let r = y.to_array();
    f32x8::from(std::array::from_fn(|i| {
        if arr[i] <= CBRT_FLOOR { 0.0 } else { r[i] }
    }))
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "vectorscope coords clamped to [0.0, 63.0] fit in usize"
)]
fn finish_bin(mut u_d: f32, mut v_d: f32) -> usize {
    let r_sq = u_d * u_d + v_d * v_d;
    if r_sq > OKAB_MAX_DISC_R * OKAB_MAX_DISC_R {
        let sc = OKAB_MAX_DISC_R / r_sq.sqrt();
        u_d *= sc;
        v_d *= sc;
    }
    let gx = ((0.5 + 0.5 * u_d) * 64.0).floor().clamp(0.0, 63.0) as usize;
    let gy = ((0.5 - 0.5 * v_d) * 64.0).floor().clamp(0.0, 63.0) as usize;
    gy * VECTORSCOPE_GRID_DIM + gx
}

/// Maps one 8-bit `sRGB` pixel `[r, g, b]` to its `64 × 64` `OKab` vectorscope bin index (`0..4096`).
#[inline]
#[must_use]
pub fn compute_okab_vectorscope_bin_scalar([ru, gu, bu]: [u8; 3]) -> usize {
    if ru == gu && gu == bu {
        return CENTER_BIN;
    }
    let (lr, lg, lb) = (
        srgb_u8_to_lin_scalar(ru),
        srgb_u8_to_lin_scalar(gu),
        srgb_u8_to_lin_scalar(bu),
    );
    let l_ = cbrt_scalar((0.412_221_47 * lr + 0.536_332_54 * lg + 0.051_445_99 * lb).max(0.0));
    let m_ = cbrt_scalar((0.211_903_5 * lr + 0.680_699_5 * lg + 0.107_396_96 * lb).max(0.0));
    let s_ = cbrt_scalar((0.088_302_46 * lr + 0.281_718_84 * lg + 0.629_978_7 * lb).max(0.0));
    let ok_a = 1.977_998_5 * l_ - 2.428_592_2 * m_ + 0.450_593_7 * s_;
    let ok_b = 0.025_904_04 * l_ + 0.782_771_77 * m_ - 0.808_675_8 * s_;
    if ok_a * ok_a + ok_b * ok_b <= ACHROMATIC_EPS_SQ {
        return CENTER_BIN;
    }
    finish_bin(
        OKAB_DISC_SCALE * (OKAB_ROT_COS * ok_a - OKAB_ROT_SIN * ok_b),
        OKAB_DISC_SCALE * (OKAB_ROT_SIN * ok_a + OKAB_ROT_COS * ok_b),
    )
}

#[inline]
fn okab_bins_simd(blk: &[[u8; 3]; SIMD_LANES]) -> [usize; SIMD_LANES] {
    let (ru, gu, bu) = (blk.map(|p| p[0]), blk.map(|p| p[1]), blk.map(|p| p[2]));
    let (lr, lg, lb) = (
        srgb_u8_lanes_to_lin_simd(ru),
        srgb_u8_lanes_to_lin_simd(gu),
        srgb_u8_lanes_to_lin_simd(bu),
    );
    let l_ = cbrt_simd(
        (f32x8::splat(0.412_221_47) * lr
            + f32x8::splat(0.536_332_54) * lg
            + f32x8::splat(0.051_445_99) * lb)
            .max(f32x8::ZERO),
    );
    let m_ = cbrt_simd(
        (f32x8::splat(0.211_903_5) * lr
            + f32x8::splat(0.680_699_5) * lg
            + f32x8::splat(0.107_396_96) * lb)
            .max(f32x8::ZERO),
    );
    let s_ = cbrt_simd(
        (f32x8::splat(0.088_302_46) * lr
            + f32x8::splat(0.281_718_84) * lg
            + f32x8::splat(0.629_978_7) * lb)
            .max(f32x8::ZERO),
    );
    let ok_a = f32x8::splat(1.977_998_5) * l_ - f32x8::splat(2.428_592_2) * m_
        + f32x8::splat(0.450_593_7) * s_;
    let ok_b = f32x8::splat(0.025_904_04) * l_ + f32x8::splat(0.782_771_77) * m_
        - f32x8::splat(0.808_675_8) * s_;
    let (sc, rc, rs) = (
        f32x8::splat(OKAB_DISC_SCALE),
        f32x8::splat(OKAB_ROT_COS),
        f32x8::splat(OKAB_ROT_SIN),
    );
    let ua = (sc * (rc * ok_a - rs * ok_b)).to_array();
    let va = (sc * (rs * ok_a + rc * ok_b)).to_array();
    let csq = (ok_a * ok_a + ok_b * ok_b).to_array();
    std::array::from_fn(|l| {
        if (ru[l] == gu[l] && gu[l] == bu[l]) || csq[l] <= ACHROMATIC_EPS_SQ {
            CENTER_BIN
        } else {
            finish_bin(ua[l], va[l])
        }
    })
}

fn accumulate_2d_scopes_wide_rows(
    pixels: &[[u8; 3]],
    iw: usize,
    vectorscope_counts: &mut [u32],
    rgb_parade_counts: &mut [u32],
) {
    let col_lut: Vec<usize> = (0..iw)
        .map(|x| ((x * RGB_PARADE_COLS) / iw).min(RGB_PARADE_COLS - 1) * RGB_PARADE_ROWS)
        .collect();
    for row in pixels.chunks_exact(iw) {
        let (blks, rem) = row.as_chunks::<SIMD_LANES>();
        for (bi, blk) in blks.iter().enumerate() {
            let vbins = okab_bins_simd(blk);
            for l in 0..SIMD_LANES {
                let [r, g, b] = blk[l];
                let cb = col_lut[bi * SIMD_LANES + l];
                rgb_parade_counts[cb + usize::from(r >> 2)] += 1;
                rgb_parade_counts[RGB_PARADE_PLANE_BINS + cb + usize::from(g >> 2)] += 1;
                rgb_parade_counts[2 * RGB_PARADE_PLANE_BINS + cb + usize::from(b >> 2)] += 1;
                vectorscope_counts[vbins[l]] += 1;
            }
        }
        let base = blks.len() * SIMD_LANES;
        for (i, &px) in rem.iter().enumerate() {
            let cb = col_lut[base + i];
            rgb_parade_counts[cb + usize::from(px[0] >> 2)] += 1;
            rgb_parade_counts[RGB_PARADE_PLANE_BINS + cb + usize::from(px[1] >> 2)] += 1;
            rgb_parade_counts[2 * RGB_PARADE_PLANE_BINS + cb + usize::from(px[2] >> 2)] += 1;
            vectorscope_counts[compute_okab_vectorscope_bin_scalar(px)] += 1;
        }
    }
}

fn accumulate_2d_scopes_narrow_rows(
    pixels: &[[u8; 3]],
    iw: usize,
    vectorscope_counts: &mut [u32],
    rgb_parade_counts: &mut [u32],
) {
    // When `width < RGB_PARADE_COLS` (e.g. `48×64` portrait live-scope thumbnails), each source
    // column spans a contiguous half-open range `[c_start, c_end)` partitioning `0..RGB_PARADE_COLS`
    // without gaps or overlaps so zero empty vertical stripes appear across any RGB lane.
    let col_spans: Vec<(usize, usize)> = (0..iw)
        .map(|x| {
            let c_start = ((x * RGB_PARADE_COLS) / iw).min(RGB_PARADE_COLS - 1);
            let c_end = (((x + 1) * RGB_PARADE_COLS) / iw)
                .max(c_start + 1)
                .min(RGB_PARADE_COLS);
            (c_start, c_end)
        })
        .collect();
    for row in pixels.chunks_exact(iw) {
        let (blks, rem) = row.as_chunks::<SIMD_LANES>();
        for (bi, blk) in blks.iter().enumerate() {
            let vbins = okab_bins_simd(blk);
            for l in 0..SIMD_LANES {
                let [r, g, b] = blk[l];
                let (c_start, c_end) = col_spans[bi * SIMD_LANES + l];
                let (rb, gb, bb) = (
                    usize::from(r >> 2),
                    usize::from(g >> 2),
                    usize::from(b >> 2),
                );
                for cx in c_start..c_end {
                    let cb = cx * RGB_PARADE_ROWS;
                    rgb_parade_counts[cb + rb] += 1;
                    rgb_parade_counts[RGB_PARADE_PLANE_BINS + cb + gb] += 1;
                    rgb_parade_counts[2 * RGB_PARADE_PLANE_BINS + cb + bb] += 1;
                }
                vectorscope_counts[vbins[l]] += 1;
            }
        }
        let base = blks.len() * SIMD_LANES;
        for (i, &px) in rem.iter().enumerate() {
            let (c_start, c_end) = col_spans[base + i];
            let (rb, gb, bb) = (
                usize::from(px[0] >> 2),
                usize::from(px[1] >> 2),
                usize::from(px[2] >> 2),
            );
            for cx in c_start..c_end {
                let cb = cx * RGB_PARADE_ROWS;
                rgb_parade_counts[cb + rb] += 1;
                rgb_parade_counts[RGB_PARADE_PLANE_BINS + cb + gb] += 1;
                rgb_parade_counts[2 * RGB_PARADE_PLANE_BINS + cb + bb] += 1;
            }
            vectorscope_counts[compute_okab_vectorscope_bin_scalar(px)] += 1;
        }
    }
}

/// Accumulates raw integer `u32` counts for the `64 × 64` `OKab` vectorscope and `3 × 64 × 64`
/// RGB parade via `wide::f32x8` SIMD, matching the WGSL GPU kernel bit-for-bit.
#[must_use]
pub fn compute_2d_scopes_counts_rgb8_simd(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
) -> RawScopes2dCounts {
    let mut vectorscope_counts = vec![0_u32; VECTORSCOPE_BIN_COUNT];
    let mut rgb_parade_counts = vec![0_u32; RGB_PARADE_BIN_COUNT];
    let (iw, ih) = (width as usize, height as usize);
    let Some(expected) = iw.checked_mul(ih).and_then(|px| px.checked_mul(3)) else {
        return RawScopes2dCounts {
            vectorscope_counts,
            rgb_parade_counts,
        };
    };
    if iw == 0 || ih == 0 || rgb_bytes.len() < expected {
        return RawScopes2dCounts {
            vectorscope_counts,
            rgb_parade_counts,
        };
    }
    let pixels = rgb_bytes[..expected].as_chunks::<3>().0;
    if iw >= RGB_PARADE_COLS {
        accumulate_2d_scopes_wide_rows(pixels, iw, &mut vectorscope_counts, &mut rgb_parade_counts);
    } else {
        accumulate_2d_scopes_narrow_rows(
            pixels,
            iw,
            &mut vectorscope_counts,
            &mut rgb_parade_counts,
        );
    }
    RawScopes2dCounts {
        vectorscope_counts,
        rgb_parade_counts,
    }
}

#[inline]
fn u32_count_f32(val: u32) -> f32 {
    f32::from(u16::try_from(val >> 16).unwrap_or(0)) * 65_536.0
        + f32::from(u16::try_from(val & 0xFFFF).unwrap_or(0))
}

/// Normalizes raw `u32` histogram counts into `[0.0, 1.0]` via logarithmic density compression.
#[must_use]
pub fn normalize_scope_counts_logarithmic(counts: &[u32]) -> Vec<f32> {
    let max_c = counts.iter().copied().max().unwrap_or(0);
    if max_c == 0 {
        return vec![0.0_f32; counts.len()];
    }
    let inv_max = 1.0 / u32_count_f32(max_c);
    let inv_log = 1.0 / (1.0 + SCOPE_LOG_DENSITY_GAIN).ln();
    counts
        .iter()
        .map(|&c| {
            if c == 0 {
                0.0
            } else {
                ((1.0 + SCOPE_LOG_DENSITY_GAIN * (u32_count_f32(c) * inv_max)).ln() * inv_log)
                    .clamp(0.0, 1.0)
            }
        })
        .collect()
}

/// Normalizes [`RawScopes2dCounts`] into [`NormalizedScopes2dBins`].
#[must_use]
pub fn normalize_2d_scopes_counts(raw: &RawScopes2dCounts) -> NormalizedScopes2dBins {
    NormalizedScopes2dBins {
        vectorscope_bins: normalize_scope_counts_logarithmic(&raw.vectorscope_counts),
        rgb_parade_bins: normalize_scope_counts_logarithmic(&raw.rgb_parade_counts),
    }
}

/// Computes normalized `[0.0..=1.0]` 2D `OKab` vectorscope and RGB parade grids via `wide::f32x8` SIMD.
#[must_use]
pub fn compute_2d_scopes_rgb8_simd(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
) -> NormalizedScopes2dBins {
    normalize_2d_scopes_counts(&compute_2d_scopes_counts_rgb8_simd(
        rgb_bytes, width, height,
    ))
}
