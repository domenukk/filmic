//! Reusable Little-Endian (`II*\0`) and Big-Endian (`MM\0*`) classic 32-bit TIFF IFD tag table
//! parser and cycle-safe `IFD0` / `SubIFDs` / `ExifIFD` / `GPSInfoIFD` walker.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::{error::ImgMetaError, exif::is_bigtiff_magic};

const TIFF_LE_MAGIC: &[u8; 4] = b"II*\0";
const TIFF_BE_MAGIC: &[u8; 4] = b"MM\0*";
const TIFF_HEADER_BYTES: usize = 8;
const TIFF_IFD0_PTR_OFFSET: usize = 4;
const TIFF_IFD_COUNT_BYTES: usize = 2;
const TIFF_IFD_ENTRY_BYTES: usize = 12;
const TIFF_INLINE_VALUE_BYTES: usize = 4;
pub(crate) const BYTES_PER_SHORT: usize = 2;
const BYTES_PER_LONG: usize = 4;
const BYTES_PER_RATIONAL: usize = 8;
const BYTES_PER_DOUBLE: usize = 8;

pub(crate) const TIFF_TYPE_BYTE: u16 = 1;
pub(crate) const TIFF_TYPE_ASCII: u16 = 2;
const TIFF_TYPE_SHORT: u16 = 3;
const TIFF_TYPE_LONG: u16 = 4;
const TIFF_TYPE_RATIONAL: u16 = 5;
pub(crate) const TIFF_TYPE_UNDEFINED: u16 = 7;
const TIFF_TYPE_SRATIONAL: u16 = 10;
const TIFF_TYPE_FLOAT: u16 = 11;
const TIFF_TYPE_DOUBLE: u16 = 12;
const TIFF_TYPE_IFD: u16 = 13;

/// Maximum number of TIFF directories visited during a single IFD graph walk.
pub const MAX_TIFF_IFDS: usize = 16;
/// Maximum number of entries decoded from a single TIFF IFD directory.
pub const MAX_TIFF_IFD_ENTRIES: usize = 512;

const MAX_DECODED_ARRAY_ELEMENTS: usize = 64;
const MAX_DECODED_BYTE_LEN: usize = 4096;
const MAX_DECODED_ASCII_LEN: usize = 4096;
const DISPLAY_BYTES_PREVIEW_LIMIT: usize = 16;

const TAG_SUB_IFDS: u16 = 0x014A;
const TAG_EXIF_IFD: u16 = 0x8769;
const TAG_GPS_IFD: u16 = 0x8825;

/// Byte order of a classic 32-bit TIFF header (`II*\0` or `MM\0*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TiffEndian {
    /// Intel / Little-Endian (`II*\0`).
    Little,
    /// Motorola / Big-Endian (`MM\0*`).
    Big,
}

impl TiffEndian {
    /// Detects the TIFF header byte order and rejects `BigTIFF` or truncated/invalid headers.
    ///
    /// # Errors
    ///
    /// Returns [`ImgMetaError::UnsupportedFeature`] for 64-bit `BigTIFF` (`II+\0` / `MM\0+`),
    /// and [`ImgMetaError::MalformedContainer`] for truncated or non-TIFF byte slices.
    pub fn detect(tiff: &[u8]) -> Result<Self, ImgMetaError> {
        if is_bigtiff_magic(tiff) {
            return Err(ImgMetaError::UnsupportedFeature(
                "BigTIFF (64-bit TIFF version 43) is not supported".to_owned(),
            ));
        }
        if tiff.len() < TIFF_HEADER_BYTES {
            return Err(ImgMetaError::MalformedContainer(format!(
                "truncated TIFF header: expected at least {TIFF_HEADER_BYTES} bytes, got {}",
                tiff.len()
            )));
        }
        if tiff.starts_with(TIFF_LE_MAGIC) {
            Ok(Self::Little)
        } else if tiff.starts_with(TIFF_BE_MAGIC) {
            Ok(Self::Big)
        } else {
            Err(ImgMetaError::MalformedContainer(
                "invalid TIFF byte-order or magic header".to_owned(),
            ))
        }
    }

    fn read_bytes<const N: usize>(buf: &[u8], offset: usize) -> Option<[u8; N]> {
        buf.get(offset..offset.checked_add(N)?)?
            .first_chunk::<N>()
            .copied()
    }

    /// Reads an endian-decoded `u16` at `offset`, returning `None` if out of bounds.
    #[inline]
    #[must_use]
    pub fn read_u16(self, buf: &[u8], offset: usize) -> Option<u16> {
        let bytes = Self::read_bytes::<BYTES_PER_SHORT>(buf, offset)?;
        Some(match self {
            Self::Little => u16::from_le_bytes(bytes),
            Self::Big => u16::from_be_bytes(bytes),
        })
    }

    /// Reads an endian-decoded `u32` at `offset`, returning `None` if out of bounds.
    #[inline]
    #[must_use]
    pub fn read_u32(self, buf: &[u8], offset: usize) -> Option<u32> {
        let bytes = Self::read_bytes::<BYTES_PER_LONG>(buf, offset)?;
        Some(match self {
            Self::Little => u32::from_le_bytes(bytes),
            Self::Big => u32::from_be_bytes(bytes),
        })
    }

    /// Reads an endian-decoded IEEE-754 `f32` at `offset`, returning `None` if out of bounds.
    #[inline]
    #[must_use]
    pub fn read_f32(self, buf: &[u8], offset: usize) -> Option<f32> {
        Some(f32::from_bits(self.read_u32(buf, offset)?))
    }

    /// Reads an endian-decoded IEEE-754 `f64` at `offset`, returning `None` if out of bounds.
    #[inline]
    #[must_use]
    pub fn read_f64(self, buf: &[u8], offset: usize) -> Option<f64> {
        let bytes = Self::read_bytes::<BYTES_PER_DOUBLE>(buf, offset)?;
        Some(match self {
            Self::Little => f64::from_le_bytes(bytes),
            Self::Big => f64::from_be_bytes(bytes),
        })
    }
}

/// TIFF directory scope where a parsed [`TiffParsedTag`] resides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TiffIfdScope {
    /// Primary image file directory (`IFD0`).
    Ifd0,
    /// Child directory referenced by `SubIFDs` (`0x014A`).
    SubIfd,
    /// EXIF metadata directory referenced by `ExifIFDPointer` (`0x8769`).
    ExifIfd,
    /// GPS metadata directory referenced by `GPSInfoIFDPointer` (`0x8825`).
    GpsIfd,
}

/// Typed value decoded from a TIFF IFD entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TiffTagValue {
    /// NUL-terminated ASCII string (`TYPE_ASCII = 2`), trimmed of surrounding whitespace.
    Ascii(String),
    /// Unsigned 16-bit integers (`TYPE_SHORT = 3`).
    Shorts(Vec<u16>),
    /// Unsigned 32-bit integers (`TYPE_LONG = 4` or `TYPE_IFD = 13`).
    Longs(Vec<u32>),
    /// Unsigned `(numerator, denominator)` rationals (`TYPE_RATIONAL = 5`).
    Rationals(Vec<(u32, u32)>),
    /// Signed `(numerator, denominator)` rationals (`TYPE_SRATIONAL = 10`).
    SRationals(Vec<(i32, i32)>),
    /// IEEE-754 32-bit floats (`TYPE_FLOAT = 11`).
    Floats(Vec<f32>),
    /// IEEE-754 64-bit floats (`TYPE_DOUBLE = 12`).
    Doubles(Vec<f64>),
    /// Raw byte slice (`TYPE_BYTE = 1`, `TYPE_UNDEFINED = 7`, or unknown type fallback).
    Bytes(Vec<u8>),
}

impl TiffTagValue {
    /// Returns the `index`-th component as `u32` (converting `Shorts`, `Longs`, `Bytes`, or
    /// truncating `Rationals` via checked division).
    #[must_use]
    pub fn u32_component(&self, index: usize) -> Option<u32> {
        match self {
            Self::Shorts(vals) => vals.get(index).map(|&v| u32::from(v)),
            Self::Longs(vals) => vals.get(index).copied(),
            Self::Bytes(vals) => vals.get(index).map(|&b| u32::from(b)),
            Self::Rationals(rats) => rats.get(index).and_then(|&(n, d)| n.checked_div(d)),
            Self::Ascii(_) | Self::SRationals(_) | Self::Floats(_) | Self::Doubles(_) => None,
        }
    }

    /// Returns the first integer element (`Shorts`, `Longs`, or `Bytes`) as `u32`.
    #[must_use]
    pub fn first_uint(&self) -> Option<u32> {
        match self {
            Self::Shorts(vals) => vals.first().map(|&v| u32::from(v)),
            Self::Longs(vals) => vals.first().copied(),
            Self::Bytes(vals) => vals.first().map(|&b| u32::from(b)),
            Self::Ascii(_)
            | Self::Rationals(_)
            | Self::SRationals(_)
            | Self::Floats(_)
            | Self::Doubles(_) => None,
        }
    }

    /// Returns the first unsigned rational `(num, den)` when `self` is [`Self::Rationals`].
    #[must_use]
    pub fn first_rational(&self) -> Option<(u32, u32)> {
        if let Self::Rationals(rats) = self {
            rats.first().copied()
        } else {
            None
        }
    }

    /// Returns the first signed rational `(num, den)` when `self` is [`Self::SRationals`].
    #[must_use]
    pub fn first_srational(&self) -> Option<(i32, i32)> {
        if let Self::SRationals(rats) = self {
            rats.first().copied()
        } else {
            None
        }
    }

    /// Converts the first numeric component to a finite `f64`.
    #[must_use]
    pub fn first_f64(&self) -> Option<f64> {
        let val = match self {
            Self::Rationals(rats) => {
                let &(n, d) = rats.first().filter(|&&(_, d)| d != 0)?;
                f64::from(n) / f64::from(d)
            }
            Self::SRationals(rats) => {
                let &(n, d) = rats.first().filter(|&&(_, d)| d != 0)?;
                f64::from(n) / f64::from(d)
            }
            Self::Floats(vals) => f64::from(*vals.first()?),
            Self::Doubles(vals) => *vals.first()?,
            Self::Shorts(vals) => f64::from(*vals.first()?),
            Self::Longs(vals) => f64::from(*vals.first()?),
            Self::Ascii(_) | Self::Bytes(_) => return None,
        };
        val.is_finite().then_some(val)
    }

    /// Returns the string slice when `self` is [`Self::Ascii`].
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        if let Self::Ascii(text) = self {
            Some(text.as_str())
        } else {
            None
        }
    }

    /// Formats a human-readable diagnostic summary consistent with DNG/TIFF tag inspectors.
    #[must_use]
    pub fn display_repr(&self, declared_count: u32) -> String {
        match self {
            Self::Ascii(text) => text.clone(),
            Self::Shorts(vals) => join_strs(vals.iter().map(u16::to_string)),
            Self::Longs(vals) => join_strs(vals.iter().map(u32::to_string)),
            Self::Rationals(rats) => join_strs(rats.iter().map(|(n, d)| format!("{n}/{d}"))),
            Self::SRationals(rats) => join_strs(rats.iter().map(|(n, d)| format!("{n}/{d}"))),
            Self::Floats(vals) => join_strs(vals.iter().map(|v| format!("{v:.6}"))),
            Self::Doubles(vals) => join_strs(vals.iter().map(|v| format!("{v:.6}"))),
            Self::Bytes(bytes)
                if bytes.len() == declared_count as usize
                    && bytes.len() <= DISPLAY_BYTES_PREVIEW_LIMIT =>
            {
                format!("{bytes:?}")
            }
            Self::Bytes(_) => format!("{declared_count} bytes"),
        }
    }
}

fn join_strs(iter: impl Iterator<Item = String>) -> String {
    iter.collect::<Vec<_>>().join(", ")
}

/// Single decoded tag entry extracted from a TIFF IFD hierarchy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TiffParsedTag {
    /// Directory scope (`Ifd0`, `SubIfd`, `ExifIfd`, or `GpsIfd`).
    pub scope: TiffIfdScope,
    /// 16-bit TIFF/EXIF/DNG tag identifier.
    pub tag: u16,
    /// Raw TIFF field type identifier (`1..=13`).
    pub type_id: u16,
    /// Full declared element count from the IFD entry header.
    pub count: u32,
    /// Typed decoded value (bounded in element/byte length for safety).
    pub value: TiffTagValue,
}

pub(crate) fn validate_ifd0(tiff: &[u8]) -> Result<(TiffEndian, usize), ImgMetaError> {
    let endian = TiffEndian::detect(tiff)?;
    let ifd0 = endian
        .read_u32(tiff, TIFF_IFD0_PTR_OFFSET)
        .map(|v| v as usize)
        .ok_or_else(|| {
            ImgMetaError::MalformedContainer("truncated TIFF IFD0 pointer".to_owned())
        })?;
    if ifd0 < TIFF_HEADER_BYTES {
        return Err(ImgMetaError::MalformedContainer(format!(
            "invalid TIFF IFD0 offset {ifd0}"
        )));
    }
    let raw_count = endian.read_u16(tiff, ifd0).ok_or_else(|| {
        ImgMetaError::MalformedContainer(format!("TIFF IFD0 offset {ifd0} out of bounds"))
    })?;
    let table_end = ifd0
        .checked_add(TIFF_IFD_COUNT_BYTES)
        .and_then(|base| {
            base.checked_add(usize::from(raw_count).checked_mul(TIFF_IFD_ENTRY_BYTES)?)
        })
        .ok_or_else(|| {
            ImgMetaError::MalformedContainer("TIFF IFD0 entry table length overflow".to_owned())
        })?;
    if table_end > tiff.len() {
        return Err(ImgMetaError::MalformedContainer(format!(
            "truncated TIFF IFD0 entry table: needs {table_end} bytes, got {}",
            tiff.len()
        )));
    }
    Ok((endian, ifd0))
}

pub(crate) fn read_tiff_value_slice<'a>(
    tiff: &'a [u8],
    endian: TiffEndian,
    val_bytes: &'a [u8],
    total_bytes: usize,
    read_bytes: usize,
) -> &'a [u8] {
    if read_bytes == 0 {
        return &[];
    }
    if total_bytes <= TIFF_INLINE_VALUE_BYTES {
        val_bytes.get(..read_bytes).unwrap_or(&[])
    } else if let Some(off) = endian.read_u32(val_bytes, 0).map(|v| v as usize)
        && off
            .checked_add(total_bytes)
            .is_some_and(|end| end <= tiff.len())
    {
        off.checked_add(read_bytes)
            .and_then(|end| tiff.get(off..end))
            .unwrap_or(&[])
    } else {
        &[]
    }
}

fn decode_seq<T>(
    raw: &[u8],
    stride: usize,
    endian: TiffEndian,
    read: fn(TiffEndian, &[u8], usize) -> Option<T>,
) -> Vec<T> {
    (0..raw.len() / stride)
        .filter_map(|i| read(endian, raw, i * stride))
        .collect()
}

fn read_rat(endian: TiffEndian, raw: &[u8], off: usize) -> Option<(u32, u32)> {
    Some((
        endian.read_u32(raw, off)?,
        endian.read_u32(raw, off + BYTES_PER_LONG)?,
    ))
}

fn read_srat(endian: TiffEndian, raw: &[u8], off: usize) -> Option<(i32, i32)> {
    let (n, d) = read_rat(endian, raw, off)?;
    Some((n.cast_signed(), d.cast_signed()))
}

pub(crate) fn decode_tiff_value(
    tiff: &[u8],
    endian: TiffEndian,
    type_id: u16,
    count: usize,
    val_bytes: &[u8],
) -> TiffTagValue {
    let elem_size = match type_id {
        TIFF_TYPE_SHORT => BYTES_PER_SHORT,
        TIFF_TYPE_LONG | TIFF_TYPE_IFD | TIFF_TYPE_FLOAT => BYTES_PER_LONG,
        TIFF_TYPE_RATIONAL | TIFF_TYPE_SRATIONAL | TIFF_TYPE_DOUBLE => BYTES_PER_RATIONAL,
        _ => 1,
    };
    let Some(total_bytes) = count.checked_mul(elem_size) else {
        return TiffTagValue::Bytes(Vec::new());
    };
    let read_len = match type_id {
        TIFF_TYPE_ASCII => count.min(MAX_DECODED_ASCII_LEN),
        TIFF_TYPE_BYTE | TIFF_TYPE_UNDEFINED => count.min(MAX_DECODED_BYTE_LEN),
        TIFF_TYPE_SHORT | TIFF_TYPE_LONG | TIFF_TYPE_IFD | TIFF_TYPE_RATIONAL
        | TIFF_TYPE_SRATIONAL | TIFF_TYPE_FLOAT | TIFF_TYPE_DOUBLE => {
            count.min(MAX_DECODED_ARRAY_ELEMENTS) * elem_size
        }
        _ => total_bytes.min(MAX_DECODED_BYTE_LEN),
    };
    let raw = read_tiff_value_slice(tiff, endian, val_bytes, total_bytes, read_len);
    match type_id {
        TIFF_TYPE_ASCII => {
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            TiffTagValue::Ascii(String::from_utf8_lossy(&raw[..end]).trim().to_owned())
        }
        TIFF_TYPE_SHORT => TiffTagValue::Shorts(decode_seq(
            raw,
            BYTES_PER_SHORT,
            endian,
            TiffEndian::read_u16,
        )),
        TIFF_TYPE_LONG | TIFF_TYPE_IFD => TiffTagValue::Longs(decode_seq(
            raw,
            BYTES_PER_LONG,
            endian,
            TiffEndian::read_u32,
        )),
        TIFF_TYPE_RATIONAL => {
            TiffTagValue::Rationals(decode_seq(raw, BYTES_PER_RATIONAL, endian, read_rat))
        }
        TIFF_TYPE_SRATIONAL => {
            TiffTagValue::SRationals(decode_seq(raw, BYTES_PER_RATIONAL, endian, read_srat))
        }
        TIFF_TYPE_FLOAT => TiffTagValue::Floats(decode_seq(
            raw,
            BYTES_PER_LONG,
            endian,
            TiffEndian::read_f32,
        )),
        TIFF_TYPE_DOUBLE => TiffTagValue::Doubles(decode_seq(
            raw,
            BYTES_PER_DOUBLE,
            endian,
            TiffEndian::read_f64,
        )),
        _ => TiffTagValue::Bytes(raw.to_vec()),
    }
}

fn enqueue_child_ifds(
    scope: TiffIfdScope,
    tag: u16,
    value: &TiffTagValue,
    queue: &mut VecDeque<(usize, TiffIfdScope)>,
) {
    if scope == TiffIfdScope::GpsIfd {
        return;
    }
    let child_scope = match tag {
        TAG_SUB_IFDS => TiffIfdScope::SubIfd,
        TAG_EXIF_IFD => TiffIfdScope::ExifIfd,
        TAG_GPS_IFD => TiffIfdScope::GpsIfd,
        _ => return,
    };
    match value {
        TiffTagValue::Longs(ptrs) => queue.extend(
            ptrs.iter()
                .filter_map(|&p| (p > 0).then_some((p as usize, child_scope))),
        ),
        TiffTagValue::Shorts(ptrs) => queue.extend(
            ptrs.iter()
                .filter_map(|&p| (p > 0).then_some((usize::from(p), child_scope))),
        ),
        _ => {}
    }
}

pub(crate) fn read_ifd_entry(
    tiff: &[u8],
    endian: TiffEndian,
    ifd_off: usize,
    index: usize,
) -> Option<(u16, u16, u32, &[u8])> {
    let pos = ifd_off
        .checked_add(TIFF_IFD_COUNT_BYTES)?
        .checked_add(index.checked_mul(TIFF_IFD_ENTRY_BYTES)?)?;
    let entry = tiff.get(pos..pos.checked_add(TIFF_IFD_ENTRY_BYTES)?)?;
    Some((
        endian.read_u16(entry, 0)?,
        endian.read_u16(entry, BYTES_PER_SHORT)?,
        endian.read_u32(entry, BYTES_PER_LONG)?,
        &entry[BYTES_PER_RATIONAL..],
    ))
}

/// Parses all reachable tags from a classic 32-bit Little- or Big-Endian TIFF payload using a
/// bounded, cycle-safe breadth-first walk across `IFD0`, `SubIFDs`, `ExifIFD`, and `GPSInfoIFD`.
///
/// # Errors
///
/// Returns [`ImgMetaError::UnsupportedFeature`] for `BigTIFF` (`II+\0` / `MM\0+`), and
/// [`ImgMetaError::MalformedContainer`] when the TIFF header, `IFD0` offset, or `IFD0` entry
/// table is invalid or truncated.
pub fn parse_tiff_ifd_tags(tiff_bytes: &[u8]) -> Result<Vec<TiffParsedTag>, ImgMetaError> {
    let (endian, ifd0) = validate_ifd0(tiff_bytes)?;
    let mut tags = Vec::new();
    let mut queue = VecDeque::from([(ifd0, TiffIfdScope::Ifd0)]);
    let mut visited = Vec::with_capacity(MAX_TIFF_IFDS);

    while let Some((ifd_off, scope)) = queue.pop_front() {
        if ifd_off < TIFF_HEADER_BYTES
            || visited.len() >= MAX_TIFF_IFDS
            || visited.contains(&ifd_off)
        {
            continue;
        }
        visited.push(ifd_off);
        let Some(entry_count) = endian
            .read_u16(tiff_bytes, ifd_off)
            .map(|n| usize::from(n).min(MAX_TIFF_IFD_ENTRIES))
        else {
            continue;
        };
        for i in 0..entry_count {
            let Some((tag, type_id, count, val_bytes)) =
                read_ifd_entry(tiff_bytes, endian, ifd_off, i)
            else {
                break;
            };
            let value = decode_tiff_value(tiff_bytes, endian, type_id, count as usize, val_bytes);
            enqueue_child_ifds(scope, tag, &value, &mut queue);
            tags.push(TiffParsedTag {
                scope,
                tag,
                type_id,
                count,
                value,
            });
        }
    }
    Ok(tags)
}
