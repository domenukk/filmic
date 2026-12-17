//! Canonical ITU-T T.81 Annex H (`SOF3`, `0xFFC3`) lossless JPEG encoder (`8..=16`-bit precision,
//! `1..=4` components, predictors `1..=7`, `SSSS = 16`, and optional `DRI` restart intervals).

use super::ljpeg::{
    MARKER_DHT, MARKER_DRI, MARKER_EOI, MARKER_PREFIX, MARKER_RST0, MARKER_SOF3, MARKER_SOI,
    MARKER_SOS, MARKER_STUFFED_ZERO, MAX_CODE_LEN, MAX_COMPONENTS, MAX_LOSSLESS_CATEGORY,
    MAX_PRECISION_BITS, SPECIAL_DIFF_16BIT, eval_predictor,
};
use crate::types::{DngError, DngErrorKind};

const ENC_DHT_COUNTS: [u8; MAX_CODE_LEN] = [0, 0, 3, 3, 5, 5, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const ENC_DHT_SYMS: [u8; 17] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];

#[inline]
fn diff_category_and_bits(diff: i32) -> (u8, u16) {
    let wrapped = ((diff + SPECIAL_DIFF_16BIT).rem_euclid(65_536)) - SPECIAL_DIFF_16BIT;
    if wrapped == 0 {
        return (0, 0);
    }
    if wrapped == -SPECIAL_DIFF_16BIT {
        return (MAX_LOSSLESS_CATEGORY, 0);
    }
    let mag = wrapped.unsigned_abs();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "mag is in 1..=32767 so bit length fits in 1..=15"
    )]
    let ssss = (32 - mag.leading_zeros()) as u8;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "encoded category magnitude is masked to 1..=15 bits"
    )]
    let vbits = if wrapped > 0 {
        wrapped as u16
    } else {
        (wrapped + ((1_i32 << ssss) - 1)) as u16
    };
    (ssss, vbits)
}

fn write_ljpeg_headers(
    (w16, h16): (u16, u16),
    nf_u8: u8,
    precision: u8,
    predictor: u8,
    restart_interval: u16,
    cap_samples: usize,
) -> (Vec<u8>, [u16; 17], [u8; 17]) {
    let mut enc_code = [0_u16; 17];
    let mut enc_len = [0_u8; 17];
    let mut code = 0_u16;
    let mut si = 0_usize;
    for (len_minus_1, &cnt) in ENC_DHT_COUNTS.iter().enumerate() {
        let len = u8::try_from(len_minus_1 + 1).unwrap_or(1);
        for _ in 0..cnt {
            let sym = usize::from(ENC_DHT_SYMS[si]);
            enc_code[sym] = code;
            enc_len[sym] = len;
            code += 1;
            si += 1;
        }
        code <<= 1;
    }
    let mut out = Vec::with_capacity(cap_samples * 2 + 128);
    out.extend_from_slice(&[MARKER_PREFIX, MARKER_SOI]);
    let dht_len = u16::try_from(2 + 1 + MAX_CODE_LEN + ENC_DHT_SYMS.len()).unwrap_or(0);
    out.extend_from_slice(&[MARKER_PREFIX, MARKER_DHT]);
    out.extend_from_slice(&dht_len.to_be_bytes());
    out.push(0x00);
    out.extend_from_slice(&ENC_DHT_COUNTS);
    out.extend_from_slice(&ENC_DHT_SYMS);
    if restart_interval > 0 {
        out.extend_from_slice(&[MARKER_PREFIX, MARKER_DRI, 0x00, 0x04]);
        out.extend_from_slice(&restart_interval.to_be_bytes());
    }
    let sof_len = 8_u16 + u16::from(nf_u8) * 3;
    out.extend_from_slice(&[MARKER_PREFIX, MARKER_SOF3]);
    out.extend_from_slice(&sof_len.to_be_bytes());
    out.push(precision);
    out.extend_from_slice(&h16.to_be_bytes());
    out.extend_from_slice(&w16.to_be_bytes());
    out.push(nf_u8);
    for ci in 0..nf_u8 {
        out.extend_from_slice(&[ci + 1, 0x11, 0x00]);
    }
    let scan_hdr_len = 6_u16 + u16::from(nf_u8) * 2;
    out.extend_from_slice(&[MARKER_PREFIX, MARKER_SOS]);
    out.extend_from_slice(&scan_hdr_len.to_be_bytes());
    out.push(nf_u8);
    for ci in 0..nf_u8 {
        out.extend_from_slice(&[ci + 1, 0x00]);
    }
    out.extend_from_slice(&[predictor, 0x00, 0x00]);
    (out, enc_code, enc_len)
}

struct StuffedBitWriter {
    buf: u64,
    cnt: u8,
    out: Vec<u8>,
}

impl StuffedBitWriter {
    #[inline]
    fn push(&mut self, val: u16, n: u8) {
        if n == 0 {
            return;
        }
        self.buf = (self.buf << n) | (u64::from(val) & ((1_u64 << n) - 1));
        self.cnt += n;
        while self.cnt >= 8 {
            self.cnt -= 8;
            let b = (self.buf >> self.cnt).to_le_bytes()[0];
            self.out.push(b);
            if b == MARKER_PREFIX {
                self.out.push(MARKER_STUFFED_ZERO);
            }
        }
    }

    fn flush_byte(&mut self) {
        if self.cnt > 0 {
            let pad = 8 - self.cnt;
            let b = ((self.buf << pad) | ((1_u64 << pad) - 1)).to_le_bytes()[0];
            self.out.push(b);
            if b == MARKER_PREFIX {
                self.out.push(MARKER_STUFFED_ZERO);
            }
            self.buf = 0;
            self.cnt = 0;
        }
    }
}

/// Encodes interleaved `u16` samples into a canonical ITU-T T.81 `SOF3` lossless JPEG stream
/// (`precision` in `8..=16`, `components` in `1..=4`, `predictor` in `1..=7`, optional `restart_interval`).
///
/// # Errors
///
/// Returns [`DngErrorKind::InvalidInput`] if dimensions, sample count, precision, or predictor are invalid.
pub fn encode_lossless_jpeg(
    samples: &[u16],
    (width, height): (usize, usize),
    components: usize,
    precision: u8,
    predictor: u8,
    restart_interval: u16,
) -> Result<Vec<u8>, DngError> {
    let inv = |m: &str| DngError::new(DngErrorKind::InvalidInput, m.to_owned());
    let (Ok(w16), Ok(h16)) = (u16::try_from(width), u16::try_from(height)) else {
        return Err(inv("SOF3 dimensions exceed u16::MAX"));
    };
    if w16 == 0
        || h16 == 0
        || !(1..=MAX_COMPONENTS).contains(&components)
        || !(8..=MAX_PRECISION_BITS).contains(&precision)
        || !(1..=7).contains(&predictor)
    {
        return Err(inv(
            "invalid SOF3 width/height/components/precision/predictor",
        ));
    }
    if width
        .checked_mul(height)
        .and_then(|p| p.checked_mul(components))
        != Some(samples.len())
    {
        return Err(inv("SOF3 sample buffer length mismatch"));
    }
    let nf_u8 = u8::try_from(components).unwrap_or(1);
    let (hdr_bytes, enc_code, enc_len) = write_ljpeg_headers(
        (w16, h16),
        nf_u8,
        precision,
        predictor,
        restart_interval,
        samples.len(),
    );
    let mut bw = StuffedBitWriter {
        buf: 0,
        cnt: 0,
        out: hdr_bytes,
    };
    let init_pred = 1_i32 << (precision - 1);
    let max_mask = if precision == 16 {
        u16::MAX
    } else {
        (1_u16 << precision) - 1
    };
    let (stride, total_mcus, ri) = (
        width * components,
        width * height,
        usize::from(restart_interval),
    );
    let (mut mcu_idx, mut rst_row, mut rst_col, mut until_rst, mut rst_seq) =
        (0_usize, 0_usize, 0_usize, ri, 0_u8);
    for row in 0..height {
        for col in 0..width {
            if ri > 0 && until_rst == 0 && mcu_idx > 0 && mcu_idx < total_mcus {
                bw.flush_byte();
                bw.out
                    .extend_from_slice(&[MARKER_PREFIX, MARKER_RST0 + (rst_seq & 7)]);
                rst_seq = rst_seq.wrapping_add(1);
                (rst_row, rst_col, until_rst) = (row, col, ri);
            }
            for ci in 0..components {
                let at = |r: usize, c: usize| {
                    i32::from(samples[r * stride + c * components + ci] & max_mask)
                };
                let pred = if row == rst_row && col == rst_col {
                    init_pred
                } else if row == rst_row {
                    at(row, col - 1)
                } else if col == 0 {
                    at(row - 1, 0)
                } else {
                    eval_predictor(
                        predictor,
                        at(row, col - 1),
                        at(row - 1, col),
                        at(row - 1, col - 1),
                    )
                };
                let (ssss, vbits) = diff_category_and_bits(at(row, col) - pred);
                bw.push(enc_code[usize::from(ssss)], enc_len[usize::from(ssss)]);
                if ssss > 0 && ssss < MAX_LOSSLESS_CATEGORY {
                    bw.push(vbits, ssss);
                }
            }
            mcu_idx += 1;
            until_rst = until_rst.saturating_sub(usize::from(ri > 0));
        }
    }
    bw.flush_byte();
    bw.out.extend_from_slice(&[MARKER_PREFIX, MARKER_EOI]);
    Ok(bw.out)
}
