//! Full ICC v2/v4 color management (`moxcms`) for accurate import of `Adobe RGB (1998)`,
//! `ProPhoto / ROMM RGB`, `ITU-R BT.2020`, theatrical `DCI-P3`, `Display P3`, and arbitrary RGB
//! ICC profiles (both matrix-shaper and `A2B`/`mAB` 3D LUT profiles), plus linear-light alpha
//! compositing and `sRGB -> Display P3` accent helpers.

#![forbid(unsafe_code)]

use std::sync::OnceLock;

use moxcms::{
    ColorProfile, DataColorSpace, Layout, RenderingIntent, ToneReprCurve, TransferCharacteristics,
    TransformOptions,
};
use serde::{Deserialize, Serialize};
use wide::f32x8;

use crate::{
    PhotoEncodeError,
    icc::{
        REC2020_TO_DISPLAY_P3, SRGB_TO_REC2020, extract_jpeg_icc_profile, extract_png_icc_profile,
        extract_webp_icc_profile, iec_61966_2_1_eotf, iec_61966_2_1_oetf, srgb_u8_to_linear_lut,
    },
    icc_builder::ICC_REC2020_D50_COLORANTS,
};

const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const TIFF_LE_MAGIC: [u8; 4] = [b'I', b'I', 0x2A, 0x00];
const TIFF_BE_MAGIC: [u8; 4] = [b'M', b'M', 0x00, 0x2A];
const TIFF_TAG_ICC_PROFILE: u16 = 0x8773;
const TIFF_IFD_ENTRY_LEN: usize = 12;
const MAX_TIFF_ICC_BYTES: usize = 4 * 1024 * 1024;
const XYZ_PRIMARY_TOL: f32 = 0.020;
const D63_WHITE_TOL: f32 = 0.022;
const DCI_GAMMA_MIN: f32 = 2.50;
const DCI_GAMMA_MAX: f32 = 2.70;
const MAX_HDR_ICC_LINEAR: f32 = 64.0;
const U8_SCALE: f32 = 255.0;
const U8_INV: f32 = 1.0 / 255.0;
const U16_INV: f32 = 1.0 / 65_535.0;

/// D50-adapted `[rXYZ, gXYZ, bXYZ]` matrices for canonical standard RGB spaces.
const SRGB_D50_COLS: [[f32; 3]; 3] = [
    [0.436_07, 0.222_50, 0.013_93],
    [0.385_08, 0.716_87, 0.097_10],
    [0.143_08, 0.060_61, 0.714_17],
];
const DISPLAY_P3_D50_COLS: [[f32; 3]; 3] = [
    [0.515_12, 0.241_20, -0.001_05],
    [0.291_98, 0.692_25, 0.041_89],
    [0.157_10, 0.066_57, 0.784_07],
];
const DCI_P3_D50_COLS: [[f32; 3]; 3] = [
    [0.486_15, 0.226_68, -0.000_80],
    [0.323_85, 0.710_32, 0.043_23],
    [0.154_20, 0.062_99, 0.782_47],
];
const ADOBE_RGB_D50_COLS: [[f32; 3]; 3] = [
    [0.609_74, 0.311_11, 0.019_47],
    [0.205_28, 0.625_67, 0.060_87],
    [0.149_19, 0.063_22, 0.744_57],
];
const PROPHOTO_D50_COLS: [[f32; 3]; 3] = [
    [0.797_67, 0.288_04, 0.000_00],
    [0.135_19, 0.711_88, 0.000_00],
    [0.031_34, 0.000_09, 0.824_91],
];
const REC2020_D50_COLS: [[f32; 3]; 3] = [
    [0.673_45, 0.279_03, -0.001_93],
    [0.165_66, 0.675_34, 0.029_98],
    [0.125_10, 0.045_63, 0.797_16],
];
/// Theatrical SMPTE RP 431-2 DCI white point `(x = 0.314, y = 0.351)` normalized to `Y = 1.0`.
const DCI_THEATER_WHITE_XYZ: [f32; 3] = [0.894_59, 1.000_00, 0.954_42];

/// Canonical RGB color space identified from an embedded ICC v2/v4 profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DetectedIccColorSpace {
    /// IEC 61966-2-1 `sRGB` / Rec.709 (`D65`).
    Srgb,
    /// Apple / W3C `Display P3` (`SMPTE EG 432-1`, `D65` white point).
    DisplayP3,
    /// Theatrical `DCI-P3` (`SMPTE RP 431-2`, `D63` `(0.314, 0.351)` white or `2.6` gamma).
    DciP3,
    /// `Adobe RGB (1998)` / `ClayRGB` (`D65`, `~2.199` gamma).
    AdobeRgb1998,
    /// `ProPhoto RGB` / ISO 22028-2 `ROMM RGB` (`D50`, `1.8` piecewise gamma).
    ProPhotoRgb,
    /// ITU-R `BT.2020` / `BT.2100` wide gamut (`D65`).
    Rec2020,
    /// Any other valid RGB ICC v2/v4 profile (custom camera/scanner/print/LUT profile).
    OtherRgb,
}

impl DetectedIccColorSpace {
    /// Returns `true` when this profile covers primaries wider than (or distinct from) `sRGB`.
    #[must_use]
    pub const fn is_wide_gamut(self) -> bool {
        !matches!(self, Self::Srgb)
    }
}

fn srgb_profile() -> &'static ColorProfile {
    static PROFILE: OnceLock<ColorProfile> = OnceLock::new();
    PROFILE.get_or_init(ColorProfile::new_srgb)
}

fn display_p3_profile() -> &'static ColorProfile {
    static PROFILE: OnceLock<ColorProfile> = OnceLock::new();
    PROFILE.get_or_init(ColorProfile::new_display_p3)
}

fn linear_rec2020_profile() -> &'static ColorProfile {
    static PROFILE: OnceLock<ColorProfile> = OnceLock::new();
    PROFILE.get_or_init(|| {
        let mut p = ColorProfile::new_bt2020();
        // ICC `curv` with 0 entries is the exact identity (linear `y = x`) transfer function.
        let linear = ToneReprCurve::Lut(Vec::new());
        p.red_trc = Some(linear.clone());
        p.green_trc = Some(linear.clone());
        p.blue_trc = Some(linear);
        p.cicp = None;
        p
    })
}

fn cmm_options() -> TransformOptions {
    TransformOptions {
        rendering_intent: RenderingIntent::RelativeColorimetric,
        allow_use_cicp_transfer: true,
        ..TransformOptions::default()
    }
}

fn cols_match(got: [[f32; 3]; 3], exp: &[[f32; 3]; 3], tol: f32) -> bool {
    (0..3).all(|c| (0..3).all(|r| (got[c][r] - exp[c][r]).abs() <= tol))
}

fn extract_raw_rtrc_gamma(icc: &[u8]) -> Option<f32> {
    let tag = crate::icc::find_icc_tag(icc, *b"rTRC")?;
    if tag.len() >= 12 && &tag[..4] == b"curv" {
        let count = crate::icc::read_be_u32(tag, 8)?;
        if count == 0 {
            return Some(1.0);
        }
        if count == 1 && tag.len() >= 14 {
            let g = f32::from(u16::from_be_bytes([tag[12], tag[13]])) / 256.0;
            return g.is_finite().then_some(g);
        }
    }
    if tag.len() >= 16 && &tag[..4] == b"para" {
        let g_fixed = crate::icc::read_be_u32(tag, 12)?.cast_signed();
        #[expect(clippy::cast_precision_loss, reason = "s15Fixed16 fits f32")]
        let g = (g_fixed as f32) / 65_536.0;
        let func_type = u16::from_be_bytes([tag[8], tag[9]]);
        if func_type == 0 && g.is_finite() {
            return Some(g);
        }
    }
    None
}

fn is_dci_white_point(icc: &[u8]) -> bool {
    let Some(wt) = crate::icc::find_icc_tag(icc, *b"wtpt").and_then(crate::icc::parse_xyz) else {
        return false;
    };
    (0..3).all(|i| (wt[i] - DCI_THEATER_WHITE_XYZ[i]).abs() <= D63_WHITE_TOL)
}

fn normalize_desc(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if matches!(ch, ' ' | '-' | '_' | '.') && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim().to_owned()
}

/// Parses and classifies a raw ICC v2/v4 RGB profile (`sRGB`, `Display P3`, `DCI-P3`,
/// `Adobe RGB (1998)`, `ProPhoto/ROMM RGB`, `Rec.2020`, or `OtherRgb`).
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Icc`] if `icc_bytes` is malformed or is not an RGB color profile.
pub fn classify_icc_color_space(
    icc_bytes: &[u8],
    container_profile_name: Option<&str>,
) -> Result<DetectedIccColorSpace, PhotoEncodeError> {
    let profile = ColorProfile::new_from_slice(icc_bytes)
        .map_err(|e| PhotoEncodeError::Icc(format!("ICC profile parse failed: {e}")))?;
    if profile.color_space != DataColorSpace::Rgb {
        return Err(PhotoEncodeError::Icc(format!(
            "unsupported non-RGB ICC profile color space: {:?}",
            profile.color_space
        )));
    }
    Ok(classify_parsed_profile(
        &profile,
        icc_bytes,
        container_profile_name,
    ))
}

fn classify_parsed_profile(
    _profile: &ColorProfile,
    icc_bytes: &[u8],
    container_profile_name: Option<&str>,
) -> DetectedIccColorSpace {
    let desc = crate::icc::find_icc_tag(icc_bytes, *b"desc")
        .and_then(crate::icc::parse_desc)
        .or_else(|| container_profile_name.map(str::to_owned))
        .map(|s| normalize_desc(&s))
        .unwrap_or_default();
    let gamma = extract_raw_rtrc_gamma(icc_bytes);
    let dci_gamma = gamma.is_some_and(|g| (DCI_GAMMA_MIN..=DCI_GAMMA_MAX).contains(&g));
    let dci_desc = desc.contains("dci p3")
        || desc.contains("dcip3")
        || desc.contains("smpte rp 431")
        || desc.contains("p3 dci");

    let xyz_cols = (|| -> Option<[[f32; 3]; 3]> {
        Some([
            crate::icc::parse_xyz(crate::icc::find_icc_tag(icc_bytes, *b"rXYZ")?)?,
            crate::icc::parse_xyz(crate::icc::find_icc_tag(icc_bytes, *b"gXYZ")?)?,
            crate::icc::parse_xyz(crate::icc::find_icc_tag(icc_bytes, *b"bXYZ")?)?,
        ])
    })();

    if let Some(cols) = xyz_cols {
        if cols_match(cols, &PROPHOTO_D50_COLS, XYZ_PRIMARY_TOL) {
            return DetectedIccColorSpace::ProPhotoRgb;
        }
        if cols_match(cols, &REC2020_D50_COLS, XYZ_PRIMARY_TOL) {
            return DetectedIccColorSpace::Rec2020;
        }
        if cols_match(cols, &ADOBE_RGB_D50_COLS, XYZ_PRIMARY_TOL) {
            return DetectedIccColorSpace::AdobeRgb1998;
        }
        if cols_match(cols, &DCI_P3_D50_COLS, XYZ_PRIMARY_TOL) {
            return DetectedIccColorSpace::DciP3;
        }
        if cols_match(cols, &DISPLAY_P3_D50_COLS, XYZ_PRIMARY_TOL) {
            if dci_desc || dci_gamma || is_dci_white_point(icc_bytes) {
                return DetectedIccColorSpace::DciP3;
            }
            return DetectedIccColorSpace::DisplayP3;
        }
        if cols_match(cols, &SRGB_D50_COLS, XYZ_PRIMARY_TOL) {
            let linear_or_custom = gamma.is_some_and(|g| (g - 2.2).abs() > 0.25);
            return if linear_or_custom {
                DetectedIccColorSpace::OtherRgb
            } else {
                DetectedIccColorSpace::Srgb
            };
        }
    }

    if desc.contains("prophoto") || desc.contains("romm rgb") {
        return DetectedIccColorSpace::ProPhotoRgb;
    }
    if desc.contains("2020") || desc.contains("2100") {
        return DetectedIccColorSpace::Rec2020;
    }
    if desc.contains("adobe rgb") || desc.contains("clayrgb") || desc.contains("oprgb") {
        return DetectedIccColorSpace::AdobeRgb1998;
    }
    if dci_desc {
        return DetectedIccColorSpace::DciP3;
    }
    if desc.contains("display p3")
        || desc.contains("displayp3")
        || desc.contains("apple wide color")
        || desc.contains("p3 d65")
    {
        return DetectedIccColorSpace::DisplayP3;
    }
    DetectedIccColorSpace::OtherRgb
}

fn parse_rgb_profile(
    icc_bytes: &[u8],
) -> Result<(ColorProfile, DetectedIccColorSpace), PhotoEncodeError> {
    let mut profile = ColorProfile::new_from_slice(icc_bytes)
        .map_err(|e| PhotoEncodeError::Icc(format!("ICC profile parse failed: {e}")))?;
    if profile.color_space != DataColorSpace::Rgb {
        return Err(PhotoEncodeError::Icc(format!(
            "unsupported non-RGB ICC color space: {:?}",
            profile.color_space
        )));
    }
    let space = classify_parsed_profile(&profile, icc_bytes, None);
    let has_a2b_lut = profile.lut_a_to_b_perceptual.is_some()
        || profile.lut_a_to_b_colorimetric.is_some()
        || profile.lut_a_to_b_saturation.is_some();
    if !has_a2b_lut
        && (profile.red_trc.is_none() || profile.green_trc.is_none() || profile.blue_trc.is_none())
    {
        let fallback_trc = srgb_profile().red_trc.clone();
        if profile.red_trc.is_none() {
            profile.red_trc.clone_from(&fallback_trc);
        }
        if profile.green_trc.is_none() {
            profile.green_trc.clone_from(&fallback_trc);
        }
        if profile.blue_trc.is_none() {
            profile.blue_trc = fallback_trc;
        }
    }
    Ok((profile, space))
}

/// Extracts an embedded ICC profile (`0x8773` `InterColorProfile`) from a Little- or Big-Endian TIFF.
#[must_use]
pub fn extract_tiff_icc_profile(tiff_bytes: &[u8]) -> Option<Vec<u8>> {
    if tiff_bytes.len() < 8 {
        return None;
    }
    let le = if tiff_bytes[..4] == TIFF_LE_MAGIC {
        true
    } else if tiff_bytes[..4] == TIFF_BE_MAGIC {
        false
    } else {
        return None;
    };
    let r16 = |o: usize| -> Option<u16> {
        let b = tiff_bytes.get(o..o + 2)?;
        Some(if le {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    };
    let r32 = |o: usize| -> Option<u32> {
        let b = tiff_bytes.get(o..o + 4)?;
        Some(if le {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        })
    };
    let ifd0 = r32(4)? as usize;
    let count = usize::from(r16(ifd0)?).min(512);
    for i in 0..count {
        let e = ifd0.checked_add(2)?.checked_add(i * TIFF_IFD_ENTRY_LEN)?;
        if e + TIFF_IFD_ENTRY_LEN > tiff_bytes.len() {
            break;
        }
        if r16(e)? == TIFF_TAG_ICC_PROFILE {
            let len = r32(e + 4)? as usize;
            if len == 0 || len > MAX_TIFF_ICC_BYTES {
                return None;
            }
            let off = if len <= 4 {
                e + 8
            } else {
                r32(e + 8)? as usize
            };
            return tiff_bytes
                .get(off..off.checked_add(len)?)
                .map(<[u8]>::to_vec);
        }
    }
    None
}

/// Extracts raw ICC profile bytes from a JPEG (`APP2`), PNG (`iCCP`), WebP (`ICCP`), TIFF (`0x8773`),
/// or raw `acsp` ICC byte buffer.
#[must_use]
pub fn extract_container_icc_profile(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        return extract_jpeg_icc_profile(bytes);
    }
    if bytes.starts_with(&PNG_MAGIC) {
        return extract_png_icc_profile(bytes).map(|(_, icc)| icc);
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return extract_webp_icc_profile(bytes);
    }
    if bytes.len() >= 8 && (bytes[..4] == TIFF_LE_MAGIC || bytes[..4] == TIFF_BE_MAGIC) {
        return extract_tiff_icc_profile(bytes);
    }
    if bytes.len() >= 132 && bytes.get(36..40) == Some(b"acsp".as_slice()) {
        return Some(bytes.to_vec());
    }
    None
}

/// Transforms packed 8-bit `RGB8` pixels described by an ICC v2/v4 profile directly into
/// scene/working `Linear Rec.2020 (D65)` via `moxcms`.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Icc`] if `rgb8.len()` is not a multiple of 3, `icc_bytes` is
/// invalid/non-RGB, or the ICC transform fails.
pub fn transform_icc_rgb8_to_linear_rec2020(
    rgb8: &[u8],
    icc_bytes: &[u8],
) -> Result<(Vec<[f32; 3]>, DetectedIccColorSpace), PhotoEncodeError> {
    if !rgb8.len().is_multiple_of(3) {
        return Err(PhotoEncodeError::Icc(
            "RGB8 slice length is not a multiple of 3".to_owned(),
        ));
    }
    let src_f32: Vec<f32> = rgb8.iter().map(|&b| f32::from(b) * U8_INV).collect();
    transform_icc_rgb_f32_to_linear_rec2020(&src_f32, icc_bytes)
}

/// Transforms packed 16-bit `RGB16` pixels described by an ICC v2/v4 profile directly into
/// full-precision `Linear Rec.2020 (D65)` via `moxcms` with zero 8-bit quantization.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Icc`] if `rgb16.len()` is not a multiple of 3, `icc_bytes` is
/// invalid/non-RGB, or the ICC transform fails.
pub fn transform_icc_rgb16_to_linear_rec2020(
    rgb16: &[u16],
    icc_bytes: &[u8],
) -> Result<(Vec<[f32; 3]>, DetectedIccColorSpace), PhotoEncodeError> {
    if !rgb16.len().is_multiple_of(3) {
        return Err(PhotoEncodeError::Icc(
            "RGB16 slice length is not a multiple of 3".to_owned(),
        ));
    }
    let src_f32: Vec<f32> = rgb16.iter().map(|&v| f32::from(v) * U16_INV).collect();
    transform_icc_rgb_f32_to_linear_rec2020(&src_f32, icc_bytes)
}

const LINEAR_GAMMA_TOL: f32 = 1.0e-3;
const CURV_U8FIXED8_ONE: u16 = 256;
const IDENTITY_MAT_TOL: f64 = 5.0e-4;
const LINEAR_SIMD_LANES: usize = 8;

fn is_linear_identity_trc(trc: Option<&ToneReprCurve>) -> bool {
    match trc {
        Some(ToneReprCurve::Lut(lut)) => {
            lut.is_empty() || (lut.len() == 1 && lut[0] == CURV_U8FIXED8_ONE)
        }
        Some(ToneReprCurve::Parametric(params)) => {
            params.len() == 1 && (params[0] - 1.0).abs() <= LINEAR_GAMMA_TOL
        }
        None => false,
    }
}

fn invert_3x3_f64(m: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let [m00, m01, m02] = m[0];
    let [m10, m11, m12] = m[1];
    let [m20, m21, m22] = m[2];
    let det = m00 * (m11 * m22 - m12 * m21) - m01 * (m10 * m22 - m12 * m20)
        + m02 * (m10 * m21 - m11 * m20);
    if !det.is_finite() || det.abs() < 1.0e-12 {
        return None;
    }
    let inv = 1.0 / det;
    Some([
        [
            (m11 * m22 - m12 * m21) * inv,
            (m02 * m21 - m01 * m22) * inv,
            (m01 * m12 - m02 * m11) * inv,
        ],
        [
            (m12 * m20 - m10 * m22) * inv,
            (m00 * m22 - m02 * m20) * inv,
            (m02 * m10 - m00 * m12) * inv,
        ],
        [
            (m10 * m21 - m11 * m20) * inv,
            (m01 * m20 - m00 * m21) * inv,
            (m00 * m11 - m01 * m10) * inv,
        ],
    ])
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "normalized 3x3 color matrix entries fit losslessly in f32"
)]
fn linear_profile_to_rec2020_matrix(profile: &ColorProfile) -> Option<[[f32; 3]; 3]> {
    let has_a2b = profile.lut_a_to_b_perceptual.is_some()
        || profile.lut_a_to_b_colorimetric.is_some()
        || profile.lut_a_to_b_saturation.is_some();
    let has_non_linear_cicp = profile
        .cicp
        .as_ref()
        .is_some_and(|cicp| cicp.transfer_characteristics != TransferCharacteristics::Linear);
    if has_a2b
        || has_non_linear_cicp
        || !is_linear_identity_trc(profile.red_trc.as_ref())
        || !is_linear_identity_trc(profile.green_trc.as_ref())
        || !is_linear_identity_trc(profile.blue_trc.as_ref())
    {
        return None;
    }
    let rec2020_d50 = [
        [
            f64::from(ICC_REC2020_D50_COLORANTS[0][0]),
            f64::from(ICC_REC2020_D50_COLORANTS[1][0]),
            f64::from(ICC_REC2020_D50_COLORANTS[2][0]),
        ],
        [
            f64::from(ICC_REC2020_D50_COLORANTS[0][1]),
            f64::from(ICC_REC2020_D50_COLORANTS[1][1]),
            f64::from(ICC_REC2020_D50_COLORANTS[2][1]),
        ],
        [
            f64::from(ICC_REC2020_D50_COLORANTS[0][2]),
            f64::from(ICC_REC2020_D50_COLORANTS[1][2]),
            f64::from(ICC_REC2020_D50_COLORANTS[2][2]),
        ],
    ];
    let inv_rec2020 = invert_3x3_f64(rec2020_d50)?;
    let (rc, gc, bc) = (
        profile.red_colorant,
        profile.green_colorant,
        profile.blue_colorant,
    );
    let src = [[rc.x, gc.x, bc.x], [rc.y, gc.y, bc.y], [rc.z, gc.z, bc.z]];
    if src
        .iter()
        .flatten()
        .all(|v| !v.is_finite() || v.abs() < 1.0e-9)
    {
        return None;
    }
    let mut prod = [[0.0_f64; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            prod[r][c] = inv_rec2020[r][0] * src[0][c]
                + inv_rec2020[r][1] * src[1][c]
                + inv_rec2020[r][2] * src[2][c];
        }
    }
    let is_identity = (0..3).all(|r| {
        (0..3).all(|c| {
            let target = if r == c { 1.0 } else { 0.0 };
            (prod[r][c] - target).abs() <= IDENTITY_MAT_TOL
        })
    });
    if is_identity {
        return Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
    }
    Some(prod.map(|row| row.map(|v| v as f32)))
}

fn transform_linear_hdr_f32_simd(rgb_f32: &[f32], mat: &[[f32; 3]; 3]) -> Vec<[f32; 3]> {
    let src = rgb_f32.as_chunks::<3>().0;
    let mut out = vec![[0.0_f32; 3]; src.len()];
    let (sb, sr) = src.as_chunks::<LINEAR_SIMD_LANES>();
    let (db, dr) = out.as_chunks_mut::<LINEAR_SIMD_LANES>();
    let clean = |v: f32| {
        if v.is_finite() {
            v.clamp(0.0, MAX_HDR_ICC_LINEAR)
        } else {
            0.0
        }
    };
    for (d, s) in db.iter_mut().zip(sb) {
        let r = f32x8::from(s.map(|p| if p[0].is_finite() { p[0] } else { 0.0 }));
        let g = f32x8::from(s.map(|p| if p[1].is_finite() { p[1] } else { 0.0 }));
        let b = f32x8::from(s.map(|p| if p[2].is_finite() { p[2] } else { 0.0 }));
        let or = (f32x8::splat(mat[0][0]) * r
            + f32x8::splat(mat[0][1]) * g
            + f32x8::splat(mat[0][2]) * b)
            .to_array();
        let og = (f32x8::splat(mat[1][0]) * r
            + f32x8::splat(mat[1][1]) * g
            + f32x8::splat(mat[1][2]) * b)
            .to_array();
        let ob = (f32x8::splat(mat[2][0]) * r
            + f32x8::splat(mat[2][1]) * g
            + f32x8::splat(mat[2][2]) * b)
            .to_array();
        *d = std::array::from_fn(|l| [clean(or[l]), clean(og[l]), clean(ob[l])]);
    }
    for (d, &s) in dr.iter_mut().zip(sr) {
        let [r, g, b] = s.map(|v| if v.is_finite() { v } else { 0.0 });
        *d = [
            clean(mat[0][0] * r + mat[0][1] * g + mat[0][2] * b),
            clean(mat[1][0] * r + mat[1][1] * g + mat[1][2] * b),
            clean(mat[2][0] * r + mat[2][1] * g + mat[2][2] * b),
        ];
    }
    out
}

/// Transforms packed `f32` `RGB` samples (including unbounded HDR `[0.0..=64.0]` linear profiles)
/// described by an ICC v2/v4 profile directly into `Linear Rec.2020 (D65)` via `moxcms` (and
/// unclipped `wide::f32x8` matrix math for linear-TRC HDR matrix-shaper profiles).
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Icc`] if `rgb_f32.len()` is not a multiple of 3, `icc_bytes` is
/// invalid/non-RGB, or the ICC transform fails.
pub fn transform_icc_rgb_f32_to_linear_rec2020(
    rgb_f32: &[f32],
    icc_bytes: &[u8],
) -> Result<(Vec<[f32; 3]>, DetectedIccColorSpace), PhotoEncodeError> {
    if !rgb_f32.len().is_multiple_of(3) {
        return Err(PhotoEncodeError::Icc(
            "RGB f32 slice length is not a multiple of 3".to_owned(),
        ));
    }
    let (src_profile, space) = parse_rgb_profile(icc_bytes)?;
    let px_count = rgb_f32.len() / 3;
    if px_count == 0 {
        return Ok((Vec::new(), space));
    }
    if let Some(mat) = linear_profile_to_rec2020_matrix(&src_profile) {
        return Ok((transform_linear_hdr_f32_simd(rgb_f32, &mat), space));
    }
    let xform = src_profile
        .create_transform_f32(
            Layout::Rgb,
            linear_rec2020_profile(),
            Layout::Rgb,
            cmm_options(),
        )
        .map_err(|e| {
            PhotoEncodeError::Icc(format!("ICC->Rec.2020 f32 transform build failed: {e}"))
        })?;
    let mut dst_flat = vec![0.0_f32; rgb_f32.len()];
    xform
        .transform(rgb_f32, &mut dst_flat)
        .map_err(|e| PhotoEncodeError::Icc(format!("ICC->Rec.2020 f32 transform failed: {e}")))?;
    let mut out = Vec::with_capacity(px_count);
    for &[r, g, b] in dst_flat.as_chunks::<3>().0 {
        let clean = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, MAX_HDR_ICC_LINEAR)
            } else {
                0.0
            }
        };
        out.push([clean(r), clean(g), clean(b)]);
    }
    Ok((out, space))
}

/// Transforms packed 8-bit `RGB8` pixels from any embedded RGB ICC v2/v4 profile into `sRGB` in place.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Icc`] if `rgb8.len()` is not a multiple of 3 or the ICC transform
/// fails.
pub fn transform_icc_rgb8_to_srgb_in_place(
    rgb8: &mut [u8],
    icc_bytes: &[u8],
) -> Result<DetectedIccColorSpace, PhotoEncodeError> {
    transform_icc_rgb8_to_target_in_place(rgb8, icc_bytes, srgb_profile())
}

/// Transforms packed 8-bit `RGB8` pixels from any embedded RGB ICC v2/v4 profile into `Display P3` in place.
///
/// # Errors
///
/// Returns [`PhotoEncodeError::Icc`] if `rgb8.len()` is not a multiple of 3 or the ICC transform
/// fails.
pub fn transform_icc_rgb8_to_display_p3_in_place(
    rgb8: &mut [u8],
    icc_bytes: &[u8],
) -> Result<DetectedIccColorSpace, PhotoEncodeError> {
    transform_icc_rgb8_to_target_in_place(rgb8, icc_bytes, display_p3_profile())
}

fn transform_icc_rgb8_to_target_in_place(
    rgb8: &mut [u8],
    icc_bytes: &[u8],
    dst_profile: &ColorProfile,
) -> Result<DetectedIccColorSpace, PhotoEncodeError> {
    if !rgb8.len().is_multiple_of(3) {
        return Err(PhotoEncodeError::Icc(
            "RGB8 slice length is not a multiple of 3".to_owned(),
        ));
    }
    let (src_profile, space) = parse_rgb_profile(icc_bytes)?;
    if rgb8.is_empty() {
        return Ok(space);
    }
    let xform = src_profile
        .create_transform_8bit(Layout::Rgb, dst_profile, Layout::Rgb, cmm_options())
        .map_err(|e| PhotoEncodeError::Icc(format!("ICC 8-bit transform build failed: {e}")))?;
    let src_copy = rgb8.to_vec();
    xform
        .transform(&src_copy, rgb8)
        .map_err(|e| PhotoEncodeError::Icc(format!("ICC 8-bit transform failed: {e}")))?;
    Ok(space)
}

/// Converts a linear `sRGB (D65)` triplet into linear `Display P3 (D65)` without saturation shift.
#[inline]
#[must_use]
pub fn convert_srgb_linear_to_display_p3_linear(lin_srgb: [f32; 3]) -> [f32; 3] {
    let rec2020: [f32; 3] = std::array::from_fn(|r| {
        SRGB_TO_REC2020[r][0] * lin_srgb[0]
            + SRGB_TO_REC2020[r][1] * lin_srgb[1]
            + SRGB_TO_REC2020[r][2] * lin_srgb[2]
    });
    std::array::from_fn(|r| {
        (REC2020_TO_DISPLAY_P3[r][0] * rec2020[0]
            + REC2020_TO_DISPLAY_P3[r][1] * rec2020[1]
            + REC2020_TO_DISPLAY_P3[r][2] * rec2020[2])
            .clamp(0.0, 1.0)
    })
}

/// Converts a single 8-bit `sRGB` UI/border/imprint color into its colorimetrically matched 8-bit
/// `Display P3` code value so chromatic accents (e.g. DX amber imprints) are never oversaturated.
#[inline]
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] rounded f32 fits strictly in u8"
)]
pub fn convert_srgb_u8_to_display_p3_u8(srgb: [u8; 3]) -> [u8; 3] {
    if srgb[0] == srgb[1] && srgb[1] == srgb[2] {
        // D65 white point and IEC 61966-2-1 TRC are shared between sRGB and Display P3, so
        // exact neutrals are 0-LSB identical.
        return srgb;
    }
    let lin = srgb.map(|c| iec_61966_2_1_eotf(f32::from(c) * U8_INV));
    let p3_lin = convert_srgb_linear_to_display_p3_linear(lin);
    p3_lin.map(|c| {
        (iec_61966_2_1_oetf(c) * U8_SCALE)
            .clamp(0.0, U8_SCALE)
            .round() as u8
    })
}

/// Composites packed 8-bit straight-alpha `RGBA8` pixels over `bg_linear` in linear light (never
/// gamma-encoded space) and returns packed OETF-encoded `RGB8`.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] rounded f32 fits strictly in u8"
)]
pub fn composite_rgba8_straight_in_linear(rgba8: &[u8], bg_linear: [f32; 3]) -> Vec<u8> {
    let lut = srgb_u8_to_linear_lut();
    let bg = bg_linear.map(|c| {
        if c.is_finite() {
            c.clamp(0.0, 1.0)
        } else {
            0.0
        }
    });
    let pixels = rgba8.as_chunks::<4>().0;
    let mut out = Vec::with_capacity(pixels.len() * 3);
    for &[r, g, b, a] in pixels {
        if a == u8::MAX {
            out.extend_from_slice(&[r, g, b]);
        } else if a == 0 {
            let bg_u8 = bg.map(|c| (iec_61966_2_1_oetf(c) * U8_SCALE).round() as u8);
            out.extend_from_slice(&bg_u8);
        } else {
            let alpha = f32::from(a) * U8_INV;
            let inv_a = 1.0 - alpha;
            let comp = [
                lut[usize::from(r)] * alpha + bg[0] * inv_a,
                lut[usize::from(g)] * alpha + bg[1] * inv_a,
                lut[usize::from(b)] * alpha + bg[2] * inv_a,
            ];
            out.extend_from_slice(&comp.map(|c| {
                (iec_61966_2_1_oetf(c) * U8_SCALE)
                    .clamp(0.0, U8_SCALE)
                    .round() as u8
            }));
        }
    }
    out
}
