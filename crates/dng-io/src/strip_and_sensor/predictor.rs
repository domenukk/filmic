//! Portable `wide::u8x16` / `wide::u16x8` SIMD horizontal `Predictor = 2` differencing (encode)
//! and Hillis-Steele prefix-sum reconstruction (decode) for 8-bit, 9..=15-bit, and 16-bit DNG
//! strips and tiles across `spp = 1, 2, 3, 4` (plus generic `spp` fallback).

use wide::{u8x16, u16x8};

use super::{SAMPLE_BITS_8, SAMPLE_BITS_16, SampleByteOrder};
use crate::types::{DngError, DngErrorKind};

const U8_LANES: usize = 16;
const U16_LANES: usize = 8;
const U16_BLOCK_BYTES: usize = U16_LANES * 2;
const Z8: u8 = 16;
const Z16: u16 = 8;

const SH8_1: [u8; U8_LANES] = [Z8, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14];
const SH8_2: [u8; U8_LANES] = [Z8, Z8, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
const SH8_3: [u8; U8_LANES] = [Z8, Z8, Z8, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
const SH8_4: [u8; U8_LANES] = [Z8, Z8, Z8, Z8, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const SH8_6: [u8; U8_LANES] = [Z8, Z8, Z8, Z8, Z8, Z8, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
const SH8_8: [u8; U8_LANES] = [Z8, Z8, Z8, Z8, Z8, Z8, Z8, Z8, 0, 1, 2, 3, 4, 5, 6, 7];
const SH8_12: [u8; U8_LANES] = [Z8, Z8, Z8, Z8, Z8, Z8, Z8, Z8, Z8, Z8, Z8, Z8, 0, 1, 2, 3];

const CARRY8_SPP1: [u8; U8_LANES] = [15; U8_LANES];
const CARRY8_SPP2: [u8; U8_LANES] = [
    14, 15, 14, 15, 14, 15, 14, 15, 14, 15, 14, 15, 14, 15, 14, 15,
];
const CARRY8_SPP3: [u8; U8_LANES] = [
    13, 14, 15, 13, 14, 15, 13, 14, 15, 13, 14, 15, 13, 14, 15, 13,
];
const CARRY8_SPP4: [u8; U8_LANES] = [
    12, 13, 14, 15, 12, 13, 14, 15, 12, 13, 14, 15, 12, 13, 14, 15,
];

const SH16_1: [u16; U16_LANES] = [Z16, 0, 1, 2, 3, 4, 5, 6];
const SH16_2: [u16; U16_LANES] = [Z16, Z16, 0, 1, 2, 3, 4, 5];
const SH16_3: [u16; U16_LANES] = [Z16, Z16, Z16, 0, 1, 2, 3, 4];
const SH16_4: [u16; U16_LANES] = [Z16, Z16, Z16, Z16, 0, 1, 2, 3];
const SH16_6: [u16; U16_LANES] = [Z16, Z16, Z16, Z16, Z16, Z16, 0, 1];

const CARRY16_SPP1: [u16; U16_LANES] = [7; U16_LANES];
const CARRY16_SPP2: [u16; U16_LANES] = [6, 7, 6, 7, 6, 7, 6, 7];
const CARRY16_SPP3: [u16; U16_LANES] = [5, 6, 7, 5, 6, 7, 5, 6];
const CARRY16_SPP4: [u16; U16_LANES] = [4, 5, 6, 7, 4, 5, 6, 7];

#[inline]
fn load_u8x16(slice: &[u8]) -> u8x16 {
    let mut arr = [0_u8; U8_LANES];
    arr.copy_from_slice(&slice[..U8_LANES]);
    u8x16::from(arr)
}

#[inline]
fn load_u16x8(slice: &[u8], order: SampleByteOrder) -> u16x8 {
    let mut lanes = [0_u16; U16_LANES];
    for (slot, chunk) in lanes
        .iter_mut()
        .zip(slice[..U16_BLOCK_BYTES].as_chunks::<2>().0)
    {
        *slot = match order {
            SampleByteOrder::Little => u16::from_le_bytes(*chunk),
            SampleByteOrder::Big => u16::from_be_bytes(*chunk),
        };
    }
    u16x8::from(lanes)
}

#[inline]
fn store_u16x8(v: u16x8, dst: &mut [u8], order: SampleByteOrder) {
    for (chunk, sample) in dst[..U16_BLOCK_BYTES]
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(v.to_array())
    {
        *chunk = order.u16_bytes(sample);
    }
}

#[inline]
fn apply_predictor2_row_u8(src_row: &[u8], dst_row: &mut [u8], spp: usize) {
    let len = src_row.len().min(dst_row.len());
    let head = spp.min(len);
    dst_row[..head].copy_from_slice(&src_row[..head]);
    if spp == 0 || len <= spp {
        return;
    }
    let mut i = spp;
    while i + U8_LANES <= len {
        let cur = load_u8x16(&src_row[i..]);
        let prev = load_u8x16(&src_row[i - spp..]);
        dst_row[i..i + U8_LANES].copy_from_slice(&(cur - prev).to_array());
        i += U8_LANES;
    }
    while i < len {
        dst_row[i] = src_row[i].wrapping_sub(src_row[i - spp]);
        i += 1;
    }
}

#[inline]
fn apply_predictor2_row_u16(
    src_row: &[u8],
    dst_row: &mut [u8],
    order: SampleByteOrder,
    spp: usize,
) {
    let samples = (src_row.len().min(dst_row.len())) / 2;
    let head = spp.min(samples);
    dst_row[..head * 2].copy_from_slice(&src_row[..head * 2]);
    if spp == 0 || samples <= spp {
        return;
    }
    let mut i = spp;
    while i + U16_LANES <= samples {
        let cur = load_u16x8(&src_row[i * 2..], order);
        let prev = load_u16x8(&src_row[(i - spp) * 2..], order);
        store_u16x8(cur - prev, &mut dst_row[i * 2..], order);
        i += U16_LANES;
    }
    while i < samples {
        let (Some(cur), Some(prev)) = (
            order.read_u16(src_row, i * 2),
            order.read_u16(src_row, (i - spp) * 2),
        ) else {
            break;
        };
        dst_row[i * 2..i * 2 + 2].copy_from_slice(&order.u16_bytes(cur.wrapping_sub(prev)));
        i += 1;
    }
}

/// Applies horizontal `Predictor = 2` differencing to a single 8-bit or 16-bit row.
pub(crate) fn apply_predictor2_row(
    src_row: &[u8],
    dst_row: &mut [u8],
    order: SampleByteOrder,
    spp: usize,
    bits: u16,
) {
    if bits == SAMPLE_BITS_8 {
        apply_predictor2_row_u8(src_row, dst_row, spp);
    } else {
        apply_predictor2_row_u16(src_row, dst_row, order, spp);
    }
}

/// Applies horizontal `Predictor = 2` differencing across a buffer of packed 8-bit or 16-bit rows.
#[cfg(test)]
pub(crate) fn apply_predictor2_rows(
    src: &[u8],
    dst: &mut [u8],
    order: SampleByteOrder,
    row_samples: usize,
    spp: usize,
    bits: u16,
) -> Result<(), DngError> {
    if !matches!(bits, SAMPLE_BITS_8 | SAMPLE_BITS_16) {
        return Err(DngError::new(
            DngErrorKind::UnsupportedFormat,
            format!("byte-level Predictor=2 encode requires 8- or 16-bit samples, got {bits}-bit"),
        ));
    }
    if spp == 0 || row_samples == 0 {
        return Ok(());
    }
    let row_bytes = row_samples * usize::from(bits / 8);
    for (s_row, d_row) in src
        .chunks_exact(row_bytes)
        .zip(dst.chunks_exact_mut(row_bytes))
    {
        apply_predictor2_row(s_row, d_row, order, spp, bits);
    }
    Ok(())
}

#[inline]
fn prefix_sum_u8x16(mut x: u8x16, carry: u8x16, spp: usize) -> (u8x16, u8x16) {
    match spp {
        1 => {
            x += x.shuffle_zeroing(u8x16::from(SH8_1));
            x += x.shuffle_zeroing(u8x16::from(SH8_2));
            x += x.shuffle_zeroing(u8x16::from(SH8_4));
            x += x.shuffle_zeroing(u8x16::from(SH8_8));
            x += carry;
            (x, x.shuffle(u8x16::from(CARRY8_SPP1)))
        }
        2 => {
            x += x.shuffle_zeroing(u8x16::from(SH8_2));
            x += x.shuffle_zeroing(u8x16::from(SH8_4));
            x += x.shuffle_zeroing(u8x16::from(SH8_8));
            x += carry;
            (x, x.shuffle(u8x16::from(CARRY8_SPP2)))
        }
        3 => {
            x += x.shuffle_zeroing(u8x16::from(SH8_3));
            x += x.shuffle_zeroing(u8x16::from(SH8_6));
            x += x.shuffle_zeroing(u8x16::from(SH8_12));
            x += carry;
            (x, x.shuffle(u8x16::from(CARRY8_SPP3)))
        }
        4 => {
            x += x.shuffle_zeroing(u8x16::from(SH8_4));
            x += x.shuffle_zeroing(u8x16::from(SH8_8));
            x += carry;
            (x, x.shuffle(u8x16::from(CARRY8_SPP4)))
        }
        _ => (x, carry),
    }
}

#[inline]
fn prefix_sum_u16x8(mut x: u16x8, carry: u16x8, spp: usize) -> (u16x8, u16x8) {
    match spp {
        1 => {
            x += x.shuffle_zeroing(u16x8::from(SH16_1));
            x += x.shuffle_zeroing(u16x8::from(SH16_2));
            x += x.shuffle_zeroing(u16x8::from(SH16_4));
            x += carry;
            (x, x.shuffle(u16x8::from(CARRY16_SPP1)))
        }
        2 => {
            x += x.shuffle_zeroing(u16x8::from(SH16_2));
            x += x.shuffle_zeroing(u16x8::from(SH16_4));
            x += carry;
            (x, x.shuffle(u16x8::from(CARRY16_SPP2)))
        }
        3 => {
            x += x.shuffle_zeroing(u16x8::from(SH16_3));
            x += x.shuffle_zeroing(u16x8::from(SH16_6));
            x += carry;
            (x, x.shuffle(u16x8::from(CARRY16_SPP3)))
        }
        4 => {
            x += x.shuffle_zeroing(u16x8::from(SH16_4));
            x += carry;
            (x, x.shuffle(u16x8::from(CARRY16_SPP4)))
        }
        _ => (x, carry),
    }
}

#[inline]
fn undo_predictor2_row_u8_simd(row: &mut [u8], spp: usize) {
    let len = row.len();
    let mut pos = 0_usize;
    if (1..=4).contains(&spp) {
        let mut carry = u8x16::ZERO;
        while pos + U8_LANES <= len {
            let x = load_u8x16(&row[pos..]);
            let (sum, next_carry) = prefix_sum_u8x16(x, carry, spp);
            row[pos..pos + U8_LANES].copy_from_slice(&sum.to_array());
            carry = next_carry;
            pos += U8_LANES;
        }
    }
    for i in pos.max(spp)..len {
        row[i] = row[i].wrapping_add(row[i - spp]);
    }
}

#[inline]
fn undo_predictor2_row_u16_bytes_simd(
    row: &mut [u8],
    order: SampleByteOrder,
    row_samples: usize,
    spp: usize,
) {
    let mut pos = 0_usize;
    if (1..=4).contains(&spp) {
        let mut carry = u16x8::ZERO;
        while pos + U16_LANES <= row_samples {
            let x = load_u16x8(&row[pos * 2..], order);
            let (sum, next_carry) = prefix_sum_u16x8(x, carry, spp);
            store_u16x8(sum, &mut row[pos * 2..], order);
            carry = next_carry;
            pos += U16_LANES;
        }
    }
    for i in pos.max(spp)..row_samples {
        let (Some(p), Some(c)) = (
            order.read_u16(row, (i - spp) * 2),
            order.read_u16(row, i * 2),
        ) else {
            break;
        };
        row[i * 2..i * 2 + 2].copy_from_slice(&order.u16_bytes(c.wrapping_add(p)));
    }
}

/// Reconstructs horizontal `Predictor = 2` differencing on 8-bit or 16-bit byte rows using
/// `wide::u8x16` / `wide::u16x8` Hillis-Steele prefix sums with carry propagation.
pub(crate) fn undo_predictor2_rows(
    buf: &mut [u8],
    order: SampleByteOrder,
    row_samples: usize,
    spp: usize,
    bits: u16,
) -> Result<(), DngError> {
    if !matches!(bits, SAMPLE_BITS_8 | SAMPLE_BITS_16) {
        return Err(DngError::new(
            DngErrorKind::UnsupportedFormat,
            format!(
                "byte-level Predictor=2 requires 8- or 16-bit samples, got {bits}-bit (use post-unpack u16 predictor)"
            ),
        ));
    }
    if spp == 0 || row_samples <= spp {
        return Ok(());
    }
    if bits == SAMPLE_BITS_8 {
        for row in buf.chunks_exact_mut(row_samples) {
            undo_predictor2_row_u8_simd(row, spp);
        }
    } else {
        for row in buf.chunks_exact_mut(row_samples * 2) {
            undo_predictor2_row_u16_bytes_simd(row, order, row_samples, spp);
        }
    }
    Ok(())
}

/// Reconstructs horizontal `Predictor = 2` differencing on unpacked `9..=15`-bit integer rows
/// modulo `1 << bps` using `wide::u16x8` Hillis-Steele prefix sums while preserving `spp` stride.
pub(crate) fn undo_predictor2_u16_rows(
    samples: &mut [u16],
    row_samples: usize,
    spp: usize,
    bps: u16,
) {
    if row_samples <= spp || spp == 0 || !(9..=15).contains(&bps) {
        return;
    }
    let mask = (1_u16 << bps) - 1;
    let mask_v = u16x8::splat(mask);
    for row in samples.chunks_exact_mut(row_samples) {
        let mut pos = 0_usize;
        if (1..=4).contains(&spp) && row_samples >= U16_LANES {
            let mut head_saved = [0_u16; 4];
            head_saved[..spp].copy_from_slice(&row[..spp]);
            let mut carry = u16x8::ZERO;
            while pos + U16_LANES <= row_samples {
                let mut block = [0_u16; U16_LANES];
                block.copy_from_slice(&row[pos..pos + U16_LANES]);
                let (sum, next_carry) = prefix_sum_u16x8(u16x8::from(block), carry, spp);
                let masked = sum & mask_v;
                row[pos..pos + U16_LANES].copy_from_slice(&masked.to_array());
                carry = next_carry & mask_v;
                pos += U16_LANES;
            }
            row[..spp].copy_from_slice(&head_saved[..spp]);
        }
        for i in pos.max(spp)..row_samples {
            row[i] = row[i].wrapping_add(row[i - spp]) & mask;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scalar_apply_predictor2(
        src: &[u8],
        order: SampleByteOrder,
        row_samples: usize,
        spp: usize,
        bits: u16,
    ) -> Vec<u8> {
        let mut out = src.to_vec();
        if spp == 0 || row_samples <= spp {
            return out;
        }
        if bits == SAMPLE_BITS_8 {
            for (sr, dr) in src
                .chunks_exact(row_samples)
                .zip(out.chunks_exact_mut(row_samples))
            {
                for i in spp..row_samples {
                    dr[i] = sr[i].wrapping_sub(sr[i - spp]);
                }
            }
        } else {
            for (sr, dr) in src
                .chunks_exact(row_samples * 2)
                .zip(out.chunks_exact_mut(row_samples * 2))
            {
                for i in spp..row_samples {
                    let c = order.read_u16(sr, i * 2).unwrap();
                    let p = order.read_u16(sr, (i - spp) * 2).unwrap();
                    dr[i * 2..i * 2 + 2].copy_from_slice(&order.u16_bytes(c.wrapping_sub(p)));
                }
            }
        }
        out
    }

    fn scalar_undo_predictor2(
        buf: &mut [u8],
        order: SampleByteOrder,
        row_samples: usize,
        spp: usize,
        bits: u16,
    ) {
        if spp == 0 || row_samples <= spp {
            return;
        }
        if bits == SAMPLE_BITS_8 {
            for row in buf.chunks_exact_mut(row_samples) {
                for i in spp..row_samples {
                    row[i] = row[i].wrapping_add(row[i - spp]);
                }
            }
        } else {
            for row in buf.chunks_exact_mut(row_samples * 2) {
                for i in spp..row_samples {
                    let p = order.read_u16(row, (i - spp) * 2).unwrap();
                    let c = order.read_u16(row, i * 2).unwrap();
                    row[i * 2..i * 2 + 2].copy_from_slice(&order.u16_bytes(c.wrapping_add(p)));
                }
            }
        }
    }

    fn scalar_undo_predictor2_u16(samples: &mut [u16], row_samples: usize, spp: usize, bps: u16) {
        if row_samples <= spp || spp == 0 || !(9..=15).contains(&bps) {
            return;
        }
        let mask = (1_u16 << bps) - 1;
        for row in samples.chunks_exact_mut(row_samples) {
            for i in spp..row_samples {
                row[i] = row[i].wrapping_add(row[i - spp]) & mask;
            }
        }
    }

    #[test]
    fn predictor2_simd_encode_decode_roundtrip_and_scalar_parity() {
        const WIDTHS: [usize; 11] = [1, 2, 7, 8, 9, 15, 16, 17, 31, 64, 129];
        const SPPS: [usize; 5] = [1, 2, 3, 4, 5];
        const ROWS: usize = 3;

        for bits in [SAMPLE_BITS_8, SAMPLE_BITS_16] {
            let bps_bytes = usize::from(bits / 8);
            for order in [SampleByteOrder::Little, SampleByteOrder::Big] {
                for spp in SPPS {
                    for width in WIDTHS {
                        let row_samples = width * spp;
                        let total_bytes = ROWS * row_samples * bps_bytes;
                        let src: Vec<u8> = (0..total_bytes)
                            .map(|i| {
                                let v = (i.wrapping_mul(173) ^ (i >> 3).wrapping_mul(41))
                                    .wrapping_add(0xC5);
                                u8::try_from(v & 0xFF).unwrap_or(0)
                            })
                            .collect();

                        let exp_enc = scalar_apply_predictor2(&src, order, row_samples, spp, bits);
                        let mut got_enc = vec![0xAA_u8; total_bytes];
                        apply_predictor2_rows(&src, &mut got_enc, order, row_samples, spp, bits)
                            .unwrap();
                        assert_eq!(
                            got_enc, exp_enc,
                            "encode mismatch bits={bits} order={order:?} spp={spp} w={width}"
                        );

                        let mut exp_dec = got_enc.clone();
                        scalar_undo_predictor2(&mut exp_dec, order, row_samples, spp, bits);
                        let mut got_dec = got_enc;
                        undo_predictor2_rows(&mut got_dec, order, row_samples, spp, bits).unwrap();
                        assert_eq!(
                            got_dec, exp_dec,
                            "decode oracle mismatch bits={bits} order={order:?} spp={spp} w={width}"
                        );
                        assert_eq!(
                            got_dec, src,
                            "roundtrip mismatch bits={bits} order={order:?} spp={spp} w={width}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn predictor2_u16_subbyte_simd_matches_scalar_oracle() {
        const WIDTHS: [usize; 11] = [1, 2, 7, 8, 9, 15, 16, 17, 31, 64, 129];
        const SPPS: [usize; 4] = [1, 2, 3, 4];
        const ROWS: usize = 2;

        for bps in 9..=15_u16 {
            let mask = (1_u16 << bps) - 1;
            for spp in SPPS {
                for width in WIDTHS {
                    let row_samples = width * spp;
                    let src: Vec<u16> = (0..ROWS * row_samples)
                        .map(|i| {
                            let raw = (i.wrapping_mul(4099) ^ (i >> 2).wrapping_mul(131)) & 0xFFFF;
                            u16::try_from(raw).unwrap_or(0) & mask
                        })
                        .collect();
                    let mut exp = src.clone();
                    scalar_undo_predictor2_u16(&mut exp, row_samples, spp, bps);
                    let mut got = src;
                    undo_predictor2_u16_rows(&mut got, row_samples, spp, bps);
                    assert_eq!(
                        got, exp,
                        "u16 sub-byte mismatch bps={bps} spp={spp} w={width}"
                    );
                }
            }
        }
    }
}
