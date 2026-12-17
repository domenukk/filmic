//! Adobe DNG 1.7.1.0 `OpcodeList1/2/3` defect, LUT, polynomial, line calibration, and
//! `GainMap` (`ID = 9`) descriptors, binary serializers, GPU packer, and SIMD evaluators.

mod apply;
mod gain_map;
mod gain_table;

pub use apply::{
    TrimmedPlane, apply_extracted_gain_maps_to_samples, apply_opcode_list1_pre_black_cfa,
    apply_opcode_list2_linear_cfa, apply_opcode_list3_linear_rgb,
    apply_poly_and_line_opcodes_cfa_f32_simd, apply_stage1_defect_and_table_opcodes_u16,
    apply_trim_bounds_f32, apply_trim_bounds_rgb_f32, apply_trim_bounds_u16,
};
pub(crate) use gain_map::parse_single_gain_map_opcode;
pub use gain_map::{
    DngGainMapOpcode, LensShadingGrid, PackedDngGainMap, build_gain_map_opcode_list2,
    pack_dng_gain_maps_for_gpu,
};
pub use gain_table::{DngProfileGainTableMap, TAG_PROFILE_GAIN_TABLE_MAP, XYZ_D50_TO_RIMM};

pub(crate) use crate::types::f64_to_f32;

pub(crate) const DNG_SPEC_1_3: u32 = 0x0103_0000;
pub(crate) const DNG_SPEC_1_6: u32 = 0x0106_0000;
pub(crate) const OPCODE_HEADER_BYTES: usize = 16;
const TRIM_BOUNDS_PARAM_BYTES: usize = 16;
const AREA_SPEC_BYTES: usize = 32;
const MAX_BAD_PIXEL_POINTS: usize = 65_536;
const MAX_BAD_PIXEL_RECTS: usize = 4_096;
const MAX_MAP_TABLE_ENTRIES: usize = 65_536;
const MAX_POLY_DEGREE: usize = 8;
const MAX_LINE_CALIB_ENTRIES: usize = 32_768;
const MAX_PLANES: usize = 4;
const MIN_SCALE_FACTOR: f32 = 0.05;
const MAX_SCALE_FACTOR: f32 = 16.0;
const MAX_DELTA_MAG: f32 = 4.0;

#[inline]
pub(crate) fn read_be_u16(bytes: &[u8], off: usize) -> Option<u16> {
    let &[b0, b1] = bytes.get(off..off.checked_add(2)?)? else {
        return None;
    };
    Some(u16::from_be_bytes([b0, b1]))
}

#[inline]
pub(crate) fn read_be_u32(bytes: &[u8], off: usize) -> Option<u32> {
    let &[b0, b1, b2, b3] = bytes.get(off..off.checked_add(4)?)? else {
        return None;
    };
    Some(u32::from_be_bytes([b0, b1, b2, b3]))
}

#[inline]
pub(crate) fn read_be_usize(bytes: &[u8], off: usize) -> Option<usize> {
    usize::try_from(read_be_u32(bytes, off)?).ok()
}

#[inline]
pub(crate) fn read_be_f32(bytes: &[u8], off: usize) -> Option<f32> {
    read_be_u32(bytes, off).map(f32::from_bits)
}

#[inline]
pub(crate) fn read_be_f64(bytes: &[u8], off: usize) -> Option<f64> {
    let &[b0, b1, b2, b3, b4, b5, b6, b7] = bytes.get(off..off.checked_add(8)?)? else {
        return None;
    };
    Some(f64::from_be_bytes([b0, b1, b2, b3, b4, b5, b6, b7]))
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "finite rounded f32 is clamped to [0.0, max_val] where max_val <= u16::MAX"
)]
pub(crate) fn f32_to_u16_clamped(val: f32, max_val: u16) -> u16 {
    if !val.is_finite() || val <= 0.0 {
        return 0;
    }
    val.round().clamp(0.0, f32::from(max_val)) as u16
}

/// Canonical Adobe DNG 1.7.1.0 opcode identifiers (`ID = 1..=14`).
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OpcodeId {
    /// `1`: `WarpRectilinear` (1- or 3-plane radial + tangential Brown-Conrady warp).
    WarpRectilinear = 1,
    /// `2`: `WarpFisheye` (1- or 3-plane equidistant polynomial warp).
    WarpFisheye = 2,
    /// `3`: `FixVignetteRadial` (5-term even polynomial radial shading).
    FixVignetteRadial = 3,
    /// `4`: `FixBadPixelsConstant` (constant-sentinel defect pixel repair).
    FixBadPixelsConstant = 4,
    /// `5`: `FixBadPixelsList` (explicit point and rectangle defect pixel repair).
    FixBadPixelsList = 5,
    /// `6`: `TrimBounds` (trims image bounds to `[top..bottom, left..right]`).
    TrimBounds = 6,
    /// `7`: `MapTable` (16-bit sensor linearization LUT).
    MapTable = 7,
    /// `8`: `MapPolynomial` (degree `0..=8` polynomial linearization).
    MapPolynomial = 8,
    /// `9`: `GainMap` (2D bilinear lens-shading gain grid).
    GainMap = 9,
    /// `10`: `DeltaPerRow` (additive per-row dark-current offset).
    DeltaPerRow = 10,
    /// `11`: `DeltaPerColumn` (additive per-column offset).
    DeltaPerColumn = 11,
    /// `12`: `ScalePerRow` (multiplicative per-row gain).
    ScalePerRow = 12,
    /// `13`: `ScalePerColumn` (multiplicative per-column PDAF gain).
    ScalePerColumn = 13,
    /// `14`: DNG 1.6 `WarpRectilinear2` (15-term radial + tangential + valid radius + reciprocal).
    WarpRectilinear2 = 14,
}

impl OpcodeId {
    /// Parses a big-endian 32-bit opcode identifier.
    #[must_use]
    pub const fn from_u32(raw: u32) -> Option<Self> {
        match raw {
            1 => Some(Self::WarpRectilinear),
            2 => Some(Self::WarpFisheye),
            3 => Some(Self::FixVignetteRadial),
            4 => Some(Self::FixBadPixelsConstant),
            5 => Some(Self::FixBadPixelsList),
            6 => Some(Self::TrimBounds),
            7 => Some(Self::MapTable),
            8 => Some(Self::MapPolynomial),
            9 => Some(Self::GainMap),
            10 => Some(Self::DeltaPerRow),
            11 => Some(Self::DeltaPerColumn),
            12 => Some(Self::ScalePerRow),
            13 => Some(Self::ScalePerColumn),
            14 => Some(Self::WarpRectilinear2),
            _ => None,
        }
    }

    /// Numeric Adobe DNG opcode ID (`1..=14`).
    #[must_use]
    pub const fn code(self) -> u32 {
        self as u32
    }
}

pub(crate) fn encode_opcode_header_with_version(
    id: OpcodeId,
    dng_spec: u32,
    flags: u32,
    param_bytes: usize,
    out: &mut Vec<u8>,
) {
    let len_u32 = u32::try_from(param_bytes).unwrap_or(0);
    for word in [id.code(), dng_spec, flags, len_u32] {
        out.extend_from_slice(&word.to_be_bytes());
    }
}

pub(crate) fn encode_opcode_header(
    id: OpcodeId,
    flags: u32,
    param_bytes: usize,
    out: &mut Vec<u8>,
) {
    encode_opcode_header_with_version(id, DNG_SPEC_1_3, flags, param_bytes, out);
}

/// Concatenates encoded opcode entries into a big-endian DNG `OpcodeList` blob (`count || entries`).
#[must_use]
pub fn encode_dng_opcode_list_stream(encoded_opcodes: &[Vec<u8>]) -> Vec<u8> {
    let body: usize = encoded_opcodes.iter().map(Vec::len).sum();
    let mut out = Vec::with_capacity(4 + body);
    out.extend_from_slice(
        &u32::try_from(encoded_opcodes.len())
            .unwrap_or(0)
            .to_be_bytes(),
    );
    for entry in encoded_opcodes {
        out.extend_from_slice(entry);
    }
    out
}

/// Adobe DNG 1.7.1.0 §7.3 32-byte `AreaSpec` rectangle, plane span, and row/column stride.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DngAreaSpec {
    /// Inclusive top row.
    pub top: usize,
    /// Inclusive left column.
    pub left: usize,
    /// Exclusive bottom row.
    pub bottom: usize,
    /// Exclusive right column.
    pub right: usize,
    /// First affected plane index.
    pub plane: usize,
    /// Number of affected planes (`1..=4`).
    pub planes: usize,
    /// Vertical pixel pitch (`>= 1`).
    pub row_pitch: usize,
    /// Horizontal pixel pitch (`>= 1`).
    pub col_pitch: usize,
}

impl DngAreaSpec {
    /// Parses a 32-byte big-endian `AreaSpec` starting at `off`.
    #[must_use]
    pub fn parse(params: &[u8], off: usize) -> Option<Self> {
        (params.len() >= off.checked_add(AREA_SPEC_BYTES)?).then_some(())?;
        let top = read_be_usize(params, off)?;
        let left = read_be_usize(params, off + 4)?;
        let bottom = read_be_usize(params, off + 8)?;
        let right = read_be_usize(params, off + 12)?;
        let plane = read_be_usize(params, off + 16)?;
        let planes = read_be_usize(params, off + 20)?.max(1);
        let row_pitch = read_be_usize(params, off + 24)?;
        let col_pitch = read_be_usize(params, off + 28)?;
        (bottom > top && right > left && row_pitch >= 1 && col_pitch >= 1 && planes <= MAX_PLANES)
            .then_some(Self {
                top,
                left,
                bottom,
                right,
                plane,
                planes,
                row_pitch,
                col_pitch,
            })
    }

    /// Appends the 32-byte big-endian `AreaSpec` to `out`.
    pub fn encode_into(&self, out: &mut Vec<u8>) {
        for v in [
            self.top,
            self.left,
            self.bottom,
            self.right,
            self.plane,
            self.planes,
            self.row_pitch,
            self.col_pitch,
        ] {
            out.extend_from_slice(&u32::try_from(v).unwrap_or(0).to_be_bytes());
        }
    }

    /// Clamps `(top, left, bottom, right)` to `(height, width)`, returning `None` if empty.
    #[must_use]
    pub fn clamped_bounds(
        &self,
        height: usize,
        width: usize,
    ) -> Option<(usize, usize, usize, usize)> {
        let (t, l) = (self.top.min(height), self.left.min(width));
        let (b, r) = (self.bottom.min(height), self.right.min(width));
        (b > t && r > l).then_some((t, l, b, r))
    }
}

/// Adobe DNG 1.7.1.0 `FixBadPixelsConstant` (`ID = 4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DngFixBadPixelsConstantOpcode {
    /// Sentinel 16-bit raw code marking defective pixels.
    pub constant_value: u16,
    /// Bayer phase indicator (`0..=3`).
    pub bayer_phase: u32,
}

impl DngFixBadPixelsConstantOpcode {
    /// Parses an 8-byte `FixBadPixelsConstant` payload.
    #[must_use]
    pub fn parse(params: &[u8]) -> Option<Self> {
        let constant_value = u16::try_from(read_be_u32(params, 0)?).ok()?;
        let bayer_phase = read_be_u32(params, 4)?;
        Some(Self {
            constant_value,
            bayer_phase,
        })
    }

    /// Encodes a single `FixBadPixelsConstant` opcode entry.
    #[must_use]
    pub fn encode_opcode_bytes(&self, flags: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(OPCODE_HEADER_BYTES + 8);
        encode_opcode_header(OpcodeId::FixBadPixelsConstant, flags, 8, &mut out);
        out.extend_from_slice(&u32::from(self.constant_value).to_be_bytes());
        out.extend_from_slice(&self.bayer_phase.to_be_bytes());
        out
    }
}

/// Adobe DNG 1.7.1.0 `FixBadPixelsList` (`ID = 5`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DngFixBadPixelsListOpcode {
    /// Bayer phase indicator (`0..=3`).
    pub bayer_phase: u32,
    /// Defective single-pixel `(row, col)` coordinates.
    pub points: Vec<(u32, u32)>,
    /// Defective `[top, left, bottom, right]` rectangles.
    pub rects: Vec<[u32; 4]>,
}

impl DngFixBadPixelsListOpcode {
    /// Parses a `FixBadPixelsList` payload.
    #[must_use]
    pub fn parse(params: &[u8]) -> Option<Self> {
        let bayer_phase = read_be_u32(params, 0)?;
        let pt_count = read_be_usize(params, 4)?.min(MAX_BAD_PIXEL_POINTS);
        let rc_count = read_be_usize(params, 8)?.min(MAX_BAD_PIXEL_RECTS);
        let needed = 12_usize
            .checked_add(pt_count.checked_mul(8)?)?
            .checked_add(rc_count.checked_mul(16)?)?;
        (params.len() >= needed).then_some(())?;
        let mut points = Vec::with_capacity(pt_count);
        for i in 0..pt_count {
            let off = 12 + i * 8;
            points.push((read_be_u32(params, off)?, read_be_u32(params, off + 4)?));
        }
        let rect_base = 12 + pt_count * 8;
        let mut rects = Vec::with_capacity(rc_count);
        for i in 0..rc_count {
            let off = rect_base + i * 16;
            let [t, l, b, r] = [
                read_be_u32(params, off)?,
                read_be_u32(params, off + 4)?,
                read_be_u32(params, off + 8)?,
                read_be_u32(params, off + 12)?,
            ];
            if b > t && r > l {
                rects.push([t, l, b, r]);
            }
        }
        Some(Self {
            bayer_phase,
            points,
            rects,
        })
    }

    /// Encodes a single `FixBadPixelsList` opcode entry.
    #[must_use]
    pub fn encode_opcode_bytes(&self, flags: u32) -> Vec<u8> {
        let pt_n = self.points.len().min(MAX_BAD_PIXEL_POINTS);
        let rc_n = self.rects.len().min(MAX_BAD_PIXEL_RECTS);
        let param_bytes = 12 + pt_n * 8 + rc_n * 16;
        let mut out = Vec::with_capacity(OPCODE_HEADER_BYTES + param_bytes);
        encode_opcode_header(OpcodeId::FixBadPixelsList, flags, param_bytes, &mut out);
        out.extend_from_slice(&self.bayer_phase.to_be_bytes());
        out.extend_from_slice(&u32::try_from(pt_n).unwrap_or(0).to_be_bytes());
        out.extend_from_slice(&u32::try_from(rc_n).unwrap_or(0).to_be_bytes());
        for &(row, col) in &self.points[..pt_n] {
            out.extend_from_slice(&row.to_be_bytes());
            out.extend_from_slice(&col.to_be_bytes());
        }
        for &[t, l, b, r] in &self.rects[..rc_n] {
            for v in [t, l, b, r] {
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        out
    }
}

/// Builds a DNG `OpcodeList1` (`0xC740`) `FixBadPixelsList` blob from interleaved `[x, y, ...]`
/// hot-pixel coordinates (Android Camera2 `STATISTICS_HOT_PIXEL_MAP` layout).
#[must_use]
pub fn build_hot_pixel_opcode_list1(xy_pairs: &[i32], width: u32, height: u32) -> Option<Vec<u8>> {
    let mut points = Vec::with_capacity((xy_pairs.len() / 2).min(MAX_BAD_PIXEL_POINTS));
    for &[x, y] in xy_pairs.as_chunks::<2>().0 {
        if let (Ok(col), Ok(row)) = (u32::try_from(x), u32::try_from(y))
            && col < width
            && row < height
        {
            points.push((row, col));
            if points.len() >= MAX_BAD_PIXEL_POINTS {
                break;
            }
        }
    }
    if points.is_empty() {
        return None;
    }
    let op = DngFixBadPixelsListOpcode {
        bayer_phase: 0,
        points,
        rects: Vec::new(),
    };
    Some(encode_dng_opcode_list_stream(&[op.encode_opcode_bytes(1)]))
}

/// Adobe DNG 1.7.1.0 §7.4.6 `TrimBounds` (`ID = 6`) trimming image bounds to `[top..bottom, left..right]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DngTrimBoundsOpcode {
    /// Inclusive top row.
    pub top: usize,
    /// Inclusive left column.
    pub left: usize,
    /// Exclusive bottom row.
    pub bottom: usize,
    /// Exclusive right column.
    pub right: usize,
}

impl DngTrimBoundsOpcode {
    /// Parses a 16-byte big-endian `TrimBounds` payload (`top, left, bottom, right`).
    #[must_use]
    pub fn parse(params: &[u8]) -> Option<Self> {
        (params.len() >= TRIM_BOUNDS_PARAM_BYTES).then_some(())?;
        let top = read_be_usize(params, 0)?;
        let left = read_be_usize(params, 4)?;
        let bottom = read_be_usize(params, 8)?;
        let right = read_be_usize(params, 12)?;
        (bottom > top && right > left).then_some(Self {
            top,
            left,
            bottom,
            right,
        })
    }

    /// Encodes a single `TrimBounds` (`ID = 6`) opcode entry.
    #[must_use]
    pub fn encode_opcode_bytes(&self, flags: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(OPCODE_HEADER_BYTES + TRIM_BOUNDS_PARAM_BYTES);
        encode_opcode_header(
            OpcodeId::TrimBounds,
            flags,
            TRIM_BOUNDS_PARAM_BYTES,
            &mut out,
        );
        for v in [self.top, self.left, self.bottom, self.right] {
            out.extend_from_slice(&u32::try_from(v).unwrap_or(0).to_be_bytes());
        }
        out
    }

    /// Clamps `[top, left, bottom, right]` to `(height, width)`, returning `None` if empty.
    #[must_use]
    pub fn clamped_bounds(
        &self,
        height: usize,
        width: usize,
    ) -> Option<(usize, usize, usize, usize)> {
        let (t, l) = (self.top.min(height), self.left.min(width));
        let (b, r) = (self.bottom.min(height), self.right.min(width));
        (b > t && r > l).then_some((t, l, b, r))
    }

    /// Transforms `[top, left, bottom, right]` across a dihedral [`crate::DngOrientation`] on a
    /// `(height, width)` image.
    #[must_use]
    pub fn transformed_for_orientation(
        &self,
        orientation: crate::types::DngOrientation,
        height: usize,
        width: usize,
    ) -> Self {
        use crate::types::DngOrientation;
        let (t, l, b, r) = (
            self.top.min(height),
            self.left.min(width),
            self.bottom.min(height),
            self.right.min(width),
        );
        let (fx, fy, sw) = match orientation {
            DngOrientation::TopLeft => (false, false, false),
            DngOrientation::TopRight => (true, false, false),
            DngOrientation::BottomRight => (true, true, false),
            DngOrientation::BottomLeft => (false, true, false),
            DngOrientation::LeftTop => (false, false, true),
            DngOrientation::RightTop => (false, true, true),
            DngOrientation::RightBottom => (true, true, true),
            DngOrientation::LeftBottom => (true, false, true),
        };
        let (mt, mb) = if fy { (height - b, height - t) } else { (t, b) };
        let (ml, mr) = if fx { (width - r, width - l) } else { (l, r) };
        if sw {
            Self {
                top: ml,
                left: mt,
                bottom: mr,
                right: mb,
            }
        } else {
            Self {
                top: mt,
                left: ml,
                bottom: mb,
                right: mr,
            }
        }
    }
}

/// Adobe DNG 1.7.1.0 `MapTable` (`ID = 7`) 16-bit sensor linearization table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DngMapTableOpcode {
    /// Active sensor area.
    pub area: DngAreaSpec,
    /// `1..=65536` 16-bit lookup table entries.
    pub table: Vec<u16>,
}

impl DngMapTableOpcode {
    /// Parses a `MapTable` payload (`32`-byte `AreaSpec` + `u32` count + `count` `u16` entries).
    #[must_use]
    pub fn parse(params: &[u8]) -> Option<Self> {
        let area = DngAreaSpec::parse(params, 0)?;
        let count = read_be_usize(params, AREA_SPEC_BYTES)
            .filter(|&n| (1..=MAX_MAP_TABLE_ENTRIES).contains(&n))?;
        let base = AREA_SPEC_BYTES + 4;
        (params.len() >= base.checked_add(count.checked_mul(2)?)?).then_some(())?;
        let mut table = Vec::with_capacity(count);
        for i in 0..count {
            table.push(read_be_u16(params, base + i * 2)?);
        }
        Some(Self { area, table })
    }

    /// Encodes a single `MapTable` opcode entry.
    #[must_use]
    pub fn encode_opcode_bytes(&self, flags: u32) -> Vec<u8> {
        let n = self.table.len().min(MAX_MAP_TABLE_ENTRIES);
        let param_bytes = AREA_SPEC_BYTES + 4 + n * 2;
        let mut out = Vec::with_capacity(OPCODE_HEADER_BYTES + param_bytes);
        encode_opcode_header(OpcodeId::MapTable, flags, param_bytes, &mut out);
        self.area.encode_into(&mut out);
        out.extend_from_slice(&u32::try_from(n).unwrap_or(0).to_be_bytes());
        for &v in &self.table[..n] {
            out.extend_from_slice(&v.to_be_bytes());
        }
        out
    }
}

/// Adobe DNG 1.7.1.0 `MapPolynomial` (`ID = 8`) degree `0..=8` polynomial `c[0] + ... + c[d]*x^d`.
#[derive(Debug, Clone, PartialEq)]
pub struct DngMapPolynomialOpcode {
    /// Active sensor area.
    pub area: DngAreaSpec,
    /// Polynomial coefficients `[c_0, ..., c_d]`.
    pub coeffs: Vec<f64>,
}

impl DngMapPolynomialOpcode {
    /// Parses a `MapPolynomial` payload (`32`-byte `AreaSpec` + `u32` degree + `d + 1` `f64`s).
    #[must_use]
    pub fn parse(params: &[u8]) -> Option<Self> {
        let area = DngAreaSpec::parse(params, 0)?;
        let degree = read_be_usize(params, AREA_SPEC_BYTES).filter(|&d| d <= MAX_POLY_DEGREE)?;
        let n = degree + 1;
        let base = AREA_SPEC_BYTES + 4;
        (params.len() >= base.checked_add(n.checked_mul(8)?)?).then_some(())?;
        let mut coeffs = Vec::with_capacity(n);
        for i in 0..n {
            coeffs.push(read_be_f64(params, base + i * 8).filter(|v| v.is_finite())?);
        }
        Some(Self { area, coeffs })
    }

    /// Encodes a single `MapPolynomial` opcode entry.
    #[must_use]
    pub fn encode_opcode_bytes(&self, flags: u32) -> Vec<u8> {
        let n = self.coeffs.len().clamp(1, MAX_POLY_DEGREE + 1);
        let param_bytes = AREA_SPEC_BYTES + 4 + n * 8;
        let mut out = Vec::with_capacity(OPCODE_HEADER_BYTES + param_bytes);
        encode_opcode_header(OpcodeId::MapPolynomial, flags, param_bytes, &mut out);
        self.area.encode_into(&mut out);
        out.extend_from_slice(&u32::try_from(n - 1).unwrap_or(0).to_be_bytes());
        for &c in &self.coeffs[..n] {
            out.extend_from_slice(&c.to_be_bytes());
        }
        out
    }
}

/// Row/column calibration variant (`ID = 10..=13`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineCalibKind {
    /// Additive row offset (`ID = 10`).
    DeltaPerRow,
    /// Additive column offset (`ID = 11`).
    DeltaPerColumn,
    /// Multiplicative row gain (`ID = 12`).
    ScalePerRow,
    /// Multiplicative column gain (`ID = 13`).
    ScalePerColumn,
}

impl LineCalibKind {
    const fn opcode_id(self) -> OpcodeId {
        match self {
            Self::DeltaPerRow => OpcodeId::DeltaPerRow,
            Self::DeltaPerColumn => OpcodeId::DeltaPerColumn,
            Self::ScalePerRow => OpcodeId::ScalePerRow,
            Self::ScalePerColumn => OpcodeId::ScalePerColumn,
        }
    }
}

/// Adobe DNG 1.7.1.0 `DeltaPerRow/Column` & `ScalePerRow/Column` (`ID = 10..=13`).
#[derive(Debug, Clone, PartialEq)]
pub struct DngLineCalibOpcode {
    /// Operation direction and kind.
    pub kind: LineCalibKind,
    /// Active sensor area.
    pub area: DngAreaSpec,
    /// Per-row or per-column offsets/gains.
    pub values: Vec<f32>,
}

impl DngLineCalibOpcode {
    /// Parses a `Delta/ScalePerRow/Column` payload (`32`-byte `AreaSpec` + `u32` count + `f32`s).
    #[must_use]
    pub fn parse(kind: LineCalibKind, params: &[u8]) -> Option<Self> {
        let area = DngAreaSpec::parse(params, 0)?;
        let count = read_be_usize(params, AREA_SPEC_BYTES)
            .filter(|&n| (1..=MAX_LINE_CALIB_ENTRIES).contains(&n))?;
        let base = AREA_SPEC_BYTES + 4;
        (params.len() >= base.checked_add(count.checked_mul(4)?)?).then_some(())?;
        let is_scale = matches!(
            kind,
            LineCalibKind::ScalePerRow | LineCalibKind::ScalePerColumn
        );
        let mut values = Vec::with_capacity(count);
        for i in 0..count {
            let v = read_be_f32(params, base + i * 4).filter(|x| x.is_finite())?;
            values.push(if is_scale {
                v.clamp(MIN_SCALE_FACTOR, MAX_SCALE_FACTOR)
            } else {
                v.clamp(-MAX_DELTA_MAG, MAX_DELTA_MAG)
            });
        }
        Some(Self { kind, area, values })
    }

    /// Encodes a single `Delta/ScalePerRow/Column` opcode entry.
    #[must_use]
    pub fn encode_opcode_bytes(&self, flags: u32) -> Vec<u8> {
        let n = self.values.len().min(MAX_LINE_CALIB_ENTRIES);
        let param_bytes = AREA_SPEC_BYTES + 4 + n * 4;
        let mut out = Vec::with_capacity(OPCODE_HEADER_BYTES + param_bytes);
        encode_opcode_header(self.kind.opcode_id(), flags, param_bytes, &mut out);
        self.area.encode_into(&mut out);
        out.extend_from_slice(&u32::try_from(n).unwrap_or(0).to_be_bytes());
        for &v in &self.values[..n] {
            out.extend_from_slice(&v.to_bits().to_be_bytes());
        }
        out
    }
}
