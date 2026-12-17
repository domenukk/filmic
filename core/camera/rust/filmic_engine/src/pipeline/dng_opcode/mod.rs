//! DNG 1.4–1.7 TIFF metadata parsing, `McCamy` mired + CIE `CAT16` dual-illuminant calibration,
//! `NoiseProfile` modeling, and `OpcodeList1/2/3` evaluation re-exported from [`dng_io`], plus
//! thin [`dng_io::RawImage`] enrichment bridges.

pub use dng_io::{
    CAT16_M, CAT16_M_INV, CIE_D50_WHITE_XYZ, CIE_D65_WHITE_XYZ, CIE_STD_A_WHITE_XYZ,
    D65_TABLE_WHITE_XYZ, DecodedDngLinearRaw, DecodedDngMosaic, DngAreaSpec, DngCalibrationInput,
    DngColorCalibration, DngFixBadPixelsConstantOpcode, DngFixBadPixelsListOpcode,
    DngFixVignetteRadialOpcode, DngGainMapOpcode, DngLineCalibOpcode, DngMapPolynomialOpcode,
    DngMapTableOpcode, DngNoiseModel, DngOpcodeLists, DngProfileGainTableMap,
    DngRadiometricExposure, DngStage3LensSpec, DngTiffMetadata, DngWarpFisheyeOpcode,
    DngWarpRectilinearOpcode, ILLUMINANT_D50, ILLUMINANT_D50_MARKER, ILLUMINANT_D65,
    ILLUMINANT_D65_MARKER, ILLUMINANT_STD_A, LineCalibKind, MAX_BASELINE_EXPOSURE_EV,
    MIN_BASELINE_EXPOSURE_EV, OpcodeId, PRECOMPUTED_CAM_TO_SRGB_MARKER, PackedDngGainMap,
    ParsedDngOpcodeSlice, RAWLOADER_DEFAULT_XYZ_TO_CAM, RawCfa, RawImage, RawImageData,
    RawOrientation, SRGB_TO_XYZ_D50, TAG_PROFILE_GAIN_TABLE_MAP,
    VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV, XYZ_D50_TO_SRGB, apply_extracted_gain_maps_to_samples,
    apply_fix_vignette_radial_cfa_f32_simd, apply_fix_vignette_radial_rgb_f32_simd,
    apply_opcode_list1_pre_black_cfa, apply_opcode_list2_linear_cfa, apply_opcode_list3_linear_rgb,
    apply_poly_and_line_opcodes_cfa_f32_simd,
    apply_poly_and_line_opcodes_cfa_f32_simd as apply_stage2_poly_and_line_opcodes_cfa_f32,
    apply_stage1_defect_and_table_opcodes_u16, apply_warp_fisheye_rgb_f32,
    apply_warp_rectilinear_rgb_f32_simd, blend_mat3, build_camera2_warp_rectilinear_opcode_list3,
    build_hot_pixel_opcode_list1, cat16_adaptation_xyz_matrix,
    cie_illuminant_xy_from_temp_and_tint, compute_camera_to_rec2020_from_rawloader,
    compute_camera_to_srgb_matrix, decode_dng_linear_raw,
    decode_dng_mosaic as decode_dng_io_mosaic, describe_unsupported_raw_container,
    encode_dng_opcode_list_stream, eval_warp_fisheye_source_coord, extract_dng_noise_and_iso,
    extract_dng_tiff_metadata, extract_optional_dng_noise_model,
    fuse_user_wb_cat16_into_color_matrix_4x4, illuminant_cct_kelvin, illuminant_white_xyz,
    invert_mat3, is_canon_cr3_container, is_true_adobe_dng, mat3_mul, mat3_vec3,
    mccamy_cct_from_xy, mired_blend_weight_g, normalize_rows_to_unit_sum,
    pack_dng_gain_maps_for_gpu, parse_dng_opcode_list_gain_maps, parse_dng_opcode_slice,
    parse_noise_profile_planes_for_cfa, parse_noise_profile_planes_to_rgb, resolve_dng_noise_model,
    sample_lanczos3_rgb_f32, select_srgb_to_xyz_basis, solve_dng_color_calibration,
    user_wb_cat16_rec2020_matrix,
};

use super::cfa::bayer_cfa_from_rawloader;
use crate::{capture::transform::TiffOrientation, constants::RGB_CHANNELS};

#[cfg(test)]
pub(crate) const D65_WHITE_XYZ: [f32; 3] = D65_TABLE_WHITE_XYZ;
#[cfg(test)]
pub(crate) const DNG_OPCODE_GAIN_MAP_ID: u32 = 9;
const RAF_MAGIC: &[u8; 16] = b"FUJIFILMCCD-RAW ";
const RAF_JPEG_OFFSET_POS: usize = 84;
const RAF_JPEG_LEN_POS: usize = 88;
pub(crate) const TIFF_TAG_ORIENTATION: u16 = 0x0112;
pub(crate) const TIFF_TAG_SUB_IFDS: u16 = 0x014A;
pub(crate) const TIFF_TAG_COLOR_MATRIX_1: u16 = 0xC621;
pub(crate) const TIFF_TAG_COLOR_MATRIX_2: u16 = 0xC622;
pub(crate) const TIFF_TAG_AS_SHOT_NEUTRAL: u16 = 0xC628;
pub(crate) const TIFF_TAG_AS_SHOT_WHITE_XY: u16 = 0xC629;
pub(crate) const TIFF_TAG_BASELINE_EXPOSURE: u16 = 0xC62A;
pub(crate) const TIFF_TAG_CALIBRATION_ILLUMINANT_1: u16 = 0xC65A;
pub(crate) const TIFF_TAG_CALIBRATION_ILLUMINANT_2: u16 = 0xC65B;
pub(crate) const TIFF_TAG_FORWARD_MATRIX_1: u16 = 0xC714;
pub(crate) const TIFF_TAG_FORWARD_MATRIX_2: u16 = 0xC715;
pub(crate) const TIFF_TAG_OPCODE_LIST_1: u16 = 0xC740;
pub(crate) const TIFF_TAG_OPCODE_LIST_2: u16 = 0xC741;
pub(crate) const TIFF_TAG_OPCODE_LIST_3: u16 = 0xC74E;

/// Parses `IFD0` `Orientation` (`0x0112`) directly from a TIFF, DNG, Olympus `.orf`, or Panasonic
/// `.rw2` header without decoding pixels.
#[must_use]
pub fn parse_raw_tiff_ifd0_orientation(bytes: &[u8]) -> Option<TiffOrientation> {
    dng_io::parse_raw_tiff_ifd0_orientation(bytes).map(TiffOrientation::from)
}

/// Extracts the embedded TIFF `Orientation` (`0x0112`) tag from a DNG or vendor RAW byte buffer
/// (including `.orf`, `.rw2`, `.raf`, and generic EXIF containers).
#[must_use]
pub fn extract_dng_tiff_orientation(bytes: &[u8]) -> TiffOrientation {
    if let Some(orient) = parse_raw_tiff_ifd0_orientation(bytes) {
        return orient;
    }
    if bytes.starts_with(RAF_MAGIC)
        && let (Some(off_b), Some(len_b)) = (
            bytes.get(RAF_JPEG_OFFSET_POS..RAF_JPEG_OFFSET_POS + 4),
            bytes.get(RAF_JPEG_LEN_POS..RAF_JPEG_LEN_POS + 4),
        )
    {
        let off = u32::from_be_bytes([off_b[0], off_b[1], off_b[2], off_b[3]]) as usize;
        let len = u32::from_be_bytes([len_b[0], len_b[1], len_b[2], len_b[3]]) as usize;
        if let Some(jpg_slice) = off.checked_add(len).and_then(|end| bytes.get(off..end)) {
            return crate::capture::image_ops::extract_exif_orientation(jpg_slice);
        }
    }
    if let Some(code) = img_meta::inspect_exif(bytes).orientation
        && let Ok(orient) = TiffOrientation::from_tag_value(code)
    {
        return orient;
    }
    TiffOrientation::TopLeft
}

pub(crate) fn apply_extracted_gain_maps(gain_maps: &[DngGainMapOpcode], image: &mut RawImage) {
    if gain_maps.is_empty() {
        return;
    }
    let Ok(cfa) = bayer_cfa_from_rawloader(&image.cfa) else {
        return;
    };
    let RawImageData::Integer(ref mut samples) = image.data else {
        return;
    };
    apply_extracted_gain_maps_to_samples(
        gain_maps,
        image.width,
        image.height,
        cfa,
        image.blacklevels,
        image.whitelevels,
        samples,
    );
}

/// Resolves the effective `BaselineExposure` (`0xC62A`) EV for a decoded RAW container:
/// - True Adobe DNGs (`is_true_adobe_dng(bytes)`) strictly honor their embedded `0xC62A` tag (or `0.0`).
/// - Synthetic unit-test `RawImage`s with empty `make` / `clean_make` stay unchanged (`None` -> `0.0`).
/// - Proprietary non-DNG camera vendor RAWs (`.orf`, `.arw`, `.nef`, `.rw2`, `.cr2`) lacking `0xC62A`
///   receive [`VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV`] (`+0.45 EV`, ISO 12232 `S_sat -> S_sos`).
#[must_use]
pub(crate) fn resolve_vendor_raw_baseline_exposure_ev(
    bytes: &[u8],
    explicit_baseline_ev: Option<f32>,
    make: &str,
    clean_make: &str,
) -> Option<f32> {
    if explicit_baseline_ev.is_some() || is_true_adobe_dng(bytes) {
        return explicit_baseline_ev;
    }
    let has_vendor_make = !make.trim().is_empty() || !clean_make.trim().is_empty();
    has_vendor_make.then_some(VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV)
}

/// Enriches `image` via [`dng_io::solve_dng_color_calibration`] and returns
/// `(DngTiffMetadata, DngColorCalibration)` with separated `OpcodeList1/2/3`, exact 4-phase `f32`
/// black/white levels, and `cam_to_rec2020_d65`.
pub(crate) fn enrich_dng_calibration_full(
    bytes: &[u8],
    image: &mut RawImage,
) -> (DngTiffMetadata, DngColorCalibration) {
    let mut tiff_meta = extract_dng_tiff_metadata(bytes);
    tiff_meta.calibration_input.fallback_wb_coeffs = image.wb_coeffs;
    tiff_meta.calibration_input.baseline_exposure_ev = resolve_vendor_raw_baseline_exposure_ev(
        bytes,
        tiff_meta.calibration_input.baseline_exposure_ev,
        &image.make,
        &image.clean_make,
    );

    let mut solved = solve_dng_color_calibration(&tiff_meta.calibration_input);
    solved.source_orientation = dng_io::DngOrientation::from(extract_dng_tiff_orientation(bytes));
    image.xyz_to_cam[3][0] = solved.baseline_exposure_ev;

    let wb_usable = image.wb_coeffs[..RGB_CHANNELS]
        .iter()
        .all(|c| c.is_finite() && *c > 0.0);
    if !wb_usable
        && (tiff_meta.calibration_input.as_shot_neutral.is_some()
            || tiff_meta.calibration_input.as_shot_white_xy.is_some())
    {
        image.wb_coeffs = [
            solved.wb_gains[0],
            solved.wb_gains[1],
            solved.wb_gains[2],
            f32::NAN,
        ];
    }

    if solved.has_camera_matrix {
        image.xyz_to_cam[..RGB_CHANNELS].copy_from_slice(&solved.cam_to_srgb_d65);
        image.xyz_to_cam[3][2] = PRECOMPUTED_CAM_TO_SRGB_MARKER;
    } else if let Some(illum) = tiff_meta
        .calibration_input
        .calib_illum_1
        .or(tiff_meta.calibration_input.calib_illum_2)
    {
        image.xyz_to_cam[3][2] = if illum == ILLUMINANT_D50 {
            ILLUMINANT_D50_MARKER
        } else {
            ILLUMINANT_D65_MARKER
        };
    }

    if !solved.has_camera_matrix
        && let Some(cam_to_srgb) = compute_camera_to_srgb_matrix(&image.xyz_to_cam)
        && let Some(cam_to_2020) = compute_camera_to_rec2020_from_rawloader(&image.xyz_to_cam)
    {
        let wb_from_raw = crate::pipeline::raw::RawWhiteBalance::of_image(image);
        let cam_d50 = mat3_mul(&SRGB_TO_XYZ_D50, &cam_to_srgb);
        let fallback_solved = DngColorCalibration {
            cam_to_srgb_d65: cam_to_srgb,
            cam_to_rec2020_d65: cam_to_2020,
            raw_cam_to_xyz_d50: cam_d50,
            cam_to_xyz_d50: cam_d50,
            wb_gains: [
                wb_from_raw.gain(0),
                wb_from_raw.gain(1),
                wb_from_raw.gain(2),
            ],
            has_camera_matrix: true,
            ..solved
        };
        return (tiff_meta, fallback_solved);
    }

    (tiff_meta, solved)
}

#[cfg(test)]
pub(crate) fn enrich_dng_calibration_extracting_gain_maps(
    bytes: &[u8],
    image: &mut RawImage,
) -> Vec<DngGainMapOpcode> {
    let (meta, _solved) = enrich_dng_calibration_full(bytes, image);
    if meta.opcodes.opcode_list_2.is_empty() {
        meta.opcodes.opcode_list_1
    } else {
        meta.opcodes.opcode_list_2
    }
}

pub(crate) fn enrich_dng_calibration_from_bytes(bytes: &[u8], image: &mut RawImage) {
    let (meta, _solved) = enrich_dng_calibration_full(bytes, image);
    if !meta.opcodes.opcode_list_1.is_empty()
        && let RawImageData::Integer(ref mut samples) = image.data
    {
        apply_opcode_list1_pre_black_cfa(
            &meta.opcodes.opcode_list_1,
            image.width,
            image.height,
            samples,
        );
    }
    if !meta.opcodes.opcode_list_2.is_empty() {
        apply_extracted_gain_maps(&meta.opcodes.opcode_list_2, image);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_EV_EPSILON: f32 = 1.0e-5;
    const EXPLICIT_DNG_EV: f32 = -0.53;
    const EXPLICIT_VENDOR_EV: f32 = 0.85;

    fn sample_raw_image(make: &str, clean_make: &str) -> RawImage {
        RawImage {
            make: make.to_string(),
            model: "TestBody".to_string(),
            clean_make: clean_make.to_string(),
            clean_model: "TestBody".to_string(),
            width: 4,
            height: 4,
            cpp: 1,
            wb_coeffs: [2.0, 1.0, 1.5, f32::NAN],
            whitelevels: [16_383; 4],
            blacklevels: [512; 4],
            xyz_to_cam: [
                [2.524, -1.008, -0.362],
                [-0.551, 1.436, 0.080],
                [-0.004, 0.019, 0.904],
                [0.0, 0.0, ILLUMINANT_D65_MARKER],
            ],
            cfa: RawCfa::new("RGGB"),
            crops: [0; 4],
            blackareas: Vec::new(),
            orientation: RawOrientation::Normal,
            data: RawImageData::Integer(vec![4_096; 16]),
        }
    }

    fn minimal_tiff_bytes(include_dng_version: bool, baseline_ev_centi: Option<i32>) -> Vec<u8> {
        let mut entries: Vec<[u8; 12]> = Vec::new();
        if include_dng_version {
            let mut e = [0_u8; 12];
            e[0..2].copy_from_slice(&0xC612_u16.to_le_bytes());
            e[2..4].copy_from_slice(&1_u16.to_le_bytes());
            e[4..8].copy_from_slice(&4_u32.to_le_bytes());
            e[8..12].copy_from_slice(&[1, 4, 0, 0]);
            entries.push(e);
        }
        let srational_offset = 8_u32 + 2 + u32::try_from(entries.len() + 1).unwrap() * 12 + 4;
        if baseline_ev_centi.is_some() {
            let mut e = [0_u8; 12];
            e[0..2].copy_from_slice(&TIFF_TAG_BASELINE_EXPOSURE.to_le_bytes());
            e[2..4].copy_from_slice(&10_u16.to_le_bytes());
            e[4..8].copy_from_slice(&1_u32.to_le_bytes());
            e[8..12].copy_from_slice(&srational_offset.to_le_bytes());
            entries.push(e);
        }
        entries.sort_by_key(|e| u16::from_le_bytes([e[0], e[1]]));

        let mut buf = Vec::new();
        buf.extend_from_slice(b"II*\0");
        buf.extend_from_slice(&8_u32.to_le_bytes());
        buf.extend_from_slice(&u16::try_from(entries.len()).unwrap().to_le_bytes());
        for e in &entries {
            buf.extend_from_slice(e);
        }
        buf.extend_from_slice(&0_u32.to_le_bytes());
        if let Some(centi) = baseline_ev_centi {
            buf.extend_from_slice(&centi.to_le_bytes());
            buf.extend_from_slice(&100_i32.to_le_bytes());
        }
        buf
    }

    #[test]
    fn vendor_raw_baseline_exposure_honors_true_dng_synthetic_empty_make_and_vendor_cameras() {
        // (a) True DNG with explicit 0xC62A (-0.53 EV) honors -0.53 EV; without 0xC62A stays 0.0 EV.
        let dng_with_ev = minimal_tiff_bytes(true, Some(-53));
        assert!(is_true_adobe_dng(&dng_with_ev));
        let mut apple_dng_ev = sample_raw_image("Apple", "Apple");
        let (_, solved_dng_ev) = enrich_dng_calibration_full(&dng_with_ev, &mut apple_dng_ev);
        assert!((solved_dng_ev.baseline_exposure_ev - EXPLICIT_DNG_EV).abs() < TEST_EV_EPSILON);
        assert!((apple_dng_ev.xyz_to_cam[3][0] - EXPLICIT_DNG_EV).abs() < TEST_EV_EPSILON);

        let dng_no_ev = minimal_tiff_bytes(true, None);
        assert!(is_true_adobe_dng(&dng_no_ev));
        let mut apple_dng_zero = sample_raw_image("Apple", "Apple");
        let (_, solved_dng_zero) = enrich_dng_calibration_full(&dng_no_ev, &mut apple_dng_zero);
        assert!(solved_dng_zero.baseline_exposure_ev.abs() < TEST_EV_EPSILON);
        assert!((solved_dng_zero.baseline_exposure_gain - 1.0).abs() < TEST_EV_EPSILON);

        // (b) Synthetic RawImage with empty make/clean_make stays 0.0 EV even on non-DNG bytes.
        let vendor_tiff_no_ev = minimal_tiff_bytes(false, None);
        assert!(!is_true_adobe_dng(&vendor_tiff_no_ev));
        let mut synthetic_img = sample_raw_image("", "");
        let (_, solved_synth) = enrich_dng_calibration_full(&vendor_tiff_no_ev, &mut synthetic_img);
        assert!(solved_synth.baseline_exposure_ev.abs() < TEST_EV_EPSILON);
        assert!((solved_synth.baseline_exposure_gain - 1.0).abs() < TEST_EV_EPSILON);
        assert!(synthetic_img.xyz_to_cam[3][0].abs() < TEST_EV_EPSILON);

        // (c) Non-DNG vendor RAW with camera make receives VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV (+0.45 EV),
        // while an explicit 0xC62A tag in a non-DNG TIFF still overrides the default.
        let mut sony_img = sample_raw_image("SONY", "Sony");
        let (meta_vendor, solved_vendor) =
            enrich_dng_calibration_full(&vendor_tiff_no_ev, &mut sony_img);
        assert_eq!(meta_vendor.baseline_exposure_ev, None);
        assert!(
            (solved_vendor.baseline_exposure_ev - VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV).abs()
                < TEST_EV_EPSILON
        );
        let expected_gain = 2.0_f32.powf(VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV);
        assert!((solved_vendor.baseline_exposure_gain - expected_gain).abs() < TEST_EV_EPSILON);
        assert!(
            (sony_img.xyz_to_cam[3][0] - VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV).abs()
                < TEST_EV_EPSILON
        );

        let vendor_tiff_explicit = minimal_tiff_bytes(false, Some(85));
        let mut olympus_img = sample_raw_image("OLYMPUS IMAGING CORP.", "Olympus");
        let (_, solved_explicit) =
            enrich_dng_calibration_full(&vendor_tiff_explicit, &mut olympus_img);
        assert!(
            (solved_explicit.baseline_exposure_ev - EXPLICIT_VENDOR_EV).abs() < TEST_EV_EPSILON
        );
    }
}
