//! Vectorized (`wide::f32x8` / `i32x8`) RGB -> `YCbCr`, `4:4:4` / `4:2:0` subsampling, 2D AAN
//! `8×8` FDCT, and reciprocal quantization.

use wide::{f32x8, i32x8};

use super::{
    huffman::{BandEncoderState, ComponentKind},
    tables::{BLOCK_DIM, BLOCK_LEN, MCU_420_DIM, NATURAL_INDEX_AT_ZIGZAG, QuantTablePair},
};
use crate::constants::RGB_CHANNELS;

/// ITU-R BT.601 / JFIF full-range RGB -> `YCbCr` coefficients (`Y` level-shifted by `-128.0`;
/// `Cb` and `Cr` omit `+128` because the `-128` FDCT level-shift cancels it identically).
const BT601_Y_R: f32 = 0.299;
const BT601_Y_G: f32 = 0.587;
const BT601_Y_B: f32 = 0.114;
const BT601_CB_R: f32 = -0.168_735_89;
const BT601_CB_G: f32 = -0.331_264_1;
const BT601_CB_B: f32 = 0.5;
const BT601_CR_R: f32 = 0.5;
const BT601_CR_G: f32 = -0.418_687_59;
const BT601_CR_B: f32 = -0.081_312_41;
const LEVEL_SHIFT: f32 = 128.0;
const BOX_2X2_WEIGHT: f32 = 0.25;

/// Arai-Agui-Nakajima (AAN) 8-point 1D FDCT butterfly constants.
const AAN_C4: f32 = 0.707_106_77;
const AAN_C6: f32 = 0.382_683_43;
const AAN_C2_MINUS_C6: f32 = 0.541_196_1;
const AAN_C2_PLUS_C6: f32 = 1.306_563;

/// Baseline 8-bit JPEG (`SOF0`) coefficient bounds (`DC` diff in `-2047..=2047`, `AC` in `-1023..=1023`).
const MIN_QUANT_DC: i32 = -1_024;
const MAX_QUANT_DC: i32 = 1_023;
const MIN_QUANT_AC: i32 = -1_023;
const MAX_QUANT_AC: i32 = 1_023;
const COL_INDEX_MASK: usize = 0x07;
const ROW_INDEX_SHIFT: usize = 3;
const BYTES_PER_8PX_RGB: usize = BLOCK_DIM * RGB_CHANNELS;
const TOP_HALF_PAIRS: usize = 4;

/// Loads 8 RGB8 pixels starting at column `x0` of `rgb_row` (clamping right-edge coordinates to
/// `width - 1`) and converts them in `f32x8` SIMD to level-shifted `(Y, Cb, Cr)`.
#[inline]
fn load_8px_ycbcr(rgb_row: &[u8], x0: usize, width: usize) -> (f32x8, f32x8, f32x8) {
    let (r_arr, g_arr, b_arr) = if x0 + BLOCK_DIM <= width {
        let s = &rgb_row[x0 * RGB_CHANNELS..x0 * RGB_CHANNELS + BYTES_PER_8PX_RGB];
        (
            [
                f32::from(s[0]),
                f32::from(s[3]),
                f32::from(s[6]),
                f32::from(s[9]),
                f32::from(s[12]),
                f32::from(s[15]),
                f32::from(s[18]),
                f32::from(s[21]),
            ],
            [
                f32::from(s[1]),
                f32::from(s[4]),
                f32::from(s[7]),
                f32::from(s[10]),
                f32::from(s[13]),
                f32::from(s[16]),
                f32::from(s[19]),
                f32::from(s[22]),
            ],
            [
                f32::from(s[2]),
                f32::from(s[5]),
                f32::from(s[8]),
                f32::from(s[11]),
                f32::from(s[14]),
                f32::from(s[17]),
                f32::from(s[20]),
                f32::from(s[23]),
            ],
        )
    } else {
        let max_x = width - 1;
        let mut r = [0.0_f32; BLOCK_DIM];
        let mut g = [0.0_f32; BLOCK_DIM];
        let mut b = [0.0_f32; BLOCK_DIM];
        for lane in 0..BLOCK_DIM {
            let px = (x0 + lane).min(max_x) * RGB_CHANNELS;
            r[lane] = f32::from(rgb_row[px]);
            g[lane] = f32::from(rgb_row[px + 1]);
            b[lane] = f32::from(rgb_row[px + 2]);
        }
        (r, g, b)
    };

    let r = f32x8::from_array(r_arr);
    let g = f32x8::from_array(g_arr);
    let b = f32x8::from_array(b_arr);

    let y = r
        .mul_add(f32x8::splat(BT601_Y_R), g * f32x8::splat(BT601_Y_G))
        .mul_add(
            f32x8::ONE,
            b.mul_sub(f32x8::splat(BT601_Y_B), f32x8::splat(LEVEL_SHIFT)),
        );
    let cb = r.mul_add(f32x8::splat(BT601_CB_R), g * f32x8::splat(BT601_CB_G))
        + b * f32x8::splat(BT601_CB_B);
    let cr = r.mul_add(f32x8::splat(BT601_CR_R), g * f32x8::splat(BT601_CR_G))
        + b * f32x8::splat(BT601_CR_B);
    (y, cb, cr)
}

/// In-place 1D 8-point AAN FDCT across 8 SIMD vectors simultaneously (`5` vector muls, `29` adds).
#[inline]
fn aan_fdct_1d(v: &mut [f32x8; BLOCK_DIM]) {
    let tmp0 = v[0] + v[7];
    let tmp7 = v[0] - v[7];
    let tmp1 = v[1] + v[6];
    let tmp6 = v[1] - v[6];
    let tmp2 = v[2] + v[5];
    let tmp5 = v[2] - v[5];
    let tmp3 = v[3] + v[4];
    let tmp4 = v[3] - v[4];

    let even_sum_outer = tmp0 + tmp3;
    let even_diff_outer = tmp0 - tmp3;
    let even_sum_inner = tmp1 + tmp2;
    let even_diff_inner = tmp1 - tmp2;

    v[0] = even_sum_outer + even_sum_inner;
    v[4] = even_sum_outer - even_sum_inner;

    let c4 = f32x8::splat(AAN_C4);
    let z1 = (even_diff_inner + even_diff_outer) * c4;
    v[2] = even_diff_outer + z1;
    v[6] = even_diff_outer - z1;

    let odd10 = tmp4 + tmp5;
    let odd11 = tmp5 + tmp6;
    let odd12 = tmp6 + tmp7;

    let z5 = (odd10 - odd12) * f32x8::splat(AAN_C6);
    let z2 = odd10.mul_add(f32x8::splat(AAN_C2_MINUS_C6), z5);
    let z4 = odd12.mul_add(f32x8::splat(AAN_C2_PLUS_C6), z5);
    let z3 = odd11 * c4;

    let z11 = tmp7 + z3;
    let z13 = tmp7 - z3;

    v[5] = z13 + z2;
    v[3] = z13 - z2;
    v[1] = z11 + z4;
    v[7] = z11 - z4;
}

/// Runs the 2D `8×8` AAN FDCT + folded reciprocal quantization on `rows` and writes the clamped
/// zig-zag `i16` coefficients (`0..64`) into `out_zigzag`.
#[inline]
// SAFETY-OF-CAST: Quantized `i32` lanes are explicitly clamped to `[-1024, 1023]` before `as i16`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "SIMD i32 lanes are clamped to [-1024, 1023] before narrowing to i16"
)]
pub(super) fn fdct_and_quantize_zigzag(
    mut rows: [f32x8; BLOCK_DIM],
    quant: &QuantTablePair,
) -> [i16; BLOCK_LEN] {
    aan_fdct_1d(&mut rows);
    let mut cols = f32x8::transpose(rows);
    aan_fdct_1d(&mut cols);

    let min_ac = i32x8::splat(MIN_QUANT_AC);
    let max_ac = i32x8::splat(MAX_QUANT_AC);
    let mut q_cols = [[0_i32; BLOCK_DIM]; BLOCK_DIM];
    for col_u in 0..BLOCK_DIM {
        let rounded = (cols[col_u] * quant.inv_scaled_cols[col_u]).fast_round_int();
        if col_u == 0 {
            let mut arr = rounded.to_array();
            arr[0] = arr[0].clamp(MIN_QUANT_DC, MAX_QUANT_DC);
            for item in &mut arr[1..] {
                *item = (*item).clamp(MIN_QUANT_AC, MAX_QUANT_AC);
            }
            q_cols[0] = arr;
        } else {
            q_cols[col_u] = rounded.max(min_ac).min(max_ac).to_array();
        }
    }

    let mut zigzag = [0_i16; BLOCK_LEN];
    for (z_idx, &nat_idx) in NATURAL_INDEX_AT_ZIGZAG.iter().enumerate() {
        zigzag[z_idx] = q_cols[nat_idx & COL_INDEX_MASK][nat_idx >> ROW_INDEX_SHIFT] as i16;
    }
    zigzag
}

#[inline]
fn horizontal_pair_average_row(v_left: f32x8, v_right: f32x8, quarter: f32x8) -> f32x8 {
    let l = v_left.to_array();
    let r = v_right.to_array();
    f32x8::from_array([
        l[0] + l[1],
        l[2] + l[3],
        l[4] + l[5],
        l[6] + l[7],
        r[0] + r[1],
        r[2] + r[3],
        r[4] + r[5],
        r[6] + r[7],
    ]) * quarter
}

/// Shared read-only frame + quantization context for parallel MCU-band DCT workers.
#[derive(Clone, Copy)]
pub(super) struct BandDctContext<'a> {
    pub(super) pixels: &'a [u8],
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) mcu_cols: usize,
    pub(super) luma_q: &'a QuantTablePair,
    pub(super) chroma_q: &'a QuantTablePair,
}

/// Encodes one `4:4:4` restart band (`mcu_row_start..mcu_row_end`, `8×8` MCUs) into `band_state`.
pub(super) fn encode_band_444(
    ctx: &BandDctContext<'_>,
    mcu_row_range: std::ops::Range<usize>,
    band_state: &mut BandEncoderState,
) {
    let row_stride = ctx.width * RGB_CHANNELS;
    let max_y = ctx.height - 1;
    for mcu_y in mcu_row_range {
        let y0 = mcu_y * BLOCK_DIM;
        for mcu_x in 0..ctx.mcu_cols {
            let x0 = mcu_x * BLOCK_DIM;
            let mut luma_rows = [f32x8::ZERO; BLOCK_DIM];
            let mut blue_diff_rows = [f32x8::ZERO; BLOCK_DIM];
            let mut red_diff_rows = [f32x8::ZERO; BLOCK_DIM];
            for r in 0..BLOCK_DIM {
                let row_off = (y0 + r).min(max_y) * row_stride;
                let rgb_row = &ctx.pixels[row_off..row_off + row_stride];
                let (luma_vec, blue_vec, red_vec) = load_8px_ycbcr(rgb_row, x0, ctx.width);
                luma_rows[r] = luma_vec;
                blue_diff_rows[r] = blue_vec;
                red_diff_rows[r] = red_vec;
            }
            let luma_zz = fdct_and_quantize_zigzag(luma_rows, ctx.luma_q);
            let blue_zz = fdct_and_quantize_zigzag(blue_diff_rows, ctx.chroma_q);
            let red_zz = fdct_and_quantize_zigzag(red_diff_rows, ctx.chroma_q);
            band_state.push_block(&luma_zz, ComponentKind::Y);
            band_state.push_block(&blue_zz, ComponentKind::Cb);
            band_state.push_block(&red_zz, ComponentKind::Cr);
        }
    }
}

/// Encodes one `4:2:0` restart band (`mcu_row_start..mcu_row_end`, `16×16` MCUs with `2×2`
/// box-averaged chroma) into `band_state`.
pub(super) fn encode_band_420(
    ctx: &BandDctContext<'_>,
    mcu_row_range: std::ops::Range<usize>,
    band_state: &mut BandEncoderState,
) {
    let row_stride = ctx.width * RGB_CHANNELS;
    let max_y = ctx.height - 1;
    let quarter = f32x8::splat(BOX_2X2_WEIGHT);

    for mcu_y in mcu_row_range {
        let y0 = mcu_y * MCU_420_DIM;
        for mcu_x in 0..ctx.mcu_cols {
            let x0 = mcu_x * MCU_420_DIM;
            let mut luma_top_left = [f32x8::ZERO; BLOCK_DIM];
            let mut luma_top_right = [f32x8::ZERO; BLOCK_DIM];
            let mut luma_bot_left = [f32x8::ZERO; BLOCK_DIM];
            let mut luma_bot_right = [f32x8::ZERO; BLOCK_DIM];
            let mut blue_diff_rows = [f32x8::ZERO; BLOCK_DIM];
            let mut red_diff_rows = [f32x8::ZERO; BLOCK_DIM];

            for pair_r in 0..BLOCK_DIM {
                let r_even = pair_r * 2;
                let off0 = (y0 + r_even).min(max_y) * row_stride;
                let off1 = (y0 + r_even + 1).min(max_y) * row_stride;
                let row0 = &ctx.pixels[off0..off0 + row_stride];
                let row1 = &ctx.pixels[off1..off1 + row_stride];

                let (luma_even_l, blue_even_l, red_even_l) = load_8px_ycbcr(row0, x0, ctx.width);
                let (luma_even_r, blue_even_r, red_even_r) =
                    load_8px_ycbcr(row0, x0 + BLOCK_DIM, ctx.width);
                let (luma_odd_l, blue_odd_l, red_odd_l) = load_8px_ycbcr(row1, x0, ctx.width);
                let (luma_odd_r, blue_odd_r, red_odd_r) =
                    load_8px_ycbcr(row1, x0 + BLOCK_DIM, ctx.width);

                if pair_r < TOP_HALF_PAIRS {
                    let sub = pair_r * 2;
                    luma_top_left[sub] = luma_even_l;
                    luma_top_left[sub + 1] = luma_odd_l;
                    luma_top_right[sub] = luma_even_r;
                    luma_top_right[sub + 1] = luma_odd_r;
                } else {
                    let sub = (pair_r - TOP_HALF_PAIRS) * 2;
                    luma_bot_left[sub] = luma_even_l;
                    luma_bot_left[sub + 1] = luma_odd_l;
                    luma_bot_right[sub] = luma_even_r;
                    luma_bot_right[sub + 1] = luma_odd_r;
                }

                blue_diff_rows[pair_r] = horizontal_pair_average_row(
                    blue_even_l + blue_odd_l,
                    blue_even_r + blue_odd_r,
                    quarter,
                );
                red_diff_rows[pair_r] = horizontal_pair_average_row(
                    red_even_l + red_odd_l,
                    red_even_r + red_odd_r,
                    quarter,
                );
            }

            band_state.push_block(
                &fdct_and_quantize_zigzag(luma_top_left, ctx.luma_q),
                ComponentKind::Y,
            );
            band_state.push_block(
                &fdct_and_quantize_zigzag(luma_top_right, ctx.luma_q),
                ComponentKind::Y,
            );
            band_state.push_block(
                &fdct_and_quantize_zigzag(luma_bot_left, ctx.luma_q),
                ComponentKind::Y,
            );
            band_state.push_block(
                &fdct_and_quantize_zigzag(luma_bot_right, ctx.luma_q),
                ComponentKind::Y,
            );
            band_state.push_block(
                &fdct_and_quantize_zigzag(blue_diff_rows, ctx.chroma_q),
                ComponentKind::Cb,
            );
            band_state.push_block(
                &fdct_and_quantize_zigzag(red_diff_rows, ctx.chroma_q),
                ComponentKind::Cr,
            );
        }
    }
}
