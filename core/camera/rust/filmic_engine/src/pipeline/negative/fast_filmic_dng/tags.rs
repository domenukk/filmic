//! Direct zero-intermediate-copy Filmic DNG 1.4 -> [`RawImage`] / [`super::RawMosaic`] fast-path.
//!
//! Skips `normalize_deflate_dng_for_rawloader`'s 25 MB patched-TIFF copy, `rawloader::decode`'s
//! 25 MB `Buffer` + 25 MB `u16` copy + `CAMERAS_TOML` re-parse, and `kamadak-exif` re-parsing
//! whenever a little-endian single-IFD 16-bit Bayer CFA DNG carries complete IFD0 calibration tags
//! (`WhiteLevel`, `BlackLevel`). Strips are inflated (or copied when uncompressed) and horizontal
//! differencing (`Predictor = 2`) is undone in parallel via Rayon directly into the target
//! `Vec<u16>` sample buffer.

use crate::{
    constants::{
        DNG_TAG_ANALOG_BALANCE, DNG_TAG_CAMERA_CALIBRATION_1, DNG_TAG_CAMERA_CALIBRATION_2,
        MIN_TIFF_HEADER_BYTES, TIFF_LE_HEADER,
    },
    pipeline::dng_opcode::{
        TIFF_TAG_AS_SHOT_NEUTRAL, TIFF_TAG_AS_SHOT_WHITE_XY, TIFF_TAG_BASELINE_EXPOSURE,
        TIFF_TAG_CALIBRATION_ILLUMINANT_1, TIFF_TAG_CALIBRATION_ILLUMINANT_2,
        TIFF_TAG_COLOR_MATRIX_1, TIFF_TAG_COLOR_MATRIX_2, TIFF_TAG_FORWARD_MATRIX_1,
        TIFF_TAG_FORWARD_MATRIX_2, TIFF_TAG_OPCODE_LIST_1, TIFF_TAG_OPCODE_LIST_2,
        TIFF_TAG_OPCODE_LIST_3, TIFF_TAG_ORIENTATION, TIFF_TAG_SUB_IFDS,
    },
};

const FIRST_IFD_OFFSET_POS: usize = 4;
const IFD_COUNT_BYTES: usize = 2;
const IFD_ENTRY_BYTES: usize = 12;
const IFD_NEXT_BYTES: usize = 4;
pub(super) const INLINE_BYTES: usize = 4;
pub(super) const U16_BYTES: usize = 2;
const U32_BYTES: usize = 4;
const RATIONAL_BYTES: usize = 8;

pub(super) const TYPE_BYTE: u16 = 1;
const TYPE_ASCII: u16 = 2;
pub(super) const TYPE_SHORT: u16 = 3;
pub(super) const TYPE_LONG: u16 = 4;
pub(super) const TYPE_RATIONAL: u16 = 5;
pub(super) const TYPE_UNDEFINED: u16 = 7;
const TYPE_SSHORT: u16 = 8;
const TYPE_SLONG: u16 = 9;
pub(super) const TYPE_SRATIONAL: u16 = 10;
pub(super) const TYPE_FLOAT: u16 = 11;
pub(super) const TYPE_DOUBLE: u16 = 12;
const TYPE_IFD: u16 = 13;

const TAG_NEW_SUBFILE_TYPE: u16 = 0x00FE;
const TAG_IMAGE_WIDTH: u16 = 0x0100;
const TAG_IMAGE_LENGTH: u16 = 0x0101;
const TAG_BITS_PER_SAMPLE: u16 = 0x0102;
const TAG_COMPRESSION: u16 = 0x0103;
const TAG_PHOTOMETRIC: u16 = 0x0106;
const TAG_MAKE: u16 = 0x010F;
const TAG_MODEL: u16 = 0x0110;
const TAG_STRIP_OFFSETS: u16 = 0x0111;
const TAG_SAMPLES_PER_PIXEL: u16 = 0x0115;
const TAG_ROWS_PER_STRIP: u16 = 0x0116;
const TAG_STRIP_BYTE_COUNTS: u16 = 0x0117;
const TAG_PLANAR_CONFIG: u16 = 0x011C;
const TAG_PREDICTOR: u16 = 0x013D;
const TAG_TILE_WIDTH: u16 = 0x0142;
const TAG_TILE_LENGTH: u16 = 0x0143;
const TAG_TILE_OFFSETS: u16 = 0x0144;
const TAG_TILE_BYTE_COUNTS: u16 = 0x0145;
const TAG_SAMPLE_FORMAT: u16 = 0x0153;
const TAG_CFA_REPEAT_DIM: u16 = 0x828D;
const TAG_CFA_PATTERN: u16 = 0x828E;
const TAG_LINEARIZATION_TABLE: u16 = 0xC618;
const TAG_BLACK_LEVEL: u16 = 0xC61A;
const TAG_WHITE_LEVEL: u16 = 0xC61D;
const TAG_ACTIVE_AREA: u16 = 0xC68D;
const TAG_MASKED_AREAS: u16 = 0xC68E;

pub(super) const PHOTOMETRIC_CFA: u32 = 32_803;
pub(super) const SAMPLE_BITS_16: u32 = 16;
pub(super) const SINGLE_COMPONENT: u32 = 1;
pub(super) const PLANAR_CONTIGUOUS: u32 = 1;
pub(super) const SAMPLE_FORMAT_UINT: u32 = 1;
pub(super) const COMPRESSION_NONE: u32 = 1;
pub(super) const COMPRESSION_DEFLATE: u32 = 8;
pub(super) const COMPRESSION_OLD_DEFLATE: u32 = 32_946;
pub(super) const PREDICTOR_NONE: u32 = 1;
pub(super) const PREDICTOR_HORIZONTAL: u32 = 2;

pub(super) const MAX_DIMENSION: usize = 50_000;
pub(super) const MAX_MOSAIC_SAMPLES: usize = 256 * 1024 * 1024;
const MATRIX_3X3_LEN: usize = 9;
pub(super) const MAX_RAWLOADER_CM_LEN: usize = 12;
pub(super) const RGB_LEN: usize = 3;

#[derive(Clone, Copy)]
pub(super) struct LeEntry {
    pub(super) tag: u16,
    pub(super) field_type: u16,
    pub(super) count: usize,
    raw_val: [u8; INLINE_BYTES],
}

pub(super) fn read_le_u16(bytes: &[u8], off: usize) -> Option<u16> {
    let s = bytes.get(off..off.checked_add(U16_BYTES)?)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn read_le_u32(bytes: &[u8], off: usize) -> Option<u32> {
    let s = bytes.get(off..off.checked_add(U32_BYTES)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_le_i32(bytes: &[u8], off: usize) -> Option<i32> {
    let s = bytes.get(off..off.checked_add(U32_BYTES)?)?;
    Some(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

const fn elem_byte_width(field_type: u16) -> Option<usize> {
    match field_type {
        TYPE_BYTE | TYPE_ASCII | TYPE_UNDEFINED => Some(1),
        TYPE_SHORT | TYPE_SSHORT => Some(U16_BYTES),
        TYPE_LONG | TYPE_SLONG | TYPE_FLOAT | TYPE_IFD => Some(U32_BYTES),
        TYPE_RATIONAL | TYPE_SRATIONAL | TYPE_DOUBLE => Some(RATIONAL_BYTES),
        _ => None,
    }
}

#[inline]
pub(super) fn try_u32_into<T: TryFrom<u32>>(v: u32) -> Option<T>
where
    T::Error: std::fmt::Display,
{
    match T::try_from(v) {
        Ok(val) => Some(val),
        Err(err) => {
            log::debug!("fast_filmic_dng u32 conversion rejected ({v}): {err}");
            None
        }
    }
}

impl LeEntry {
    pub(super) fn value_slice<'a>(&self, file: &'a [u8]) -> Option<&'a [u8]> {
        let total = self.count.checked_mul(elem_byte_width(self.field_type)?)?;
        if total <= INLINE_BYTES {
            return None;
        }
        let off: usize = try_u32_into(u32::from_le_bytes(self.raw_val))?;
        file.get(off..off.checked_add(total)?)
    }

    fn bytes_view<'a>(&'a self, file: &'a [u8]) -> Option<&'a [u8]> {
        let total = self.count.checked_mul(elem_byte_width(self.field_type)?)?;
        if total <= INLINE_BYTES {
            Some(&self.raw_val[..total])
        } else {
            self.value_slice(file)
        }
    }

    pub(super) fn read_u32_vec(&self, file: &[u8]) -> Option<Vec<u32>> {
        if self.count == 0 {
            return None;
        }
        let data = self.bytes_view(file)?;
        let mut out = Vec::with_capacity(self.count);
        match self.field_type {
            TYPE_BYTE | TYPE_UNDEFINED => {
                for &b in data.iter().take(self.count) {
                    out.push(u32::from(b));
                }
            }
            TYPE_SHORT => {
                for i in 0..self.count {
                    out.push(u32::from(read_le_u16(data, i * U16_BYTES)?));
                }
            }
            TYPE_LONG | TYPE_IFD => {
                for i in 0..self.count {
                    out.push(read_le_u32(data, i * U32_BYTES)?);
                }
            }
            _ => return None,
        }
        Some(out)
    }

    pub(super) fn first_u32(&self, file: &[u8]) -> Option<u32> {
        if self.count == 0 {
            return None;
        }
        let data = self.bytes_view(file)?;
        match self.field_type {
            TYPE_BYTE | TYPE_UNDEFINED => data.first().copied().map(u32::from),
            TYPE_SHORT => read_le_u16(data, 0).map(u32::from),
            TYPE_LONG | TYPE_IFD => read_le_u32(data, 0),
            _ => None,
        }
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "matching rawloader TiffEntry::get_f32 u32/i32 -> f32 conversion"
    )]
    pub(super) fn f32_rawloader_at(&self, file: &[u8], idx: usize) -> Option<f32> {
        if idx >= self.count {
            return None;
        }
        let data = self.bytes_view(file)?;
        match self.field_type {
            TYPE_RATIONAL => {
                let num = read_le_u32(data, idx * RATIONAL_BYTES)? as f32;
                let den = read_le_u32(data, idx * RATIONAL_BYTES + U32_BYTES)? as f32;
                Some(num / den)
            }
            TYPE_SRATIONAL => {
                let num = read_le_i32(data, idx * RATIONAL_BYTES)? as f32;
                let den = read_le_i32(data, idx * RATIONAL_BYTES + U32_BYTES)? as f32;
                Some(num / den)
            }
            TYPE_BYTE | TYPE_UNDEFINED => data.get(idx).copied().map(f32::from),
            TYPE_SHORT => read_le_u16(data, idx * U16_BYTES).map(f32::from),
            TYPE_LONG | TYPE_IFD => read_le_u32(data, idx * U32_BYTES).map(|v| v as f32),
            _ => None,
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "matching dng_opcode::parse_exif_f32_at f64 rational ratio -> f32"
    )]
    pub(super) fn f32_exif_at(&self, file: &[u8], idx: usize) -> Option<f32> {
        if idx >= self.count {
            return None;
        }
        let data = self.bytes_view(file)?;
        let val = match self.field_type {
            TYPE_RATIONAL => {
                let num = read_le_u32(data, idx * RATIONAL_BYTES)?;
                let den = read_le_u32(data, idx * RATIONAL_BYTES + U32_BYTES)?;
                (den != 0).then(|| (f64::from(num) / f64::from(den)) as f32)?
            }
            TYPE_SRATIONAL => {
                let num = read_le_i32(data, idx * RATIONAL_BYTES)?;
                let den = read_le_i32(data, idx * RATIONAL_BYTES + U32_BYTES)?;
                (den != 0).then(|| (f64::from(num) / f64::from(den)) as f32)?
            }
            TYPE_FLOAT => {
                let bits = read_le_u32(data, idx * U32_BYTES)?;
                f32::from_bits(bits)
            }
            TYPE_DOUBLE => {
                let off = idx * RATIONAL_BYTES;
                let slice = data.get(off..off + RATIONAL_BYTES)?;
                let mut arr = [0_u8; RATIONAL_BYTES];
                arr.copy_from_slice(slice);
                f64::from_le_bytes(arr) as f32
            }
            _ => {
                let u = match self.field_type {
                    TYPE_BYTE | TYPE_UNDEFINED => u32::from(*data.get(idx)?),
                    TYPE_SHORT => u32::from(read_le_u16(data, idx * U16_BYTES)?),
                    TYPE_LONG => read_le_u32(data, idx * U32_BYTES)?,
                    _ => return None,
                };
                f32::from(try_u32_into::<u16>(u)?)
            }
        };
        val.is_finite().then_some(val)
    }

    pub(super) fn trimmed_utf8_str<'a>(&'a self, file: &'a [u8]) -> Option<&'a str> {
        if self.field_type != TYPE_ASCII {
            return None;
        }
        let raw = self.bytes_view(file)?;
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        match std::str::from_utf8(&raw[..end]) {
            Ok(s) => Some(s.trim()),
            Err(err) => {
                log::debug!("fast_filmic_dng non-UTF8 ASCII tag skipped: {err}");
                None
            }
        }
    }
}

pub(super) fn parse_cfa_name(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0, 1, 1, 2] => Some("RGGB"),
        [2, 1, 1, 0] => Some("BGGR"),
        [1, 0, 2, 1] => Some("GRBG"),
        [1, 2, 0, 1] => Some("GBRG"),
        _ => None,
    }
}

pub(super) fn read_mat3_exif(entry: &LeEntry, file: &[u8]) -> Option<[[f32; 3]; 3]> {
    let mut mat = [[0.0_f32; RGB_LEN]; RGB_LEN];
    for i in 0..MATRIX_3X3_LEN {
        mat[i / RGB_LEN][i % RGB_LEN] = entry.f32_exif_at(file, i)?;
    }
    Some(mat)
}

pub(super) fn read_vec3_exif(entry: &LeEntry, file: &[u8]) -> Option<[f32; 3]> {
    Some([
        entry.f32_exif_at(file, 0)?,
        entry.f32_exif_at(file, 1)?,
        entry.f32_exif_at(file, 2)?,
    ])
}

#[derive(Default)]
pub(super) struct FastIfd0Tags {
    pub(super) subfile_type: Option<u32>,
    pub(super) width: Option<u32>,
    pub(super) height: Option<u32>,
    pub(super) bits_per_sample: Option<LeEntry>,
    pub(super) compression: Option<u32>,
    pub(super) photometric: Option<u32>,
    pub(super) make: Option<LeEntry>,
    pub(super) model: Option<LeEntry>,
    pub(super) strip_offsets: Option<LeEntry>,
    pub(super) orientation: Option<u16>,
    pub(super) samples_per_pixel: Option<u32>,
    pub(super) rows_per_strip: Option<u32>,
    pub(super) strip_byte_counts: Option<LeEntry>,
    pub(super) planar_config: Option<u32>,
    pub(super) predictor: Option<u32>,
    pub(super) sample_format: Option<u32>,
    pub(super) cfa_repeat_dim: Option<LeEntry>,
    pub(super) cfa_pattern: Option<LeEntry>,
    pub(super) black_level: Option<LeEntry>,
    pub(super) white_level: Option<LeEntry>,
    pub(super) active_area: Option<LeEntry>,
    pub(super) color_matrix_1: Option<LeEntry>,
    pub(super) color_matrix_2: Option<LeEntry>,
    pub(super) forward_matrix_1: Option<LeEntry>,
    pub(super) forward_matrix_2: Option<LeEntry>,
    pub(super) camera_calib_1: Option<LeEntry>,
    pub(super) camera_calib_2: Option<LeEntry>,
    pub(super) analog_balance: Option<LeEntry>,
    pub(super) calib_illum_1: Option<u32>,
    pub(super) calib_illum_2: Option<u32>,
    pub(super) as_shot_neutral: Option<LeEntry>,
    pub(super) as_shot_white_xy: Option<LeEntry>,
    pub(super) baseline_exposure: Option<LeEntry>,
    pub(super) opcode_list_1: Option<LeEntry>,
    pub(super) opcode_list_2: Option<LeEntry>,
    pub(super) opcode_list_3: Option<LeEntry>,
}

pub(super) fn parse_single_le_ifd0(bytes: &[u8]) -> Option<FastIfd0Tags> {
    if bytes.len() < MIN_TIFF_HEADER_BYTES || !bytes.starts_with(TIFF_LE_HEADER) {
        return None;
    }
    let ifd0_off: usize = try_u32_into(read_le_u32(bytes, FIRST_IFD_OFFSET_POS)?)?;
    if ifd0_off < MIN_TIFF_HEADER_BYTES {
        return None;
    }
    let entry_count = usize::from(read_le_u16(bytes, ifd0_off)?);
    let entries_start = ifd0_off.checked_add(IFD_COUNT_BYTES)?;
    let next_ptr_pos = entries_start.checked_add(entry_count.checked_mul(IFD_ENTRY_BYTES)?)?;
    if next_ptr_pos.checked_add(IFD_NEXT_BYTES)? > bytes.len() {
        return None;
    }
    // Single-IFD requirement: chained IFDs delegate to rawloader.
    if read_le_u32(bytes, next_ptr_pos)? != 0 {
        return None;
    }

    let mut tags = FastIfd0Tags::default();
    for idx in 0..entry_count {
        let pos = entries_start + idx * IFD_ENTRY_BYTES;
        let tag = read_le_u16(bytes, pos)?;
        let field_type = read_le_u16(bytes, pos + U16_BYTES)?;
        let count: usize = try_u32_into(read_le_u32(bytes, pos + U32_BYTES)?)?;
        let mut raw_val = [0_u8; INLINE_BYTES];
        raw_val.copy_from_slice(&bytes[pos + 8..pos + IFD_ENTRY_BYTES]);
        let entry = LeEntry {
            tag,
            field_type,
            count,
            raw_val,
        };

        // Disqualifying tags for the direct single-IFD 16-bit Bayer fast-path:
        if matches!(
            tag,
            TIFF_TAG_SUB_IFDS
                | TAG_TILE_WIDTH
                | TAG_TILE_LENGTH
                | TAG_TILE_OFFSETS
                | TAG_TILE_BYTE_COUNTS
                | TAG_LINEARIZATION_TABLE
                | 0xC61B
                | 0xC61C
                | TAG_MASKED_AREAS
                | 0xCD2D
        ) {
            return None;
        }
        if tag == 0xC619 {
            let r0 = entry.f32_exif_at(bytes, 0).unwrap_or(1.0);
            let r1 = entry.f32_exif_at(bytes, 1).unwrap_or(1.0);
            let std_rep = ((r0 - 1.0).abs() < 1e-3 && (r1 - 1.0).abs() < 1e-3)
                || ((r0 - 2.0).abs() < 1e-3 && (r1 - 2.0).abs() < 1e-3);
            if !std_rep {
                return None;
            }
        }
        record_ifd0_tag(&mut tags, entry, bytes);
    }
    Some(tags)
}

fn record_ifd0_tag(tags: &mut FastIfd0Tags, entry: LeEntry, bytes: &[u8]) {
    match entry.tag {
        TAG_NEW_SUBFILE_TYPE => tags.subfile_type = entry.first_u32(bytes),
        TAG_IMAGE_WIDTH => tags.width = entry.first_u32(bytes),
        TAG_IMAGE_LENGTH => tags.height = entry.first_u32(bytes),
        TAG_BITS_PER_SAMPLE => tags.bits_per_sample = Some(entry),
        TAG_COMPRESSION => tags.compression = entry.first_u32(bytes),
        TAG_PHOTOMETRIC => tags.photometric = entry.first_u32(bytes),
        TAG_MAKE => tags.make = Some(entry),
        TAG_MODEL => tags.model = Some(entry),
        TAG_STRIP_OFFSETS => tags.strip_offsets = Some(entry),
        TIFF_TAG_ORIENTATION => {
            tags.orientation = entry.first_u32(bytes).and_then(try_u32_into::<u16>);
        }
        TAG_SAMPLES_PER_PIXEL => tags.samples_per_pixel = entry.first_u32(bytes),
        TAG_ROWS_PER_STRIP => tags.rows_per_strip = entry.first_u32(bytes),
        TAG_STRIP_BYTE_COUNTS => tags.strip_byte_counts = Some(entry),
        TAG_PLANAR_CONFIG => tags.planar_config = entry.first_u32(bytes),
        TAG_PREDICTOR => tags.predictor = entry.first_u32(bytes),
        TAG_SAMPLE_FORMAT => tags.sample_format = entry.first_u32(bytes),
        TAG_CFA_REPEAT_DIM => tags.cfa_repeat_dim = Some(entry),
        TAG_CFA_PATTERN => tags.cfa_pattern = Some(entry),
        TAG_BLACK_LEVEL => tags.black_level = Some(entry),
        TAG_WHITE_LEVEL => tags.white_level = Some(entry),
        TAG_ACTIVE_AREA => tags.active_area = Some(entry),
        TIFF_TAG_COLOR_MATRIX_1 => tags.color_matrix_1 = Some(entry),
        TIFF_TAG_COLOR_MATRIX_2 => tags.color_matrix_2 = Some(entry),
        TIFF_TAG_FORWARD_MATRIX_1 => tags.forward_matrix_1 = Some(entry),
        TIFF_TAG_FORWARD_MATRIX_2 => tags.forward_matrix_2 = Some(entry),
        DNG_TAG_CAMERA_CALIBRATION_1 => tags.camera_calib_1 = Some(entry),
        DNG_TAG_CAMERA_CALIBRATION_2 => tags.camera_calib_2 = Some(entry),
        DNG_TAG_ANALOG_BALANCE => tags.analog_balance = Some(entry),
        TIFF_TAG_CALIBRATION_ILLUMINANT_1 => tags.calib_illum_1 = entry.first_u32(bytes),
        TIFF_TAG_CALIBRATION_ILLUMINANT_2 => tags.calib_illum_2 = entry.first_u32(bytes),
        TIFF_TAG_AS_SHOT_NEUTRAL => tags.as_shot_neutral = Some(entry),
        TIFF_TAG_AS_SHOT_WHITE_XY => tags.as_shot_white_xy = Some(entry),
        TIFF_TAG_BASELINE_EXPOSURE => tags.baseline_exposure = Some(entry),
        TIFF_TAG_OPCODE_LIST_1 => tags.opcode_list_1 = Some(entry),
        TIFF_TAG_OPCODE_LIST_2 => tags.opcode_list_2 = Some(entry),
        TIFF_TAG_OPCODE_LIST_3 => tags.opcode_list_3 = Some(entry),
        _ => {}
    }
}
