//! Parallel lossless DNG Deflate strip compression (`Predictor = 2` integer & `Predictor = 3`
//! IEEE float), bounded Zlib/raw-Deflate strip inflation, and in-memory Deflate DNG normalizer.

use std::{borrow::Cow, io::Write};

use flate2::{
    Compression as FlateCompression, Decompress, FlushDecompress, Status, write::ZlibEncoder,
};

use super::{
    SAMPLE_BITS_8, SAMPLE_BITS_16, SampleByteOrder,
    predictor::{apply_predictor2_row, undo_predictor2_rows},
};
use crate::{
    codecs::encode_predictor3_row,
    types::{DngError, DngErrorKind, DngSize},
};

const ARCHIVAL_DEFLATE_LEVEL: u32 = 3;
const MAX_DEFLATE_RAW_BYTES: usize = 512 * 1024 * 1024;
const MAX_VISITED_IFDS: usize = 32;

const TAG_IMAGE_WIDTH: u16 = 0x0100;
const TAG_IMAGE_LENGTH: u16 = 0x0101;
const TAG_BITS_PER_SAMPLE: u16 = 0x0102;
const TAG_COMPRESSION: u16 = 0x0103;
const TAG_STRIP_OFFSETS: u16 = 0x0111;
const TAG_SAMPLES_PER_PIXEL: u16 = 0x0115;
const TAG_ROWS_PER_STRIP: u16 = 0x0116;
const TAG_STRIP_BYTE_COUNTS: u16 = 0x0117;
const TAG_PLANAR_CONFIG: u16 = 0x011C;
const TAG_PREDICTOR: u16 = 0x013D;
const TAG_SUB_IFDS: u16 = 0x014A;
const TAG_SAMPLE_FORMAT: u16 = 0x0153;

fn compress_one_strip(
    strip_rows: &[u8],
    row_bytes: usize,
    bits: u16,
    order: SampleByteOrder,
) -> Result<Vec<u8>, DngError> {
    let mut diff = vec![0_u8; row_bytes];
    let mut enc = ZlibEncoder::new(
        Vec::with_capacity(strip_rows.len() / 2),
        FlateCompression::new(ARCHIVAL_DEFLATE_LEVEL),
    );
    for src_row in strip_rows.chunks_exact(row_bytes) {
        apply_predictor2_row(src_row, &mut diff, order, 1, bits);
        enc.write_all(&diff).map_err(|e| {
            DngError::new(DngErrorKind::Encode, format!("Deflate write failed: {e}"))
        })?;
    }
    enc.finish()
        .map_err(|e| DngError::new(DngErrorKind::Encode, format!("Deflate finish failed: {e}")))
}

/// Compresses an 8-bit or 16-bit CFA mosaic into Zlib/Deflate (`Compression = 8`) strips with
/// horizontal differencing (`Predictor = 2`), parallelized across strips with Rayon.
///
/// # Errors
///
/// Returns [`DngErrorKind::InvalidInput`] on depth/size mismatch or [`DngErrorKind::Encode`] on error.
pub fn compress_cfa_strips_deflate(
    uncompressed: &[u8],
    size: DngSize,
    bits_per_sample: u16,
    rows_per_strip: u32,
    order: SampleByteOrder,
) -> Result<Vec<Vec<u8>>, DngError> {
    let invalid = |m: &str| DngError::new(DngErrorKind::InvalidInput, m.to_owned());
    if !matches!(bits_per_sample, SAMPLE_BITS_8 | SAMPLE_BITS_16) {
        return Err(invalid(
            "unsupported BitsPerSample for Predictor 2 (expected 8 or 16)",
        ));
    }
    let row_bytes = (size.width as usize)
        .checked_mul(usize::from(bits_per_sample / 8))
        .ok_or_else(|| invalid("DNG row bytes overflow"))?;
    if row_bytes.checked_mul(size.height as usize) != Some(uncompressed.len()) {
        return Err(invalid("DNG mosaic byte length does not match dimensions"));
    }
    let strip_bytes = (rows_per_strip.max(2) as usize)
        .checked_mul(row_bytes)
        .ok_or_else(|| invalid("DNG strip byte length overflows"))?;
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    {
        use rayon::prelude::*;
        uncompressed
            .par_chunks(strip_bytes)
            .map(|s| compress_one_strip(s, row_bytes, bits_per_sample, order))
            .collect()
    }
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    {
        uncompressed
            .chunks(strip_bytes)
            .map(|s| compress_one_strip(s, row_bytes, bits_per_sample, order))
            .collect()
    }
}

/// Compresses IEEE floating-point (`16` or `32`-bit) CFA/RGB rows into lossless Zlib/Deflate
/// (`Compression = 8`) strips with TIFF Technical Note 3 horizontal `Predictor = 3`.
///
/// # Errors
///
/// Returns [`DngError`] if dimensions/byte length mismatch or Deflate compression fails.
pub fn compress_float_strips_deflate_pred3(
    uncompressed: &[u8],
    size: DngSize,
    spp: u16,
    bits_per_sample: u16,
    rows_per_strip: u32,
    order: SampleByteOrder,
) -> Result<Vec<Vec<u8>>, DngError> {
    let invalid = |m: &str| DngError::new(DngErrorKind::InvalidInput, m.to_owned());
    if !matches!(bits_per_sample, 16 | 32) || spp == 0 {
        return Err(invalid("Predictor=3 expects 16- or 32-bit float samples"));
    }
    let bps_bytes = usize::from(bits_per_sample / 8);
    let spp_u = usize::from(spp);
    let row_samples = (size.width as usize)
        .checked_mul(spp_u)
        .ok_or_else(|| invalid("float row samples overflow"))?;
    let row_bytes = row_samples
        .checked_mul(bps_bytes)
        .ok_or_else(|| invalid("float row bytes overflow"))?;
    if row_bytes.checked_mul(size.height as usize) != Some(uncompressed.len()) {
        return Err(invalid("float buffer length does not match dimensions"));
    }
    let strip_bytes = (rows_per_strip.max(2) as usize)
        .checked_mul(row_bytes)
        .ok_or_else(|| invalid("float strip bytes overflow"))?;
    let encode_strip = |s: &[u8]| -> Result<Vec<u8>, DngError> {
        let mut enc = ZlibEncoder::new(
            Vec::with_capacity(s.len() / 2),
            FlateCompression::new(ARCHIVAL_DEFLATE_LEVEL),
        );
        for row in s.chunks_exact(row_bytes) {
            let shuffled = encode_predictor3_row(row, order, row_samples, spp_u, bps_bytes);
            enc.write_all(&shuffled)
                .map_err(|e| DngError::new(DngErrorKind::Encode, format!("Deflate write: {e}")))?;
        }
        enc.finish()
            .map_err(|e| DngError::new(DngErrorKind::Encode, format!("Deflate finish: {e}")))
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    {
        use rayon::prelude::*;
        uncompressed
            .par_chunks(strip_bytes)
            .map(encode_strip)
            .collect()
    }
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    {
        uncompressed.chunks(strip_bytes).map(encode_strip).collect()
    }
}

enum InflateOutcome {
    Done,
    OverBudget,
    Corrupt(String),
}

fn inflate_vec_mode(
    decomp: &mut Decompress,
    zlib: bool,
    src: &[u8],
    dst: &mut Vec<u8>,
    budget: usize,
) -> InflateOutcome {
    decomp.reset(zlib);
    let start = dst.len();
    dst.reserve(
        budget
            .saturating_add(1)
            .saturating_sub(dst.capacity() - start),
    );
    let mut in_pos = 0_usize;
    loop {
        let (bi, bo) = (decomp.total_in(), decomp.total_out());
        let Ok(status) = decomp.decompress_vec(&src[in_pos..], dst, FlushDecompress::Finish) else {
            dst.truncate(start);
            return InflateOutcome::Corrupt("Deflate stream error".to_owned());
        };
        if dst.len() - start > budget {
            dst.truncate(start);
            return InflateOutcome::OverBudget;
        }
        let ci = usize::try_from(decomp.total_in() - bi).unwrap_or(0);
        let co = usize::try_from(decomp.total_out() - bo).unwrap_or(0);
        in_pos += ci;
        match status {
            Status::StreamEnd => return InflateOutcome::Done,
            Status::Ok | Status::BufError if ci == 0 && co == 0 => {
                dst.truncate(start);
                return InflateOutcome::Corrupt("unexpected EOF in Deflate strip".to_owned());
            }
            Status::Ok | Status::BufError => {}
        }
    }
}

/// Inflates a single Zlib- or raw-Deflate-compressed TIFF strip into `dst`, bounded by `budget`.
///
/// # Errors
///
/// Returns [`DngErrorKind::Decode`] if the stream is corrupt or exceeds `budget` bytes.
pub fn inflate_strip(
    decomp: &mut Decompress,
    compressed: &[u8],
    dst: &mut Vec<u8>,
    budget: usize,
) -> Result<(), DngError> {
    for zlib in [true, false] {
        match inflate_vec_mode(decomp, zlib, compressed, dst, budget) {
            InflateOutcome::Done => return Ok(()),
            InflateOutcome::OverBudget => {
                return Err(DngError::new(
                    DngErrorKind::Decode,
                    format!("DNG Deflate strip exceeded {budget}-byte budget"),
                ));
            }
            InflateOutcome::Corrupt(msg) if !zlib => {
                return Err(DngError::new(DngErrorKind::Decode, msg));
            }
            InflateOutcome::Corrupt(_) => {}
        }
    }
    Err(DngError::new(
        DngErrorKind::Decode,
        "Deflate inflate failed",
    ))
}

fn inflate_exact_mode(
    decomp: &mut Decompress,
    zlib: bool,
    src: &[u8],
    dst: &mut [u8],
) -> InflateOutcome {
    decomp.reset(zlib);
    let (mut ip, mut op) = (0_usize, 0_usize);
    loop {
        let (bi, bo) = (decomp.total_in(), decomp.total_out());
        let Ok(st) = decomp.decompress(&src[ip..], &mut dst[op..], FlushDecompress::Finish) else {
            return InflateOutcome::Corrupt("Deflate stream error".to_owned());
        };
        let ci = usize::try_from(decomp.total_in() - bi).unwrap_or(0);
        let co = usize::try_from(decomp.total_out() - bo).unwrap_or(0);
        ip += ci;
        op += co;
        match st {
            Status::StreamEnd => {
                return if op == dst.len() {
                    InflateOutcome::Done
                } else {
                    InflateOutcome::Corrupt(format!(
                        "strip inflated to {op}, expected {}",
                        dst.len()
                    ))
                };
            }
            Status::Ok | Status::BufError if op == dst.len() => {
                let mut probe = [0_u8; 1];
                let bp = decomp.total_out();
                return match decomp.decompress(&src[ip..], &mut probe, FlushDecompress::Finish) {
                    Ok(_) if decomp.total_out() > bp => InflateOutcome::OverBudget,
                    Ok(Status::StreamEnd) => InflateOutcome::Done,
                    _ => InflateOutcome::Corrupt("trailing bytes in Deflate strip".to_owned()),
                };
            }
            Status::Ok | Status::BufError if ci == 0 && co == 0 => {
                return InflateOutcome::Corrupt("unexpected EOF in Deflate strip".to_owned());
            }
            Status::Ok | Status::BufError => {}
        }
    }
}

/// Inflates a single Zlib- or raw-Deflate-compressed TIFF strip into the exact-length slice `dst`.
///
/// # Errors
///
/// Returns [`DngErrorKind::Decode`] if the inflated length differs from `dst.len()` or is corrupt.
pub fn inflate_strip_exact(
    decomp: &mut Decompress,
    compressed: &[u8],
    dst: &mut [u8],
) -> Result<(), DngError> {
    for zlib in [true, false] {
        match inflate_exact_mode(decomp, zlib, compressed, dst) {
            InflateOutcome::Done => return Ok(()),
            InflateOutcome::OverBudget => {
                return Err(DngError::new(
                    DngErrorKind::Decode,
                    format!("DNG Deflate strip exceeded {}-byte budget", dst.len()),
                ));
            }
            InflateOutcome::Corrupt(msg) if !zlib => {
                return Err(DngError::new(DngErrorKind::Decode, msg));
            }
            InflateOutcome::Corrupt(_) => {}
        }
    }
    Err(DngError::new(
        DngErrorKind::Decode,
        "Deflate inflate failed",
    ))
}

/// Slices every strip described by `(offsets, counts)` from `bytes` with bounds checks.
///
/// # Errors
///
/// Returns [`DngErrorKind::Decode`] if `offsets`/`counts` differ in length or overflow `bytes`.
pub fn collect_strips<'a>(
    bytes: &'a [u8],
    offsets: &[u32],
    counts: &[u32],
) -> Result<Vec<&'a [u8]>, DngError> {
    if offsets.is_empty() || offsets.len() != counts.len() {
        return Err(DngError::new(
            DngErrorKind::Decode,
            "DNG StripOffsets / StripByteCounts count mismatch",
        ));
    }
    offsets
        .iter()
        .zip(counts)
        .map(|(&o, &n)| {
            let start = usize::try_from(o)
                .map_err(|_| DngError::new(DngErrorKind::Decode, "strip offset overflow"))?;
            let end = start
                .checked_add(
                    usize::try_from(n)
                        .map_err(|_| DngError::new(DngErrorKind::Decode, "strip len overflow"))?,
                )
                .ok_or_else(|| DngError::new(DngErrorKind::Decode, "strip range overflow"))?;
            bytes
                .get(start..end)
                .ok_or_else(|| DngError::new(DngErrorKind::Decode, "strip slice out of bounds"))
        })
        .collect()
}

#[derive(Clone, Copy)]
struct EntryLoc {
    off: usize,
    ft: u16,
    count: u32,
}

impl EntryLoc {
    fn read_u32s(self, bytes: &[u8], order: SampleByteOrder) -> Option<Vec<u32>> {
        let n = usize::try_from(self.count).ok().filter(|&v| v > 0)?;
        match (self.ft, n) {
            (3, 1) => Some(vec![u32::from(order.read_u16(bytes, self.off + 8)?)]),
            (3, 2) => Some(vec![
                u32::from(order.read_u16(bytes, self.off + 8)?),
                u32::from(order.read_u16(bytes, self.off + 10)?),
            ]),
            (4 | 13, 1) => Some(vec![order.read_u32(bytes, self.off + 8)?]),
            (3, _) => {
                let base = usize::try_from(order.read_u32(bytes, self.off + 8)?).ok()?;
                (0..n)
                    .map(|i| {
                        order
                            .read_u16(bytes, base.checked_add(i * 2)?)
                            .map(u32::from)
                    })
                    .collect()
            }
            (4 | 13, _) => {
                let base = usize::try_from(order.read_u32(bytes, self.off + 8)?).ok()?;
                (0..n)
                    .map(|i| order.read_u32(bytes, base.checked_add(i * 4)?))
                    .collect()
            }
            _ => None,
        }
    }

    fn first_u32(self, bytes: &[u8], order: SampleByteOrder) -> Option<u32> {
        self.read_u32s(bytes, order)?.first().copied()
    }
}

struct DeflatePlan {
    width: u32,
    height: u32,
    bps: u16,
    spp: u16,
    planar: u16,
    predictor: u32,
    rps: Option<u32>,
    comp_off: usize,
    so: EntryLoc,
    rps_off: Option<usize>,
    sbc: EntryLoc,
    pred_off: Option<usize>,
}

fn scan_deflate_ifd(
    bytes: &[u8],
    order: SampleByteOrder,
    ifd_off: usize,
) -> Option<(Option<DeflatePlan>, Vec<usize>)> {
    let n = usize::from(order.read_u16(bytes, ifd_off)?);
    let start = ifd_off.checked_add(2)?;
    let next_pos = start.checked_add(n.checked_mul(12)?)?;
    (next_pos.checked_add(4)? <= bytes.len()).then_some(())?;
    let (mut w, mut h, mut comp, mut comp_off) = (None, None, None, None);
    let (mut bps, mut spp, mut planar, mut pred, mut sfmt) = (16_u16, 1_u16, 1_u16, 1_u32, 1_u32);
    let (mut so, mut sbc, mut rps, mut rps_off, mut pred_off) = (None, None, None, None, None);
    let mut kids = Vec::new();
    for i in 0..n {
        let off = start + i * 12;
        let loc = EntryLoc {
            off,
            ft: order.read_u16(bytes, off + 2)?,
            count: order.read_u32(bytes, off + 4)?,
        };
        match order.read_u16(bytes, off)? {
            TAG_IMAGE_WIDTH => w = loc.first_u32(bytes, order),
            TAG_IMAGE_LENGTH => h = loc.first_u32(bytes, order),
            TAG_BITS_PER_SAMPLE => {
                if let Some(v) = loc.first_u32(bytes, order) {
                    bps = u16::try_from(v).unwrap_or(u16::MAX);
                }
            }
            TAG_COMPRESSION => {
                comp = loc.first_u32(bytes, order);
                comp_off = Some(off);
            }
            TAG_STRIP_OFFSETS => so = Some(loc),
            TAG_SAMPLES_PER_PIXEL => {
                if let Some(v) = loc.first_u32(bytes, order) {
                    spp = u16::try_from(v).unwrap_or(u16::MAX);
                }
            }
            TAG_ROWS_PER_STRIP => {
                rps = loc.first_u32(bytes, order);
                rps_off = Some(off);
            }
            TAG_STRIP_BYTE_COUNTS => sbc = Some(loc),
            TAG_PLANAR_CONFIG => {
                if let Some(v) = loc.first_u32(bytes, order) {
                    planar = u16::try_from(v).unwrap_or(u16::MAX);
                }
            }
            TAG_PREDICTOR => {
                if let Some(v) = loc.first_u32(bytes, order) {
                    pred = v;
                    pred_off = Some(off);
                }
            }
            TAG_SAMPLE_FORMAT => {
                if let Some(v) = loc.first_u32(bytes, order) {
                    sfmt = v;
                }
            }
            TAG_SUB_IFDS => {
                for raw in loc.read_u32s(bytes, order).into_iter().flatten() {
                    if let Ok(k) = usize::try_from(raw)
                        && k > 0
                    {
                        kids.push(k);
                    }
                }
            }
            _ => {}
        }
    }
    if let Ok(next) = usize::try_from(order.read_u32(bytes, next_pos)?)
        && next > 0
    {
        kids.push(next);
    }
    let plan = if matches!(comp, Some(8 | 32_946)) && sfmt == 1 {
        Some(DeflatePlan {
            width: w?,
            height: h?,
            bps,
            spp,
            planar,
            predictor: pred,
            rps,
            comp_off: comp_off?,
            so: so?,
            rps_off,
            sbc: sbc?,
            pred_off,
        })
    } else {
        None
    };
    Some((plan, kids))
}

fn scan_ifd_any(
    bytes: &[u8],
    order: SampleByteOrder,
    ifd_off: usize,
) -> Option<(Option<DeflatePlan>, Vec<usize>)> {
    let n = usize::from(order.read_u16(bytes, ifd_off)?);
    let start = ifd_off.checked_add(2)?;
    let next_pos = start.checked_add(n.checked_mul(12)?)?;
    (next_pos.checked_add(4)? <= bytes.len()).then_some(())?;
    let mut is_deflate = false;
    let mut kids = Vec::new();
    for i in 0..n {
        let off = start + i * 12;
        let tag = order.read_u16(bytes, off)?;
        let loc = EntryLoc {
            off,
            ft: order.read_u16(bytes, off + 2)?,
            count: order.read_u32(bytes, off + 4)?,
        };
        if tag == TAG_COMPRESSION && matches!(loc.first_u32(bytes, order), Some(8 | 32_946)) {
            is_deflate = true;
        } else if tag == TAG_SUB_IFDS {
            for raw in loc.read_u32s(bytes, order).into_iter().flatten() {
                if let Ok(k) = usize::try_from(raw)
                    && k > 0
                {
                    kids.push(k);
                }
            }
        }
    }
    if is_deflate {
        return scan_deflate_ifd(bytes, order, ifd_off);
    }
    if let Ok(next) = usize::try_from(order.read_u32(bytes, next_pos)?)
        && next > 0
    {
        kids.push(next);
    }
    Some((None, kids))
}

fn patch_entry_short(buf: &mut [u8], order: SampleByteOrder, off: usize, val: u16) {
    buf[off + 2..off + 4].copy_from_slice(&order.u16_bytes(3));
    buf[off + 4..off + 8].copy_from_slice(&order.u32_bytes(1));
    buf[off + 8..off + 10].copy_from_slice(&order.u16_bytes(val));
    buf[off + 10..off + 12].copy_from_slice(&[0, 0]);
}

fn patch_entry_long(buf: &mut [u8], order: SampleByteOrder, off: usize, val: u32) {
    buf[off + 2..off + 4].copy_from_slice(&order.u16_bytes(4));
    buf[off + 4..off + 8].copy_from_slice(&order.u32_bytes(1));
    buf[off + 8..off + 12].copy_from_slice(&order.u32_bytes(val));
}

fn apply_deflate_plan(
    src: &[u8],
    patched: &mut Vec<u8>,
    order: SampleByteOrder,
    plan: &DeflatePlan,
    expected: usize,
) -> Result<(), DngError> {
    let offsets = plan
        .so
        .read_u32s(src, order)
        .ok_or_else(|| DngError::new(DngErrorKind::Decode, "malformed DNG StripOffsets"))?;
    let counts = plan
        .sbc
        .read_u32s(src, order)
        .ok_or_else(|| DngError::new(DngErrorKind::Decode, "malformed DNG StripByteCounts"))?;
    let strips = collect_strips(src, &offsets, &counts)?;
    if !patched.len().is_multiple_of(2) {
        patched.push(0);
    }
    let start = patched.len();
    let new_off = u32::try_from(start)
        .map_err(|_| DngError::new(DngErrorKind::Decode, "DNG exceeds 4 GiB limit"))?;
    let new_len = u32::try_from(expected)
        .map_err(|_| DngError::new(DngErrorKind::Decode, "DNG strip overflows u32"))?;
    let spp = usize::from(plan.spp.max(1));
    let row_samples = (plan.width as usize) * spp;
    let row_bytes = row_samples * usize::from(plan.bps.div_ceil(8));
    let uniform = plan
        .rps
        .filter(|&r| r > 0 && strips.len() > 1)
        .and_then(|r| (r as usize).checked_mul(row_bytes))
        .filter(|&c| c > 0 && expected.div_ceil(c) == strips.len());
    if let Some(chunk) = uniform {
        patched.resize(start + expected, 0);
        let dst = &mut patched[start..start + expected];
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        {
            use rayon::prelude::*;
            dst.par_chunks_mut(chunk)
                .zip(strips.par_iter().copied())
                .try_for_each_init(
                    || Decompress::new(true),
                    |dec, (out, comp)| -> Result<(), DngError> {
                        inflate_strip_exact(dec, comp, out)?;
                        if plan.predictor == 2 {
                            undo_predictor2_rows(out, order, row_samples, spp, plan.bps)?;
                        }
                        Ok(())
                    },
                )?;
        }
        #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
        {
            let mut dec = Decompress::new(true);
            for (out, &comp) in dst.chunks_mut(chunk).zip(&strips) {
                inflate_strip_exact(&mut dec, comp, out)?;
                if plan.predictor == 2 {
                    undo_predictor2_rows(out, order, row_samples, spp, plan.bps)?;
                }
            }
        }
    } else {
        let mut dec = Decompress::new(true);
        for &comp in &strips {
            let rem = expected.saturating_sub(patched.len() - start);
            inflate_strip(&mut dec, comp, patched, rem)?;
        }
        if patched.len() - start != expected {
            return Err(DngError::new(
                DngErrorKind::Decode,
                "inflated Deflate DNG size mismatch",
            ));
        }
        if plan.predictor == 2 {
            undo_predictor2_rows(&mut patched[start..], order, row_samples, spp, plan.bps)?;
        }
    }
    patch_entry_short(patched, order, plan.comp_off, 1);
    patch_entry_long(patched, order, plan.so.off, new_off);
    if let Some(ro) = plan.rps_off {
        patch_entry_long(patched, order, ro, plan.height);
    }
    patch_entry_long(patched, order, plan.sbc.off, new_len);
    if let Some(po) = plan.pred_off {
        patch_entry_short(patched, order, po, 1);
    }
    Ok(())
}

/// Normalizes a lossless Deflate (`Compression = 8` / `32946`) DNG buffer into an uncompressed
/// (`Compression = 1`, `Predictor = 1`) DNG in memory, returning `Cow::Borrowed(bytes)` in `O(1)`
/// when no IFD uses Deflate.
///
/// # Errors
///
/// Returns [`DngErrorKind::Decode`] if a Deflate IFD has unsupported layout, truncated strips, or
/// corrupt compressed data.
pub fn normalize_deflate_dng_for_rawloader(bytes: &[u8]) -> Result<Cow<'_, [u8]>, DngError> {
    if bytes.len() < 8 {
        return Ok(Cow::Borrowed(bytes));
    }
    let order = match &bytes[..4] {
        b"II*\0" => SampleByteOrder::Little,
        b"MM\0*" => SampleByteOrder::Big,
        _ => return Ok(Cow::Borrowed(bytes)),
    };
    let Some(first) = order
        .read_u32(bytes, 4)
        .and_then(|v| usize::try_from(v).ok())
    else {
        return Ok(Cow::Borrowed(bytes));
    };
    let (mut queue, mut visited, mut plans) = (vec![first], Vec::new(), Vec::new());
    while let Some(off) = queue.pop() {
        if visited.contains(&off) || visited.len() >= MAX_VISITED_IFDS {
            continue;
        }
        visited.push(off);
        if let Some((plan, kids)) = scan_ifd_any(bytes, order, off) {
            if let Some(p) = plan {
                plans.push(p);
            }
            queue.extend(kids);
        }
    }
    if plans.is_empty() {
        return Ok(Cow::Borrowed(bytes));
    }
    let mut lens = Vec::with_capacity(plans.len());
    let mut total = bytes.len();
    for p in &plans {
        if !matches!(p.predictor, 1 | 2)
            || (p.predictor == 2 && (p.planar != 1 || !matches!(p.bps, 8 | 16)))
            || p.width == 0
            || p.height == 0
            || p.bps == 0
            || p.spp == 0
        {
            return Err(DngError::new(
                DngErrorKind::Decode,
                "unsupported Deflate DNG Predictor/BitsPerSample/dimensions",
            ));
        }
        let len = (p.width as usize)
            .checked_mul(p.height as usize)
            .and_then(|px| px.checked_mul(usize::from(p.spp)))
            .and_then(|s| s.checked_mul(usize::from(p.bps.div_ceil(8))))
            .filter(|&n| n <= MAX_DEFLATE_RAW_BYTES && u32::try_from(n).is_ok())
            .ok_or_else(|| {
                DngError::new(DngErrorKind::Decode, "Deflate DNG exceeds 512 MiB budget")
            })?;
        total = total
            .checked_add(len + 2)
            .filter(|&t| u32::try_from(t).is_ok())
            .ok_or_else(|| DngError::new(DngErrorKind::Decode, "DNG exceeds 4 GiB TIFF limit"))?;
        lens.push(len);
    }
    let mut patched = Vec::with_capacity(total);
    patched.extend_from_slice(bytes);
    for (p, len) in plans.iter().zip(lens) {
        apply_deflate_plan(bytes, &mut patched, order, p, len)?;
    }
    Ok(Cow::Owned(patched))
}
