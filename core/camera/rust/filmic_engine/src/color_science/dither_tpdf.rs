//! Deterministic 0-ULP 3-channel Roberts R2 quasirandom 1-LSB Triangular PDF (TPDF) dithering
//! (`wide::f32x8` SIMD + scalar), matching `src/shaders/include/dither_tpdf.tmpl.wgsl` bit-for-bit.
//!
//! Eliminates 8-bit sky and shadow stair-step banding via two orthogonal 2D plastic-constant
//! (`phi_2 = 1.324718`) low-discrepancy generators per RGB channel, preserving
//! exact achromatic silver-gelatin neutrality (`R == G == B`) when `chroma == 0`, decorrelating
//! R/G/B across color gradients, and preserving exact `0.0 -> 0` and `1.0 -> 255` endpoints.

use wide::f32x8;

use crate::constants::{RGB_CHANNELS, U8_MAX_F32};

const SIMD_LANES: usize = 8;

const DITHER_R2_STEP_X: u32 = 0xC13F_A9A9;
const DITHER_R2_STEP_Y: u32 = 0x91E1_0DA5;

const DITHER_PHASE1_RGB: [u32; RGB_CHANNELS] = [0x159A_55E5, 0x6AE9_F96E, 0xBF39_9CF7];
const DITHER_PHASE2_RGB: [u32; RGB_CHANNELS] = [0x9E37_79B9, 0xF387_1D42, 0x48D6_C0CB];

const DITHER_INV_24BIT: f32 = 1.0 / 16_777_216.0;
const DITHER_INV_U8_SCALE: f32 = 1.0 / 255.0;
const ROUND_HALF_F32: f32 = 0.5;

#[inline]
const fn clean_unit_f32(c: f32) -> f32 {
    if c >= 0.0 { c.min(1.0) } else { 0.0 }
}

#[inline]
#[expect(
    clippy::cast_precision_loss,
    reason = "24-bit shifted u32 (< 16,777,216) fits losslessly in IEEE-754 f32 mantissa"
)]
fn u24_to_f32_exact(word: u32) -> f32 {
    (word >> 8) as f32
}

#[inline]
fn r2_tpdf_sample_channel_u32(ux: u32, uy: u32, phase1: u32, phase2: u32) -> f32 {
    let h1 = ux
        .wrapping_mul(DITHER_R2_STEP_X)
        .wrapping_add(uy.wrapping_mul(DITHER_R2_STEP_Y))
        .wrapping_add(phase1);
    let h2 = ux
        .wrapping_mul(DITHER_R2_STEP_Y)
        .wrapping_sub(uy.wrapping_mul(DITHER_R2_STEP_X))
        .wrapping_add(phase2);
    let u1 = u24_to_f32_exact(h1) * DITHER_INV_24BIT;
    let u2 = u24_to_f32_exact(h2) * DITHER_INV_24BIT;
    u1 - u2
}

#[inline]
fn apply_dither_with_tri(clean: f32, tri: f32) -> f32 {
    let amp = (clean.min(1.0 - clean) * U8_MAX_F32).clamp(0.0, 1.0);
    (clean + amp * tri * DITHER_INV_U8_SCALE).clamp(0.0, 1.0)
}

/// Applies deterministic 1-LSB 3-channel Roberts R2-TPDF dither to a single normalized `[0.0, 1.0]`
/// RGB pixel at global integer coordinates `(px, py)`, matching `apply_tpdf_dither_rgb` in WGSL.
#[inline]
#[must_use]
pub fn apply_tpdf_dither_rgb_cpu(
    rgb: [f32; RGB_CHANNELS],
    coords: (i32, i32),
) -> [f32; RGB_CHANNELS] {
    let r = clean_unit_f32(rgb[0]);
    let g = clean_unit_f32(rgb[1]);
    let b = clean_unit_f32(rgb[2]);
    let ux = coords.0.cast_unsigned();
    let uy = coords.1.cast_unsigned();

    let tri_g = r2_tpdf_sample_channel_u32(ux, uy, DITHER_PHASE1_RGB[1], DITHER_PHASE2_RGB[1]);
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let chroma_mix = ((max_c - min_c) * U8_MAX_F32).clamp(0.0, 1.0);
    if chroma_mix <= 0.0 {
        return [
            apply_dither_with_tri(r, tri_g),
            apply_dither_with_tri(g, tri_g),
            apply_dither_with_tri(b, tri_g),
        ];
    }
    let raw_r = r2_tpdf_sample_channel_u32(ux, uy, DITHER_PHASE1_RGB[0], DITHER_PHASE2_RGB[0]);
    let raw_b = r2_tpdf_sample_channel_u32(ux, uy, DITHER_PHASE1_RGB[2], DITHER_PHASE2_RGB[2]);
    let tri_r = tri_g + (raw_r - tri_g) * chroma_mix;
    let tri_b = tri_g + (raw_b - tri_g) * chroma_mix;
    [
        apply_dither_with_tri(r, tri_r),
        apply_dither_with_tri(g, tri_g),
        apply_dither_with_tri(b, tri_b),
    ]
}

/// Quantizes a single normalized `[0.0, 1.0]` RGB pixel to 8-bit `u8` with 1-LSB 3-channel R2-TPDF dither.
#[inline]
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "dithered channels are clamped to [0.0, 1.0] and scaled to [0.0, 255.5] before u8 cast"
)]
pub fn quantize_rgb_tpdf_dither_scalar(
    rgb: [f32; RGB_CHANNELS],
    coords: (i32, i32),
) -> [u8; RGB_CHANNELS] {
    apply_tpdf_dither_rgb_cpu(rgb, coords).map(|d| (d * U8_MAX_F32 + ROUND_HALF_F32) as u8)
}

#[inline]
fn r2_tpdf_channel_lanes(base_ux: u32, uy: u32, ch: usize) -> f32x8 {
    let p1 = DITHER_PHASE1_RGB[ch];
    let p2 = DITHER_PHASE2_RGB[ch];
    let inv24 = f32x8::splat(DITHER_INV_24BIT);
    let uy_y1 = uy.wrapping_mul(DITHER_R2_STEP_Y).wrapping_add(p1);
    let uy_y2 = p2.wrapping_sub(uy.wrapping_mul(DITHER_R2_STEP_X));
    let u1_raw: [f32; SIMD_LANES] = std::array::from_fn(|lane| {
        let ux = base_ux.wrapping_add(u32::try_from(lane).unwrap_or(0));
        u24_to_f32_exact(ux.wrapping_mul(DITHER_R2_STEP_X).wrapping_add(uy_y1))
    });
    let u2_raw: [f32; SIMD_LANES] = std::array::from_fn(|lane| {
        let ux = base_ux.wrapping_add(u32::try_from(lane).unwrap_or(0));
        u24_to_f32_exact(ux.wrapping_mul(DITHER_R2_STEP_Y).wrapping_add(uy_y2))
    });
    f32x8::from(u1_raw) * inv24 - f32x8::from(u2_raw) * inv24
}

#[inline]
fn sanitize_unit_simd(v: f32x8) -> f32x8 {
    f32x8::from(v.to_array().map(clean_unit_f32))
}

/// Quantizes 8 horizontally contiguous `[f32; 3]` pixels starting at `(base_x, y)` into 8-bit `RGB8`
/// using `wide::f32x8` SIMD 1-LSB 3-channel Roberts R2-TPDF dithering.
#[inline]
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "dithered lanes are clamped to [0.0, 1.0], scaled by 255.0, and rounded before u8 cast"
)]
pub fn quantize_rgb_tpdf_dither_lanes(
    r: f32x8,
    g: f32x8,
    b: f32x8,
    base_x: i32,
    y: i32,
) -> [[u8; RGB_CHANNELS]; SIMD_LANES] {
    let cr = sanitize_unit_simd(r);
    let cg = sanitize_unit_simd(g);
    let cb = sanitize_unit_simd(b);

    let start_col = base_x.cast_unsigned();
    let row_u32 = y.cast_unsigned();
    let scale = f32x8::splat(U8_MAX_F32);
    let inv_scale = f32x8::splat(DITHER_INV_U8_SCALE);
    let half = f32x8::splat(ROUND_HALF_F32);
    let one = f32x8::ONE;
    let zero = f32x8::ZERO;

    let max_c = cr.max(cg).max(cb);
    let min_c = cr.min(cg).min(cb);
    let chroma_mix = ((max_c - min_c) * scale).max(zero).min(one);

    let tri_g = r2_tpdf_channel_lanes(start_col, row_u32, 1);
    let raw_r = r2_tpdf_channel_lanes(start_col, row_u32, 0);
    let raw_b = r2_tpdf_channel_lanes(start_col, row_u32, 2);
    let tri_r = tri_g + (raw_r - tri_g) * chroma_mix;
    let tri_b = tri_g + (raw_b - tri_g) * chroma_mix;

    let finish = |clean: f32x8, tri: f32x8| -> [f32; SIMD_LANES] {
        let amp = (clean.min(one - clean) * scale).max(zero).min(one);
        let dithered = (clean + amp * tri * inv_scale).max(zero).min(one);
        (dithered * scale + half).to_array()
    };

    let rq = finish(cr, tri_r);
    let gq = finish(cg, tri_g);
    let bq = finish(cb, tri_b);
    std::array::from_fn(|lane| [rq[lane] as u8, gq[lane] as u8, bq[lane] as u8])
}

/// Quantizes a contiguous horizontal row slice of `[f32; 3]` pixels starting at `(start_x, y)`
/// into `dst_rgb` (`len >= src_row.len() * 3`) via `wide::f32x8` SIMD 1-LSB R2-TPDF dithering.
pub fn quantize_rgb_tpdf_dither_simd(
    src_row: &[[f32; RGB_CHANNELS]],
    start_x: i32,
    y: i32,
    dst_rgb: &mut [u8],
) {
    let (dst_px, _) = dst_rgb.as_chunks_mut::<RGB_CHANNELS>();
    let n = src_row.len().min(dst_px.len());
    let (src_blocks, src_rem) = src_row[..n].as_chunks::<SIMD_LANES>();
    let (dst_blocks, dst_rem) = dst_px[..n].as_chunks_mut::<SIMD_LANES>();

    for (blk_idx, (s_blk, d_blk)) in src_blocks.iter().zip(dst_blocks.iter_mut()).enumerate() {
        let off = i32::try_from(blk_idx * SIMD_LANES).unwrap_or(0);
        *d_blk = quantize_rgb_tpdf_dither_lanes(
            f32x8::from(s_blk.map(|[r, _, _]| r)),
            f32x8::from(s_blk.map(|[_, g, _]| g)),
            f32x8::from(s_blk.map(|[_, _, b]| b)),
            start_x.saturating_add(off),
            y,
        );
    }

    let rem_base =
        start_x.saturating_add(i32::try_from(src_blocks.len() * SIMD_LANES).unwrap_or(0));
    for (idx, (&px, slot)) in src_rem.iter().zip(dst_rem.iter_mut()).enumerate() {
        let off = i32::try_from(idx).unwrap_or(0);
        *slot = quantize_rgb_tpdf_dither_scalar(px, (rem_base.saturating_add(off), y));
    }
}
