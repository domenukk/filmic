//! Zero-pixel-move in-place DNG `TAG_XMP` (`0x02BC`) extraction and trailer injection.

use super::{
    MAX_TIFF_XMP_TAG_BYTES, RawIfdEntry, elem_bytes, extract_dng_tiff_metadata, parse_ifd_at,
    tiff_order,
};
use crate::calibration::{DngNoiseModel, solve_dng_color_calibration};
use crate::{
    strip_and_sensor::SampleByteOrder,
    types::{DngError, DngErrorKind, DngOrientation},
    writer::TAG_XMP,
};

const fn align_even(off: usize) -> Option<usize> {
    match off.checked_add(1) {
        Some(n) => Some(n & !1),
        None => None,
    }
}

fn trim_trailing_nuls(mut b: &[u8]) -> &[u8] {
    while let Some((&0, head)) = b.split_last() {
        b = head;
    }
    b
}

pub(super) fn parse_ifd0(
    bytes: &[u8],
    order: SampleByteOrder,
) -> Result<(usize, usize, u32, Vec<RawIfdEntry>), DngError> {
    let ifd0 = order
        .read_u32(bytes, 4)
        .and_then(|v| usize::try_from(v).ok())
        .filter(|&o| o >= 8)
        .ok_or_else(|| DngError::new(DngErrorKind::Decode, "invalid TIFF IFD0 offset"))?;
    let (end, next_ifd, entries) = parse_ifd_at(bytes, order, ifd0)?;
    Ok((ifd0, end, next_ifd, entries))
}

/// Returns the zero-copy IFD0 `TAG_XMP` (`0x02BC`) payload slice (trimmed of trailing NULs).
#[must_use]
pub fn extract_dng_xmp_slice(bytes: &[u8]) -> Option<&[u8]> {
    let order = tiff_order(bytes)?;
    let (_, _, _, entries) = parse_ifd0(bytes, order).ok()?;
    let xmp = entries
        .iter()
        .find(|e| e.tag == TAG_XMP && matches!(e.ft, 1 | 2 | 7))?;
    let len = usize::try_from(xmp.count)
        .ok()
        .filter(|&n| n > 0 && n <= MAX_TIFF_XMP_TAG_BYTES)?;
    let raw = if len <= 4 {
        &bytes[xmp.pos + 8..xmp.pos + 8 + len]
    } else {
        let off = usize::try_from(order.read_u32(&xmp.raw, 8)?).ok()?;
        bytes.get(off..off.checked_add(len)?)?
    };
    let trimmed = trim_trailing_nuls(raw);
    (!trimmed.is_empty()).then_some(trimmed)
}

fn ptrs_before(slice: &[u8], n: usize, elem: usize, order: SampleByteOrder, limit: usize) -> bool {
    match elem {
        1 => slice
            .get(..n)
            .is_some_and(|s| s.iter().all(|&o| usize::from(o) < limit)),
        2 => (0..n).all(|i| {
            order
                .read_u16(slice, i * 2)
                .is_some_and(|o| usize::from(o) < limit)
        }),
        4 => (0..n).all(|i| {
            order
                .read_u32(slice, i * 4)
                .and_then(|o| usize::try_from(o).ok())
                .is_some_and(|o| o < limit)
        }),
        _ => false,
    }
}

fn entry_before(bytes: &[u8], e: &RawIfdEntry, order: SampleByteOrder, limit: usize) -> bool {
    let Ok(n) = usize::try_from(e.count) else {
        return false;
    };
    if n == 0 {
        return true;
    }
    let Some(ew) = elem_bytes(e.ft) else {
        return false;
    };
    let Some(bl) = n.checked_mul(ew) else {
        return false;
    };
    let is_ptr = e.ft == 13
        || matches!(
            e.tag,
            0x0111 | 0x0120 | 0x0144 | 0x014A | 0x0190 | 0x0201 | 0x8769 | 0x8825 | 0xA005 | 0xC6F5
        );
    if bl <= 4 {
        return !is_ptr || ptrs_before(&e.raw[8..], n, ew, order, limit);
    }
    let Some(vo) = order
        .read_u32(&e.raw, 8)
        .and_then(|v| usize::try_from(v).ok())
    else {
        return false;
    };
    let Some(ve) = vo.checked_add(bl) else {
        return false;
    };
    ve <= limit
        && ve <= bytes.len()
        && (!is_ptr || ptrs_before(&bytes[vo..ve], n, ew, order, limit))
}

fn reusable_trailing_xmp(
    bytes: &[u8],
    order: SampleByteOrder,
    (ifd0, end, next_ifd): (usize, usize, u32),
    entries: &[RawIfdEntry],
) -> bool {
    if ifd0 <= 8
        || !ifd0.is_multiple_of(2)
        || (next_ifd != 0 && usize::try_from(next_ifd).is_ok_and(|o| o >= ifd0))
    {
        return false;
    }
    let mut xmp_opt: Option<&RawIfdEntry> = None;
    for e in entries {
        if e.tag == TAG_XMP {
            if xmp_opt.replace(e).is_some() {
                return false;
            }
        } else if !entry_before(bytes, e, order, ifd0) {
            return false;
        }
    }
    let Some(xmp) = xmp_opt else {
        return false;
    };
    let (Ok(xl), Some(eof2), Some(exp_off)) = (
        usize::try_from(xmp.count),
        align_even(bytes.len()),
        align_even(end),
    ) else {
        return false;
    };
    if xl <= 4 {
        return exp_off == eof2;
    }
    order
        .read_u32(&xmp.raw, 8)
        .and_then(|v| usize::try_from(v).ok())
        .and_then(|xo| xo.checked_add(xl).and_then(align_even).map(|ae| (xo, ae)))
        .is_some_and(|(xo, ae)| xo == exp_off && ae == eof2)
}

struct XmpPlan<'a> {
    order: SampleByteOrder,
    prefix: usize,
    new_ifd: usize,
    new_ifd_u32: u32,
    cnt_u16: u16,
    next_ifd: u32,
    xmp_off: usize,
    total: usize,
    entries: Vec<RawIfdEntry>,
    xmp: &'a [u8],
}

fn prepare_xmp<'a>(dng: &[u8], xmp_packet: &'a [u8]) -> Result<XmpPlan<'a>, DngError> {
    let xmp = trim_trailing_nuls(xmp_packet);
    if xmp.is_empty() || xmp.contains(&0) || xmp.len() > MAX_TIFF_XMP_TAG_BYTES {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            "DNG XMP packet must be non-empty, NUL-free, and <= 4 MiB",
        ));
    }
    let order = tiff_order(dng).ok_or_else(|| {
        DngError::new(
            DngErrorKind::UnsupportedFormat,
            "invalid LE/BE TIFF/DNG header",
        )
    })?;
    let (ifd0, end, next_ifd, mut entries) = parse_ifd0(dng, order)?;
    let prefix = if reusable_trailing_xmp(dng, order, (ifd0, end, next_ifd), &entries) {
        ifd0
    } else {
        dng.len()
    };
    entries.retain(|e| e.tag != TAG_XMP);
    let enc = |m: &str| DngError::new(DngErrorKind::Encode, m.to_owned());
    let cnt = entries
        .len()
        .checked_add(1)
        .ok_or_else(|| enc("IFD0 overflow"))?;
    let cnt_u16 = u16::try_from(cnt).map_err(|_| enc("IFD0 count > u16::MAX"))?;
    let new_ifd = align_even(prefix).ok_or_else(|| enc("IFD0 offset overflow"))?;
    let new_ifd_u32 = u32::try_from(new_ifd).map_err(|_| enc("IFD0 exceeds 4 GiB"))?;
    let tbl = cnt
        .checked_mul(12)
        .and_then(|b| b.checked_add(6))
        .ok_or_else(|| enc("IFD0 table overflow"))?;
    let xmp_off = new_ifd
        .checked_add(tbl)
        .and_then(align_even)
        .ok_or_else(|| enc("XMP offset overflow"))?;
    let xmp_off_u32 = u32::try_from(xmp_off).map_err(|_| enc("XMP offset exceeds 4 GiB"))?;
    let xmp_cnt = u32::try_from(xmp.len()).map_err(|_| enc("XMP len overflows u32"))?;
    let mut raw = [0_u8; 12];
    raw[0..2].copy_from_slice(&order.u16_bytes(TAG_XMP));
    raw[2..4].copy_from_slice(&order.u16_bytes(1));
    raw[4..8].copy_from_slice(&order.u32_bytes(xmp_cnt));
    if xmp.len() <= 4 {
        raw[8..8 + xmp.len()].copy_from_slice(xmp);
    } else {
        raw[8..12].copy_from_slice(&order.u32_bytes(xmp_off_u32));
    }
    entries.push(RawIfdEntry {
        tag: TAG_XMP,
        ft: 1,
        count: xmp_cnt,
        pos: 0,
        raw,
    });
    entries.sort_by_key(|e| e.tag);
    let payload = if xmp.len() <= 4 {
        0
    } else {
        align_even(xmp.len()).ok_or_else(|| enc("XMP pad overflow"))?
    };
    let total = xmp_off
        .checked_add(payload)
        .ok_or_else(|| enc("DNG size overflow"))?;
    Ok(XmpPlan {
        order,
        prefix,
        new_ifd,
        new_ifd_u32,
        cnt_u16,
        next_ifd,
        xmp_off,
        total,
        entries,
        xmp,
    })
}

fn append_xmp_tail(buf: &mut Vec<u8>, p: &XmpPlan<'_>) {
    if buf.len() < p.new_ifd {
        buf.resize(p.new_ifd, 0);
    }
    buf[4..8].copy_from_slice(&p.order.u32_bytes(p.new_ifd_u32));
    buf.extend_from_slice(&p.order.u16_bytes(p.cnt_u16));
    for e in &p.entries {
        buf.extend_from_slice(&e.raw);
    }
    buf.extend_from_slice(&p.order.u32_bytes(p.next_ifd));
    if p.xmp.len() > 4 {
        if buf.len() < p.xmp_off {
            buf.resize(p.xmp_off, 0);
        }
        buf.extend_from_slice(p.xmp);
        if !buf.len().is_multiple_of(2) {
            buf.push(0);
        }
    }
}

/// Embeds or updates `TAG_XMP` (`0x02BC`) in place inside `dng_bytes` without moving pixel strips,
/// truncating and replacing any prior self-contained trailing IFD0+XMP block so repeated edits
/// never bloat file size.
///
/// # Errors
///
/// Returns [`DngError`] if `xmp_packet` or `dng_bytes` is invalid or exceeds 4 GiB.
pub fn embed_or_update_dng_xmp_in_place(
    dng_bytes: &mut Vec<u8>,
    xmp_packet: &[u8],
) -> Result<(), DngError> {
    let plan = prepare_xmp(dng_bytes, xmp_packet)?;
    dng_bytes.truncate(plan.prefix);
    dng_bytes.reserve(plan.total.saturating_sub(dng_bytes.len()));
    append_xmp_tail(dng_bytes, &plan);
    Ok(())
}

/// Returns a copy of `dng_bytes` with IFD0 `TAG_XMP` (`0x02BC`) injected or updated.
///
/// # Errors
///
/// See [`embed_or_update_dng_xmp_in_place`].
pub fn embed_or_update_dng_xmp(dng_bytes: &[u8], xmp_packet: &[u8]) -> Result<Vec<u8>, DngError> {
    let plan = prepare_xmp(dng_bytes, xmp_packet)?;
    let mut out = Vec::with_capacity(plan.total);
    out.extend_from_slice(&dng_bytes[..plan.prefix]);
    append_xmp_tail(&mut out, &plan);
    Ok(out)
}

const RAF_MAGIC: &[u8; 16] = b"FUJIFILMCCD-RAW ";

/// Parses IFD0 `Orientation` (`0x0112`) directly in `O(1)` from TIFF, DNG, `.orf`, or `.rw2` headers.
#[must_use]
pub fn parse_raw_tiff_ifd0_orientation(bytes: &[u8]) -> Option<DngOrientation> {
    let order = match bytes.get(..4)? {
        b"II*\0" | b"IIRS" | b"IIRO" | [b'I', b'I', 0x55, 0x00] => SampleByteOrder::Little,
        b"MM\0*" => SampleByteOrder::Big,
        _ => return None,
    };
    let ifd0 = usize::try_from(order.read_u32(bytes, 4)?).ok()?;
    let cnt = usize::from(order.read_u16(bytes, ifd0)?).min(256);
    let start = ifd0.checked_add(2)?;
    for i in 0..cnt {
        let pos = start.checked_add(i * 12)?;
        if order.read_u16(bytes, pos)? == 0x0112 {
            let ft = order.read_u16(bytes, pos + 2)?;
            let code = if ft == 3 {
                order.read_u16(bytes, pos + 8)?
            } else {
                u16::try_from(order.read_u32(bytes, pos + 8)?).ok()?
            };
            return DngOrientation::from_tag_value(code).ok();
        }
    }
    None
}

/// Extracts `Orientation` from a DNG, TIFF, `.orf`, `.rw2`, or `.raf` buffer (default `TopLeft`).
#[must_use]
pub fn extract_dng_tiff_orientation(bytes: &[u8]) -> DngOrientation {
    if let Some(o) = parse_raw_tiff_ifd0_orientation(bytes) {
        return o;
    }
    if bytes.starts_with(RAF_MAGIC)
        && let (Some(off), Some(len)) = (
            SampleByteOrder::Big
                .read_u32(bytes, 84)
                .and_then(|v| usize::try_from(v).ok()),
            SampleByteOrder::Big
                .read_u32(bytes, 88)
                .and_then(|v| usize::try_from(v).ok()),
        )
        && let Some(jpg) = off.checked_add(len).and_then(|end| bytes.get(off..end))
        && let Some(code) = img_meta::inspect_exif(jpg).orientation
        && let Ok(o) = DngOrientation::from_tag_value(code)
    {
        return o;
    }
    img_meta::inspect_exif(bytes)
        .orientation
        .and_then(|c| DngOrientation::from_tag_value(c).ok())
        .unwrap_or(DngOrientation::TopLeft)
}

const ISOBMFF_FTYP_MAGIC: &[u8; 4] = b"ftyp";
const CANON_CR3_BRAND: &[u8; 4] = b"crx ";
const ISOBMFF_MIN_HEADER_BYTES: usize = 12;
const ISOBMFF_COMPAT_BRANDS_OFFSET: usize = 16;
const ISOBMFF_MAX_FTYP_SCAN_BYTES: usize = 128;
const UNSUPPORTED_CANON_CR3_MESSAGE: &str = "Canon CR3 (ISOBMFF 'ftypcrx ') RAW container is not supported directly; convert to lossless Adobe DNG first";

/// Returns `true` when `bytes` begins with an ISO Base Media File Format (`ISOBMFF`) `ftyp` box
/// identifying a Canon `.CR3` (`crx `) camera RAW container.
#[must_use]
pub fn is_canon_cr3_container(bytes: &[u8]) -> bool {
    if bytes.len() < ISOBMFF_MIN_HEADER_BYTES || &bytes[4..8] != ISOBMFF_FTYP_MAGIC {
        return false;
    }
    if &bytes[8..12] == CANON_CR3_BRAND {
        return true;
    }
    let declared_len = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let scan_end = if declared_len >= ISOBMFF_COMPAT_BRANDS_OFFSET {
        declared_len
            .min(bytes.len())
            .min(ISOBMFF_MAX_FTYP_SCAN_BYTES)
    } else {
        bytes.len().min(ISOBMFF_MAX_FTYP_SCAN_BYTES)
    };
    bytes
        .get(ISOBMFF_COMPAT_BRANDS_OFFSET..scan_end)
        .is_some_and(|compat| {
            compat
                .as_chunks::<4>()
                .0
                .iter()
                .any(|b| b == CANON_CR3_BRAND)
        })
}

/// Inspects container magic bytes for known unsupported proprietary non-TIFF RAW formats (such as
/// Canon ISOBMFF `.CR3` `ftypcrx `) and returns an actionable diagnostic message when matched.
#[must_use]
pub fn describe_unsupported_raw_container(bytes: &[u8]) -> Option<&'static str> {
    if is_canon_cr3_container(bytes) {
        return Some(UNSUPPORTED_CANON_CR3_MESSAGE);
    }
    None
}

/// Returns `true` when `bytes` begins with a valid LE/BE TIFF header whose IFD0 declares `DNGVersion` (`0xC612`).
#[must_use]
pub fn is_true_adobe_dng(bytes: &[u8]) -> bool {
    tiff_order(bytes)
        .and_then(|o| parse_ifd0(bytes, o).ok())
        .is_some_and(|(_, _, _, entries)| entries.iter().any(|e| e.tag == 0xC612))
}

const fn resolve_iso_pair(iso: Option<u32>, rei: Option<u32>) -> Option<u32> {
    match (iso, rei) {
        (Some(65_535) | None, Some(r)) if r > 0 => Some(r),
        (Some(s), _) if s > 0 => Some(s),
        _ => None,
    }
}

/// Extracts `(NoiseProfile (a, b), EXIF ISO / REI)` from a DNG or camera RAW buffer.
#[must_use]
pub fn extract_dng_noise_and_iso(bytes: &[u8]) -> (Option<(f32, f32)>, Option<u32>) {
    let m = extract_dng_tiff_metadata(bytes);
    let iso = resolve_iso_pair(m.iso_speed, m.rei_iso)
        .or_else(|| img_meta::inspect_exif(bytes).iso.filter(|&v| v > 0));
    (m.noise_profile, iso)
}

/// Extracts a WB-scaled [`DngNoiseModel`] ONLY when an explicit DNG `NoiseProfile` (`0xC761`) tag
/// (`noise_profile` or `noise_profile_rgb`) is present in `bytes`, returning `None` when only
/// nominal EXIF ISO (`0x8827` / `0x8832`) metadata is available.
#[must_use]
pub fn extract_explicit_dng_noise_profile_model(bytes: &[u8]) -> Option<DngNoiseModel> {
    DngNoiseModel::extract_explicit_dng_noise_profile_model(bytes)
}

/// Extracts an explicit WB-scaled [`DngNoiseModel`] when `NoiseProfile` or EXIF ISO tags exist.
#[must_use]
pub fn extract_optional_dng_noise_model(bytes: &[u8]) -> Option<DngNoiseModel> {
    if let Some(explicit) = extract_explicit_dng_noise_profile_model(bytes) {
        return Some(explicit);
    }
    let m = extract_dng_tiff_metadata(bytes);
    let iso = resolve_iso_pair(m.iso_speed, m.rei_iso)
        .or_else(|| img_meta::inspect_exif(bytes).iso.filter(|&v| v > 0))?;
    let model = DngNoiseModel::from_iso(iso);
    let has_wb = m.calibration_input.as_shot_neutral.is_some()
        || m.calibration_input.as_shot_white_xy.is_some();
    Some(if has_wb {
        model.with_wb_gains(solve_dng_color_calibration(&m.calibration_input).wb_gains)
    } else {
        model
    })
}

/// Resolves a WB-scaled [`DngNoiseModel`] from `bytes`, falling back to `fallback_iso`.
#[must_use]
pub fn resolve_dng_noise_model(bytes: &[u8], fallback_iso: u32) -> DngNoiseModel {
    extract_optional_dng_noise_model(bytes).unwrap_or_else(|| DngNoiseModel::from_iso(fallback_iso))
}

#[cfg(test)]
mod cr3_tests {
    use super::*;

    #[test]
    fn detects_canon_cr3_major_and_compatible_isobmff_brands() {
        // Major brand `crx ` at bytes 8..12:
        let mut major_cr3 = Vec::new();
        major_cr3.extend_from_slice(&24_u32.to_be_bytes());
        major_cr3.extend_from_slice(b"ftypcrx ");
        major_cr3.extend_from_slice(&1_u32.to_be_bytes());
        major_cr3.extend_from_slice(b"crx isom");
        assert!(is_canon_cr3_container(&major_cr3));
        assert!(describe_unsupported_raw_container(&major_cr3).is_some());

        // Compatible brand `crx ` after `mif1` major brand:
        let mut compat_cr3 = Vec::new();
        compat_cr3.extend_from_slice(&24_u32.to_be_bytes());
        compat_cr3.extend_from_slice(b"ftypmif1");
        compat_cr3.extend_from_slice(&0_u32.to_be_bytes());
        compat_cr3.extend_from_slice(b"mif1crx ");
        assert!(is_canon_cr3_container(&compat_cr3));

        // Non-CR3 containers must not match:
        let mut mp4 = Vec::new();
        mp4.extend_from_slice(&20_u32.to_be_bytes());
        mp4.extend_from_slice(b"ftypisom");
        mp4.extend_from_slice(&0_u32.to_be_bytes());
        mp4.extend_from_slice(b"isom");
        assert!(!is_canon_cr3_container(&mp4));
        assert!(!is_canon_cr3_container(b"II*\0\x08\x00\x00\x00"));
        assert!(!is_canon_cr3_container(b"short"));
    }
}
