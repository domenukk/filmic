//! Lossless runtime decoder for byte-plane-transposed and opcode-aligned delta-compressed
//! build-time prebaked SPIR-V modules (`build_support/spirv_codec.rs`).

use std::io::Read as _;

/// Sentinel `base_index` marking a standalone byte-plane-transposed zlib SPIR-V entry.
pub(super) const STANDALONE_BASE_INDEX: u16 = u16::MAX;

const SPIRV_HEADER_WORDS: usize = 5;
const SPIRV_HEADER_BYTES: usize = SPIRV_HEADER_WORDS * 4;
const CTRL_LEN_BYTES: usize = 4;
const CTRL_TAG_LITERAL: u8 = 0;
const CTRL_TAG_DELTA_COPY: u8 = 1;

fn untangle_planes_to_words(planes: &[u8]) -> Option<Vec<u32>> {
    if !planes.len().is_multiple_of(4) {
        return None;
    }
    let count = planes.len() / 4;
    let p0 = &planes[..count];
    let p1 = &planes[count..2 * count];
    let p2 = &planes[2 * count..3 * count];
    let p3 = &planes[3 * count..];
    let mut words = Vec::with_capacity(count);
    for i in 0..count {
        words.push(u32::from_le_bytes([p0[i], p1[i], p2[i], p3[i]]));
    }
    Some(words)
}

fn inflate_zlib_bytes(compressed: &[u8], capacity_hint: usize) -> Option<Vec<u8>> {
    let mut raw = Vec::with_capacity(capacity_hint);
    if let Err(err) = flate2::read::ZlibDecoder::new(compressed).read_to_end(&mut raw) {
        log::warn!("Failed to inflate prebaked SPIR-V zlib payload: {err}");
        return None;
    }
    Some(raw)
}

/// Inflates a standalone byte-plane-transposed zlib-compressed SPIR-V binary.
pub(super) fn inflate_standalone_spirv_words(
    compressed: &[u8],
    expected_words: usize,
) -> Option<Vec<u32>> {
    let expected_bytes = expected_words.checked_mul(4)?;
    let raw = inflate_zlib_bytes(compressed, expected_bytes)?;
    if raw.len() != expected_bytes {
        log::warn!(
            "Prebaked SPIR-V byte length mismatch: got {}, expected {expected_bytes}",
            raw.len()
        );
        return None;
    }
    untangle_planes_to_words(&raw)
}

fn split_base_instructions(base_words: &[u32]) -> Option<Vec<&[u32]>> {
    if base_words.len() < SPIRV_HEADER_WORDS {
        return None;
    }
    let mut insts = Vec::with_capacity(base_words.len() / 4);
    let mut idx = SPIRV_HEADER_WORDS;
    while idx < base_words.len() {
        let wc = (base_words[idx] >> 16) as usize;
        if wc == 0 || idx + wc > base_words.len() {
            return None;
        }
        insts.push(&base_words[idx..idx + wc]);
        idx += wc;
    }
    Some(insts)
}

fn read_u32_le(slice: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let &[b0, b1, b2, b3] = slice.get(offset..end)? else {
        return None;
    };
    Some(u32::from_le_bytes([b0, b1, b2, b3]))
}

fn u32_to_usize(val: u32) -> Option<usize> {
    match usize::try_from(val) {
        Ok(n) => Some(n),
        Err(err) => {
            log::warn!("Prebaked SPIR-V length {val} exceeds usize range: {err}");
            None
        }
    }
}

/// Reconstructs a sibling SPIR-V module from an opcode-aligned residual-delta payload and its
/// inflated base anchor SPIR-V words.
pub(super) fn inflate_delta_spirv_words(
    compressed: &[u8],
    base_words: &[u32],
    expected_words: usize,
) -> Option<Vec<u32>> {
    let payload = inflate_zlib_bytes(compressed, expected_words.saturating_mul(2))?;
    let header_bytes = payload.get(..SPIRV_HEADER_BYTES)?;
    let ctrl_len = u32_to_usize(read_u32_le(&payload, SPIRV_HEADER_BYTES)?)?;
    let ctrl_start = SPIRV_HEADER_BYTES + CTRL_LEN_BYTES;
    let ctrl_end = ctrl_start.checked_add(ctrl_len)?;
    let ctrl = payload.get(ctrl_start..ctrl_end)?;
    let res_words = untangle_planes_to_words(payload.get(ctrl_end..)?)?;
    let base_insts = split_base_instructions(base_words)?;

    let mut out = Vec::with_capacity(expected_words);
    for chunk in header_bytes.as_chunks::<4>().0 {
        out.push(u32::from_le_bytes(*chunk));
    }

    let mut c_pos = 0_usize;
    let mut r_pos = 0_usize;
    while c_pos < ctrl.len() {
        let tag = ctrl[c_pos];
        c_pos += 1;
        match tag {
            CTRL_TAG_DELTA_COPY => {
                let base_pos = u32_to_usize(read_u32_le(ctrl, c_pos)?)?;
                let run_len = u32_to_usize(read_u32_le(ctrl, c_pos + 4)?)?;
                c_pos += 8;
                let run = base_insts.get(base_pos..base_pos.checked_add(run_len)?)?;
                for bi in run {
                    out.push(bi[0]);
                    let arg_count = bi.len() - 1;
                    let deltas = res_words.get(r_pos..r_pos.checked_add(arg_count)?)?;
                    for (&base_arg, &delta) in bi[1..].iter().zip(deltas.iter()) {
                        out.push(base_arg.wrapping_add(delta));
                    }
                    r_pos += arg_count;
                }
            }
            CTRL_TAG_LITERAL => {
                let lit_count = u32_to_usize(read_u32_le(ctrl, c_pos)?)?;
                c_pos += 4;
                for _ in 0..lit_count {
                    let op = *res_words.get(r_pos)?;
                    let wc = (op >> 16) as usize;
                    if wc == 0 {
                        return None;
                    }
                    let inst = res_words.get(r_pos..r_pos.checked_add(wc)?)?;
                    out.extend_from_slice(inst);
                    r_pos += wc;
                }
            }
            _ => return None,
        }
    }

    if r_pos != res_words.len() || out.len() != expected_words {
        log::warn!(
            "Prebaked delta SPIR-V reconstruction mismatch: words {} vs {expected_words}, residuals {r_pos} vs {}",
            out.len(),
            res_words.len()
        );
        return None;
    }
    Some(out)
}
