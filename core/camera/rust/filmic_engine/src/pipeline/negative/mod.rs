//! Shared RAW negative decode layer: `fast_filmic_dng` / `rawloader` decode -> `ActiveArea` crop
//! -> `OpcodeList1` -> 3-pass `bayer_prepare_and_hlrecon` (`SceneLinearRawPayload`) -> burst merge
//! -> RGGB alignment. Every DNG/RAW development path goes through here.

mod burst;
pub mod burst_hdr;
mod calibrate;
pub(crate) mod deflate_dng;
mod dng_bridge;
mod fast_filmic_dng;
mod linear_raw_dng;
mod quad_bayer;
pub mod raf_xtrans;
mod raw_mosaic_ops;
#[cfg(not(target_arch = "wasm32"))]
pub mod rawler_decode;
pub mod scene_linear;
mod uncalibrated_wb;

use std::sync::Arc;

use dng_io::{RawImage, RawImageData};

#[cfg(test)]
pub(crate) use self::calibrate::cpu_calibrate_mosaic_reference_for_test;
#[cfg(test)]
use self::calibrate::{apply_camera_to_srgb_on_mosaic, linear_to_srgb_scalar};
#[cfg(test)]
use self::raw_mosaic_ops::normalized_mosaic_with_gain_maps;
#[cfg(test)]
pub(crate) use self::scene_linear::register_post_demosaic_lens_opcodes;
pub(super) use self::uncalibrated_wb::{
    merge_dng_burst_to_rggb_le_bytes, try_develop_dng_raw_to_rgb,
};
pub use self::{
    burst::{
        decode_dng_burst_frame, infer_bayer_dimensions, merge_burst_mosaics_hdr, merge_mosaics,
        merge_mosaics_resampled, normalize_burst_raw_frames,
    },
    burst_hdr::{
        BurstMergeFrame, FrameRadiometricExposure, WarpedSameColorCfa,
        extract_dng_radiometric_exposure, merge_dng_burst_bytes_streaming,
        merge_linear_cfa_burst_wiener_hdr, resample_same_color_cfa_subgrid,
        wiener_ghost_rejection_weight,
    },
    quad_bayer::{
        is_quad_bayer_mosaic, is_quad_bayer_mosaic_calibrated, remosaic_quad_bayer_in_place,
        remosaic_quad_bayer_linear_f32_in_place, remosaic_quad_bayer_with_phase_blacks_f32,
    },
    raf_xtrans::{
        FUJI_RAF_MAGIC, decode_rawloader_xtrans_image, has_custom_raw_sensor_calibration,
    },
    raw_mosaic_ops::normalized_mosaic,
    scene_linear::{
        DecodedLinearRawDng, SceneLinearRawPayload, crop_raw_image_to_active_area,
        quantize_linear_cfa_f32_to_u16_simd, run_capture_deconv_rl_gpu_or_simd_in_place,
        run_prepare_and_hlrecon_gpu_or_simd,
        run_prepare_and_hlrecon_gpu_or_simd_with_explicit_noise,
        run_prepare_and_hlrecon_gpu_or_simd_with_noise_and_dpc,
        run_vst_wavelet_denoise_gpu_or_simd_in_place, shift_phase_slots,
        transform_camera_rgb_to_linear_rec2020_in_place_simd, try_decode_linear_raw_dng,
        try_decode_linear_raw_dng_with_recipe,
    },
};
use self::{
    calibrate::{MosaicCalibContext, calibrate_mosaic_samples_with_gain_maps},
    dng_bridge::{
        FullDngDecodeSpec, decode_full_dng_spec, format_unsupported_tiff_cfa_diagnostic,
        is_unsupported_camera_or_codec_fallback, prepare_pre_normalized_cfa_f32,
        should_build_scene_linear_payload, spec_from_decoded_dng_io,
    },
    quad_bayer::{
        remosaic_quad_bayer_for_prepare_if_needed, remosaic_quad_bayer_raw_image_if_needed,
    },
    raw_mosaic_ops::size_of_image,
    uncalibrated_wb::calibrate_uncalibrated_wb_with_highlight_recon,
};
pub(crate) use self::{
    raf_xtrans::{apply_xtrans_black_pedestal_in_place, try_decode_rawloader_xtrans_bytes},
    scene_linear::clone_oriented_post_demosaic_lens_opcodes,
};
#[cfg(test)]
use super::cfa::CfaColor;
#[cfg(test)]
use super::dng_opcode::enrich_dng_calibration_extracting_gain_maps;
pub use super::dng_opcode::{
    DngNoiseModel, VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV, describe_unsupported_raw_container,
    extract_dng_noise_and_iso, extract_dng_tiff_orientation, extract_optional_dng_noise_model,
    is_canon_cr3_container, resolve_dng_noise_model,
};
use super::{
    cfa::BayerCfa,
    dng_opcode::{
        DngGainMapOpcode, apply_extracted_gain_maps, apply_fix_vignette_radial_cfa_f32_simd,
        apply_opcode_list1_pre_black_cfa, compute_camera_to_srgb_matrix, decode_dng_io_mosaic,
        enrich_dng_calibration_from_bytes,
    },
    raw::{BayerPrepareHlreconConfig, RawCalibration, RawWhiteBalance},
};
#[cfg(test)]
use crate::capture::transform::PixelRect;
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        transform::{PixelSize, TiffOrientation},
    },
    constants::{
        CFA_CHANNELS, CFA_U16_MAX_F32, MIN_TIFF_HEADER_BYTES, TIFF_BE_HEADER, TIFF_LE_HEADER,
    },
};

/// Components per pixel of a Bayer mosaic.
const BAYER_COMPONENTS_PER_PIXEL: usize = 1;
const TIFF_FIRST_IFD_OFFSET: usize = 4;
const TIFF_IFD_COUNT_BYTES: usize = 2;
const TIFF_IFD_ENTRY_BYTES: usize = 12;
const TIFF_IFD_NEXT_BYTES: usize = 4;

/// Single-channel Bayer mosaic carrying both legacy 16-bit samples (bit-exact on uncalibrated
/// archival DNGs) and an `Arc`-shared [`SceneLinearRawPayload`] for calibrated scene-referred DNGs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawMosaic {
    /// Stored active sensor size.
    pub size: PixelSize,
    /// Bayer layout of the stored samples.
    pub cfa: BayerCfa,
    /// Row-major 16-bit samples.
    pub samples: Vec<u16>,
    /// Optional calibrated DNG `NoiseProfile` (`0xC761`) / EXIF ISO sensor noise model.
    pub dng_noise: Option<DngNoiseModel>,
    /// Optional unbounded scene-linear `f32` CFA + camera calibration + `OpcodeList3` (`O(1)` clone).
    pub scene_linear: Option<Arc<SceneLinearRawPayload>>,
}

/// Mosaic transformed so its layout is RGGB, ready for the development kernels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignedMosaic {
    /// Size of the stored negative before alignment.
    pub stored_size: PixelSize,
    /// Size after alignment (width/height swap for transposing alignments).
    pub aligned_size: PixelSize,
    /// Transform from stored pixels to aligned pixels; undo it with `alignment.inverse()`.
    pub alignment: TiffOrientation,
    /// Row-major 16-bit little-endian samples in RGGB layout.
    pub samples_le: Vec<u8>,
    /// Optional calibrated DNG `NoiseProfile` (`0xC761`) / EXIF ISO sensor noise model.
    pub dng_noise: Option<DngNoiseModel>,
    /// Optional RGGB-aligned unbounded scene-linear `f32` CFA + camera calibration + `OpcodeList3`.
    pub scene_linear: Option<Arc<SceneLinearRawPayload>>,
}

fn validate_root_tiff_ifd0_bounds(bytes: &[u8]) -> Result<(), CaptureError> {
    if bytes.len() < MIN_TIFF_HEADER_BYTES {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!(
                "RAW buffer ({} bytes) is shorter than 8-byte header",
                bytes.len()
            ),
        ));
    }
    let little_endian = if bytes.starts_with(TIFF_LE_HEADER) {
        true
    } else if bytes.starts_with(TIFF_BE_HEADER) {
        false
    } else {
        return Ok(());
    };
    let first_ifd_bytes = [
        bytes[TIFF_FIRST_IFD_OFFSET],
        bytes[TIFF_FIRST_IFD_OFFSET + 1],
        bytes[TIFF_FIRST_IFD_OFFSET + 2],
        bytes[TIFF_FIRST_IFD_OFFSET + 3],
    ];
    let first_ifd_u32 = if little_endian {
        u32::from_le_bytes(first_ifd_bytes)
    } else {
        u32::from_be_bytes(first_ifd_bytes)
    };
    let first_ifd = usize::try_from(first_ifd_u32).map_err(|_| {
        CaptureError::new(CaptureErrorKind::Decode, "TIFF IFD0 offset overflows usize")
    })?;
    if first_ifd < MIN_TIFF_HEADER_BYTES {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!("invalid TIFF IFD0 offset {first_ifd} (< {MIN_TIFF_HEADER_BYTES})"),
        ));
    }
    let count_slice = bytes
        .get(first_ifd..first_ifd.saturating_add(TIFF_IFD_COUNT_BYTES))
        .ok_or_else(|| {
            CaptureError::new(
                CaptureErrorKind::Decode,
                format!(
                    "TIFF IFD0 offset {first_ifd} exceeds buffer length {}",
                    bytes.len()
                ),
            )
        })?;
    let entry_count = usize::from(if little_endian {
        u16::from_le_bytes([count_slice[0], count_slice[1]])
    } else {
        u16::from_be_bytes([count_slice[0], count_slice[1]])
    });
    let ifd0_end = first_ifd
        .checked_add(TIFF_IFD_COUNT_BYTES)
        .and_then(|pos| pos.checked_add(entry_count.checked_mul(TIFF_IFD_ENTRY_BYTES)?))
        .and_then(|pos| pos.checked_add(TIFF_IFD_NEXT_BYTES))
        .ok_or_else(|| {
            CaptureError::new(CaptureErrorKind::Decode, "TIFF IFD0 byte length overflows")
        })?;
    if ifd0_end > bytes.len() {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!(
                "truncated TIFF IFD0 ({first_ifd}..{ifd0_end}) exceeds buffer length {}",
                bytes.len()
            ),
        ));
    }
    Ok(())
}

/// Repairs `rawloader`'s unpopulated fourth black-level slot (`RGBE` order) when computing
/// masked optical-black averages for 3-color Bayer mosaics. `rawloader::RawImage::new` maps pixels
/// with `cfa.color_at(r, c) -> 0..=2`, leaving `avg[3]/count[3] = NaN as u16 = 0` (`[bR, bG, bB, 0]`)
/// on cameras with optical-black borders (e.g. Canon `.CR2`).
#[cfg(any(target_arch = "wasm32", test))]
fn normalize_rawloader_bayer_blacklevels(image: &mut RawImage) {
    if image.cpp == BAYER_COMPONENTS_PER_PIXEL
        && image.blacklevels[3] == 0
        && image.blacklevels[0] > 0
        && image.blacklevels[1] > 0
        && image.blacklevels[2] > 0
        && super::cfa::bayer_cfa_from_rawloader(&image.cfa).is_ok()
    {
        image.blacklevels[3] = image.blacklevels[1];
    }
}

#[cfg(any(target_arch = "wasm32", test))]
fn rawloader_image_to_dng_io(img: rawloader::RawImage) -> RawImage {
    let orientation = match img.orientation {
        rawloader::Orientation::Normal => dng_io::RawOrientation::Normal,
        rawloader::Orientation::HorizontalFlip => dng_io::RawOrientation::HorizontalFlip,
        rawloader::Orientation::Rotate180 => dng_io::RawOrientation::Rotate180,
        rawloader::Orientation::VerticalFlip => dng_io::RawOrientation::VerticalFlip,
        rawloader::Orientation::Transpose => dng_io::RawOrientation::Transpose,
        rawloader::Orientation::Rotate90 => dng_io::RawOrientation::Rotate90,
        rawloader::Orientation::Transverse => dng_io::RawOrientation::Transverse,
        rawloader::Orientation::Rotate270 => dng_io::RawOrientation::Rotate270,
        rawloader::Orientation::Unknown => dng_io::RawOrientation::Unknown,
    };
    let data = match img.data {
        rawloader::RawImageData::Integer(v) => RawImageData::Integer(v),
        rawloader::RawImageData::Float(v) => RawImageData::Float(v),
    };
    RawImage {
        make: img.make,
        model: img.model,
        clean_make: img.clean_make,
        clean_model: img.clean_model,
        width: img.width,
        height: img.height,
        cpp: img.cpp,
        wb_coeffs: img.wb_coeffs,
        whitelevels: img.whitelevels,
        blacklevels: img.blacklevels,
        xyz_to_cam: img.xyz_to_cam,
        cfa: dng_io::RawCfa::new(&img.cfa.name),
        crops: img.crops,
        blackareas: img.blackareas,
        orientation,
        data,
    }
}

#[cfg(any(target_arch = "wasm32", test))]
fn decode_rawloader_catch_unwind(bytes: &[u8]) -> Result<RawImage, CaptureError> {
    if let Some(unsupported_msg) = describe_unsupported_raw_container(bytes) {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedFormat,
            unsupported_msg,
        ));
    }
    let normalized = deflate_dng::normalize_deflate_dng_for_rawloader(bytes)?;
    validate_root_tiff_ifd0_bounds(normalized.as_ref())?;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut cursor = std::io::Cursor::new(normalized.as_ref());
        rawloader::decode(&mut cursor)
    }));
    match result {
        Ok(Ok(raw_img)) => {
            let mut image = rawloader_image_to_dng_io(raw_img);
            normalize_rawloader_bayer_blacklevels(&mut image);
            Ok(image)
        }
        Ok(Err(err)) => Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!("rawloader decode failed: {err}"),
        )),
        Err(payload) => {
            let msg = if let Some(s) = payload.downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "unknown panic".to_string()
            };
            Err(CaptureError::new(
                CaptureErrorKind::Decode,
                format!("rawloader decode panicked ({msg})"),
            ))
        }
    }
}

fn try_decode_dng_io_raw_image(bytes: &[u8]) -> Option<Result<RawImage, dng_io::DngError>> {
    let is_tiff = bytes.starts_with(TIFF_LE_HEADER) || bytes.starts_with(TIFF_BE_HEADER);
    if !is_tiff || validate_root_tiff_ifd0_bounds(bytes).is_err() {
        return None;
    }
    Some(decode_dng_io_mosaic(bytes).map(|decoded| {
        let mut spec = spec_from_decoded_dng_io(decoded);
        run_stage1_integer_opcodes(&mut spec);
        if spec.pre_normalized_cfa.is_none() && !spec.opcodes.opcode_list_2.is_empty() {
            apply_extracted_gain_maps(&spec.opcodes.opcode_list_2, &mut spec.image);
        }
        remosaic_quad_bayer_raw_image_if_needed(&mut spec.image);
        spec.image
    }))
}

#[cfg(test)]
fn decode_raw_image_and_gain_maps_via_rawloader(
    bytes: &[u8],
) -> Result<(RawImage, Vec<DngGainMapOpcode>), CaptureError> {
    let mut image = decode_rawloader_catch_unwind(bytes)?;
    let gain_maps = enrich_dng_calibration_extracting_gain_maps(bytes, &mut image);
    Ok((image, gain_maps))
}

#[cfg(test)]
pub(crate) fn decode_raw_image_and_gain_maps(
    bytes: &[u8],
) -> Result<(RawImage, Vec<DngGainMapOpcode>), CaptureError> {
    if let Some(fast_result) =
        fast_filmic_dng::try_decode_fast_filmic_dng_image_and_gain_maps(bytes)
    {
        fast_result
    } else {
        decode_raw_image_and_gain_maps_via_rawloader(bytes)
    }
}

/// Decodes a DNG or camera RAW file using `fast_filmic_dng` when eligible, `dng_io` for Adobe DNGs
/// and TIFF/CFA fallbacks, and native `rawler` (`rawloader` on `wasm32`) for vendor camera RAWs.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::UnsupportedFormat`] for unsupported containers or codecs and
/// [`CaptureErrorKind::Decode`] if decoding fails or panics.
pub fn decode_raw_image(bytes: &[u8]) -> Result<RawImage, CaptureError> {
    if let Some(fast_result) =
        fast_filmic_dng::try_decode_fast_filmic_dng_image_and_gain_maps(bytes)
    {
        let (mut img, gain_maps) = fast_result?;
        if !gain_maps.is_empty() {
            apply_extracted_gain_maps(&gain_maps, &mut img);
        }
        remosaic_quad_bayer_raw_image_if_needed(&mut img);
        return Ok(img);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        validate_root_tiff_ifd0_bounds(bytes)?;
        let is_dng = dng_io::is_true_adobe_dng(bytes);
        if is_dng && let Some(dng_res) = try_decode_dng_io_raw_image(bytes) {
            match dng_res {
                Ok(img) => return Ok(img),
                Err(err) => {
                    log::debug!("decode_raw_image dng_io falling back to rawler: {err}");
                }
            }
        }
        match rawler_decode::decode_with_rawler(bytes) {
            Ok(mut decoded) => {
                enrich_dng_calibration_from_bytes(bytes, &mut decoded.image);
                remosaic_quad_bayer_raw_image_if_needed(&mut decoded.image);
                Ok(decoded.image)
            }
            Err(rawler_err) => {
                if is_canon_cr3_container(bytes) {
                    return Err(rawler_err);
                }
                if !is_dng && let Some(dng_res) = try_decode_dng_io_raw_image(bytes) {
                    match dng_res {
                        Ok(img) => return Ok(img),
                        Err(dng_err) => {
                            if rawler_err.kind == CaptureErrorKind::UnsupportedFormat
                                || is_unsupported_camera_or_codec_fallback(
                                    &rawler_err.detail,
                                    &dng_err,
                                )
                            {
                                return Err(CaptureError::new(
                                    CaptureErrorKind::UnsupportedFormat,
                                    format_unsupported_tiff_cfa_diagnostic(
                                        bytes,
                                        &rawler_err.detail,
                                        &dng_err,
                                    ),
                                ));
                            }
                            log::debug!(
                                "decode_raw_image dng_io fallback skipped after rawler error: {dng_err}"
                            );
                        }
                    }
                }
                Err(rawler_err)
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    decode_raw_image_wasm(bytes)
}

#[cfg(target_arch = "wasm32")]
fn decode_raw_image_wasm(bytes: &[u8]) -> Result<RawImage, CaptureError> {
    if is_canon_cr3_container(bytes) {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedFormat,
            "Canon CR3 RAW files are not yet supported in the browser (open in the native Filmic app on Android, iOS, macOS, Linux, or Windows, or convert to DNG).",
        ));
    }
    match decode_rawloader_catch_unwind(bytes) {
        Ok(mut img) => {
            enrich_dng_calibration_from_bytes(bytes, &mut img);
            remosaic_quad_bayer_raw_image_if_needed(&mut img);
            Ok(img)
        }
        Err(raw_err) => {
            if raw_err.kind != CaptureErrorKind::UnsupportedFormat
                && let Some(dng_res) = try_decode_dng_io_raw_image(bytes)
            {
                match dng_res {
                    Ok(img) => return Ok(img),
                    Err(dng_err) => {
                        if is_unsupported_camera_or_codec_fallback(&raw_err.detail, &dng_err) {
                            return Err(CaptureError::new(
                                CaptureErrorKind::UnsupportedFormat,
                                format_unsupported_tiff_cfa_diagnostic(
                                    bytes,
                                    &raw_err.detail,
                                    &dng_err,
                                ),
                            ));
                        }
                        log::debug!(
                            "decode_raw_image dng_io fallback skipped after rawloader error: {dng_err}"
                        );
                    }
                }
            }
            Err(raw_err)
        }
    }
}

fn take_bayer_mosaic_samples(
    image: &mut RawImage,
) -> Result<(PixelSize, BayerCfa, Vec<u16>), CaptureError> {
    let size = size_of_image(image)?;
    if image.cpp != BAYER_COMPONENTS_PER_PIXEL {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedFormat,
            format!(
                "RAW has {} components per pixel; only Bayer mosaics are supported",
                image.cpp
            ),
        ));
    }
    let cfa = crate::pipeline::cfa::bayer_cfa_from_rawloader(&image.cfa)?;
    let expected = usize::try_from(size.pixel_count()).map_err(|_| {
        CaptureError::new(
            CaptureErrorKind::Decode,
            format!("RAW {size:?} does not fit in memory"),
        )
    })?;
    let RawImageData::Integer(samples) =
        std::mem::replace(&mut image.data, RawImageData::Integer(Vec::new()))
    else {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedFormat,
            "floating-point RAW data is not supported",
        ));
    };
    if samples.len() != expected {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!("RAW has {} samples for {size:?}", samples.len()),
        ));
    }
    Ok((size, cfa, samples))
}

fn normalize_uncalibrated_mosaic_samples(
    image: &RawImage,
    cfa: BayerCfa,
    white_balance: RawWhiteBalance,
    gain_maps: &[DngGainMapOpcode],
    samples: &mut [u16],
) {
    let calibration = RawCalibration {
        cfa: &image.cfa,
        blacklevels: &image.blacklevels,
        whitelevels: &image.whitelevels,
        white_balance,
    };
    let ctx = MosaicCalibContext {
        width: image.width,
        height: image.height,
        cfa,
        xyz_to_cam: &image.xyz_to_cam,
        blacklevels: image.blacklevels,
        whitelevels: image.whitelevels,
        calibration: &calibration,
        gain_maps,
    };
    let uncalibrated_wb =
        !white_balance.is_identity() && compute_camera_to_srgb_matrix(&image.xyz_to_cam).is_none();
    if uncalibrated_wb {
        calibrate_uncalibrated_wb_with_highlight_recon(&ctx, samples);
    } else {
        calibrate_mosaic_samples_with_gain_maps(&ctx, samples);
    }
}

/// Extracts a WB-scaled [`DngNoiseModel`] ONLY when an explicit DNG `NoiseProfile` (`0xC761`) tag
/// is present in `bytes`, returning `None` when only nominal EXIF ISO (`0x8827`/`0x8832`) exists.
#[must_use]
pub fn extract_explicit_dng_noise_profile_model(bytes: &[u8]) -> Option<DngNoiseModel> {
    DngNoiseModel::extract_explicit_dng_noise_profile_model(bytes)
}

#[derive(Clone, Copy)]
struct RawSensorPrepCal {
    black_pedestal: f32,
    dpc_threshold: f32,
    hlrecon: raw_develop::HlreconConfig,
}

impl RawSensorPrepCal {
    const DEFAULT: Self = Self {
        black_pedestal: raw_develop::constants::DEFAULT_RAW_BLACK_PEDESTAL,
        dpc_threshold: raw_develop::constants::DEFAULT_RAW_DPC_THRESHOLD,
        hlrecon: raw_develop::HlreconConfig::DEFAULT,
    };

    const fn from_recipe(recipe: &crate::recipe::FilmRecipe) -> Self {
        Self {
            black_pedestal: recipe.black_level,
            dpc_threshold: recipe.dpc_threshold,
            hlrecon: recipe.resolved_hlrecon_config(),
        }
    }
}

fn build_prepared_scene_linear_mosaic(
    (size, cfa): (PixelSize, BayerCfa),
    (dng_noise, pre_wb_explicit_noise_ab): (Option<DngNoiseModel>, Option<(f32, f32)>),
    mut spec: FullDngDecodeSpec,
    (eff_blacks, eff_whites): ([f32; CFA_CHANNELS], [f32; CFA_CHANNELS]),
    (eff_op2, raw_samples): (&[DngGainMapOpcode], &[u16]),
    exposure: FrameRadiometricExposure,
    (populate_u16_samples, prep_cal): (bool, RawSensorPrepCal),
) -> RawMosaic {
    let (w, h) = (spec.image.width, spec.image.height);
    let (hot_pixel_filter, dpc_scale) =
        raw_develop::constants::resolve_dpc_hot_pixel_scale(prep_cal.dpc_threshold);
    let mut cfa_f32 = if let Some(mut pre) = spec.pre_normalized_cfa.take() {
        raf_xtrans::apply_prenorm_bayer_black_pedestal_in_place(&mut pre, prep_cal.black_pedestal);
        prepare_pre_normalized_cfa_f32(
            pre,
            (w, h),
            cfa,
            spec.color_calib.wb_gains,
            eff_op2,
            (
                hot_pixel_filter,
                dpc_scale,
                pre_wb_explicit_noise_ab,
                prep_cal.hlrecon,
            ),
        )
    } else {
        let cfg = BayerPrepareHlreconConfig {
            width: w,
            height: h,
            cfa,
            phase_black_levels: eff_blacks,
            phase_white_levels: eff_whites,
            wb_gains_rgb: spec.color_calib.wb_gains,
            kappa_rgb: [1.0, 1.0, 1.0],
            opcode_list_2: eff_op2,
            hot_pixel_filter,
            highlight_recon: true,
        }
        .with_black_pedestal(prep_cal.black_pedestal);
        scene_linear::run_prepare_and_hlrecon_gpu_or_simd_with_noise_dpc_and_hlrecon(
            &cfg,
            raw_samples,
            pre_wb_explicit_noise_ab,
            dpc_scale,
            prep_cal.hlrecon,
        )
    };
    crate::pipeline::dng_opcode::apply_stage2_poly_and_line_opcodes_cfa_f32(
        &mut cfa_f32,
        w,
        h,
        &spec.opcodes.map_polynomials_2,
        &spec.opcodes.line_calibs_2,
    );
    apply_fix_vignette_radial_cfa_f32_simd(&spec.opcodes.vignette_radial_2, w, h, &mut cfa_f32);
    if dng_noise.is_none()
        && let Some(ob_var) = spec.masked_read_var_rgb
    {
        scene_linear::record_dng_masked_read_var_in_ring(&cfa_f32, ob_var);
    }
    let samples = if populate_u16_samples {
        quantize_linear_cfa_f32_to_u16_simd(&cfa_f32, spec.color_calib.baseline_exposure_gain)
    } else {
        Vec::new()
    };
    let mut combined_warps = spec.opcodes.warp_rectilinear_2;
    combined_warps.extend(spec.opcodes.warp_rectilinear_3);
    let mut combined_warps2 = spec.opcodes.warp_rectilinear2_2;
    combined_warps2.extend(spec.opcodes.warp_rectilinear2_3);
    let sl_arc = Arc::new(
        SceneLinearRawPayload::with_embedded_metadata(
            cfa_f32,
            spec.color_calib,
            spec.opcodes.opcode_list_3,
            &spec.opcodes.vignette_radial_3,
            &combined_warps,
            &spec.opcodes.warp_fisheye_3,
            Some(burst_hdr::to_embedded_exposure(exposure)),
        )
        .with_warp_rectilinear2(&combined_warps2)
        .with_trim_bounds_3(&spec.opcodes.trim_bounds_3),
    );
    RawMosaic {
        size,
        cfa,
        samples,
        dng_noise,
        scene_linear: Some(sl_arc),
    }
}

/// Decodes a DNG or camera RAW buffer directly into a calibrated [`RawMosaic`] carrying its
/// unbounded `f32` [`SceneLinearRawPayload`] (4-phase `BlackLevel`, `ActiveArea` crop, separated
/// `OpcodeList1/2/3`, embedded exposure/orientation/Stage-3 lens opcodes, and Opposed `HLRecon`).
///
/// # Errors
///
/// Returns a [`CaptureError`] if decoding or mosaic normalization fails.
pub fn decode_dng_mosaic(bytes: &[u8]) -> Result<RawMosaic, CaptureError> {
    decode_dng_mosaic_inner(bytes, true, RawSensorPrepCal::DEFAULT, |_| ())
        .map(|(mosaic, ())| mosaic)
}

/// Streaming burst variant omitting the redundant `width * height * 2` `u16` buffer on scene-linear frames.
pub(super) fn decode_dng_mosaic_for_burst_stream(bytes: &[u8]) -> Result<RawMosaic, CaptureError> {
    decode_dng_mosaic_inner(bytes, false, RawSensorPrepCal::DEFAULT, |_| ())
        .map(|(mosaic, ())| mosaic)
}

/// Decodes a DNG or camera RAW buffer in a single pass, invoking `inspect_raw_image` on the
/// `ActiveArea`-cropped [`RawImage`] before moving its sample buffers into mosaic preparation.
///
/// # Errors
///
/// Returns a [`CaptureError`] if decoding or mosaic normalization fails.
pub(crate) fn decode_dng_mosaic_with_inspector_options<T, F>(
    bytes: &[u8],
    populate_u16_samples: bool,
    recipe: Option<&crate::recipe::FilmRecipe>,
    inspect_raw_image: F,
) -> Result<(RawMosaic, T), CaptureError>
where
    F: FnOnce(&RawImage) -> T,
{
    let prep_cal = recipe.map_or(RawSensorPrepCal::DEFAULT, RawSensorPrepCal::from_recipe);
    decode_dng_mosaic_inner(bytes, populate_u16_samples, prep_cal, inspect_raw_image)
}

fn run_stage1_integer_opcodes(spec: &mut FullDngDecodeSpec) {
    if spec.pre_normalized_cfa.is_some() {
        return;
    }
    if spec.opcodes.has_stage1_defect_or_table_opcodes()
        && let RawImageData::Integer(ref mut samples) = spec.image.data
    {
        crate::pipeline::dng_opcode::apply_stage1_defect_and_table_opcodes_u16(
            samples,
            spec.image.width,
            spec.image.height,
            &spec.opcodes.bad_pixels_const_1,
            &spec.opcodes.bad_pixels_list_1,
            &spec.opcodes.map_tables_1,
        );
    }
    if !spec.opcodes.opcode_list_1.is_empty()
        && let RawImageData::Integer(ref mut samples) = spec.image.data
    {
        apply_opcode_list1_pre_black_cfa(
            &spec.opcodes.opcode_list_1,
            spec.image.width,
            spec.image.height,
            samples,
        );
    }
}

/// Looks up a persisted `.nprof` profile in the configured cache directory, logging warnings for
/// any skipped corrupt candidate files.
pub(crate) fn lookup_cached_camera_noise_profile_logged(
    maker: &str,
    model: &str,
    iso: u32,
) -> Option<dng_io::CameraNoiseProfile> {
    let dir = dng_io::nprof_cache_dir()?;
    let outcome =
        dng_io::lookup_camera_noise_profile_in_dir_with_diagnostics(&dir, maker, model, iso);
    for (path, reason) in &outcome.skipped_corrupt {
        log::warn!("Skipping corrupt .nprof '{}': {reason}", path.display());
    }
    outcome.profile
}

fn resolve_mosaic_dng_noise_policy(
    bytes: &[u8],
    spec: &FullDngDecodeSpec,
) -> (Option<DngNoiseModel>, Option<(f32, f32)>) {
    let explicit_dng_noise = extract_explicit_dng_noise_profile_model(bytes);
    let pre_wb_explicit_noise_ab = DngNoiseModel::extract_pre_wb_explicit_dng_noise_ab(bytes);
    if explicit_dng_noise.is_some() {
        return (explicit_dng_noise, pre_wb_explicit_noise_ab);
    }
    if let Some(explicit_override) = spec.dng_noise_override {
        return (Some(explicit_override), pre_wb_explicit_noise_ab);
    }
    if let (_, Some(iso)) = extract_dng_noise_and_iso(bytes)
        && iso > 0
    {
        let make = if spec.image.clean_make.trim().is_empty() {
            spec.image.make.as_str()
        } else {
            spec.image.clean_make.as_str()
        };
        let model = if spec.image.clean_model.trim().is_empty() {
            spec.image.model.as_str()
        } else {
            spec.image.clean_model.as_str()
        };
        if let Some(profile) = lookup_cached_camera_noise_profile_logged(make, model, iso) {
            return (
                Some(
                    profile
                        .to_noise_model()
                        .with_wb_gains(spec.color_calib.wb_gains),
                ),
                Some((profile.noise_a_rgb[1], profile.noise_b_rgb[1])),
            );
        }
    }
    (None, None)
}

fn decode_dng_mosaic_inner<T, F>(
    bytes: &[u8],
    populate_u16_samples: bool,
    prep_cal: RawSensorPrepCal,
    inspect_raw_image: F,
) -> Result<(RawMosaic, T), CaptureError>
where
    F: FnOnce(&RawImage) -> T,
{
    let mut spec = decode_full_dng_spec(bytes)?;
    let (dng_noise, pre_wb_explicit_noise_ab) = resolve_mosaic_dng_noise_policy(bytes, &spec);
    let (crop_left, crop_top) = (spec.image.crops[3], spec.image.crops[0]);
    scene_linear::crop_raw_image_to_active_area_with_noise_policy(
        &mut spec.image,
        &mut spec.opcodes,
        dng_noise.is_none(),
    );
    let phase_blacks = shift_phase_slots(spec.phase_blacks_f32, crop_left, crop_top);
    let phase_whites = shift_phase_slots(spec.phase_whites_f32, crop_left, crop_top);
    run_stage1_integer_opcodes(&mut spec);

    let inspected = inspect_raw_image(&spec.image);
    let (size, cfa, mut raw_samples) = take_bayer_mosaic_samples(&mut spec.image)?;
    let quad_remosaiced = if spec.pre_normalized_cfa.is_none() {
        remosaic_quad_bayer_for_prepare_if_needed(
            spec.image.width,
            spec.image.height,
            cfa,
            phase_blacks,
            phase_whites,
            &spec.opcodes.opcode_list_2,
            &raw_samples,
        )
    } else {
        None
    };
    let was_quad = quad_remosaiced.is_some();
    let (eff_blacks, eff_whites) = if let Some((remosaiced_u16, max_gain)) = quad_remosaiced {
        raw_samples = remosaiced_u16;
        (
            [0.0; CFA_CHANNELS],
            [CFA_U16_MAX_F32 / max_gain; CFA_CHANNELS],
        )
    } else {
        (phase_blacks, phase_whites)
    };
    let exposure_noise_hint = dng_noise.or_else(|| extract_optional_dng_noise_model(bytes));
    let exposure = extract_dng_radiometric_exposure(
        bytes,
        spec.color_calib.baseline_exposure_gain,
        exposure_noise_hint,
    );
    if was_quad
        || should_build_scene_linear_payload(
            phase_blacks,
            &spec.opcodes,
            &spec.color_calib,
            spec.pre_normalized_cfa.is_some(),
        )
    {
        let op2_clone = if was_quad {
            Vec::new()
        } else {
            spec.opcodes.opcode_list_2.clone()
        };
        let mut mosaic = build_prepared_scene_linear_mosaic(
            (size, cfa),
            (dng_noise, pre_wb_explicit_noise_ab),
            spec,
            (eff_blacks, eff_whites),
            (&op2_clone, &raw_samples),
            exposure,
            (populate_u16_samples, prep_cal),
        );
        if mosaic.dng_noise.is_none()
            && let (_, Some(iso)) = extract_dng_noise_and_iso(bytes)
            && let Some(ref sl) = mosaic.scene_linear
        {
            mosaic.dng_noise = Some(sl.resolve_empirical_noise_model(size, cfa, iso));
        }
        return Ok((mosaic, inspected));
    }

    let eff_op2: &[DngGainMapOpcode] = if was_quad {
        &[]
    } else {
        &spec.opcodes.opcode_list_2
    };
    let white_balance = RawWhiteBalance::of_image(&spec.image);
    normalize_uncalibrated_mosaic_samples(
        &spec.image,
        cfa,
        white_balance,
        eff_op2,
        &mut raw_samples,
    );
    Ok((
        RawMosaic {
            size,
            cfa,
            samples: raw_samples,
            dng_noise,
            scene_linear: None,
        },
        inspected,
    ))
}

/// Decodes a DNG or camera RAW buffer and normalizes its Bayer mosaic in a single step.
///
/// # Errors
///
/// Returns a [`CaptureError`] if decoding or mosaic normalization fails.
pub fn decode_and_normalize_mosaic(bytes: &[u8]) -> Result<RawMosaic, CaptureError> {
    decode_dng_mosaic(bytes)
}

/// Variant of [`decode_and_normalize_mosaic`] applying recipe-driven `Bayer Calibration` fine
/// sensor black pedestal (`recipe.black_level`) and Pass-0 defective-pixel threshold scaling
/// (`recipe.dpc_threshold`). Bit-identical (`0-ULP`) to [`decode_and_normalize_mosaic`] at default recipe.
///
/// # Errors
///
/// Returns a [`CaptureError`] if decoding or mosaic normalization fails.
pub fn decode_and_normalize_mosaic_with_recipe(
    bytes: &[u8],
    recipe: &crate::recipe::FilmRecipe,
) -> Result<RawMosaic, CaptureError> {
    decode_dng_mosaic_inner(bytes, true, RawSensorPrepCal::from_recipe(recipe), |_| ())
        .map(|(mosaic, ())| mosaic)
}

#[cfg(test)]
mod tests;
