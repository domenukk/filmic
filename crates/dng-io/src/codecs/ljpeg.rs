//! Pure-Rust ITU-T T.81 Annex H (`SOF3`, `0xFFC3`) lossless JPEG decoder and encoder for DNG
//! `Compression = 7` strips and tiles (`2..=16`-bit precision, `1..=4` components, predictors
//! `1..=7`, point transform `Pt`, `SSSS = 16` full-range difference, and `DRI` restart intervals).

use crate::types::{DngError, DngErrorKind};

pub(super) const MARKER_PREFIX: u8 = 0xFF;
pub(super) const MARKER_STUFFED_ZERO: u8 = 0x00;
const MARKER_TEM: u8 = 0x01;
pub(super) const MARKER_SOF3: u8 = 0xC3;
pub(super) const MARKER_DHT: u8 = 0xC4;
pub(super) const MARKER_RST0: u8 = 0xD0;
const MARKER_RST7: u8 = 0xD7;
pub(super) const MARKER_SOI: u8 = 0xD8;
pub(super) const MARKER_EOI: u8 = 0xD9;
pub(super) const MARKER_SOS: u8 = 0xDA;
pub(super) const MARKER_DRI: u8 = 0xDD;

const MIN_PRECISION_BITS: u8 = 2;
pub(super) const MAX_PRECISION_BITS: u8 = 16;
pub(super) const MAX_COMPONENTS: usize = 4;
const MAX_HUFF_TABLES: usize = 4;
pub(super) const MAX_CODE_LEN: usize = 16;
const MAX_HUFF_SYMBOLS: usize = 256;
pub(super) const MAX_LOSSLESS_CATEGORY: u8 = 16;
pub(super) const SPECIAL_DIFF_16BIT: i32 = 32_768;
const MODULO_16BIT_MASK: i32 = 0xFFFF;
const FAST_PREFIX_BITS: usize = 8;
const FAST_PREFIX_BITS_U8: u8 = 8;
const MAX_CODE_LEN_U8: u8 = 16;
const FAST_PREFIX_SIZE: usize = 1 << FAST_PREFIX_BITS;
const MAX_SAMPLING_FACTOR: u8 = 4;
const MAX_LJPEG_SAMPLES: usize = 256 * 1024 * 1024;

type ParsedLjpegHeaders = (
    Sof3Header,
    [Option<HuffTable>; MAX_HUFF_TABLES],
    usize,
    SosHeader,
);

/// Decoded ITU-T T.81 `SOF3` lossless JPEG frame in interleaved row-major `u16` order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedLosslessJpeg {
    /// Frame width (`SOF3.X`) in multi-component pixels.
    pub width: usize,
    /// Frame height (`SOF3.Y`) in lines.
    pub height: usize,
    /// Components per pixel (`SOF3.Nf`, `1..=4`).
    pub components: usize,
    /// Sample precision in bits (`SOF3.P`, `2..=16`).
    pub precision: u8,
    /// Interleaved row-major samples (`len == width * height * components`).
    pub samples: Vec<u16>,
}

#[derive(Clone)]
struct HuffTable {
    fast: [u16; FAST_PREFIX_SIZE],
    maxcode: [i32; MAX_CODE_LEN + 1],
    valoffset: [i32; MAX_CODE_LEN + 1],
    symbols: Vec<u8>,
}

impl HuffTable {
    fn build(counts: &[u8; MAX_CODE_LEN], symbols: Vec<u8>) -> Result<Self, DngError> {
        let mut fast = [0_u16; FAST_PREFIX_SIZE];
        let mut maxcode = [-1_i32; MAX_CODE_LEN + 1];
        let mut valoffset = [0_i32; MAX_CODE_LEN + 1];
        let mut code = 0_u32;
        let mut sym_idx = 0_usize;
        for len in 1..=MAX_CODE_LEN {
            let cnt = usize::from(counts[len - 1]);
            let limit = 1_u32 << len;
            if cnt > 0 {
                let first_code =
                    i32::try_from(code).map_err(|_| decode_err("DHT code overflow"))?;
                let first_idx =
                    i32::try_from(sym_idx).map_err(|_| decode_err("DHT index overflow"))?;
                valoffset[len] = first_idx - first_code;
                for _ in 0..cnt {
                    if code >= limit {
                        return Err(decode_err("oversubscribed lossless JPEG Huffman table"));
                    }
                    let sym = symbols[sym_idx];
                    if sym > MAX_LOSSLESS_CATEGORY {
                        return Err(decode_err("lossless JPEG Huffman category exceeds 16"));
                    }
                    if len <= FAST_PREFIX_BITS {
                        let shift = FAST_PREFIX_BITS - len;
                        let fill = 1_usize << shift;
                        let base = (code as usize) << shift;
                        let len_u16 = u16::try_from(len).unwrap_or(0);
                        let packed = u16::from(sym) | (len_u16 << 8);
                        for slot in &mut fast[base..base + fill] {
                            *slot = packed;
                        }
                    }
                    code += 1;
                    sym_idx += 1;
                }
                maxcode[len] =
                    i32::try_from(code - 1).map_err(|_| decode_err("DHT maxcode overflow"))?;
            }
            code <<= 1;
        }
        Ok(Self {
            fast,
            maxcode,
            valoffset,
            symbols,
        })
    }
}

#[derive(Clone, Copy, Default)]
struct FrameComp {
    id: u8,
    h_samp: u8,
    v_samp: u8,
}

#[derive(Default)]
struct Sof3Header {
    precision: u8,
    height: usize,
    width: usize,
    comps: Vec<FrameComp>,
}

struct SosHeader {
    comp_tables: Vec<(usize, usize)>,
    predictor: u8,
    point_transform: u8,
    ecs_offset: usize,
}

fn decode_err(msg: &str) -> DngError {
    DngError::new(DngErrorKind::Decode, msg.to_owned())
}

#[inline]
fn be_u16(bytes: &[u8], off: usize) -> Result<u16, DngError> {
    let &[b0, b1] = bytes
        .get(
            off..off
                .checked_add(2)
                .ok_or_else(|| decode_err("LJPEG offset overflow"))?,
        )
        .ok_or_else(|| decode_err("truncated lossless JPEG header"))?
    else {
        return Err(decode_err("truncated lossless JPEG u16"));
    };
    Ok(u16::from_be_bytes([b0, b1]))
}

fn parse_sof3(seg: &[u8]) -> Result<Sof3Header, DngError> {
    if seg.len() < 6 {
        return Err(decode_err("truncated SOF3 segment"));
    }
    let precision = seg[0];
    if !(MIN_PRECISION_BITS..=MAX_PRECISION_BITS).contains(&precision) {
        return Err(decode_err("unsupported SOF3 sample precision"));
    }
    let height = usize::from(be_u16(seg, 1)?);
    let width = usize::from(be_u16(seg, 3)?);
    let nf = usize::from(seg[5]);
    if width == 0 || height == 0 || !(1..=MAX_COMPONENTS).contains(&nf) {
        return Err(decode_err("invalid SOF3 dimensions or component count"));
    }
    if seg.len() < 6 + nf * 3 {
        return Err(decode_err("truncated SOF3 component list"));
    }
    let mut comps = Vec::with_capacity(nf);
    for i in 0..nf {
        let off = 6 + i * 3;
        let hv = seg[off + 1];
        let (h_samp, v_samp) = (hv >> 4, hv & 0x0F);
        if !(1..=MAX_SAMPLING_FACTOR).contains(&h_samp)
            || !(1..=MAX_SAMPLING_FACTOR).contains(&v_samp)
        {
            return Err(decode_err("invalid SOF3 sampling factor"));
        }
        comps.push(FrameComp {
            id: seg[off],
            h_samp,
            v_samp,
        });
    }
    Ok(Sof3Header {
        precision,
        height,
        width,
        comps,
    })
}

fn parse_dht(
    seg: &[u8],
    tables: &mut [Option<HuffTable>; MAX_HUFF_TABLES],
) -> Result<(), DngError> {
    let mut pos = 0_usize;
    while pos < seg.len() {
        if seg.len() - pos < 1 + MAX_CODE_LEN {
            return Err(decode_err("truncated DHT header"));
        }
        let tc_th = seg[pos];
        let (tc, th) = (tc_th >> 4, usize::from(tc_th & 0x0F));
        pos += 1;
        let mut counts = [0_u8; MAX_CODE_LEN];
        counts.copy_from_slice(&seg[pos..pos + MAX_CODE_LEN]);
        pos += MAX_CODE_LEN;
        let total: usize = counts.iter().map(|&c| usize::from(c)).sum();
        if total > MAX_HUFF_SYMBOLS || seg.len() - pos < total {
            return Err(decode_err("invalid DHT symbol count"));
        }
        let syms = seg[pos..pos + total].to_vec();
        pos += total;
        if tc == 0 {
            if th >= MAX_HUFF_TABLES {
                return Err(decode_err("DHT table destination out of range"));
            }
            tables[th] = Some(HuffTable::build(&counts, syms)?);
        } else if tc > 1 {
            return Err(decode_err("invalid DHT table class"));
        }
    }
    Ok(())
}

fn parse_sos(seg: &[u8], sof: &Sof3Header, ecs_offset: usize) -> Result<SosHeader, DngError> {
    if seg.is_empty() {
        return Err(decode_err("empty SOS segment"));
    }
    let ns = usize::from(seg[0]);
    if ns != sof.comps.len() || seg.len() < 1 + ns * 2 + 3 {
        return Err(decode_err("unsupported or truncated SOS scan header"));
    }
    let mut comp_tables = Vec::with_capacity(ns);
    for j in 0..ns {
        let cs = seg[1 + j * 2];
        let td = usize::from(seg[2 + j * 2] >> 4);
        if td >= MAX_HUFF_TABLES {
            return Err(decode_err("SOS Huffman table selector out of range"));
        }
        let comp_idx = sof.comps.iter().position(|c| c.id == cs).unwrap_or(j);
        comp_tables.push((comp_idx, td));
    }
    let tail = 1 + ns * 2;
    let predictor = seg[tail];
    let point_transform = seg[tail + 2] & 0x0F;
    if predictor > 7 || point_transform >= sof.precision {
        return Err(decode_err(
            "invalid SOS lossless predictor or point transform",
        ));
    }
    Ok(SosHeader {
        comp_tables,
        predictor,
        point_transform,
        ecs_offset,
    })
}

fn parse_headers(bytes: &[u8]) -> Result<ParsedLjpegHeaders, DngError> {
    if bytes.len() < 4 || bytes[0] != MARKER_PREFIX || bytes[1] != MARKER_SOI {
        return Err(decode_err(
            "missing JPEG SOI marker in Compression=7 stream",
        ));
    }
    let mut pos = 2_usize;
    let mut sof: Option<Sof3Header> = None;
    let mut tables: [Option<HuffTable>; MAX_HUFF_TABLES] = [const { None }; MAX_HUFF_TABLES];
    let mut restart_interval = 0_usize;
    while pos < bytes.len() {
        if bytes[pos] != MARKER_PREFIX {
            return Err(decode_err("expected JPEG marker prefix 0xFF"));
        }
        while pos < bytes.len() && bytes[pos] == MARKER_PREFIX {
            pos += 1;
        }
        let marker = *bytes
            .get(pos)
            .ok_or_else(|| decode_err("truncated JPEG marker"))?;
        pos += 1;
        if matches!(marker, MARKER_TEM | MARKER_SOI | MARKER_RST0..=MARKER_RST7) {
            continue;
        }
        if marker == MARKER_EOI {
            return Err(decode_err("unexpected EOI before SOS in lossless JPEG"));
        }
        let seg_len = usize::from(be_u16(bytes, pos)?);
        if seg_len < 2 || pos + seg_len > bytes.len() {
            return Err(decode_err("lossless JPEG segment exceeds stream length"));
        }
        let body = &bytes[pos + 2..pos + seg_len];
        let next = pos + seg_len;
        match marker {
            MARKER_SOF3 => sof = Some(parse_sof3(body)?),
            MARKER_DHT => parse_dht(body, &mut tables)?,
            MARKER_DRI => {
                if body.len() < 2 {
                    return Err(decode_err("truncated DRI segment"));
                }
                restart_interval = usize::from(be_u16(body, 0)?);
            }
            MARKER_SOS => {
                let hdr = sof.ok_or_else(|| decode_err("SOS precedes SOF3 in lossless JPEG"))?;
                let sos = parse_sos(body, &hdr, next)?;
                return Ok((hdr, tables, restart_interval, sos));
            }
            0xC0..=0xC2 | 0xC5..=0xCF => {
                return Err(DngError::new(
                    DngErrorKind::UnsupportedFormat,
                    format!("Compression=7 frame uses non-SOF3 marker 0xFF{marker:02X}"),
                ));
            }
            _ => {}
        }
        pos = next;
    }
    Err(decode_err("missing SOS marker in lossless JPEG"))
}

struct EntropyReader<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u64,
    bits: u8,
    pending_marker: Option<u8>,
}

impl<'a> EntropyReader<'a> {
    const fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            buf: 0,
            bits: 0,
            pending_marker: None,
        }
    }

    #[inline]
    fn refill(&mut self) {
        while self.bits <= 56 && self.pending_marker.is_none() && self.pos < self.data.len() {
            let b = self.data[self.pos];
            self.pos += 1;
            if b == MARKER_PREFIX {
                while self.pos < self.data.len() && self.data[self.pos] == MARKER_PREFIX {
                    self.pos += 1;
                }
                let Some(&m) = self.data.get(self.pos) else {
                    self.pending_marker = Some(MARKER_EOI);
                    break;
                };
                self.pos += 1;
                if m == MARKER_STUFFED_ZERO {
                    self.buf = (self.buf << 8) | u64::from(MARKER_PREFIX);
                    self.bits += 8;
                } else {
                    self.pending_marker = Some(m);
                    break;
                }
            } else {
                self.buf = (self.buf << 8) | u64::from(b);
                self.bits += 8;
            }
        }
    }

    #[inline]
    fn peek_bits(&mut self, count: u8) -> Result<u32, DngError> {
        if self.bits < count {
            self.refill();
        }
        if self.bits >= count {
            let shift = self.bits - count;
            let mask = (1_u64 << count) - 1;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "count <= 16 so masked value fits in u32"
            )]
            return Ok(((self.buf >> shift) & mask) as u32);
        }
        if self.bits == 0 {
            return Err(decode_err("truncated lossless JPEG entropy bitstream"));
        }
        let pad = count - self.bits;
        let mask = (1_u64 << self.bits) - 1;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "count <= 16 so zero-padded tail code fits in u32"
        )]
        Ok((((self.buf & mask) << pad) | ((1_u64 << pad) - 1)) as u32)
    }

    #[inline]
    fn take_bits(&mut self, count: u8) -> Result<u32, DngError> {
        if count == 0 {
            return Ok(0);
        }
        if self.bits < count {
            self.refill();
            if self.bits < count {
                return Err(decode_err("truncated lossless JPEG magnitude bits"));
            }
        }
        self.bits -= count;
        let mask = (1_u64 << count) - 1;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "count <= 16 so masked value fits in u32"
        )]
        Ok(((self.buf >> self.bits) & mask) as u32)
    }

    #[inline]
    fn decode_diff(&mut self, tbl: &HuffTable) -> Result<i32, DngError> {
        if self.bits < MAX_CODE_LEN_U8 {
            self.refill();
        }
        let ssss = if self.bits >= FAST_PREFIX_BITS_U8 {
            let idx = ((self.buf >> (self.bits - FAST_PREFIX_BITS_U8)) & 0xFF) as usize;
            let entry = tbl.fast[idx];
            if entry != 0 {
                let len = (entry >> 8) as u8;
                self.bits -= len;
                (entry & 0xFF) as u8
            } else {
                self.decode_slow(tbl)?
            }
        } else {
            self.decode_slow(tbl)?
        };
        match ssss {
            0 => Ok(0),
            MAX_LOSSLESS_CATEGORY => Ok(SPECIAL_DIFF_16BIT),
            1..=15 => {
                let raw = self.take_bits(ssss)?.cast_signed();
                let thresh = 1_i32 << (ssss - 1);
                Ok(if raw < thresh {
                    raw - ((1_i32 << ssss) - 1)
                } else {
                    raw
                })
            }
            _ => Err(decode_err("invalid lossless JPEG difference category")),
        }
    }

    fn decode_slow(&mut self, tbl: &HuffTable) -> Result<u8, DngError> {
        for len in 1..=MAX_CODE_LEN {
            let len_u8 = u8::try_from(len).unwrap_or(16);
            let code = self.peek_bits(len_u8)?.cast_signed();
            if code <= tbl.maxcode[len] {
                if self.bits < len_u8 {
                    return Err(decode_err("truncated lossless JPEG Huffman code"));
                }
                self.bits -= len_u8;
                let idx = usize::try_from(code + tbl.valoffset[len])
                    .map_err(|_| decode_err("invalid Huffman table lookup"))?;
                return tbl
                    .symbols
                    .get(idx)
                    .copied()
                    .ok_or_else(|| decode_err("Huffman symbol index out of range"));
            }
        }
        Err(decode_err("corrupt Huffman codeword in lossless JPEG"))
    }

    fn consume_restart(&mut self) -> Result<(), DngError> {
        self.buf = 0;
        self.bits = 0;
        if let Some(m) = self.pending_marker.take() {
            if matches!(m, MARKER_RST0..=MARKER_RST7) {
                return Ok(());
            }
            return Err(decode_err("unexpected JPEG marker instead of RSTm"));
        }
        while self.pos < self.data.len() {
            if self.data[self.pos] == MARKER_PREFIX {
                while self.pos < self.data.len() && self.data[self.pos] == MARKER_PREFIX {
                    self.pos += 1;
                }
                if let Some(&m) = self.data.get(self.pos) {
                    self.pos += 1;
                    if matches!(m, MARKER_RST0..=MARKER_RST7) {
                        return Ok(());
                    }
                    if m != MARKER_STUFFED_ZERO {
                        return Err(decode_err("unexpected non-RST marker in restart interval"));
                    }
                }
            } else {
                self.pos += 1;
            }
        }
        Err(decode_err("missing RSTm marker in lossless JPEG stream"))
    }
}

#[inline]
pub(super) fn eval_predictor(sel: u8, ra: i32, rb: i32, rc: i32) -> i32 {
    match sel {
        0 => 0,
        1 => ra,
        2 => rb,
        3 => rc,
        4 => ra + rb - rc,
        5 => ra + ((rb - rc) >> 1),
        6 => rb + ((ra - rc) >> 1),
        _ => (ra + rb) >> 1,
    }
}

/// Decodes an ITU-T T.81 `SOF3` lossless JPEG stream (`Compression = 7`).
///
/// # Errors
///
/// Returns [`DngError`] if markers, Huffman tables, predictors, or entropy data are malformed.
pub fn decode_lossless_jpeg(bytes: &[u8]) -> Result<DecodedLosslessJpeg, DngError> {
    let (sof, tables, restart_interval, sos) = parse_headers(bytes)?;
    let nf = sof.comps.len();
    let total = sof
        .width
        .checked_mul(sof.height)
        .and_then(|px| px.checked_mul(nf))
        .filter(|&n| n <= MAX_LJPEG_SAMPLES)
        .ok_or_else(|| decode_err("lossless JPEG sample count exceeds limit"))?;

    let all_unit_sampling = sof.comps.iter().all(|c| c.h_samp == 1 && c.v_samp == 1);
    if !all_unit_sampling {
        return decode_subsampled_mcu(&sof, &tables, restart_interval, &sos, bytes, total);
    }

    let mut scan_tbls = Vec::with_capacity(nf);
    let mut comp_order = Vec::with_capacity(nf);
    for &(ci, td) in &sos.comp_tables {
        let t = tables[td]
            .as_ref()
            .ok_or_else(|| decode_err("SOS references undefined Huffman table"))?;
        scan_tbls.push(t);
        comp_order.push(ci);
    }

    let mut reader = EntropyReader::new(&bytes[sos.ecs_offset..]);
    let init_pred = 1_i32 << (sof.precision - sos.point_transform - 1);
    let pt_shift = u32::from(sos.point_transform);
    let stride = sof.width * nf;
    let mut prev_row = vec![0_u16; stride];
    let mut cur_row = vec![0_u16; stride];
    let mut samples = vec![0_u16; total];
    let total_mcus = sof.width * sof.height;
    let mut mcu_idx = 0_usize;
    let mut rst_start_row = 0_usize;
    let mut rst_start_col = 0_usize;
    let mut until_rst = restart_interval;

    for row in 0..sof.height {
        let dst_base = row * stride;
        for col in 0..sof.width {
            if restart_interval > 0 && until_rst == 0 && mcu_idx > 0 && mcu_idx < total_mcus {
                reader.consume_restart()?;
                rst_start_row = row;
                rst_start_col = col;
                until_rst = restart_interval;
            }
            let first_in_rst = row == rst_start_row && col == rst_start_col;
            let first_row_of_rst = row == rst_start_row;
            for s in 0..nf {
                let ci = comp_order[s];
                let pred = if first_in_rst {
                    init_pred
                } else if first_row_of_rst {
                    i32::from(cur_row[(col - 1) * nf + ci])
                } else if col == 0 {
                    i32::from(prev_row[ci])
                } else {
                    eval_predictor(
                        sos.predictor,
                        i32::from(cur_row[(col - 1) * nf + ci]),
                        i32::from(prev_row[col * nf + ci]),
                        i32::from(prev_row[(col - 1) * nf + ci]),
                    )
                };
                let diff = reader.decode_diff(scan_tbls[s])?;
                #[expect(
                    clippy::cast_sign_loss,
                    reason = "masked with 0xFFFF to exact ITU-T T.81 modulo-65536 u16 range"
                )]
                let recon = ((pred + diff) & MODULO_16BIT_MASK) as u16;
                cur_row[col * nf + ci] = recon;
                samples[dst_base + col * nf + ci] = recon.wrapping_shl(pt_shift);
            }
            mcu_idx += 1;
            if restart_interval > 0 {
                until_rst -= 1;
            }
        }
        std::mem::swap(&mut prev_row, &mut cur_row);
    }

    Ok(DecodedLosslessJpeg {
        width: sof.width,
        height: sof.height,
        components: nf,
        precision: sof.precision,
        samples,
    })
}

fn decode_subsampled_mcu(
    sof: &Sof3Header,
    tables: &[Option<HuffTable>; MAX_HUFF_TABLES],
    restart_interval: usize,
    sos: &SosHeader,
    bytes: &[u8],
    total: usize,
) -> Result<DecodedLosslessJpeg, DngError> {
    let nf = sof.comps.len();
    let max_h = usize::from(sof.comps.iter().map(|c| c.h_samp).max().unwrap_or(1));
    let max_v = usize::from(sof.comps.iter().map(|c| c.v_samp).max().unwrap_or(1));
    let mcu_cols = sof.width.div_ceil(max_h);
    let mcu_rows = sof.height.div_ceil(max_v);
    let mut planes: Vec<Vec<u16>> = sof
        .comps
        .iter()
        .map(|c| vec![0_u16; mcu_cols * usize::from(c.h_samp) * mcu_rows * usize::from(c.v_samp)])
        .collect();
    let init_pred = 1_i32 << (sof.precision - sos.point_transform - 1);
    let pt_shift = u32::from(sos.point_transform);
    let mut reader = EntropyReader::new(&bytes[sos.ecs_offset..]);
    let total_mcus = mcu_cols * mcu_rows;
    let mut mcu_idx = 0_usize;
    let mut rst_row = 0_usize;
    let mut rst_col = 0_usize;
    let mut until_rst = restart_interval;

    for mr in 0..mcu_rows {
        for mc in 0..mcu_cols {
            if restart_interval > 0 && until_rst == 0 && mcu_idx > 0 && mcu_idx < total_mcus {
                reader.consume_restart()?;
                rst_row = mr;
                rst_col = mc;
                until_rst = restart_interval;
            }
            for &(ci, td) in &sos.comp_tables {
                let tbl = tables[td]
                    .as_ref()
                    .ok_or_else(|| decode_err("SOS references undefined Huffman table"))?;
                let (hs, vs) = (
                    usize::from(sof.comps[ci].h_samp),
                    usize::from(sof.comps[ci].v_samp),
                );
                let pw = mcu_cols * hs;
                for vy in 0..vs {
                    for hx in 0..hs {
                        let (py, px) = (mr * vs + vy, mc * hs + hx);
                        let pred = if mr == rst_row && mc == rst_col && vy == 0 && hx == 0 {
                            init_pred
                        } else if mr == rst_row && vy == 0 {
                            i32::from(planes[ci][py * pw + px - 1])
                        } else if px == 0 {
                            i32::from(planes[ci][(py - 1) * pw])
                        } else {
                            eval_predictor(
                                sos.predictor,
                                i32::from(planes[ci][py * pw + px - 1]),
                                i32::from(planes[ci][(py - 1) * pw + px]),
                                i32::from(planes[ci][(py - 1) * pw + px - 1]),
                            )
                        };
                        let diff = reader.decode_diff(tbl)?;
                        #[expect(
                            clippy::cast_sign_loss,
                            reason = "masked with 0xFFFF to exact ITU-T T.81 modulo-65536 u16 range"
                        )]
                        let recon = ((pred + diff) & MODULO_16BIT_MASK) as u16;
                        planes[ci][py * pw + px] = recon;
                    }
                }
            }
            mcu_idx += 1;
            if restart_interval > 0 {
                until_rst -= 1;
            }
        }
    }

    let mut samples = vec![0_u16; total];
    for y in 0..sof.height {
        for x in 0..sof.width {
            for ci in 0..nf {
                let (hs, vs) = (
                    usize::from(sof.comps[ci].h_samp),
                    usize::from(sof.comps[ci].v_samp),
                );
                let pw = mcu_cols * hs;
                let (px, py) = ((x * hs) / max_h, (y * vs) / max_v);
                samples[(y * sof.width + x) * nf + ci] = planes[ci][py * pw + px] << pt_shift;
            }
        }
    }
    Ok(DecodedLosslessJpeg {
        width: sof.width,
        height: sof.height,
        components: nf,
        precision: sof.precision,
        samples,
    })
}
