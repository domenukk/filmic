//! Native `rawler 0.8.0` (`LGPL-2.1`) camera RAW decoder bridge unlocking Canon `.CR3`
//! (ISOBMFF `ftypcrx `), compressed Fujifilm `.RAF` (`6×6` X-Trans & Bayer), and modern Sony,
//! Nikon, OM System, Panasonic, and Leica vendor negatives while keeping `crates/dng-io` as the
//! primary DNG 1.4–1.7 decoder and `rawloader` on `wasm32`.

use dng_io::{
    RawCfa as RawloaderCfa, RawImage, RawImageData, RawOrientation as RawloaderOrientation,
};
use rawler::{
    Orientation as RawlerOrientation, RawImage as RawlerRawImage,
    RawImageData as RawlerRawImageData, RawlerError, decoders::RawDecodeParams,
    imgop::xyz::Illuminant, rawimage::RawPhotometricInterpretation, rawsource::RawSource,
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
const ILLUMINANT_PREFERENCE: [Illuminant; 7] = [
    Illuminant::D65,
    Illuminant::D50,
    Illuminant::Daylight,
    Illuminant::D55,
    Illuminant::FineWeather,
    Illuminant::A,
    Illuminant::Tungsten,
];

/// Photometric sensor category reported by `rawler`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RawlerPhotometricKind {
    /// Single-component color filter array (`2×2` Bayer or `6×6` Fujifilm X-Trans).
    Cfa,
    /// Single-component monochrome sensor (`BlackIsZero`, no color filter array).
    Monochrome,
    /// Multi-component linear RGB (`cpp == 3`, e.g., Canon sRAW/mRAW or `LinearRaw`).
    LinearRaw,
}

/// Row-major `3×3` `XYZ -> Camera` color matrix.
pub type ColorMatrix3x3 = [[f32; 3]; 3];
/// Dual-illuminant `(StdA, D65)` `3×3` `XYZ -> Camera` color matrix pair.
pub type DualIlluminantMatrices = (ColorMatrix3x3, ColorMatrix3x3);

/// Decoded native `rawler` RAW converted into our `rawloader`-compatible [`RawImage`] plus exact
/// floating-point 4-phase sensor black/white levels and dual-illuminant color matrices.
#[derive(Debug)]
pub struct DecodedRawlerImage {
    /// `rawloader`-compatible image carrying zero-copy pixel data, active-area crop margins,
    /// optical-black rectangles, white-balance gains, CFA lattice, and XYZ-to-camera matrix.
    pub image: RawImage,
    /// Exact floating-point 4-phase black levels (`[slot(0,0), slot(1,0), slot(0,1), slot(1,1)]`).
    pub phase_blacks_f32: [f32; CFA_CHANNELS],
    /// Exact floating-point 4-phase white levels (`[slot(0,0), slot(1,0), slot(0,1), slot(1,1)]`).
    pub phase_whites_f32: [f32; CFA_CHANNELS],
    /// Sensor photometric category (`Cfa`, `Monochrome`, or `LinearRaw`).
    pub photometric: RawlerPhotometricKind,
    /// Embedded DNG-compatible orientation extracted by `rawler`.
    pub orientation: dng_io::DngOrientation,
    /// Optional `(StdA, D65)` 3×3 `XYZ -> Camera` matrix pair when `rawler` carries dual matrices.
    pub dual_illuminant_matrices: Option<DualIlluminantMatrices>,
}

const fn map_rawler_orientation(
    orient: RawlerOrientation,
) -> (RawloaderOrientation, dng_io::DngOrientation) {
    match orient {
        RawlerOrientation::Normal | RawlerOrientation::Unknown => (
            RawloaderOrientation::Normal,
            dng_io::DngOrientation::TopLeft,
        ),
        RawlerOrientation::HorizontalFlip => (
            RawloaderOrientation::HorizontalFlip,
            dng_io::DngOrientation::TopRight,
        ),
        RawlerOrientation::Rotate180 => (
            RawloaderOrientation::Rotate180,
            dng_io::DngOrientation::BottomRight,
        ),
        RawlerOrientation::VerticalFlip => (
            RawloaderOrientation::VerticalFlip,
            dng_io::DngOrientation::BottomLeft,
        ),
        RawlerOrientation::Transpose => (
            RawloaderOrientation::Unknown,
            dng_io::DngOrientation::LeftTop,
        ),
        RawlerOrientation::Rotate90 => (
            RawloaderOrientation::Rotate90,
            dng_io::DngOrientation::RightTop,
        ),
        RawlerOrientation::Transverse => (
            RawloaderOrientation::Unknown,
            dng_io::DngOrientation::RightBottom,
        ),
        RawlerOrientation::Rotate270 => (
            RawloaderOrientation::Rotate270,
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
        v.round().clamp(0.0, U16_MAX_F32) as u16
    } else {
        0
    }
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

fn extract_mat3(flat: &[f32]) -> Option<[[f32; 3]; 3]> {
    if flat.len() < 9 || !flat[..9].iter().all(|v| v.is_finite()) {
        return None;
    }
    let m = [
        [flat[0], flat[1], flat[2]],
        [flat[3], flat[4], flat[5]],
        [flat[6], flat[7], flat[8]],
    ];
    let norm: f32 = m.iter().flatten().map(|v| v.abs()).sum();
    (norm > 1.0e-4).then_some(m)
}

fn extract_xyz_to_cam(rimg: &RawlerRawImage) -> ([[f32; 3]; 4], Option<DualIlluminantMatrices>) {
    let mut out = [[0.0_f32; 3]; 4];
    let mat_a = rimg
        .color_matrix
        .get(&Illuminant::A)
        .and_then(|v| extract_mat3(v));
    let mat_d65 = rimg
        .color_matrix
        .get(&Illuminant::D65)
        .and_then(|v| extract_mat3(v));
    let dual = mat_a.zip(mat_d65);

    let chosen = ILLUMINANT_PREFERENCE
        .iter()
        .find_map(|illum| rimg.color_matrix.get(illum).and_then(|v| extract_mat3(v)))
        .or_else(|| rimg.color_matrix.values().find_map(|v| extract_mat3(v)));

    if let Some(m) = chosen {
        out[..RGB_CHANNELS].copy_from_slice(&m);
        return (out, dual);
    }
    let legacy_norm: f32 = rimg.xyz_to_cam[..RGB_CHANNELS]
        .iter()
        .flatten()
        .map(|v| v.abs())
        .sum();
    if legacy_norm > 1.0e-4
        && rimg.xyz_to_cam[..RGB_CHANNELS]
            .iter()
            .flatten()
            .all(|v| v.is_finite())
    {
        out = rimg.xyz_to_cam;
    }
    (out, dual)
}

fn rect_to_crop_margins(
    rect: Option<rawler::imgop::Rect>,
    width: usize,
    height: usize,
) -> [usize; CFA_CHANNELS] {
    let Some(r) = rect else {
        return [0; CFA_CHANNELS];
    };
    if r.d.w == 0 || r.d.h == 0 || r.p.x >= width || r.p.y >= height {
        return [0; CFA_CHANNELS];
    }
    let top = r.p.y;
    let left = r.p.x;
    let end_x = left.saturating_add(r.d.w).min(width);
    let end_y = top.saturating_add(r.d.h).min(height);
    if end_x <= left || end_y <= top {
        return [0; CFA_CHANNELS];
    }
    let right = width.saturating_sub(end_x);
    let bottom = height.saturating_sub(end_y);
    [top, right, bottom, left]
}

fn extract_levels_for_image(
    rimg: &RawlerRawImage,
    cfa: &RawloaderCfa,
) -> (
    [f32; CFA_CHANNELS],
    [f32; CFA_CHANNELS],
    [u16; CFA_CHANNELS],
    [u16; CFA_CHANNELS],
) {
    let bl_vec = rimg.blacklevel.as_vec();
    let wl_vec = rimg.whitelevel.as_vec();
    let phase_blacks_f32 = if bl_vec.len() == CFA_CHANNELS {
        [bl_vec[0], bl_vec[1], bl_vec[2], bl_vec[3]]
    } else if bl_vec.len() == RGB_CHANNELS {
        [bl_vec[0], bl_vec[1], bl_vec[2], bl_vec[1]]
    } else {
        let v = bl_vec.first().copied().unwrap_or(0.0);
        [v; CFA_CHANNELS]
    };
    let phase_whites_f32 = if wl_vec.len() == CFA_CHANNELS {
        [wl_vec[0], wl_vec[1], wl_vec[2], wl_vec[3]]
    } else if wl_vec.len() == RGB_CHANNELS {
        [wl_vec[0], wl_vec[1], wl_vec[2], wl_vec[1]]
    } else {
        let v = wl_vec.first().copied().unwrap_or(U16_MAX_F32);
        [v; CFA_CHANNELS]
    };
    let (blacklevels, whitelevels) = if let Ok(bayer) = bayer_cfa_from_rawloader(cfa) {
        (
            phase_slots_to_rgbg_u16(bayer, phase_blacks_f32),
            phase_slots_to_rgbg_u16(bayer, phase_whites_f32),
        )
    } else {
        (
            phase_blacks_f32.map(f32_level_to_u16),
            phase_whites_f32.map(f32_level_to_u16),
        )
    };
    (phase_blacks_f32, phase_whites_f32, blacklevels, whitelevels)
}

fn convert_rawler_data_buffer(
    data: RawlerRawImageData,
    expected: usize,
) -> Result<RawImageData, CaptureError> {
    match data {
        RawlerRawImageData::Integer(samples) => {
            if samples.len() < expected {
                return Err(CaptureError::new(
                    CaptureErrorKind::Decode,
                    format!(
                        "rawler integer buffer too short ({} < {expected})",
                        samples.len()
                    ),
                ));
            }
            Ok(RawImageData::Integer(samples))
        }
        RawlerRawImageData::Float(samples) => {
            if samples.len() < expected {
                return Err(CaptureError::new(
                    CaptureErrorKind::Decode,
                    format!(
                        "rawler float buffer too short ({} < {expected})",
                        samples.len()
                    ),
                ));
            }
            Ok(RawImageData::Float(samples))
        }
    }
}

/// Converts a decoded [`rawler::RawImage`] (Bayer, `6×6` X-Trans, monochrome, or `cpp == 3`
/// `LinearRaw`) into Filmic's [`DecodedRawlerImage`] representation.
///
/// # Errors
///
/// Returns [`CaptureError`] if dimensions are zero or sample length does not match `w * h * cpp`.
pub fn convert_rawler_image(rimg: RawlerRawImage) -> Result<DecodedRawlerImage, CaptureError> {
    if rimg.width == 0 || rimg.height == 0 || rimg.cpp == 0 {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!(
                "rawler returned degenerate dimensions {}x{} cpp={}",
                rimg.width, rimg.height, rimg.cpp
            ),
        ));
    }
    let expected = rimg
        .width
        .checked_mul(rimg.height)
        .and_then(|n| n.checked_mul(rimg.cpp))
        .ok_or_else(|| {
            CaptureError::new(
                CaptureErrorKind::Decode,
                format!(
                    "rawler dimensions {}x{} cpp={} overflow",
                    rimg.width, rimg.height, rimg.cpp
                ),
            )
        })?;

    let (photometric, cfa) = match &rimg.photometric {
        RawPhotometricInterpretation::Cfa(cfg) => {
            (RawlerPhotometricKind::Cfa, RawloaderCfa::new(&cfg.cfa.name))
        }
        RawPhotometricInterpretation::BlackIsZero => {
            (RawlerPhotometricKind::Monochrome, RawloaderCfa::new(""))
        }
        RawPhotometricInterpretation::LinearRaw => {
            (RawlerPhotometricKind::LinearRaw, RawloaderCfa::new(""))
        }
    };

    let (phase_blacks_f32, phase_whites_f32, blacklevels, whitelevels) =
        extract_levels_for_image(&rimg, &cfa);
    let (xyz_to_cam, dual_illuminant_matrices) = extract_xyz_to_cam(&rimg);
    let crops = rect_to_crop_margins(rimg.crop_area.or(rimg.active_area), rimg.width, rimg.height);
    let blackareas = rimg
        .blackareas
        .iter()
        .map(|r| {
            let top = u64::try_from(r.p.y).unwrap_or(0);
            let left = u64::try_from(r.p.x).unwrap_or(0);
            let right = u64::try_from(r.p.x.saturating_add(r.d.w)).unwrap_or(0);
            let bottom = u64::try_from(r.p.y.saturating_add(r.d.h)).unwrap_or(0);
            (top, right, bottom, left)
        })
        .collect();
    let (rl_orient, dng_orient) = map_rawler_orientation(rimg.orientation);
    let wb_coeffs = if photometric == RawlerPhotometricKind::Monochrome
        || !rimg.wb_coeffs[..RGB_CHANNELS]
            .iter()
            .all(|v| v.is_finite() && *v > 0.0)
    {
        [1.0, 1.0, 1.0, f32::NAN]
    } else {
        rimg.wb_coeffs
    };
    let data = convert_rawler_data_buffer(rimg.data, expected)?;

    let image = RawImage {
        make: rimg.make,
        model: rimg.model,
        clean_make: rimg.clean_make,
        clean_model: rimg.clean_model,
        width: rimg.width,
        height: rimg.height,
        cpp: rimg.cpp,
        wb_coeffs,
        whitelevels,
        blacklevels,
        xyz_to_cam,
        cfa,
        crops,
        blackareas,
        orientation: rl_orient,
        data,
    };
    Ok(DecodedRawlerImage {
        image,
        phase_blacks_f32,
        phase_whites_f32,
        photometric,
        orientation: dng_orient,
        dual_illuminant_matrices,
    })
}

/// Decodes a vendor camera RAW byte buffer using native `rawler 0.8.0` with `catch_unwind`
/// isolation, translating `RawlerError::Unsupported` and corrupt Canon `.CR3` containers cleanly
/// into [`CaptureErrorKind::UnsupportedFormat`].
///
/// # Errors
///
/// Returns [`CaptureErrorKind::UnsupportedFormat`] for unsupported camera models/containers or
/// corrupt Canon `.CR3` payloads, and [`CaptureErrorKind::Decode`] for other decode failures.
pub fn decode_with_rawler(bytes: &[u8]) -> Result<DecodedRawlerImage, CaptureError> {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let source = RawSource::new_from_slice(bytes);
        rawler::decode(&source, &RawDecodeParams::default())
    }));
    match result {
        Ok(Ok(rimg)) => convert_rawler_image(rimg),
        Ok(Err(err)) => {
            if is_canon_cr3_container(bytes) {
                return Err(CaptureError::new(
                    CaptureErrorKind::UnsupportedFormat,
                    format!("Canon CR3 (ISOBMFF 'ftypcrx ') decode failed: {err}"),
                ));
            }
            let kind = match &err {
                RawlerError::Unsupported {
                    make, model, mode, ..
                } if !make.is_empty() || !model.is_empty() || !mode.is_empty() => {
                    CaptureErrorKind::UnsupportedFormat
                }
                RawlerError::Unsupported { .. } | RawlerError::DecoderFailed(_) => {
                    CaptureErrorKind::Decode
                }
            };
            Err(CaptureError::new(
                kind,
                format!("rawler decode failed: {err}"),
            ))
        }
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
                format!("rawler decode panicked ({msg})"),
            ))
        }
    }
}

/// Synthesizes a dual-illuminant (`StdA` + `D65`) [`DngColorCalibration`] when `rawler` provides
/// both camera matrices and TIFF/EXIF did not carry explicit DNG `ColorMatrix1/2` tags.
pub(crate) fn refine_calibration_with_rawler_dual_matrices(
    calib: &mut DngColorCalibration,
    decoded: &DecodedRawlerImage,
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
