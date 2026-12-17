//! Pure-Rust DNG 1.4–1.7 RAW reader and writer, MIPI CSI-2 `RAW10`/`RAW12`/`RAW16` unpacker,
//! tiled & `SubIFD` decoder, ITU-T T.81 `SOF3` lossless JPEG (`Compression = 7`), lossless Deflate
//! (`Compression = 8`, `Predictor = 2` integer & `Predictor = 3` IEEE `f16`/`f32` float), DNG 1.7
//! JPEG XL (`Compression = 52546`), lossy JPEG (`Compression = 34892`), zero-pixel-move in-place
//! `TAG_XMP` updater, `wide::f32x8` SIMD `OpcodeList1/2/3` & `ProfileGainTableMap` engine, and
//! CIE `CAT16` dual-illuminant color calibration solver.
//!
//! # Example
//!
//! ```rust
//! use dng_io::{
//!     BayerCfa, DngCompressionMode, DngOrientation, DngSize, SensorBlackLevels,
//!     SensorDngMetadata, decode_dng_mosaic, embed_or_update_dng_xmp_in_place,
//!     extract_dng_xmp_slice, write_mosaic_dng,
//! };
//!
//! let size = DngSize { width: 16, height: 12 };
//! let samples: Vec<u16> = (0_u16..(16 * 12)).map(|i| 64 + (i * 5) % 900).collect();
//! let raw_le: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
//!
//! let meta = SensorDngMetadata {
//!     make: "Reference",
//!     model: "BayerSensor",
//!     unique_camera_model: "Reference BayerSensor",
//!     cfa: BayerCfa::Rggb,
//!     orientation: DngOrientation::RightTop,
//!     black_levels: SensorBlackLevels::CfaQuad([64.0; 4]),
//!     camera_white_level: Some(1023),
//!     compression: DngCompressionMode::ArchivalLossless,
//!     ..SensorDngMetadata::default()
//! };
//!
//! let mut dng = Vec::new();
//! write_mosaic_dng(&mut dng, &raw_le, size, &meta).expect("encode lossless DNG");
//!
//! let xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/">recipe-v1</x:xmpmeta>"#;
//! embed_or_update_dng_xmp_in_place(&mut dng, xmp).expect("stamp XMP in place");
//! assert_eq!(extract_dng_xmp_slice(&dng), Some(xmp.as_slice()));
//!
//! let decoded = decode_dng_mosaic(&dng).expect("decode DNG");
//! assert_eq!(decoded.samples, samples);
//! assert_eq!(decoded.cfa, BayerCfa::Rggb);
//! assert_eq!(decoded.orientation, DngOrientation::RightTop);
//! assert_eq!(decoded.white_levels, [1023.0; 4]);
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod archival;
mod calibration;
mod codecs;
mod opcodes;
mod opcodes_lens;
mod profile_tables;
mod raw_image;
mod reader_and_xmp;
mod strip_and_sensor;
mod types;
mod writer;

pub use archival::{
    ArchivalDngBytes, ArchivalDngOutcome, ArchivalDngReport, compress_dng_archival_lossless_bytes,
    compress_dng_archival_lossless_file, finalize_archival_dng_bytes,
    finalize_archival_dng_bytes_with_gps, stamp_dng_gps_and_timestamp_bytes, stamp_dng_gps_bytes,
    write_file_atomically,
};
pub use calibration::{
    ANALOG_BALANCE_CHANNEL_COUNT, ANALOG_BALANCE_RATIONAL_INT_COUNT, BLACK_LEVEL_CHANNEL_COUNT,
    CALIBRATION_MATRIX_DIM, CALIBRATION_MATRIX_LEN, CAT16_M, CAT16_M_INV, CIE_D50_WHITE_XYZ,
    CIE_D65_WHITE_XYZ, CIE_STD_A_WHITE_XYZ, CameraNoiseProfile, ColorReferencePatch,
    D65_TABLE_WHITE_XYZ, DEFAULT_FALLBACK_BLACK_LEVEL, DEFAULT_RBF_RIDGE_LAMBDA,
    DngCalibrationInput, DngColorCalibration, DngDefaultCrop, DngNoiseModel,
    DngRadiometricExposure, ENV_FILMIC_NPROF_DIR, ILLUMINANT_D50, ILLUMINANT_D50_MARKER,
    ILLUMINANT_D65, ILLUMINANT_D65_MARKER, ILLUMINANT_STD_A, INTRINSIC_ELEMENT_COUNT,
    LEGACY_RADIAL_DISTORTION_ELEMENT_COUNT, LENS_DISTORTION_ELEMENT_COUNT,
    MAX_BASELINE_EXPOSURE_EV, MAX_HOT_PIXEL_COUNT, MAX_SPECTRAL_RBF_PATCHES,
    MIN_BASELINE_EXPOSURE_EV, NPROF_FILE_EXTENSION, NPROF_SCHEMA_VERSION, NprofLookupOutcome,
    PRECOMPUTED_CAM_TO_SRGB_MARKER, RAWLOADER_DEFAULT_XYZ_TO_CAM, REC2020_TO_XYZ_D65,
    ResolvedDngLensGeometry, SRATIONAL_MATRIX_INT_COUNT, SRATIONAL_SCALE, SRGB_TO_REC2020,
    SRGB_TO_XYZ_D50, SensorLensCalibrationSource, SensorPixelRect, SpectralRbfCalibration,
    VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV, XYZ_D50_TO_REC2020_D65, XYZ_D50_TO_SRGB,
    XYZ_D65_TO_REC2020, XYZ_D65_TO_SRGB, are_dimensions_same_readout_tier, blend_mat3,
    cat16_adaptation_xyz_matrix, cie_illuminant_xy_from_temp_and_tint,
    compose_calibration_and_color_matrix_srational, compute_camera_to_rec2020_from_rawloader,
    compute_camera_to_srgb_matrix, fuse_user_wb_cat16_into_color_matrix_4x4,
    guard_out_of_locus_rec2020, guard_out_of_locus_rec2020_in_place_simd, illuminant_cct_kelvin,
    illuminant_white_xyz, invert_mat3, lookup_camera_noise_profile,
    lookup_camera_noise_profile_in_dir, lookup_camera_noise_profile_in_dir_with_diagnostics,
    map_hot_pixels_to_raw_buffer, mat3_mul, mat3_vec3, mccamy_cct_from_xy, mired_blend_weight_g,
    normalize_distortion_coefficients, normalize_rows_to_unit_sum, nprof_cache_dir, nprof_filename,
    pack_analog_balance_rational, resolve_default_crop, resolve_sensor_black_levels,
    resolve_sensor_lens_geometry, save_camera_noise_profile, save_camera_noise_profile_to_dir,
    select_srgb_to_xyz_basis, solve_dng_color_calibration, user_wb_cat16_rec2020_matrix,
    validate_srational_3x3,
};
#[cfg(feature = "lossy-jpeg")]
pub use codecs::decode_dng_lossy_jpeg_u16;
#[cfg(feature = "jxl")]
pub use codecs::{
    DecodedDngJxlFrame, decode_dng_jxl_frame, encode_dng_jxl_lossless_gray_u16,
    encode_dng_jxl_lossless_rgb_u16,
};
pub use codecs::{
    DecodedLosslessJpeg, TIFF_COMPRESSION_ADOBE_DEFLATE, TIFF_COMPRESSION_DEFLATE_LEGACY,
    TIFF_COMPRESSION_JPEG_XL, TIFF_COMPRESSION_JPEG_XL_LEGACY, TIFF_COMPRESSION_LOSSLESS_JPEG,
    TIFF_COMPRESSION_LOSSY_JPEG, TIFF_COMPRESSION_NONE, TIFF_PREDICTOR_FLOATING_POINT,
    TIFF_PREDICTOR_HORIZONTAL, TIFF_PREDICTOR_NONE, TIFF_SAMPLE_FORMAT_IEEEFP,
    TIFF_SAMPLE_FORMAT_UINT, decode_lossless_jpeg, dng_fp24_be_to_f32, encode_lossless_jpeg,
    encode_predictor3_row, pack_f32_to_f16_le_bytes, undo_predictor3_rows,
    unpack_ieee_float_samples, unpack_uint_rows,
};
pub use opcodes::{
    DngAreaSpec, DngFixBadPixelsConstantOpcode, DngFixBadPixelsListOpcode, DngGainMapOpcode,
    DngLineCalibOpcode, DngMapPolynomialOpcode, DngMapTableOpcode, DngProfileGainTableMap,
    DngTrimBoundsOpcode, LensShadingGrid, LineCalibKind, OpcodeId, PackedDngGainMap,
    TAG_PROFILE_GAIN_TABLE_MAP, TrimmedPlane, XYZ_D50_TO_RIMM,
    apply_extracted_gain_maps_to_samples, apply_opcode_list1_pre_black_cfa,
    apply_opcode_list2_linear_cfa, apply_opcode_list3_linear_rgb,
    apply_poly_and_line_opcodes_cfa_f32_simd, apply_stage1_defect_and_table_opcodes_u16,
    apply_trim_bounds_f32, apply_trim_bounds_rgb_f32, apply_trim_bounds_u16,
    build_gain_map_opcode_list2, build_hot_pixel_opcode_list1, encode_dng_opcode_list_stream,
    pack_dng_gain_maps_for_gpu,
};
pub use opcodes_lens::{
    DngFixVignetteRadialOpcode, DngOpcodeLists, DngStage3LensSpec, DngWarpFisheyeOpcode,
    DngWarpRectilinear2Opcode, DngWarpRectilinear2Plane, DngWarpRectilinearOpcode,
    LANCZOS3_LUT_INTERVALS, LANCZOS3_LUT_LEN, ParsedDngOpcodeSlice, WARP_RECTILINEAR2_RADIAL_TERMS,
    apply_fix_vignette_radial_cfa_f32_simd, apply_fix_vignette_radial_rgb_f32_simd,
    apply_warp_fisheye_rgb_f32, apply_warp_rectilinear_rgb_f32_simd,
    apply_warp_rectilinear2_rgb_f32_simd, build_camera2_warp_rectilinear_opcode_list3,
    eval_warp_fisheye_source_coord, eval_warp_rectilinear2_source_coord,
    parse_dng_opcode_list_gain_maps, parse_dng_opcode_slice, sample_lanczos3_rgb_f32,
};
pub use profile_tables::{
    DngHueSatEntry, DngHueSatMap, DngHueSatMapDims, DngProfileTableEncoding,
    DngProfileTableWarning, DngProfileTables, DngProfileToneCurve, MAX_HUE_SAT_AXIS_DIVS,
    MAX_HUE_SAT_MAP_ENTRIES, MAX_PROFILE_TONE_CURVE_POINTS, PROPHOTO_D50_TO_REC2020_D65,
    REC2020_D65_TO_PROPHOTO_D50, RIMM_TO_XYZ_D50, TAG_PROFILE_HUE_SAT_MAP_DATA_1,
    TAG_PROFILE_HUE_SAT_MAP_DATA_2, TAG_PROFILE_HUE_SAT_MAP_DIMS, TAG_PROFILE_HUE_SAT_MAP_ENCODING,
    TAG_PROFILE_LOOK_TABLE_DATA, TAG_PROFILE_LOOK_TABLE_DIMS, TAG_PROFILE_LOOK_TABLE_ENCODING,
    TAG_PROFILE_NAME, TAG_PROFILE_TONE_CURVE, apply_hue_sat_map_prophoto_slice,
    apply_profile_tables_camera_to_rec2020_slice, apply_profile_tables_rec2020_in_place,
    apply_profile_tone_curve_slice, hsv_to_prophoto_rgb, prophoto_rgb_to_hsv,
};
pub use raw_image::{RawCfa, RawImage, RawImageData, RawOrientation};
pub use reader_and_xmp::{
    DecodedDngLinearRaw, DecodedDngMosaic, DecodedDngXTransMosaic, DngTiffMetadata,
    MAX_TIFF_XMP_TAG_BYTES, decode_dng_linear_raw, decode_dng_mosaic, decode_dng_xtrans_mosaic,
    describe_unsupported_raw_container, embed_or_update_dng_xmp, embed_or_update_dng_xmp_in_place,
    extract_dng_noise_and_iso, extract_dng_profile_tables, extract_dng_tiff_metadata,
    extract_dng_tiff_orientation, extract_dng_xmp_slice, extract_explicit_dng_noise_profile_model,
    extract_optional_dng_noise_model, is_canon_cr3_container, is_true_adobe_dng,
    parse_noise_profile_planes_for_cfa, parse_noise_profile_planes_to_rgb,
    parse_raw_tiff_ifd0_orientation, resolve_dng_noise_model,
};
pub use strip_and_sensor::{
    ANDROID_IMAGE_FORMAT_RAW_SENSOR, ANDROID_IMAGE_FORMAT_RAW10, ANDROID_IMAGE_FORMAT_RAW12,
    DEFAULT_BLACK_LEVEL, DngCompressionMode, RAW10_MAX_SAMPLE, RAW12_MAX_SAMPLE, RAW16_MAX_SAMPLE,
    SampleByteOrder, SensorBlackLevels, SensorPlaneInput, SensorRawFormat, collect_strips,
    compress_cfa_strips_deflate, compress_float_strips_deflate_pred3, inflate_strip,
    inflate_strip_exact, normalize_deflate_dng_for_rawloader, optimal_cfa_rows_per_strip,
    pack_raw10_samples, pack_raw12_samples, remap_rggb_black_levels_to_cfa,
    resolve_native_white_and_black_scale, unpack_sensor_raw_to_le_bytes,
};
pub use types::{
    BayerCfa, CfaColor, DngError, DngErrorKind, DngOrientation, DngRect, DngSize, DngTimestamp,
    RawCfaLayout, Srational, Urational, XTRANS_CFA_DIM, XTRANS_CFA_LEN, XTransCfaPattern,
    orient_region,
};
#[cfg(feature = "jxl")]
pub use writer::write_mosaic_dng_jxl17;
pub use writer::{
    ANALOG_BALANCE_TAG, BASELINE_EXPOSURE_EPSILON_EV, BLACK_LEVEL_TAG, CAMERA_CALIBRATION_1_TAG,
    CAMERA_CALIBRATION_2_TAG, CFA_PATTERN_TAG, CFA_REPEAT_PATTERN_DIM_TAG, CaptureAcquisition,
    DEFAULT_CROP_ORIGIN_TAG, DEFAULT_CROP_SIZE_TAG, DEFAULT_DNG_MAKE, DEFAULT_DNG_MODEL,
    DNG_BACKWARD_VERSION_TAG, DNG_VERSION_TAG, DngExportOptions, DngGps, DngProfileAndCfaSpec,
    LINEARIZATION_TABLE_TAG, NEUTRAL_POST_RAW_SENSITIVITY_BOOST, PostRawExposureMetadata,
    SensorDngMetadata, SensorDngOpticalCalibration, TAG_BASELINE_EXPOSURE, TAG_GPS_IFD_POINTER,
    TAG_NOISE_PROFILE, TAG_OPCODE_LIST_1, TAG_OPCODE_LIST_2, TAG_OPCODE_LIST_3,
    TAG_RECOMMENDED_EXPOSURE_INDEX, TAG_SENSITIVITY_TYPE, TAG_XMP, UNIQUE_CAMERA_MODEL_TAG,
    WHITE_LEVEL_TAG, export_dng, export_dng_with_options, write_float16_mosaic_dng,
    write_mosaic_dng, write_mosaic_dng_with_calibration, write_mosaic_dng_with_post_raw_exposure,
    write_mosaic_dng_with_profile_and_cfa, write_sensor_raw_dng,
    write_sensor_raw_dng_with_calibration, write_sensor_raw_dng_with_post_raw_exposure,
};
