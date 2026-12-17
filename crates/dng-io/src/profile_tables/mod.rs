//! Adobe DNG 1.4/1.7 non-linear camera profile tables:
//! - `ProfileHueSatMapDims` (`0xC6F9`), `ProfileHueSatMapData1` (`0xC6FA`),
//!   `ProfileHueSatMapData2` (`0xC6FB`), and `ProfileHueSatMapEncoding` (`0xC7A3`),
//! - `ProfileLookTableDims` (`0xC725`), `ProfileLookTableData` (`0xC726`), and
//!   `ProfileLookTableEncoding` (`0xC7A4`),
//! - `ProfileToneCurve` (`0xC6FC`, Fritsch-Carlson / PCHIP monotone cubic Hermite spline with
//!   `C^1` linear highlight extrapolation above `1.0`).

mod eval;
#[cfg(test)]
mod tests;

use std::borrow::Cow;

pub use eval::{
    apply_hue_sat_map_prophoto_slice, apply_profile_tables_camera_to_rec2020_slice,
    apply_profile_tables_rec2020_in_place, apply_profile_tone_curve_slice, hsv_to_prophoto_rgb,
    prophoto_rgb_to_hsv,
};

use crate::{
    calibration::{DngCalibrationInput, DngColorCalibration, illuminant_cct_kelvin},
    reader_and_xmp::{RawIfdEntry, read_f32_vec_bounded, read_first_uint, read_uint_vec},
    strip_and_sensor::SampleByteOrder,
};

/// DNG `ProfileName` tag ID (`50936`, `0xC6F8`, ASCII).
pub const TAG_PROFILE_NAME: u16 = 0xC6F8;
/// DNG `ProfileHueSatMapDims` tag ID (`50937`, `0xC6F9`, `3× LONG`).
pub const TAG_PROFILE_HUE_SAT_MAP_DIMS: u16 = 0xC6F9;
/// DNG `ProfileHueSatMapData1` tag ID (`50938`, `0xC6FA`, `FLOAT` triplets).
pub const TAG_PROFILE_HUE_SAT_MAP_DATA_1: u16 = 0xC6FA;
/// DNG `ProfileHueSatMapData2` tag ID (`50939`, `0xC6FB`, `FLOAT` triplets).
pub const TAG_PROFILE_HUE_SAT_MAP_DATA_2: u16 = 0xC6FB;
/// DNG `ProfileToneCurve` tag ID (`50940`, `0xC6FC`, `FLOAT` `(x_i, y_i)` pairs).
pub const TAG_PROFILE_TONE_CURVE: u16 = 0xC6FC;
/// DNG `ProfileLookTableDims` tag ID (`50981`, `0xC725`, `3× LONG`).
pub const TAG_PROFILE_LOOK_TABLE_DIMS: u16 = 0xC725;
/// DNG `ProfileLookTableData` tag ID (`50982`, `0xC726`, `FLOAT` triplets).
pub const TAG_PROFILE_LOOK_TABLE_DATA: u16 = 0xC726;
/// DNG `ProfileHueSatMapEncoding` tag ID (`51107`, `0xC7A3`, `LONG`: `0 = Linear`, `1 = sRGB`).
pub const TAG_PROFILE_HUE_SAT_MAP_ENCODING: u16 = 0xC7A3;
/// DNG `ProfileLookTableEncoding` tag ID (`51108`, `0xC7A4`, `LONG`: `0 = Linear`, `1 = sRGB`).
pub const TAG_PROFILE_LOOK_TABLE_ENCODING: u16 = 0xC7A4;

/// Maximum permitted HSV table entry count (`hue * sat * val <= 65_536`).
pub const MAX_HUE_SAT_MAP_ENTRIES: usize = 65_536;
/// Maximum permitted single axis division count in an HSV profile table (`<= 1_024`).
pub const MAX_HUE_SAT_AXIS_DIVS: usize = 1_024;
/// Maximum permitted control-point count in `ProfileToneCurve` (`<= 4_096`).
pub const MAX_PROFILE_TONE_CURVE_POINTS: usize = 4_096;

/// Linear `ProPhoto RGB (ROMM D50)` to `CIE XYZ (D50)` `3×3` matrix (inverse of `XYZ_D50_TO_RIMM`).
pub const RIMM_TO_XYZ_D50: [[f32; 3]; 3] = [
    [0.797_674_9, 0.135_191_7, 0.031_353_4],
    [0.288_040_3, 0.711_874_1, 0.000_085_7],
    [0.0, 0.0, 0.825_21],
];

/// Linear `ProPhoto RGB (D50)` to `Linear Rec.2020 (D65)` `3×3` matrix (`XYZ_D50_TO_REC2020_D65 * RIMM_TO_XYZ_D50`).
pub const PROPHOTO_D50_TO_REC2020_D65: [[f32; 3]; 3] = [
    [1.200_617_1, -0.057_497_3, -0.143_119_7],
    [-0.069_927_4, 1.080_612_2, -0.010_684_9],
    [0.005_538_7, -0.040_778_6, 1.035_239_9],
];

/// Linear `Rec.2020 (D65)` to `Linear ProPhoto RGB (D50)` `3×3` matrix (exact inverse of [`PROPHOTO_D50_TO_REC2020_D65`]).
pub const REC2020_D65_TO_PROPHOTO_D50: [[f32; 3]; 3] = [
    [0.835_213_2, 0.048_816_4, 0.115_970_3],
    [0.054_024_2, 0.928_919_5, 0.017_056_3],
    [-0.002_340_4, 0.036_329_4, 0.966_011_1],
];

const TIFF_TYPE_FLOAT: u16 = 11;
const TRIPLE_COMPONENTS: usize = 3;
const CURVE_PAIR_COMPONENTS: usize = 2;
const MIN_CURVE_POINTS: usize = 2;
const MIN_CURVE_KNOT_STEP: f32 = 1.0e-6;
const MAX_HUE_SHIFT_ABS_DEG: f32 = 360.0;
const MAX_SCALE_FACTOR: f32 = 64.0;
const ENCODING_CODE_LINEAR: u32 = 0;
const ENCODING_CODE_SRGB: u32 = 1;

/// Encoding space applied to linear `ProPhoto` RGB before and after HSV table lookup
/// (`ProfileHueSatMapEncoding` `0xC7A3` and `ProfileLookTableEncoding` `0xC7A4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DngProfileTableEncoding {
    /// `0`: Linear `ProPhoto` RGB (DNG 1.2/1.4 default when encoding tag is omitted).
    #[default]
    Linear,
    /// `1`: sRGB gamma encoding applied around the HSV lookup table.
    Srgb,
}

impl DngProfileTableEncoding {
    /// Parses a DNG `Profile*Encoding` (`LONG`) tag value (`0 = Linear`, `1 = sRGB`).
    #[must_use]
    pub const fn from_tag_value(code: u32) -> Option<Self> {
        match code {
            ENCODING_CODE_LINEAR => Some(Self::Linear),
            ENCODING_CODE_SRGB => Some(Self::Srgb),
            _ => None,
        }
    }

    /// Returns the DNG `LONG` tag value (`0` or `1`).
    #[must_use]
    pub const fn tag_value(self) -> u32 {
        match self {
            Self::Linear => ENCODING_CODE_LINEAR,
            Self::Srgb => ENCODING_CODE_SRGB,
        }
    }
}

/// 3D `(hue, saturation, value)` grid dimensions of a DNG `ProfileHueSatMap` or `ProfileLookTable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DngHueSatMapDims {
    /// Periodic hue divisions (`>= 1`).
    pub hue_divisions: u32,
    /// Clamped saturation divisions (`>= 1`).
    pub sat_divisions: u32,
    /// Clamped value divisions (`>= 1`).
    pub val_divisions: u32,
}

impl DngHueSatMapDims {
    /// Validates grid dimensions against DNG bounds (`1..=MAX_HUE_SAT_AXIS_DIVS` per axis and
    /// total product `<= MAX_HUE_SAT_MAP_ENTRIES`) and returns total entry count.
    #[must_use]
    pub fn validated_entry_count(self) -> Option<usize> {
        let h = usize::try_from(self.hue_divisions).ok()?;
        let s = usize::try_from(self.sat_divisions).ok()?;
        let v = usize::try_from(self.val_divisions).ok()?;
        let axis_ok = |n: usize| (1..=MAX_HUE_SAT_AXIS_DIVS).contains(&n);
        if !axis_ok(h) || !axis_ok(s) || !axis_ok(v) {
            return None;
        }
        h.checked_mul(s)?
            .checked_mul(v)
            .filter(|&total| total <= MAX_HUE_SAT_MAP_ENTRIES)
    }

    /// Returns `[hue_divisions, sat_divisions, val_divisions]` for TIFF serialization.
    #[must_use]
    pub const fn as_tag_array(self) -> [u32; TRIPLE_COMPONENTS] {
        [self.hue_divisions, self.sat_divisions, self.val_divisions]
    }
}

/// Single HSV adjustment node `(hue_shift_deg, sat_scale, val_scale)` in a DNG HSV map table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DngHueSatEntry {
    /// Additive hue shift in degrees (`[-360.0, 360.0]`).
    pub hue_shift_deg: f32,
    /// Multiplicative saturation scale (`>= 0.0`).
    pub sat_scale: f32,
    /// Multiplicative value scale (`>= 0.0`).
    pub val_scale: f32,
}

impl DngHueSatEntry {
    /// Identity HSV table node (`0.0°` hue shift, `1.0×` saturation, `1.0×` value).
    pub const IDENTITY: Self = Self {
        hue_shift_deg: 0.0,
        sat_scale: 1.0,
        val_scale: 1.0,
    };

    #[inline]
    pub(crate) fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            hue_shift_deg: self.hue_shift_deg + (other.hue_shift_deg - self.hue_shift_deg) * t,
            sat_scale: self.sat_scale + (other.sat_scale - self.sat_scale) * t,
            val_scale: self.val_scale + (other.val_scale - self.val_scale) * t,
        }
    }
}

/// Validated DNG 1.4/1.7 3D HSV lookup table (`ProfileHueSatMapData1/2` or `ProfileLookTableData`)
/// stored in DNG spec order: value-major, then hue, then saturation.
#[derive(Debug, Clone, PartialEq)]
pub struct DngHueSatMap {
    /// Grid dimensions `(hue, sat, val)`.
    pub dims: DngHueSatMapDims,
    /// Value/RGB encoding space around the table lookup.
    pub encoding: DngProfileTableEncoding,
    /// Flattened `(val * hue_divs + hue) * sat_divs + sat` HSV adjustment nodes.
    pub entries: Vec<DngHueSatEntry>,
}

impl DngHueSatMap {
    /// Constructs a validated [`DngHueSatMap`] from interleaved `[hue_shift, sat_scale, val_scale]`
    /// `FLOAT` payloads, returning `None` if dimensions, length, or float values are malformed.
    #[must_use]
    pub fn from_flat_floats(
        dims: DngHueSatMapDims,
        encoding: DngProfileTableEncoding,
        floats: &[f32],
    ) -> Option<Self> {
        let entry_count = dims.validated_entry_count()?;
        let expected_floats = entry_count.checked_mul(TRIPLE_COMPONENTS)?;
        if floats.len() != expected_floats {
            return None;
        }
        let mut entries = Vec::with_capacity(entry_count);
        for &[hue_shift_deg, sat_scale, val_scale] in floats.as_chunks::<TRIPLE_COMPONENTS>().0 {
            if !hue_shift_deg.is_finite()
                || !sat_scale.is_finite()
                || !val_scale.is_finite()
                || sat_scale < 0.0
                || val_scale < 0.0
            {
                return None;
            }
            entries.push(DngHueSatEntry {
                hue_shift_deg: hue_shift_deg.clamp(-MAX_HUE_SHIFT_ABS_DEG, MAX_HUE_SHIFT_ABS_DEG),
                sat_scale: sat_scale.clamp(0.0, MAX_SCALE_FACTOR),
                val_scale: val_scale.clamp(0.0, MAX_SCALE_FACTOR),
            });
        }
        Some(Self {
            dims,
            encoding,
            entries,
        })
    }

    /// Serializes entries back into flat `[hue_shift_deg, sat_scale, val_scale, ...]` floats.
    #[must_use]
    pub fn to_flat_floats(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.entries.len().saturating_mul(TRIPLE_COMPONENTS));
        for e in &self.entries {
            out.push(e.hue_shift_deg);
            out.push(e.sat_scale);
            out.push(e.val_scale);
        }
        out
    }

    /// Linearly interpolates two matching-dimension dual-illuminant HSV maps:
    /// `weight_1 * map1 + (1.0 - weight_1) * map2` (with `weight_1` clamped to `[0.0, 1.0]`).
    #[must_use]
    pub fn interpolate(map1: &Self, map2: &Self, weight_1: f32) -> Option<Self> {
        if map1.dims != map2.dims || map1.entries.len() != map2.entries.len() {
            return None;
        }
        let w1 = if weight_1.is_finite() {
            weight_1.clamp(0.0, 1.0)
        } else {
            0.5
        };
        let w2 = 1.0 - w1;
        let entries = map1
            .entries
            .iter()
            .zip(&map2.entries)
            .map(|(a, b)| a.lerp(*b, w2))
            .collect();
        Some(Self {
            dims: map1.dims,
            encoding: map1.encoding,
            entries,
        })
    }
}

/// Validated DNG `ProfileToneCurve` (`0xC6FC`) with precomputed Fritsch-Carlson / PCHIP monotone
/// cubic Hermite tangents for allocation-free evaluation and `C^1` HDR highlight extrapolation.
#[derive(Debug, Clone, PartialEq)]
pub struct DngProfileToneCurve {
    points: Vec<[f32; CURVE_PAIR_COMPONENTS]>,
    tangents: Vec<f32>,
}

impl DngProfileToneCurve {
    /// Parses interleaved `[x_0, y_0, x_1, y_1, ...]` `FLOAT` control points into a validated
    /// monotone cubic Hermite spline, rejecting non-finite, unsorted, or oversized payloads.
    #[must_use]
    pub fn from_flat_floats(floats: &[f32]) -> Option<Self> {
        if floats.len() < MIN_CURVE_POINTS * CURVE_PAIR_COMPONENTS
            || !floats.len().is_multiple_of(CURVE_PAIR_COMPONENTS)
        {
            return None;
        }
        let point_count = floats.len() / CURVE_PAIR_COMPONENTS;
        if point_count > MAX_PROFILE_TONE_CURVE_POINTS {
            return None;
        }
        let mut points = Vec::with_capacity(point_count);
        for &[x, y] in floats.as_chunks::<CURVE_PAIR_COMPONENTS>().0 {
            if !x.is_finite() || !y.is_finite() {
                return None;
            }
            points.push([x, y]);
        }
        Self::from_points(points)
    }

    /// Builds a validated PCHIP monotone cubic Hermite spline from `(x, y)` control points.
    #[must_use]
    pub fn from_points(points: Vec<[f32; CURVE_PAIR_COMPONENTS]>) -> Option<Self> {
        let n = points.len();
        if !(MIN_CURVE_POINTS..=MAX_PROFILE_TONE_CURVE_POINTS).contains(&n) {
            return None;
        }
        if points
            .iter()
            .any(|&[x, y]| !x.is_finite() || !y.is_finite())
        {
            return None;
        }
        for pair in points.windows(2) {
            if pair[1][0] - pair[0][0] <= MIN_CURVE_KNOT_STEP {
                return None;
            }
        }
        let tangents = compute_pchip_tangents(&points);
        Some(Self { points, tangents })
    }

    /// Control points `(x_i, y_i)` in strictly ascending `x` order.
    #[must_use]
    pub fn points(&self) -> &[[f32; CURVE_PAIR_COMPONENTS]] {
        &self.points
    }

    /// Precomputed Fritsch-Carlson / PCHIP knot slopes `m_i`.
    #[must_use]
    pub fn tangents(&self) -> &[f32] {
        &self.tangents
    }

    /// Serializes control points back into flat `[x_0, y_0, x_1, y_1, ...]` floats.
    #[must_use]
    pub fn to_flat_floats(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.points.len().saturating_mul(CURVE_PAIR_COMPONENTS));
        for &[x, y] in &self.points {
            out.push(x);
            out.push(y);
        }
        out
    }
}

fn compute_pchip_tangents(points: &[[f32; CURVE_PAIR_COMPONENTS]]) -> Vec<f32> {
    let n = points.len();
    let intervals = n - 1;
    let mut h = Vec::with_capacity(intervals);
    let mut d = Vec::with_capacity(intervals);
    for k in 0..intervals {
        let hk = f64::from(points[k + 1][0]) - f64::from(points[k][0]);
        let dk = (f64::from(points[k + 1][1]) - f64::from(points[k][1])) / hk;
        h.push(hk);
        d.push(dk);
    }
    if n == MIN_CURVE_POINTS {
        let slope = crate::types::f64_to_f32(d[0]);
        return vec![slope, slope];
    }

    let mut m = vec![0.0_f64; n];
    for k in 1..intervals {
        if d[k - 1] * d[k] > 0.0 {
            let w1 = 2.0 * h[k] + h[k - 1];
            let w2 = h[k] + 2.0 * h[k - 1];
            m[k] = (w1 + w2) / (w1 / d[k - 1] + w2 / d[k]);
        }
    }
    m[0] = pchip_endpoint_slope(h[0], h[1], d[0], d[1]);
    m[n - 1] = pchip_endpoint_slope(
        h[intervals - 1],
        h[intervals - 2],
        d[intervals - 1],
        d[intervals - 2],
    );
    m.into_iter().map(crate::types::f64_to_f32).collect()
}

fn pchip_endpoint_slope(h0: f64, h1: f64, d0: f64, d1: f64) -> f64 {
    const MAX_ENDPOINT_SLOPE_RATIO: f64 = 3.0;
    if d0 == 0.0 {
        return 0.0;
    }
    let mut slope = ((2.0 * h0 + h1) * d0 - h0 * d1) / (h0 + h1);
    if slope.signum() != d0.signum() {
        slope = 0.0;
    } else if d0.signum() != d1.signum() && slope.abs() > MAX_ENDPOINT_SLOPE_RATIO * d0.abs() {
        slope = MAX_ENDPOINT_SLOPE_RATIO * d0;
    }
    slope
}

/// Diagnostic recorded when a malformed or truncated DNG 1.4/1.7 profile table tag is skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DngProfileTableWarning {
    /// `ProfileHueSatMapDims` (`0xC6F9`) had invalid count or out-of-range dimensions.
    MalformedHueSatMapDims,
    /// `ProfileHueSatMapData1` (`0xC6FA`) was truncated, oversized, non-finite, or mismatched dims.
    MalformedHueSatMapData1,
    /// `ProfileHueSatMapData2` (`0xC6FB`) was truncated, oversized, non-finite, or mismatched dims.
    MalformedHueSatMapData2,
    /// `ProfileHueSatMapEncoding` (`0xC7A3`) held an unknown encoding code.
    InvalidHueSatMapEncoding,
    /// `ProfileLookTableDims` (`0xC725`) had invalid count or out-of-range dimensions.
    MalformedLookTableDims,
    /// `ProfileLookTableData` (`0xC726`) was truncated, oversized, non-finite, or mismatched dims.
    MalformedLookTableData,
    /// `ProfileLookTableEncoding` (`0xC7A4`) held an unknown encoding code.
    InvalidLookTableEncoding,
    /// `ProfileToneCurve` (`0xC6FC`) was truncated, odd-length, oversized, non-finite, or unsorted.
    MalformedProfileToneCurve,
}

/// Parsed DNG 1.4/1.7 camera profile tables (`ProfileHueSatMap`, `ProfileLookTable`, `ProfileToneCurve`).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct DngProfileTables {
    /// First illuminant `ProfileHueSatMapData1` (`0xC6FA`).
    pub hue_sat_map_1: Option<DngHueSatMap>,
    /// Optional second illuminant `ProfileHueSatMapData2` (`0xC6FB`).
    pub hue_sat_map_2: Option<DngHueSatMap>,
    /// Optional creative `ProfileLookTableData` (`0xC726`).
    pub look_table: Option<DngHueSatMap>,
    /// Optional `ProfileToneCurve` (`0xC6FC`) monotone cubic Hermite spline.
    pub tone_curve: Option<DngProfileToneCurve>,
    /// Non-fatal diagnostics recorded for any malformed/truncated profile tags skipped during parsing.
    pub warnings: Vec<DngProfileTableWarning>,
}

impl DngProfileTables {
    /// Returns `true` when no profile maps, look tables, or tone curves are populated.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.hue_sat_map_1.is_none()
            && self.hue_sat_map_2.is_none()
            && self.look_table.is_none()
            && self.tone_curve.is_none()
    }

    /// Returns `true` when at least one `ProPhoto` HSV color table (`HueSatMap` or `LookTable`) is present.
    #[must_use]
    pub const fn has_color_tables(&self) -> bool {
        self.hue_sat_map_1.is_some() || self.hue_sat_map_2.is_some() || self.look_table.is_some()
    }

    /// Computes the interpolation weight for `hue_sat_map_1` (`1.0` = illuminant 1, `0.0` = illuminant 2),
    /// matching [`crate::solve_dng_color_calibration`]'s warmer-first illuminant canonicalization.
    #[must_use]
    pub fn hue_sat_map_weight_1(cal: &DngColorCalibration, input: &DngCalibrationInput) -> f32 {
        let g = cal.mired_weight_g.clamp(0.0, 1.0);
        let is_dual = (input.color_matrix_1.is_some() && input.color_matrix_2.is_some())
            || (input.forward_matrix_1.is_some() && input.forward_matrix_2.is_some())
            || (input.camera_calib_1.is_some() && input.camera_calib_2.is_some());
        if !is_dual {
            return g;
        }
        let illum1 = input.calib_illum_1.unwrap_or(crate::ILLUMINANT_STD_A);
        let illum2 = input.calib_illum_2.unwrap_or(crate::ILLUMINANT_D65);
        if illuminant_cct_kelvin(illum1) > illuminant_cct_kelvin(illum2) {
            1.0 - g
        } else {
            g
        }
    }

    /// Resolves the active `ProfileHueSatMap` by interpolating `hue_sat_map_1` and `hue_sat_map_2`
    /// using `weight_1` (`1.0` = `hue_sat_map_1`, `0.0` = `hue_sat_map_2`).
    #[must_use]
    pub fn resolve_hue_sat_map(&self, weight_1: f32) -> Option<Cow<'_, DngHueSatMap>> {
        match (&self.hue_sat_map_1, &self.hue_sat_map_2) {
            (Some(m1), Some(m2)) => DngHueSatMap::interpolate(m1, m2, weight_1)
                .map(Cow::Owned)
                .or(Some(Cow::Borrowed(m1))),
            (Some(m1), None) => Some(Cow::Borrowed(m1)),
            (None, Some(m2)) => Some(Cow::Borrowed(m2)),
            (None, None) => None,
        }
    }
}

fn parse_dims_entry(
    bytes: &[u8],
    order: SampleByteOrder,
    entry: &RawIfdEntry,
) -> Option<DngHueSatMapDims> {
    let n = usize::try_from(entry.count).ok()?;
    if n < TRIPLE_COMPONENTS {
        return None;
    }
    let v = read_uint_vec(bytes, order, entry.pos, entry.ft, TRIPLE_COMPONENTS)?;
    let dims = DngHueSatMapDims {
        hue_divisions: v[0],
        sat_divisions: v[1],
        val_divisions: v[2],
    };
    dims.validated_entry_count()?;
    Some(dims)
}

fn parse_hsv_table_entry(
    bytes: &[u8],
    order: SampleByteOrder,
    entry: &RawIfdEntry,
    dims: DngHueSatMapDims,
    encoding: DngProfileTableEncoding,
) -> Option<DngHueSatMap> {
    if entry.ft != TIFF_TYPE_FLOAT {
        return None;
    }
    let expected = dims
        .validated_entry_count()?
        .checked_mul(TRIPLE_COMPONENTS)?;
    let count = usize::try_from(entry.count).ok()?;
    if count != expected {
        return None;
    }
    let floats = read_f32_vec_bounded(bytes, order, entry.pos, entry.ft, count, expected)?;
    DngHueSatMap::from_flat_floats(dims, encoding, &floats)
}

pub(crate) fn parse_profile_tables_from_ifd_entries(
    bytes: &[u8],
    order: SampleByteOrder,
    entries: &[RawIfdEntry],
    dst: &mut DngProfileTables,
) {
    let mut hs_dims: Option<DngHueSatMapDims> = None;
    let mut hs_enc = DngProfileTableEncoding::Linear;
    let mut hs_data_1: Option<&RawIfdEntry> = None;
    let mut hs_data_2: Option<&RawIfdEntry> = None;

    let mut look_dims: Option<DngHueSatMapDims> = None;
    let mut look_enc = DngProfileTableEncoding::Linear;
    let mut look_data: Option<&RawIfdEntry> = None;

    for e in entries {
        match e.tag {
            TAG_PROFILE_HUE_SAT_MAP_DIMS => {
                if let Some(d) = parse_dims_entry(bytes, order, e) {
                    hs_dims = Some(d);
                } else {
                    dst.warnings
                        .push(DngProfileTableWarning::MalformedHueSatMapDims);
                }
            }
            TAG_PROFILE_HUE_SAT_MAP_ENCODING => {
                let parsed = usize::try_from(e.count)
                    .ok()
                    .and_then(|n| read_first_uint(bytes, order, e.pos, e.ft, n))
                    .and_then(DngProfileTableEncoding::from_tag_value);
                if let Some(enc) = parsed {
                    hs_enc = enc;
                } else {
                    dst.warnings
                        .push(DngProfileTableWarning::InvalidHueSatMapEncoding);
                }
            }
            TAG_PROFILE_HUE_SAT_MAP_DATA_1 => hs_data_1 = Some(e),
            TAG_PROFILE_HUE_SAT_MAP_DATA_2 => hs_data_2 = Some(e),
            TAG_PROFILE_LOOK_TABLE_DIMS => {
                if let Some(d) = parse_dims_entry(bytes, order, e) {
                    look_dims = Some(d);
                } else {
                    dst.warnings
                        .push(DngProfileTableWarning::MalformedLookTableDims);
                }
            }
            TAG_PROFILE_LOOK_TABLE_ENCODING => {
                let parsed = usize::try_from(e.count)
                    .ok()
                    .and_then(|n| read_first_uint(bytes, order, e.pos, e.ft, n))
                    .and_then(DngProfileTableEncoding::from_tag_value);
                if let Some(enc) = parsed {
                    look_enc = enc;
                } else {
                    dst.warnings
                        .push(DngProfileTableWarning::InvalidLookTableEncoding);
                }
            }
            TAG_PROFILE_LOOK_TABLE_DATA => look_data = Some(e),
            TAG_PROFILE_TONE_CURVE => parse_tone_curve_entry(bytes, order, e, dst),
            _ => {}
        }
    }

    if let Some(entry) = hs_data_1 {
        if let Some(dims) = hs_dims
            && let Some(map) = parse_hsv_table_entry(bytes, order, entry, dims, hs_enc)
        {
            dst.hue_sat_map_1 = Some(map);
        } else {
            dst.warnings
                .push(DngProfileTableWarning::MalformedHueSatMapData1);
        }
    }
    if let Some(entry) = hs_data_2 {
        if let Some(dims) = hs_dims
            && let Some(map) = parse_hsv_table_entry(bytes, order, entry, dims, hs_enc)
        {
            dst.hue_sat_map_2 = Some(map);
        } else {
            dst.warnings
                .push(DngProfileTableWarning::MalformedHueSatMapData2);
        }
    }
    if let Some(entry) = look_data {
        if let Some(dims) = look_dims
            && let Some(map) = parse_hsv_table_entry(bytes, order, entry, dims, look_enc)
        {
            dst.look_table = Some(map);
        } else {
            dst.warnings
                .push(DngProfileTableWarning::MalformedLookTableData);
        }
    }
}

fn parse_tone_curve_entry(
    bytes: &[u8],
    order: SampleByteOrder,
    entry: &RawIfdEntry,
    dst: &mut DngProfileTables,
) {
    let max_floats = MAX_PROFILE_TONE_CURVE_POINTS * CURVE_PAIR_COMPONENTS;
    let parsed = (entry.ft == TIFF_TYPE_FLOAT)
        .then(|| usize::try_from(entry.count).ok())
        .flatten()
        .and_then(|n| read_f32_vec_bounded(bytes, order, entry.pos, entry.ft, n, max_floats))
        .and_then(|v| DngProfileToneCurve::from_flat_floats(&v));
    if let Some(curve) = parsed {
        dst.tone_curve = Some(curve);
    } else {
        dst.warnings
            .push(DngProfileTableWarning::MalformedProfileToneCurve);
    }
}
