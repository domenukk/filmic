//! Per-image ITU-T T.81 Annex K.2 16-bit bounded canonical Huffman tables, packed RLE token
//! histogramming, and SWAR-accelerated `0xFF -> 0xFF 0x00` parallel restart-band bitstreams.

use super::tables::BLOCK_LEN;

const HUFF_SYMBOLS: usize = 256;
const HUFF_SYMBOLS_WITH_DUMMY: usize = 257;
const MAX_HUFF_CODE_LEN: usize = 16;
const MAX_TREE_DEPTH: usize = 32;
const HUFF_TABLE_COUNT: usize = 4;

const TABLE_DC_LUMA: usize = 0;
const TABLE_AC_LUMA: usize = 1;
const TABLE_DC_CHROMA: usize = 2;
const TABLE_AC_CHROMA: usize = 3;

const ZRL_SYMBOL: u8 = 0xF0;
const EOB_SYMBOL: u8 = 0x00;
const MAX_ZERO_RUN_PER_SYMBOL: u8 = 16;

const TOKEN_SYM_SHIFT: u32 = 16;
const TOKEN_LEN_SHIFT: u32 = 24;
const TOKEN_TBL_SHIFT: u32 = 28;
const TOKEN_EXTRA_MASK: u32 = 0xFFFF;
const TOKEN_SYM_MASK: u32 = 0xFF;
const TOKEN_LEN_MASK: u32 = 0x0F;
const TOKEN_TBL_MASK: u32 = 0x03;

const SWAR_LO_ONES: u32 = 0x0101_0101;
const SWAR_HI_BITS: u32 = 0x8080_8080;
const FLUSH_THRESHOLD_BITS: u32 = 32;
const BITS_PER_BYTE: u32 = 8;
const JPEG_FF_BYTE: u8 = 0xFF;
const JPEG_STUFF_ZERO: u8 = 0x00;
const U16_BIT_WIDTH: u32 = 16;

/// Color component index inside an interleaved `Y, Cb, Cr` baseline scan.
#[derive(Debug, Clone, Copy)]
pub(super) enum ComponentKind {
    Y = 0,
    Cb = 1,
    Cr = 2,
}

impl ComponentKind {
    const fn tables(self) -> (usize, usize) {
        match self {
            Self::Y => (TABLE_DC_LUMA, TABLE_AC_LUMA),
            Self::Cb | Self::Cr => (TABLE_DC_CHROMA, TABLE_AC_CHROMA),
        }
    }
}

/// Per-band RLE token stream + 4-table symbol frequency histograms.
pub(super) struct BandEncoderState {
    dc_prev: [i16; 3],
    tokens: Vec<u32>,
    pub(super) freqs: [[u64; HUFF_SYMBOLS]; HUFF_TABLE_COUNT],
}

impl BandEncoderState {
    #[must_use]
    pub(super) fn with_estimated_blocks(blocks: usize) -> Self {
        const EST_TOKENS_PER_BLOCK: usize = 12;
        Self {
            dc_prev: [0; 3],
            tokens: Vec::with_capacity(blocks.saturating_mul(EST_TOKENS_PER_BLOCK)),
            freqs: [[0_u64; HUFF_SYMBOLS]; HUFF_TABLE_COUNT],
        }
    }

    #[inline]
    fn emit_token(&mut self, table_idx: usize, symbol: u8, extra_len: u8, extra_bits: u16) {
        self.freqs[table_idx][usize::from(symbol)] += 1;
        let tbl_u32 = u32::try_from(table_idx).unwrap_or(0);
        let packed = u32::from(extra_bits)
            | (u32::from(symbol) << TOKEN_SYM_SHIFT)
            | (u32::from(extra_len) << TOKEN_LEN_SHIFT)
            | (tbl_u32 << TOKEN_TBL_SHIFT);
        self.tokens.push(packed);
    }

    /// Encodes one `64`-element zig-zag quantized block into compact RLE tokens.
    #[inline]
    pub(super) fn push_block(&mut self, zigzag: &[i16; BLOCK_LEN], comp: ComponentKind) {
        let comp_idx = comp as usize;
        let (dc_table, ac_table) = comp.tables();

        let dc = zigzag[0];
        let diff = dc - self.dc_prev[comp_idx];
        self.dc_prev[comp_idx] = dc;
        let (dc_size, dc_bits) = magnitude_category_and_bits(diff);
        self.emit_token(dc_table, dc_size, dc_size, dc_bits);

        let mut zero_run = 0_u8;
        for &ac in &zigzag[1..] {
            if ac == 0 {
                zero_run += 1;
            } else {
                while zero_run >= MAX_ZERO_RUN_PER_SYMBOL {
                    self.emit_token(ac_table, ZRL_SYMBOL, 0, 0);
                    zero_run -= MAX_ZERO_RUN_PER_SYMBOL;
                }
                let (ac_size, ac_bits) = magnitude_category_and_bits(ac);
                let rs = (zero_run << 4) | ac_size;
                self.emit_token(ac_table, rs, ac_size, ac_bits);
                zero_run = 0;
            }
        }
        if zero_run > 0 {
            self.emit_token(ac_table, EOB_SYMBOL, 0, 0);
        }
    }

    /// Encodes all tokens in this band into a byte-stuffed JPEG bitstream, padding remaining
    /// sub-byte bits with `1`s and appending `optional_rst_marker` (`0xFF, 0xD0..=0xD7`).
    #[must_use]
    pub(super) fn encode_bitstream(
        &self,
        tables: &[CanonicalHuffmanTable; HUFF_TABLE_COUNT],
        optional_rst_marker: Option<u8>,
    ) -> Vec<u8> {
        let mut writer = StuffedBitWriter::with_capacity(self.tokens.len() * 2 + 8);
        for &packed in &self.tokens {
            let extra_bits = u16::try_from(packed & TOKEN_EXTRA_MASK).unwrap_or(0);
            let symbol = ((packed >> TOKEN_SYM_SHIFT) & TOKEN_SYM_MASK) as usize;
            let extra_len = (packed >> TOKEN_LEN_SHIFT) & TOKEN_LEN_MASK;
            let table_idx = ((packed >> TOKEN_TBL_SHIFT) & TOKEN_TBL_MASK) as usize;
            let entry = tables[table_idx].codes[symbol];
            let code_len = u32::from(entry.len);
            let combined = (u32::from(entry.code) << extra_len) | u32::from(extra_bits);
            writer.write_bits(combined, code_len + extra_len);
        }
        writer.finish_band(optional_rst_marker)
    }
}

#[inline]
// SAFETY-OF-CAST: `leading_zeros` on non-zero `u16` is in `0..=15`, so `16 - lz` fits in `u8`,
// and two's-complement bit masking produces exact unsigned bit patterns in `u16`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "16 - u16::leading_zeros fits in u8 and masked two's-complement bits fit in u16"
)]
fn magnitude_category_and_bits(val: i16) -> (u8, u16) {
    if val == 0 {
        return (0, 0);
    }
    let abs_val = val.unsigned_abs();
    let size = (U16_BIT_WIDTH - abs_val.leading_zeros()) as u8;
    let extra_bits = if val > 0 {
        abs_val
    } else {
        let mask = (1_u16 << size) - 1;
        ((val - 1) as u16) & mask
    };
    (size, extra_bits)
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct HuffCode {
    pub(super) code: u16,
    pub(super) len: u8,
}

/// Canonical JPEG Huffman table (`BITS[1..=16]`, `HUFFVAL`, and fast `[HuffCode; 256]` lookup).
#[derive(Debug, Clone)]
pub(super) struct CanonicalHuffmanTable {
    /// `Tc << 4 | Th` class/destination byte for `DHT` (`0x00`, `0x10`, `0x01`, `0x11`).
    pub(super) class_and_id: u8,
    /// Symbol counts per bit length `1..=16`.
    pub(super) bits: [u8; MAX_HUFF_CODE_LEN],
    /// Sorted symbols matching `bits`.
    pub(super) huffval: Vec<u8>,
    /// O(1) encoder lookup table indexed by symbol `0..=255`.
    pub(super) codes: [HuffCode; HUFF_SYMBOLS],
}

impl CanonicalHuffmanTable {
    /// Builds an optimal length-limited (`<= 16` bits) canonical Huffman table per ITU-T T.81
    /// Annex K.2 (Figures K.1, K.2, C.1, C.2), reserving the all-`1`s prefix via pseudo-symbol 256.
    #[must_use]
    pub(super) fn from_frequencies(class_and_id: u8, sym_freqs: &[u64; HUFF_SYMBOLS]) -> Self {
        let mut freq = [0_u64; HUFF_SYMBOLS_WITH_DUMMY];
        let mut any_nonzero = false;
        for (idx, &f) in sym_freqs.iter().enumerate() {
            freq[idx] = f;
            if f > 0 {
                any_nonzero = true;
            }
        }
        if !any_nonzero {
            freq[0] = 1;
        }
        // Dummy pseudo-symbol 256 ensures no real symbol receives the all-ones codeword.
        freq[HUFF_SYMBOLS] = 1;

        let codesize = compute_unbounded_code_sizes(&mut freq);
        let bits = limit_code_lengths_to_16(&codesize);

        // Sort real symbols (0..=255 with codesize > 0) by (codesize, symbol).
        let mut active: Vec<(usize, u8)> = (0..HUFF_SYMBOLS)
            .filter_map(|sym| {
                (codesize[sym] > 0)
                    .then(|| u8::try_from(sym).ok().map(|b| (codesize[sym], b)))
                    .flatten()
            })
            .collect();
        active.sort_unstable();
        let huffval: Vec<u8> = active.into_iter().map(|(_, sym)| sym).collect();

        let mut codes = [HuffCode::default(); HUFF_SYMBOLS];
        let mut code_val = 0_u32;
        let mut val_idx = 0_usize;
        for (len_minus_1, &count) in bits.iter().enumerate() {
            let bit_len = u8::try_from(len_minus_1 + 1).unwrap_or(16);
            for _ in 0..usize::from(count) {
                let sym = usize::from(huffval[val_idx]);
                codes[sym] = HuffCode {
                    code: u16::try_from(code_val).unwrap_or(0),
                    len: bit_len,
                };
                code_val += 1;
                val_idx += 1;
            }
            code_val <<= 1;
        }

        Self {
            class_and_id,
            bits,
            huffval,
            codes,
        }
    }

    /// Encoded byte length of this table inside a `DHT` segment (`1 + 16 + huffval.len()`).
    #[must_use]
    pub(super) fn dht_entry_bytes(&self) -> usize {
        1 + MAX_HUFF_CODE_LEN + self.huffval.len()
    }

    /// Appends this table's `Tc|Th`, `BITS[1..=16]`, and `HUFFVAL` bytes to `out`.
    pub(super) fn write_dht_entry(&self, out: &mut Vec<u8>) {
        out.push(self.class_and_id);
        out.extend_from_slice(&self.bits);
        out.extend_from_slice(&self.huffval);
    }
}

/// ITU-T T.81 Figure K.1 `Code_size` tree merge with largest-index tie-breaking so pseudo-symbol
/// `256` always stays at the deepest leaf.
fn compute_unbounded_code_sizes(
    freq: &mut [u64; HUFF_SYMBOLS_WITH_DUMMY],
) -> [usize; HUFF_SYMBOLS_WITH_DUMMY] {
    let mut codesize = [0_usize; HUFF_SYMBOLS_WITH_DUMMY];
    let mut others = [None::<usize>; HUFF_SYMBOLS_WITH_DUMMY];

    loop {
        let mut v1: Option<usize> = None;
        for (idx, &f) in freq.iter().enumerate() {
            if f > 0 && v1.is_none_or(|best| f <= freq[best]) {
                v1 = Some(idx);
            }
        }
        let Some(mut c1) = v1 else {
            break;
        };
        let mut v2: Option<usize> = None;
        for (idx, &f) in freq.iter().enumerate() {
            if f > 0 && idx != c1 && v2.is_none_or(|best| f <= freq[best]) {
                v2 = Some(idx);
            }
        }
        let Some(mut c2) = v2 else {
            break;
        };

        freq[c1] += freq[c2];
        freq[c2] = 0;

        codesize[c1] += 1;
        while let Some(next) = others[c1] {
            c1 = next;
            codesize[c1] += 1;
        }
        others[c1] = Some(c2);

        codesize[c2] += 1;
        while let Some(next) = others[c2] {
            c2 = next;
            codesize[c2] += 1;
        }
    }
    codesize
}

/// ITU-T T.81 Figure K.2 `Adjust_BITS`: Kraft-preserving tree depth reduction to `<= 16` bits,
/// followed by removing dummy pseudo-symbol `256` from the longest code-length bucket.
fn limit_code_lengths_to_16(
    codesize: &[usize; HUFF_SYMBOLS_WITH_DUMMY],
) -> [u8; MAX_HUFF_CODE_LEN] {
    let mut counts = [0_usize; MAX_TREE_DEPTH + 1];
    for &sz in codesize {
        if sz > 0 {
            let clamped_sz = sz.min(MAX_TREE_DEPTH);
            counts[clamped_sz] += 1;
        }
    }

    for depth in ((MAX_HUFF_CODE_LEN + 1)..=MAX_TREE_DEPTH).rev() {
        while counts[depth] > 0 {
            let mut split = depth - 2;
            while split > 0 && counts[split] == 0 {
                split -= 1;
            }
            counts[depth] -= 2;
            counts[depth - 1] += 1;
            counts[split + 1] += 2;
            counts[split] -= 1;
        }
    }

    // Remove the dummy pseudo-symbol 256 from the deepest non-empty bucket.
    for depth in (1..=MAX_HUFF_CODE_LEN).rev() {
        if counts[depth] > 0 {
            counts[depth] -= 1;
            break;
        }
    }

    std::array::from_fn(|idx| u8::try_from(counts[idx + 1]).unwrap_or(u8::MAX))
}

/// Builds all 4 per-image canonical Huffman tables (`DC0`, `AC0`, `DC1`, `AC1`) from reduced
/// band histograms.
#[must_use]
pub(super) fn build_optimized_tables(
    band_states: &[BandEncoderState],
) -> [CanonicalHuffmanTable; HUFF_TABLE_COUNT] {
    const TABLE_IDS: [u8; HUFF_TABLE_COUNT] = [0x00, 0x10, 0x01, 0x11];
    let mut total = [[0_u64; HUFF_SYMBOLS]; HUFF_TABLE_COUNT];
    for band in band_states {
        for (dst_table, src_table) in total.iter_mut().zip(&band.freqs) {
            for (dst_count, &src_count) in dst_table.iter_mut().zip(src_table) {
                *dst_count += src_count;
            }
        }
    }
    std::array::from_fn(|t| CanonicalHuffmanTable::from_frequencies(TABLE_IDS[t], &total[t]))
}

struct StuffedBitWriter {
    bit_buf: u64,
    bit_count: u32,
    out: Vec<u8>,
}

impl StuffedBitWriter {
    fn with_capacity(cap: usize) -> Self {
        Self {
            bit_buf: 0,
            bit_count: 0,
            out: Vec::with_capacity(cap),
        }
    }

    #[inline]
    // SAFETY-OF-CAST: `word` extracts the top 32 bits of `bit_buf`.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "top 32 bits shifted to low 32 bits fit losslessly in u32"
    )]
    fn write_bits(&mut self, bits: u32, len: u32) {
        self.bit_buf = (self.bit_buf << len) | u64::from(bits);
        self.bit_count += len;
        if self.bit_count >= FLUSH_THRESHOLD_BITS {
            let shift = self.bit_count - FLUSH_THRESHOLD_BITS;
            let word = (self.bit_buf >> shift) as u32;
            self.bit_count = shift;
            let inv = !word;
            let has_ff = (inv.wrapping_sub(SWAR_LO_ONES) & word & SWAR_HI_BITS) != 0;
            if has_ff {
                for b in word.to_be_bytes() {
                    self.push_stuffed_byte(b);
                }
            } else {
                self.out.extend_from_slice(&word.to_be_bytes());
            }
        }
    }

    #[inline]
    fn push_stuffed_byte(&mut self, byte: u8) {
        self.out.push(byte);
        if byte == JPEG_FF_BYTE {
            self.out.push(JPEG_STUFF_ZERO);
        }
    }

    fn finish_band(mut self, optional_rst_marker: Option<u8>) -> Vec<u8> {
        while self.bit_count >= BITS_PER_BYTE {
            self.bit_count -= BITS_PER_BYTE;
            let byte = u8::try_from((self.bit_buf >> self.bit_count) & 0xFF).unwrap_or(0);
            self.push_stuffed_byte(byte);
        }
        if self.bit_count > 0 {
            let pad_len = BITS_PER_BYTE - self.bit_count;
            let pad_mask = (1_u64 << pad_len) - 1;
            let padded = ((self.bit_buf << pad_len) | pad_mask) & 0xFF;
            self.push_stuffed_byte(u8::try_from(padded).unwrap_or(JPEG_FF_BYTE));
        }
        if let Some(rst_code) = optional_rst_marker {
            self.out.push(JPEG_FF_BYTE);
            self.out.push(rst_code);
        }
        self.out
    }
}
