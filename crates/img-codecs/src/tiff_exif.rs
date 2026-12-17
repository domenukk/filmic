//! Pure-Rust classic TIFF IFD0 + `ExifIFD` (`0x8769`) + `GPSInfoIFD` (`0x8825`) metadata merger
//! for 16-bit and 32-bit float TIFF exports.

#![forbid(unsafe_code)]

use crate::types::PhotoEncodeError;

const EXIF_HEADER: &[u8; 6] = b"Exif\0\0";
const TIFF_LE_MAGIC: &[u8; 4] = b"II*\0";
const TIFF_BE_MAGIC: &[u8; 4] = b"MM\0*";
const TIFF_HEADER_BYTES: usize = 8;
const IFD_COUNT_BYTES: usize = 2;
const IFD_ENTRY_BYTES: usize = 12;
const IFD_NEXT_OFFSET_BYTES: usize = 4;
const INLINE_VALUE_MAX_BYTES: usize = 4;
const MAX_IFD_ENTRIES: usize = 512;

const TAG_EXIF_IFD: u16 = 0x8769;
const TAG_GPS_IFD: u16 = 0x8825;
const TAG_INTEROP_IFD: u16 = 0xA005;
const TAG_ICC_PROFILE: u16 = 0x8773;
const TAG_XMP: u16 = 0x02BC;

const TYPE_BYTE: u16 = 1;
const TYPE_ASCII: u16 = 2;
const TYPE_SHORT: u16 = 3;
const TYPE_LONG: u16 = 4;
const TYPE_RATIONAL: u16 = 5;
const TYPE_SBYTE: u16 = 6;
const TYPE_UNDEFINED: u16 = 7;
const TYPE_SSHORT: u16 = 8;
const TYPE_SLONG: u16 = 9;
const TYPE_SRATIONAL: u16 = 10;
const TYPE_FLOAT: u16 = 11;
const TYPE_DOUBLE: u16 = 12;
const TYPE_IFD: u16 = 13;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TiffEndian {
    Little,
    Big,
}

impl TiffEndian {
    fn detect(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < TIFF_HEADER_BYTES {
            return None;
        }
        if bytes.starts_with(TIFF_LE_MAGIC) {
            Some(Self::Little)
        } else if bytes.starts_with(TIFF_BE_MAGIC) {
            Some(Self::Big)
        } else {
            None
        }
    }

    #[inline]
    fn read_u16(self, buf: &[u8], off: usize) -> Option<u16> {
        let slice = buf.get(off..off + 2)?;
        let arr = [slice[0], slice[1]];
        Some(match self {
            Self::Little => u16::from_le_bytes(arr),
            Self::Big => u16::from_be_bytes(arr),
        })
    }

    #[inline]
    fn read_u32(self, buf: &[u8], off: usize) -> Option<u32> {
        let slice = buf.get(off..off + 4)?;
        let arr = [slice[0], slice[1], slice[2], slice[3]];
        Some(match self {
            Self::Little => u32::from_le_bytes(arr),
            Self::Big => u32::from_be_bytes(arr),
        })
    }

    #[inline]
    const fn write_u16(self, val: u16) -> [u8; 2] {
        match self {
            Self::Little => val.to_le_bytes(),
            Self::Big => val.to_be_bytes(),
        }
    }

    #[inline]
    const fn write_u32(self, val: u32) -> [u8; 4] {
        match self {
            Self::Little => val.to_le_bytes(),
            Self::Big => val.to_be_bytes(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct RawIfdEntry {
    tag: u16,
    field_type: u16,
    count: u32,
    raw_value_or_offset: [u8; 4],
}

const fn type_unit_bytes(field_type: u16) -> Option<usize> {
    match field_type {
        TYPE_BYTE | TYPE_ASCII | TYPE_SBYTE | TYPE_UNDEFINED => Some(1),
        TYPE_SHORT | TYPE_SSHORT => Some(2),
        TYPE_LONG | TYPE_SLONG | TYPE_FLOAT | TYPE_IFD => Some(4),
        TYPE_RATIONAL | TYPE_SRATIONAL | TYPE_DOUBLE => Some(8),
        _ => None,
    }
}

const fn is_ifd0_metadata_tag_allowed(tag: u16) -> bool {
    // Allow descriptive camera/author metadata in IFD0 while never colliding with image raster,
    // compression, strip/tile layout, ICC, or XMP tags written by `TiffEncoder`.
    matches!(
        tag,
        0x010E | 0x010F | 0x0110 | 0x0131 | 0x0132 | 0x013B | 0x013C | 0x8298
    )
}

fn parse_ifd_entries(
    buf: &[u8],
    endian: TiffEndian,
    ifd_offset: usize,
) -> Result<Vec<RawIfdEntry>, PhotoEncodeError> {
    let count = usize::from(endian.read_u16(buf, ifd_offset).ok_or_else(|| {
        PhotoEncodeError::Tiff("truncated TIFF IFD entry count during EXIF embed".to_owned())
    })?);
    if count > MAX_IFD_ENTRIES {
        return Err(PhotoEncodeError::Tiff(format!(
            "TIFF IFD entry count {count} exceeds safety cap {MAX_IFD_ENTRIES}"
        )));
    }
    let mut entries = Vec::with_capacity(count);
    let base = ifd_offset + IFD_COUNT_BYTES;
    for idx in 0..count {
        let off = base
            .checked_add(idx * IFD_ENTRY_BYTES)
            .ok_or_else(|| PhotoEncodeError::Tiff("TIFF IFD offset overflow".to_owned()))?;
        let tag = endian
            .read_u16(buf, off)
            .ok_or_else(|| PhotoEncodeError::Tiff("truncated TIFF IFD tag".to_owned()))?;
        let field_type = endian
            .read_u16(buf, off + 2)
            .ok_or_else(|| PhotoEncodeError::Tiff("truncated TIFF IFD type".to_owned()))?;
        let elem_count = endian
            .read_u32(buf, off + 4)
            .ok_or_else(|| PhotoEncodeError::Tiff("truncated TIFF IFD count".to_owned()))?;
        let val_slice = buf
            .get(off + 8..off + IFD_ENTRY_BYTES)
            .ok_or_else(|| PhotoEncodeError::Tiff("truncated TIFF IFD value".to_owned()))?;
        entries.push(RawIfdEntry {
            tag,
            field_type,
            count: elem_count,
            raw_value_or_offset: [val_slice[0], val_slice[1], val_slice[2], val_slice[3]],
        });
    }
    Ok(entries)
}

fn extract_entry_bytes<'a>(
    src: &'a [u8],
    src_endian: TiffEndian,
    entry: &RawIfdEntry,
) -> Result<Option<&'a [u8]>, PhotoEncodeError> {
    let Some(unit) = type_unit_bytes(entry.field_type) else {
        return Ok(None);
    };
    let count = usize::try_from(entry.count).map_err(|_| {
        PhotoEncodeError::Tiff("TIFF IFD entry count exceeds platform usize".to_owned())
    })?;
    let Some(total) = count.checked_mul(unit) else {
        return Ok(None);
    };
    if total <= INLINE_VALUE_MAX_BYTES {
        Ok(None)
    } else {
        let Some(off_u32) = src_endian.read_u32(&entry.raw_value_or_offset, 0) else {
            return Ok(None);
        };
        let off = usize::try_from(off_u32).map_err(|_| {
            PhotoEncodeError::Tiff("TIFF IFD entry offset exceeds platform usize".to_owned())
        })?;
        let Some(end) = off.checked_add(total) else {
            return Ok(None);
        };
        Ok(src.get(off..end))
    }
}

fn convert_bytes_endianness(
    bytes: &[u8],
    field_type: u16,
    src_endian: TiffEndian,
    dst_endian: TiffEndian,
) -> Vec<u8> {
    if src_endian == dst_endian {
        return bytes.to_vec();
    }
    let swap_width = match field_type {
        TYPE_SHORT | TYPE_SSHORT => 2,
        TYPE_LONG | TYPE_SLONG | TYPE_FLOAT | TYPE_IFD | TYPE_RATIONAL | TYPE_SRATIONAL => 4,
        TYPE_DOUBLE => 8,
        _ => return bytes.to_vec(),
    };
    let mut out = Vec::with_capacity(bytes.len());
    for chunk in bytes.chunks(swap_width) {
        for &b in chunk.iter().rev() {
            out.push(b);
        }
    }
    out
}

fn align_even(dst: &mut Vec<u8>) {
    if !dst.len().is_multiple_of(2) {
        dst.push(0);
    }
}

fn copy_entry_to_dst(
    src: &[u8],
    src_endian: TiffEndian,
    entry: &RawIfdEntry,
    dst: &mut Vec<u8>,
    dst_endian: TiffEndian,
) -> Result<Option<RawIfdEntry>, PhotoEncodeError> {
    let Some(unit) = type_unit_bytes(entry.field_type) else {
        return Ok(None);
    };
    let count = usize::try_from(entry.count).map_err(|_| {
        PhotoEncodeError::Tiff("TIFF IFD entry count exceeds platform usize".to_owned())
    })?;
    let Some(total) = count.checked_mul(unit) else {
        return Ok(None);
    };
    if total <= INLINE_VALUE_MAX_BYTES {
        let converted = convert_bytes_endianness(
            &entry.raw_value_or_offset[..total],
            entry.field_type,
            src_endian,
            dst_endian,
        );
        let mut inline_val = [0_u8; INLINE_VALUE_MAX_BYTES];
        inline_val[..total].copy_from_slice(&converted);
        return Ok(Some(RawIfdEntry {
            tag: entry.tag,
            field_type: entry.field_type,
            count: entry.count,
            raw_value_or_offset: inline_val,
        }));
    }
    let Some(raw_bytes) = extract_entry_bytes(src, src_endian, entry)? else {
        return Ok(None);
    };
    align_even(dst);
    let offset = u32::try_from(dst.len()).map_err(|_| {
        PhotoEncodeError::Tiff("TIFF exceeds 4 GiB classic offset limit".to_owned())
    })?;
    let converted = convert_bytes_endianness(raw_bytes, entry.field_type, src_endian, dst_endian);
    dst.extend_from_slice(&converted);
    Ok(Some(RawIfdEntry {
        tag: entry.tag,
        field_type: entry.field_type,
        count: entry.count,
        raw_value_or_offset: dst_endian.write_u32(offset),
    }))
}

fn write_ifd_table(
    dst: &mut Vec<u8>,
    dst_endian: TiffEndian,
    entries: &mut [RawIfdEntry],
    next_ifd_offset: u32,
) -> Result<u32, PhotoEncodeError> {
    entries.sort_unstable_by_key(|e| e.tag);
    align_even(dst);
    let ifd_offset = u32::try_from(dst.len())
        .map_err(|_| PhotoEncodeError::Tiff("TIFF IFD offset exceeds u32".to_owned()))?;
    let count_u16 = u16::try_from(entries.len())
        .map_err(|_| PhotoEncodeError::Tiff("TIFF IFD entry count exceeds u16".to_owned()))?;
    dst.extend_from_slice(&dst_endian.write_u16(count_u16));
    for entry in entries.iter() {
        dst.extend_from_slice(&dst_endian.write_u16(entry.tag));
        dst.extend_from_slice(&dst_endian.write_u16(entry.field_type));
        dst.extend_from_slice(&dst_endian.write_u32(entry.count));
        dst.extend_from_slice(&entry.raw_value_or_offset);
    }
    dst.extend_from_slice(&dst_endian.write_u32(next_ifd_offset));
    Ok(ifd_offset)
}

fn copy_sub_ifd(
    src: &[u8],
    src_endian: TiffEndian,
    sub_offset: usize,
    dst: &mut Vec<u8>,
    dst_endian: TiffEndian,
) -> Result<Option<u32>, PhotoEncodeError> {
    let raw_entries = parse_ifd_entries(src, src_endian, sub_offset)?;
    let mut copied = Vec::with_capacity(raw_entries.len());
    for entry in &raw_entries {
        if matches!(entry.tag, TAG_EXIF_IFD | TAG_GPS_IFD | TAG_INTEROP_IFD) {
            continue;
        }
        if let Some(relocated) = copy_entry_to_dst(src, src_endian, entry, dst, dst_endian)? {
            copied.push(relocated);
        }
    }
    if copied.is_empty() {
        return Ok(None);
    }
    let new_offset = write_ifd_table(dst, dst_endian, &mut copied, 0)?;
    Ok(Some(new_offset))
}

/// Merges camera metadata tags, `ExifIFD` (`0x8769`), and `GPSInfoIFD` (`0x8825`) from a classic
/// TIFF EXIF payload (`exif_tiff`, with or without leading `"Exif\0\0"`) into `base_tiff`'s IFD0
/// without disturbing image pixel strips, ICC profiles, or XMP packets.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Tiff`] if `base_tiff` or `exif_tiff` is not a valid classic TIFF
/// container or if offsets overflow 32-bit classic TIFF bounds.
pub(crate) fn merge_exif_tiff_into_tiff(
    mut base_tiff: Vec<u8>,
    exif_tiff_raw: &[u8],
) -> Result<Vec<u8>, PhotoEncodeError> {
    let exif_tiff = exif_tiff_raw
        .strip_prefix(EXIF_HEADER)
        .unwrap_or(exif_tiff_raw);
    if exif_tiff.is_empty() {
        return Ok(base_tiff);
    }
    let dst_endian = TiffEndian::detect(&base_tiff)
        .ok_or_else(|| PhotoEncodeError::Tiff("invalid base TIFF header".to_owned()))?;
    let src_endian = TiffEndian::detect(exif_tiff)
        .ok_or_else(|| PhotoEncodeError::Tiff("invalid EXIF TIFF header".to_owned()))?;

    let base_ifd0_off = usize::try_from(
        dst_endian
            .read_u32(&base_tiff, 4)
            .ok_or_else(|| PhotoEncodeError::Tiff("missing base TIFF IFD0 offset".to_owned()))?,
    )
    .map_err(|_| PhotoEncodeError::Tiff("base TIFF IFD0 offset overflow".to_owned()))?;
    let src_ifd0_off = usize::try_from(
        src_endian
            .read_u32(exif_tiff, 4)
            .ok_or_else(|| PhotoEncodeError::Tiff("missing EXIF TIFF IFD0 offset".to_owned()))?,
    )
    .map_err(|_| PhotoEncodeError::Tiff("EXIF TIFF IFD0 offset overflow".to_owned()))?;

    let mut merged = parse_ifd_entries(&base_tiff, dst_endian, base_ifd0_off)?;
    let next_ifd_pos = base_ifd0_off + IFD_COUNT_BYTES + merged.len() * IFD_ENTRY_BYTES;
    let base_next_ifd = if next_ifd_pos + IFD_NEXT_OFFSET_BYTES <= base_tiff.len() {
        dst_endian.read_u32(&base_tiff, next_ifd_pos).unwrap_or(0)
    } else {
        0
    };
    let exif_entries = parse_ifd_entries(exif_tiff, src_endian, src_ifd0_off)?;

    let mut added_any = false;
    for entry in &exif_entries {
        if matches!(entry.tag, TAG_ICC_PROFILE | TAG_XMP)
            || merged.iter().any(|existing| existing.tag == entry.tag)
        {
            continue;
        }
        if matches!(entry.tag, TAG_EXIF_IFD | TAG_GPS_IFD)
            && entry.count == 1
            && matches!(entry.field_type, TYPE_LONG | TYPE_IFD)
        {
            let Some(sub_off_u32) = src_endian.read_u32(&entry.raw_value_or_offset, 0) else {
                continue;
            };
            let Ok(sub_off) = usize::try_from(sub_off_u32) else {
                continue;
            };
            if sub_off >= TIFF_HEADER_BYTES
                && sub_off < exif_tiff.len()
                && let Some(new_sub_off) =
                    copy_sub_ifd(exif_tiff, src_endian, sub_off, &mut base_tiff, dst_endian)?
            {
                merged.push(RawIfdEntry {
                    tag: entry.tag,
                    field_type: TYPE_LONG,
                    count: 1,
                    raw_value_or_offset: dst_endian.write_u32(new_sub_off),
                });
                added_any = true;
            }
            continue;
        }
        if is_ifd0_metadata_tag_allowed(entry.tag)
            && let Some(relocated) =
                copy_entry_to_dst(exif_tiff, src_endian, entry, &mut base_tiff, dst_endian)?
        {
            merged.push(relocated);
            added_any = true;
        }
    }

    if !added_any {
        return Ok(base_tiff);
    }
    let new_ifd0 = write_ifd_table(&mut base_tiff, dst_endian, &mut merged, base_next_ifd)?;
    base_tiff[4..8].copy_from_slice(&dst_endian.write_u32(new_ifd0));
    Ok(base_tiff)
}
