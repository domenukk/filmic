//! Cross-platform `flashraw 0.7.2` (`MIT OR Apache-2.0`) camera RAW decoder bridge supporting
//! Canon `.CR3` (ISOBMFF `ftypcrx `), compressed Fujifilm `.RAF` (`6×6` X-Trans & Bayer), and
//! Sony, Nikon, OM System, Panasonic, and Leica vendor negatives on both native and `wasm32`,
//! while keeping `crates/dng-io` as the primary DNG 1.4–1.7 decoder.

use dng_io::{RawCfa, RawImage, RawImageData, RawOrientation};
use flashraw::{
    BlackLevel, CfaColor as FlashCfaColor, CfaPattern, ColorMatrices, CorruptionPolicy,
    DecodeOptions, Error as FlashRawError, FlashRaw, Illuminant, Limits,
    Orientation as FlashOrientation, OutputFormat, RawFrame, RawPixelData, Rect, SampleFormat,
    SensorLayout, WhiteLevel,
};

use crate::{
    capture::error::{CaptureError, CaptureErrorKind},
    constants::{CFA_CHANNELS, RGB_CHANNELS},
    pipeline::{
        cfa::{BayerCfa, CfaColor, bayer_cfa_from_rawloader},
        dng_opcode::{DngColorCalibration, is_canon_cr3_container, solve_dng_color_calibration},
    },
};

const U16_MAX_F32: f32 = 65_535.0;
const MATRIX_3X3_LEN: usize = 9;
const MATRIX_NORM_EPSILON: f32 = 1.0e-4;
const ILLUMINANT_DAYLIGHT: Illuminant = Illuminant(1);
const ILLUMINANT_TUNGSTEN: Illuminant = Illuminant(3);
const ILLUMINANT_FINE_WEATHER: Illuminant = Illuminant(9);
const MSG_NO_RECOGNISABLE_HEADER: &str = "no recognisable header";
const MSG_FILE_TOO_SMALL: &str = "file too small";

#[cfg(any(target_os = "android", target_arch = "wasm32"))]
const MAX_VENDOR_RAW_SAMPLES: u64 = 64 * 1024 * 1024;
#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
const MAX_VENDOR_RAW_SAMPLES: u64 = 256 * 1024 * 1024;

const ILLUMINANT_PREFERENCE: [Illuminant; 7] = [
    Illuminant::D65,
    Illuminant::D50,
    ILLUMINANT_DAYLIGHT,
    Illuminant::D55,
    ILLUMINANT_FINE_WEATHER,
    Illuminant::STANDARD_A,
    ILLUMINANT_TUNGSTEN,
];

/// Photometric sensor category reported by `flashraw`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum VendorPhotometricKind {
    /// Single-component color filter array (`2×2` Bayer or `6×6` Fujifilm X-Trans).
    Cfa,
    /// Single-component monochrome sensor (`BlackIsZero`, no color filter array).
    Monochrome,
    /// Multi-component linear RGB (`cpp == 3`, e.g., Canon `sRAW`/`mRAW` or `LinearRaw`).
    LinearRaw,
}

/// Row-major `3×3` `XYZ -> Camera` color matrix.
pub type ColorMatrix3x3 = [[f32; 3]; 3];
/// Dual-illuminant (`StdA`, `D65`) `3×3` `XYZ -> Camera` color matrix pair.
pub type DualIlluminantMatrices = (ColorMatrix3x3, ColorMatrix3x3);

/// Decoded `flashraw` RAW converted into [`RawImage`] plus exact floating-point 4-phase sensor
/// black/white levels and dual-illuminant color matrices.
#[derive(Debug)]
pub struct DecodedVendorRawImage {
    /// Decoded image carrying zero-copy pixel data, active-area crop margins, optical-black
    /// rectangles, white-balance gains, CFA lattice, and XYZ-to-camera matrix.
    pub image: RawImage,
    /// Exact floating-point 4-phase black levels (`[slot(0,0), slot(1,0), slot(0,1), slot(1,1)]`).
    pub phase_blacks_f32: [f32; CFA_CHANNELS],
    /// Exact floating-point 4-phase white levels (`[slot(0,0), slot(1,0), slot(0,1), slot(1,1)]`).
    pub phase_whites_f32: [f32; CFA_CHANNELS],
    /// Sensor photometric category (`Cfa`, `Monochrome`, or `LinearRaw`).
    pub photometric: VendorPhotometricKind,
    /// Embedded DNG-compatible orientation extracted by `flashraw`.
    pub orientation: dng_io::DngOrientation,
    /// Optional (`StdA`, `D65`) `3×3` `XYZ -> Camera` matrix pair when dual matrices are present.
    pub dual_illuminant_matrices: Option<DualIlluminantMatrices>,
}

const fn map_orientation(orient: FlashOrientation) -> (RawOrientation, dng_io::DngOrientation) {
    match orient {
        FlashOrientation::Normal => (RawOrientation::Normal, dng_io::DngOrientation::TopLeft),
        FlashOrientation::FlipH => (
            RawOrientation::HorizontalFlip,
            dng_io::DngOrientation::TopRight,
        ),
        FlashOrientation::Rotate180 => (
            RawOrientation::Rotate180,
            dng_io::DngOrientation::BottomRight,
        ),
        FlashOrientation::FlipV => (
            RawOrientation::VerticalFlip,
            dng_io::DngOrientation::BottomLeft,
        ),
        FlashOrientation::Transpose => (RawOrientation::Transpose, dng_io::DngOrientation::LeftTop),
        FlashOrientation::Rotate90 => (RawOrientation::Rotate90, dng_io::DngOrientation::RightTop),
        FlashOrientation::Transverse => (
            RawOrientation::Transverse,
            dng_io::DngOrientation::RightBottom,
        ),
        FlashOrientation::Rotate270 => (
            RawOrientation::Rotate270,
            dng_io::DngOrientation::LeftBottom,
        ),
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] sensor levels fit losslessly in u16"
)]
fn f32_level_to_u16(v: f32) -> u16 {
    if v.is_finite() {
        // SAFETY-OF-CAST: finite value is rounded and clamped to [0.0, 65535.0] before casting.
        v.round().clamp(0.0, U16_MAX_F32) as u16
    } else {
        0
    }
}

fn u32_level_to_f32(v: u32) -> f32 {
    let clamped = v.min(u32::from(u16::MAX));
    f32::from(u16::try_from(clamped).unwrap_or(u16::MAX))
}

fn phase_slots_to_rgbg_u16(cfa: BayerCfa, phase: [f32; CFA_CHANNELS]) -> [u16; CFA_CHANNELS] {
    let mut r = phase[0];
    let mut g1: Option<f32> = None;
    let mut g2: Option<f32> = None;
    let mut b = phase[0];
    for (slot, color) in cfa.cell().into_iter().enumerate() {
        match color {
            CfaColor::Red => r = phase[slot],
            CfaColor::Blue => b = phase[slot],
            CfaColor::Green => {
                if g1.is_none() {
                    g1 = Some(phase[slot]);
                } else {
                    g2 = Some(phase[slot]);
                }
            }
        }
    }
    let g_first = g1.unwrap_or(phase[1]);
    let g_second = g2.unwrap_or(g_first);
    [
        f32_level_to_u16(r),
        f32_level_to_u16(g_first),
        f32_level_to_u16(b),
        f32_level_to_u16(g_second),
    ]
}

fn cfa_pattern_to_raw_cfa(pattern: CfaPattern) -> RawCfa {
    // `CfaPattern::Display` inserts `/` between rows for patterns larger than 2x2 (e.g. X-Trans),
    // whereas `RawCfa::new` expects a contiguous row-major letter string (4 or 36 chars).
    let name: String = pattern
        .colors()
        .into_iter()
        .map(FlashCfaColor::letter)
        .collect();
    RawCfa::new(&name)
}

fn extract_mat3(flat: &[f32]) -> Option<ColorMatrix3x3> {
    if flat.len() < MATRIX_3X3_LEN || !flat[..MATRIX_3X3_LEN].iter().all(|v| v.is_finite()) {
        return None;
    }
    let m = [
        [flat[0], flat[1], flat[2]],
        [flat[3], flat[4], flat[5]],
        [flat[6], flat[7], flat[8]],
    ];
    let norm: f32 = m.iter().flatten().map(|v| v.abs()).sum();
    (norm > MATRIX_NORM_EPSILON).then_some(m)
}

fn find_illuminant_matrix(matrices: &ColorMatrices, illum: Illuminant) -> Option<ColorMatrix3x3> {
    matrices
        .color
        .iter()
        .find(|m| m.illuminant == illum && usize::from(m.rows) >= RGB_CHANNELS)
        .and_then(|m| extract_mat3(&m.values))
}

fn extract_xyz_to_cam(matrices: &ColorMatrices) -> ([[f32; 3]; 4], Option<DualIlluminantMatrices>) {
    let mut out = [[0.0_f32; 3]; 4];
    let mat_a = find_illuminant_matrix(matrices, Illuminant::STANDARD_A);
    let mat_d65 = find_illuminant_matrix(matrices, Illuminant::D65);
    let dual = mat_a.zip(mat_d65);

    let chosen = ILLUMINANT_PREFERENCE
        .iter()
        .find_map(|&illum| find_illuminant_matrix(matrices, illum))
        .or_else(|| {
            matrices
                .color
                .iter()
                .filter(|m| usize::from(m.rows) >= RGB_CHANNELS)
                .find_map(|m| extract_mat3(&m.values))
        });

    if let Some(m) = chosen {
        out[..RGB_CHANNELS].copy_from_slice(&m);
    }
    (out, dual)
}

fn rect_to_crop_margins(rect: Rect, width: usize, height: usize) -> [usize; CFA_CHANNELS] {
    let (Ok(left), Ok(top), Ok(rw), Ok(rh)) = (
        usize::try_from(rect.x),
        usize::try_from(rect.y),
        usize::try_from(rect.width),
        usize::try_from(rect.height),
    ) else {
        return [0; CFA_CHANNELS];
    };
    if rw == 0 || rh == 0 || left >= width || top >= height {
        return [0; CFA_CHANNELS];
    }
    let end_x = left.saturating_add(rw).min(width);
    let end_y = top.saturating_add(rh).min(height);
    if end_x <= left || end_y <= top {
        return [0; CFA_CHANNELS];
    }
    let right = width.saturating_sub(end_x);
    let bottom = height.saturating_sub(end_y);
    [top, right, bottom, left]
}

fn extract_levels_for_frame(
    black_level: &BlackLevel,
    white_level: &WhiteLevel,
    cfa: &RawCfa,
) -> (
    [f32; CFA_CHANNELS],
    [f32; CFA_CHANNELS],
    [u16; CFA_CHANNELS],
    [u16; CFA_CHANNELS],
) {
    let bayer_opt = match bayer_cfa_from_rawloader(cfa) {
        Ok(bayer) => Some(bayer),
        Err(err) => {
            if cfa.is_valid() {
                log::debug!(
                    "vendor_raw_decode keeping flat channel order for non-Bayer CFA '{}': {err}",
                    cfa.name
                );
            }
            None
        }
    };
    let phase_blacks_f32 = match black_level.values.as_slice() {
        [b0, b1, b2, b3] => [*b0, *b1, *b2, *b3],
        [b0, b1, b2] => [*b0, *b1, *b2, *b1],
        [] => [0.0; CFA_CHANNELS],
        _ => [black_level.mean(); CFA_CHANNELS],
    };
    let phase_whites_f32 = match white_level.values.as_slice() {
        [w0, w1, w2, w3] => [*w0, *w1, *w2, *w3].map(u32_level_to_f32),
        [wr, wg, wb] => {
            let rgb = [*wr, *wg, *wb].map(u32_level_to_f32);
            bayer_opt.map_or([rgb[0], rgb[1], rgb[2], rgb[1]], |bayer| {
                bayer.cell().map(|color| match color {
                    CfaColor::Red => rgb[0],
                    CfaColor::Green => rgb[1],
                    CfaColor::Blue => rgb[2],
                })
            })
        }
        [w0, ..] => [u32_level_to_f32(*w0); CFA_CHANNELS],
        [] => [U16_MAX_F32; CFA_CHANNELS],
    };
    let (blacklevels, whitelevels) = bayer_opt.map_or_else(
        || {
            (
                phase_blacks_f32.map(f32_level_to_u16),
                phase_whites_f32.map(f32_level_to_u16),
            )
        },
        |bayer| {
            (
                phase_slots_to_rgbg_u16(bayer, phase_blacks_f32),
                phase_slots_to_rgbg_u16(bayer, phase_whites_f32),
            )
        },
    );
    (phase_blacks_f32, phase_whites_f32, blacklevels, whitelevels)
}

fn convert_pixel_data(data: RawPixelData, expected: usize) -> Result<RawImageData, CaptureError> {
    match data {
        RawPixelData::U16(samples) => {
            if samples.len() < expected {
                return Err(CaptureError::new(
                    CaptureErrorKind::Decode,
                    format!(
                        "flashraw integer buffer too short ({} < {expected})",
                        samples.len()
                    ),
                ));
            }
            Ok(RawImageData::Integer(samples))
        }
        RawPixelData::F32(samples) => {
            if samples.len() < expected {
                return Err(CaptureError::new(
                    CaptureErrorKind::Decode,
                    format!(
                        "flashraw float buffer too short ({} < {expected})",
                        samples.len()
                    ),
                ));
            }
            Ok(RawImageData::Float(samples))
        }
        _ => Err(CaptureError::new(
            CaptureErrorKind::Decode,
            "flashraw returned unexpected non-sensor pixel buffer format",
        )),
    }
}

fn resolve_photometric_and_cfa(
    layout: SensorLayout,
    cfa: Option<CfaPattern>,
    cpp: usize,
) -> (VendorPhotometricKind, RawCfa) {
    match layout {
        SensorLayout::Monochrome => (VendorPhotometricKind::Monochrome, RawCfa::new("")),
        SensorLayout::Linear | SensorLayout::Foveon => {
            (VendorPhotometricKind::LinearRaw, RawCfa::new(""))
        }
        _ => match cfa {
            Some(pattern) => (VendorPhotometricKind::Cfa, cfa_pattern_to_raw_cfa(pattern)),
            None if cpp == 1 => (VendorPhotometricKind::Monochrome, RawCfa::new("")),
            None => (VendorPhotometricKind::LinearRaw, RawCfa::new("")),
        },
    }
}

fn resolve_wb_coeffs(frame: &RawFrame, photometric: VendorPhotometricKind) -> [f32; CFA_CHANNELS] {
    if photometric == VendorPhotometricKind::Monochrome || frame.white_balance_applied {
        return [1.0, 1.0, 1.0, f32::NAN];
    }
    match frame.white_balance {
        Some(wb)
            if wb.coeffs[..RGB_CHANNELS]
                .iter()
                .all(|v| v.is_finite() && *v > 0.0) =>
        {
            wb.coeffs
        }
        _ => [1.0, 1.0, 1.0, f32::NAN],
    }
}

/// Converts a decoded [`flashraw::RawFrame`] (Bayer, `6×6` X-Trans, monochrome, or `cpp == 3`
/// `LinearRaw`) into Filmic's [`DecodedVendorRawImage`] representation.
///
/// # Errors
///
/// Returns [`CaptureError`] if dimensions are zero, overflow `usize`, or the sample buffer is
/// shorter than `width * height * cpp`.
pub fn convert_flashraw_frame(frame: RawFrame) -> Result<DecodedVendorRawImage, CaptureError> {
    let (Ok(width), Ok(height), Ok(cpp)) = (
        usize::try_from(frame.width),
        usize::try_from(frame.height),
        usize::try_from(frame.cpp),
    ) else {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!(
                "flashraw dimensions {}x{} cpp={} overflow usize",
                frame.width, frame.height, frame.cpp
            ),
        ));
    };
    if width == 0 || height == 0 || cpp == 0 {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!("flashraw returned degenerate dimensions {width}x{height} cpp={cpp}"),
        ));
    }
    let expected = width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(cpp))
        .ok_or_else(|| {
            CaptureError::new(
                CaptureErrorKind::Decode,
                format!("flashraw dimensions {width}x{height} cpp={cpp} overflow"),
            )
        })?;

    let (photometric, cfa) = resolve_photometric_and_cfa(frame.sensor_layout, frame.cfa, cpp);
    let (phase_blacks_f32, phase_whites_f32, blacklevels, whitelevels) =
        extract_levels_for_frame(&frame.black_level, &frame.white_level, &cfa);
    let (xyz_to_cam, dual_illuminant_matrices) = extract_xyz_to_cam(&frame.color_matrices);
    let crop_rect = if frame.crop.is_empty() {
        frame.active_area
    } else {
        frame.crop
    };
    let crops = rect_to_crop_margins(crop_rect, width, height);
    let blackareas = frame
        .masked_areas
        .iter()
        .map(|r| {
            (
                u64::from(r.y),
                u64::from(r.right()),
                u64::from(r.bottom()),
                u64::from(r.x),
            )
        })
        .collect();
    let (raw_orient, dng_orient) = map_orientation(frame.orientation);
    let wb_coeffs = resolve_wb_coeffs(&frame, photometric);
    let data = convert_pixel_data(frame.data, expected)?;

    let make = frame.metadata.make;
    let model = frame.metadata.model;
    let clean_make = if frame.metadata.canonical_make.is_empty() {
        make.clone()
    } else {
        frame.metadata.canonical_make
    };
    let clean_model = if frame.metadata.canonical_model.is_empty() {
        model.clone()
    } else {
        frame.metadata.canonical_model
    };

    let image = RawImage {
        make,
        model,
        clean_make,
        clean_model,
        width,
        height,
        cpp,
        wb_coeffs,
        whitelevels,
        blacklevels,
        xyz_to_cam,
        cfa,
        crops,
        blackareas,
        orientation: raw_orient,
        data,
    };
    Ok(DecodedVendorRawImage {
        image,
        phase_blacks_f32,
        phase_whites_f32,
        photometric,
        orientation: dng_orient,
        dual_illuminant_matrices,
    })
}

fn map_flashraw_error(bytes: &[u8], err: &FlashRawError) -> CaptureError {
    if is_canon_cr3_container(bytes) {
        return CaptureError::new(
            CaptureErrorKind::UnsupportedFormat,
            format!("Canon CR3 (ISOBMFF 'ftypcrx ') decode failed: {err}"),
        );
    }
    let kind = match err {
        FlashRawError::UnsupportedCompression { .. } | FlashRawError::CameraUnsupported { .. } => {
            CaptureErrorKind::UnsupportedFormat
        }
        FlashRawError::UnsupportedFormat(msg)
            if !msg.is_empty()
                && msg != MSG_NO_RECOGNISABLE_HEADER
                && msg != MSG_FILE_TOO_SMALL =>
        {
            CaptureErrorKind::UnsupportedFormat
        }
        _ => CaptureErrorKind::Decode,
    };
    CaptureError::new(kind, format!("flashraw decode failed: {err}"))
}

/// Decodes a vendor camera RAW byte buffer using `flashraw 0.7.2` with `catch_unwind` isolation
/// and strict sample limits (`256 Mi` samples on desktop, `64 Mi` on Android/`wasm32`).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::UnsupportedFormat`] for unsupported camera models, compression
/// schemes, or corrupt Canon `.CR3` payloads, and [`CaptureErrorKind::Decode`] for other failures.
pub fn decode_with_flashraw(bytes: &[u8]) -> Result<DecodedVendorRawImage, CaptureError> {
    let limits = Limits::default().with_max_samples(MAX_VENDOR_RAW_SAMPLES);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let raw = FlashRaw::open_with(bytes, limits)?;
        let output = if raw.frame_info().sample_format == SampleFormat::F32 {
            OutputFormat::RawF32
        } else {
            OutputFormat::RawU16
        };
        let mut opts = DecodeOptions::new(output);
        opts.limits = limits;
        opts.apply_opcodes = false;
        opts.corruption_policy = CorruptionPolicy::Strict;
        raw.decode(opts)
    }));
    match result {
        Ok(Ok(frame)) => convert_flashraw_frame(frame),
        Ok(Err(err)) => Err(map_flashraw_error(bytes, &err)),
        Err(payload) => {
            let msg = if let Some(s) = payload.downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "unknown panic".to_string()
            };
            if is_canon_cr3_container(bytes) {
                return Err(CaptureError::new(
                    CaptureErrorKind::UnsupportedFormat,
                    format!("Canon CR3 (ISOBMFF 'ftypcrx ') decode panicked ({msg})"),
                ));
            }
            Err(CaptureError::new(
                CaptureErrorKind::Decode,
                format!("flashraw decode panicked ({msg})"),
            ))
        }
    }
}

/// Synthesizes a dual-illuminant (`StdA` + `D65`) [`DngColorCalibration`] when `flashraw` provides
/// both camera matrices and TIFF/EXIF did not carry explicit DNG `ColorMatrix1/2` tags.
pub(crate) fn refine_calibration_with_vendor_dual_matrices(
    calib: &mut DngColorCalibration,
    decoded: &DecodedVendorRawImage,
) {
    if calib.source_orientation == dng_io::DngOrientation::TopLeft
        && decoded.orientation != dng_io::DngOrientation::TopLeft
    {
        calib.source_orientation = decoded.orientation;
    }
    let Some((mat_a, mat_d65)) = decoded.dual_illuminant_matrices else {
        return;
    };
    let wb = &decoded.image.wb_coeffs;
    if !wb[..RGB_CHANNELS].iter().all(|v| v.is_finite() && *v > 0.0) {
        return;
    }
    let wb_max = wb[0].max(wb[1]).max(wb[2]);
    let as_shot_neutral = [wb_max / wb[0], wb_max / wb[1], wb_max / wb[2]];
    let input = dng_io::DngCalibrationInput {
        color_matrix_1: Some(mat_a),
        color_matrix_2: Some(mat_d65),
        calib_illum_1: Some(dng_io::ILLUMINANT_STD_A),
        calib_illum_2: Some(dng_io::ILLUMINANT_D65),
        as_shot_neutral: Some(as_shot_neutral),
        baseline_exposure_ev: Some(calib.baseline_exposure_ev),
        ..dng_io::DngCalibrationInput::default()
    };
    let solved = solve_dng_color_calibration(&input);
    if solved.has_camera_matrix {
        let orient = calib.source_orientation;
        let stage3 = calib.stage3_lens;
        let exp = calib.radiometric_exposure;
        *calib = solved;
        calib.source_orientation = orient;
        calib.stage3_lens = stage3;
        calib.radiometric_exposure = exp;
    }
}

#[cfg(test)]
mod tests {
    use flashraw::ColorMatrix;

    use super::*;

    #[test]
    fn cfa_pattern_to_raw_cfa_strips_xtrans_row_slashes() {
        let xtrans_str = "GBGGRGRGRBGBGBGGRGGRGGBGBGBRGRGRGGBG";
        let pat = CfaPattern::parse(xtrans_str).expect("parse 6x6 X-Trans");
        assert!(pat.to_string().contains('/'));
        let raw_cfa = cfa_pattern_to_raw_cfa(pat);
        assert_eq!((raw_cfa.width, raw_cfa.height), (6, 6));
        assert_eq!(raw_cfa.name, xtrans_str);
    }

    #[test]
    fn levels_and_dual_illuminant_matrices_map_accurately() {
        let bayer = RawCfa::new("GBRG");
        let bl = BlackLevel::pattern2x2([512.0, 514.0, 513.0, 515.0]);
        let wl = WhiteLevel {
            values: vec![16_383, 16_380, 16_381],
        };
        let (pb, pw, bl_u16, wl_u16) = extract_levels_for_frame(&bl, &wl, &bayer);
        assert_eq!(pb, [512.0, 514.0, 513.0, 515.0]);
        assert_eq!(bl_u16, [513, 512, 514, 515]);
        assert_eq!(pw, [16_380.0, 16_381.0, 16_383.0, 16_380.0]);
        assert_eq!(wl_u16, [16_383, 16_380, 16_381, 16_380]);

        let mut matrices = ColorMatrices::default();
        matrices.color.push(
            ColorMatrix::new(
                Illuminant::STANDARD_A,
                3,
                vec![0.75, -0.19, -0.04, -0.38, 1.12, 0.28, -0.03, 0.12, 0.66],
            )
            .expect("StdA matrix"),
        );
        matrices.color.push(
            ColorMatrix::new(
                Illuminant::D65,
                3,
                vec![0.67, -0.12, -0.06, -0.43, 1.22, 0.22, -0.07, 0.16, 0.64],
            )
            .expect("D65 matrix"),
        );
        let (xyz, dual) = extract_xyz_to_cam(&matrices);
        assert!(dual.is_some());
        assert!((xyz[0][0] - 0.67).abs() < 1.0e-6);
        assert_eq!(
            rect_to_crop_margins(Rect::new(2, 2, 12, 8), 16, 12),
            [2, 2, 2, 2]
        );
    }
}
