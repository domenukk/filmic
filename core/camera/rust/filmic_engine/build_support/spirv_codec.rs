//! Lossless byte-plane-transposed & opcode-aligned SPIR-V delta compressor for `build.rs`.
//!
//! Large specialization families (notably the 15+ `film_grade_image` variants at ~280 KiB raw
//! each) share >90% identical SPIR-V instruction streams with monotonically shifted SSA IDs.
//! Matching 6-instruction opcode runs against a per-family base anchor turns shifted IDs into
//! constant-offset residuals that compress ~4x smaller under `flate2::Compression::best()` with
//! zero external dependencies and O(1) lazy per-kernel runtime inflation.

use std::collections::HashMap;

use super::zlib_compress_best;

/// Sentinel `base_index` marking a standalone byte-plane-transposed zlib SPIR-V entry.
pub(crate) const STANDALONE_BASE_INDEX: u16 = u16::MAX;
/// Minimum raw SPIR-V word count (`32 KiB`) eligible for per-family opcode-aligned delta coding.
pub(crate) const MIN_DELTA_WORDS: usize = 8_192;

const SPIRV_HEADER_WORDS: usize = 5;
const MATCH_WINDOW_INSTS: usize = 6;
const MAX_CANDIDATES_PER_KEY: usize = 8;
const CTRL_TAG_LITERAL: u8 = 0;
const CTRL_TAG_DELTA_COPY: u8 = 1;
const MIN_DELTA_SAVINGS_BYTES: usize = 64;

pub(crate) fn transpose_u32_words_to_planes(words: &[u32]) -> Vec<u8> {
    let n = words.len();
    let mut planes = vec![0_u8; n * 4];
    for (idx, &word) in words.iter().enumerate() {
        let le = word.to_le_bytes();
        planes[idx] = le[0];
        planes[n + idx] = le[1];
        planes[2 * n + idx] = le[2];
        planes[3 * n + idx] = le[3];
    }
    planes
}

pub(crate) fn encode_standalone_spirv(words: &[u32]) -> Vec<u8> {
    zlib_compress_best(&transpose_u32_words_to_planes(words))
}

fn split_spirv_instructions(words: &[u32]) -> Option<(&[u32], Vec<&[u32]>)> {
    if words.len() < SPIRV_HEADER_WORDS {
        return None;
    }
    let header = &words[..SPIRV_HEADER_WORDS];
    let mut insts = Vec::with_capacity(words.len() / 4);
    let mut idx = SPIRV_HEADER_WORDS;
    while idx < words.len() {
        let wc = (words[idx] >> 16) as usize;
        if wc == 0 || idx + wc > words.len() {
            return None;
        }
        insts.push(&words[idx..idx + wc]);
        idx += wc;
    }
    Some((header, insts))
}

/// Pre-indexed base SPIR-V instruction table for fast sibling delta encoding.
pub(crate) struct SpirvDeltaBase<'a> {
    insts: Vec<&'a [u32]>,
    opcodes: Vec<u32>,
    op_index: HashMap<[u32; MATCH_WINDOW_INSTS], Vec<usize>>,
}

impl<'a> SpirvDeltaBase<'a> {
    pub(crate) fn build(base_words: &'a [u32]) -> Option<Self> {
        let (_, insts) = split_spirv_instructions(base_words)?;
        let opcodes: Vec<u32> = insts.iter().map(|ins| ins[0]).collect();
        let mut op_index: HashMap<[u32; MATCH_WINDOW_INSTS], Vec<usize>> =
            HashMap::with_capacity(opcodes.len());
        if opcodes.len() >= MATCH_WINDOW_INSTS {
            for pos in 0..=(opcodes.len() - MATCH_WINDOW_INSTS) {
                let key = [
                    opcodes[pos],
                    opcodes[pos + 1],
                    opcodes[pos + 2],
                    opcodes[pos + 3],
                    opcodes[pos + 4],
                    opcodes[pos + 5],
                ];
                let bucket = op_index.entry(key).or_default();
                if bucket.len() < MAX_CANDIDATES_PER_KEY {
                    bucket.push(pos);
                }
            }
        }
        Some(Self {
            insts,
            opcodes,
            op_index,
        })
    }

    fn find_best_match(
        &self,
        target_ops: &[u32],
        start: usize,
        prev_base_pos: usize,
    ) -> Option<(usize, usize)> {
        if start + MATCH_WINDOW_INSTS > target_ops.len() {
            return None;
        }
        let key = [
            target_ops[start],
            target_ops[start + 1],
            target_ops[start + 2],
            target_ops[start + 3],
            target_ops[start + 4],
            target_ops[start + 5],
        ];
        let cands = self.op_index.get(&key)?;
        let mut best_pos = 0_usize;
        let mut best_len = 0_usize;
        for &pos in cands {
            let mut matched = MATCH_WINDOW_INSTS;
            while start + matched < target_ops.len()
                && pos + matched < self.opcodes.len()
                && target_ops[start + matched] == self.opcodes[pos + matched]
            {
                matched += 1;
            }
            if matched > best_len
                || (matched == best_len
                    && pos.abs_diff(prev_base_pos) < best_pos.abs_diff(prev_base_pos))
            {
                best_len = matched;
                best_pos = pos;
            }
        }
        (best_len >= MATCH_WINDOW_INSTS).then_some((best_pos, best_len))
    }

    /// Compresses `target_words` as an opcode-aligned residual delta against `self`, returning
    /// `Some(zlib_bytes)` only when strictly smaller than `standalone_len` by at least 64 bytes.
    pub(crate) fn try_encode_delta(
        &self,
        target_words: &[u32],
        standalone_len: usize,
    ) -> Option<Vec<u8>> {
        let (header, target_insts) = split_spirv_instructions(target_words)?;
        let target_ops: Vec<u32> = target_insts.iter().map(|ins| ins[0]).collect();

        let mut ctrl = Vec::with_capacity(4096);
        let mut res_words = Vec::with_capacity(target_words.len());
        let mut i = 0_usize;
        let mut prev_base_pos = 0_usize;

        while i < target_insts.len() {
            if let Some((base_pos, run_len)) = self.find_best_match(&target_ops, i, prev_base_pos) {
                let Ok(base_pos_u32) = u32::try_from(base_pos) else {
                    return None;
                };
                let Ok(run_len_u32) = u32::try_from(run_len) else {
                    return None;
                };
                ctrl.push(CTRL_TAG_DELTA_COPY);
                ctrl.extend_from_slice(&base_pos_u32.to_le_bytes());
                ctrl.extend_from_slice(&run_len_u32.to_le_bytes());
                for k in 0..run_len {
                    let bi = self.insts[base_pos + k];
                    let ti = target_insts[i + k];
                    for a in 1..ti.len() {
                        res_words.push(ti[a].wrapping_sub(bi[a]));
                    }
                }
                prev_base_pos = base_pos + run_len;
                i += run_len;
            } else {
                let lit_start = i;
                i += 1;
                while i < target_insts.len()
                    && self
                        .find_best_match(&target_ops, i, prev_base_pos)
                        .is_none()
                {
                    i += 1;
                }
                let Ok(lit_count) = u32::try_from(i - lit_start) else {
                    return None;
                };
                ctrl.push(CTRL_TAG_LITERAL);
                ctrl.extend_from_slice(&lit_count.to_le_bytes());
                for ins in &target_insts[lit_start..i] {
                    res_words.extend_from_slice(ins);
                }
            }
        }

        let transposed = transpose_u32_words_to_planes(&res_words);
        let Ok(ctrl_len_u32) = u32::try_from(ctrl.len()) else {
            return None;
        };
        let mut payload =
            Vec::with_capacity(SPIRV_HEADER_WORDS * 4 + 4 + ctrl.len() + transposed.len());
        for &hw in header {
            payload.extend_from_slice(&hw.to_le_bytes());
        }
        payload.extend_from_slice(&ctrl_len_u32.to_le_bytes());
        payload.extend_from_slice(&ctrl);
        payload.extend_from_slice(&transposed);

        let compressed = zlib_compress_best(&payload);
        if compressed.len().saturating_add(MIN_DELTA_SAVINGS_BYTES) < standalone_len {
            Some(compressed)
        } else {
            None
        }
    }
}
