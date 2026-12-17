//! Non-FFI multi-frame burst merging and multi-exposure compositing helpers for `api::capture`.
//!
//! NOTE: Never declare `const` items inside `src/api/**` (`flutter_rust_bridge` 2.8 exports every
//! `const` in `src/api/**` as a broken getter); import constants from domain modules instead.

use std::borrow::Cow;

use super::{
    CompositeFramesRequest,
    exif_preserve::{extract_multi_frame_exif, merged_dng_acquisition_and_camera},
    pipeline::{
        CaptureSource, EncodedCapturePayload, decode_mosaic_and_metadata, is_tiff_container,
        load_capture,
    },
};
use crate::{
    api::{
        BayerRawDevelopRequest, DevelopedPhotoResult, PhotoPackageTarget, RawMetadataInfo,
        RgbDevelopCropParams, develop_bayer_raw_bytes_with_crop,
        develop_helpers::{
            develop_rgb_cow_with_crop_and_exif, package_developed_photo_with_delivery_and_exif,
        },
    },
    capture::{
        develop::{
            OutputGeometry, UngradedPreviewPolicy, develop_imported_photo_bytes,
            develop_linear_raw_decoded, develop_mosaic, develop_mosaic_with_ungraded_policy,
            develop_raw_or_fallback,
        },
        error::CaptureError,
        exif_xmp::PhotoExifMetadata,
        finishing::{CaptureFinishing, OutputResolution, plan_finishing},
        image_ops::{decode_upright_rgb_from_encoded_bytes, resize_rgb_buffer_to_match},
        transform::{PixelSize, TiffOrientation},
    },
    color_science::photo_encoder::PhotoDeliveryFormat,
    constants::Stopwatch,
    pipeline::{
        RgbBuffer,
        dng::DngExportOptions,
        multi_exposure::{
            BorderCoveragePolicy, EvCompensationMode, MultiExposureBlendMode, MultiExposureConfig,
            RegistrationMode, composite_raw_mosaics, composite_rgb_buffers,
        },
        negative::{
            RawMosaic,
            burst_hdr::{export_merged_burst_dng, is_dng17_jxl_compressed},
            merge_dng_burst_bytes_streaming,
        },
        raw::merge_burst_frames,
    },
    presets::FilmStockId,
    recipe::{FilmRecipe, sanitize_recipe},
};

pub(super) fn try_decode_homogeneous_multi_exposure_mosaics(
    raw_bytes_list: &[Vec<u8>],
) -> Option<(Vec<RawMosaic>, Option<RawMetadataInfo>)> {
    let mut raw_metadata = None;
    let mut mosaics = Vec::with_capacity(raw_bytes_list.len());
    for bytes in raw_bytes_list {
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        match decode_mosaic_and_metadata(bytes) {
            Ok((mosaic, frame_meta)) => {
                if raw_metadata.is_none() {
                    raw_metadata = frame_meta;
                }
                mosaics.push(mosaic);
            }
            Err(err) => {
                log::debug!(
                    "multi-exposure frame is not a homogeneous Bayer RAW ({err}); falling back to RGB composite"
                );
                return None;
            }
        }
    }
    Some((mosaics, raw_metadata))
}

fn align_rgb_buffers_to_first<I>(frames: I) -> Result<Vec<RgbBuffer>, CaptureError>
where
    I: IntoIterator<Item = Result<RgbBuffer, CaptureError>>,
{
    let iter = frames.into_iter();
    let mut aligned = Vec::with_capacity(iter.size_hint().0);
    let mut base_size: Option<PixelSize> = None;
    for frame in iter {
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let rgb = frame?;
        let target_size = *base_size.get_or_insert(PixelSize {
            width: rgb.width,
            height: rgb.height,
        });
        aligned.push(resize_rgb_buffer_to_match(rgb, target_size)?);
    }
    Ok(aligned)
}

pub(super) fn decode_aligned_multi_exposure_rgb_frames(
    raw_bytes_list: &[Vec<u8>],
    grading_recipe: &FilmRecipe,
) -> Result<Vec<RgbBuffer>, CaptureError> {
    align_rgb_buffers_to_first(raw_bytes_list.iter().map(|bytes| {
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        match load_capture(bytes)? {
            CaptureSource::Raw { mosaic, .. } => {
                Ok(develop_mosaic(&mosaic, grading_recipe, None, OutputGeometry::Stored)?.ungraded)
            }
            CaptureSource::LinearRaw { decoded, .. } => Ok(develop_linear_raw_decoded(
                decoded,
                grading_recipe,
                None,
                None,
                OutputGeometry::Stored,
            )?
            .ungraded),
            CaptureSource::Encoded { payload, .. } => match payload {
                EncodedCapturePayload::ContainerBytes { bytes: enc, .. } => {
                    Ok(develop_imported_photo_bytes(
                        &enc,
                        grading_recipe,
                        None,
                        OutputGeometry::Stored,
                    )?
                    .ungraded)
                }
                EncodedCapturePayload::Rgb(image) => Ok(image),
            },
        }
    }))
}

fn is_encoded_or_tiff_frame(bytes: &[u8]) -> bool {
    is_tiff_container(bytes) || image::guess_format(bytes).is_ok()
}

fn decode_frame_to_ungraded_rgb(
    bytes: &[u8],
    grading_recipe: &FilmRecipe,
) -> Result<RgbBuffer, CaptureError> {
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    if is_tiff_container(bytes)
        && let Ok(developed) =
            develop_raw_or_fallback(bytes, grading_recipe, None, OutputGeometry::Stored)
    {
        return Ok(developed.ungraded);
    }
    decode_upright_rgb_from_encoded_bytes(bytes)
}

fn merge_and_develop_heterogeneous_frames(
    frames: &[Vec<u8>],
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
    edit_crop: f32,
) -> Result<DevelopedPhotoResult, String> {
    crate::workload_priority::run_in_background_photo_pool(move || {
        let sanitized = sanitize_recipe(recipe.clone());
        let source_exif = extract_multi_frame_exif(frames, &sanitized, None);
        let grading_recipe = sanitized.without_framing_matte();
        let rgb_buffers = align_rgb_buffers_to_first(
            frames
                .iter()
                .map(|frame| decode_frame_to_ungraded_rgb(frame, &grading_recipe)),
        )
        .map_err(|e| e.to_string())?;
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let config = MultiExposureConfig {
            blend_mode: MultiExposureBlendMode::Average,
            ev_compensation: EvCompensationMode::None,
            registration: RegistrationMode::None,
            border_policy: BorderCoveragePolicy::NormalizeByCoverage,
        };
        let composited = composite_rgb_buffers(&rgb_buffers, &config).map_err(|e| e.to_string())?;
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let capture_time = frames
            .iter()
            .find_map(|f| crate::capture::exif_xmp::extract_capture_timestamp_from_photo(f));
        let user_caption = frames
            .iter()
            .find_map(|f| crate::capture::exif_xmp::extract_user_caption_from_photo_xmp(f));
        develop_rgb_cow_with_crop_and_exif(
            RgbDevelopCropParams {
                rgb_bytes: Cow::Owned(composited.pixels),
                width: composited.width,
                height: composited.height,
                recipe,
                stock_id,
                format,
                quality,
                crop_factor: edit_crop,
                capture_time,
                user_caption: user_caption.as_deref(),
            },
            source_exif.as_ref(),
        )
    })
}

fn merge_and_develop_dng_frames(
    frames: &[Vec<u8>],
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
    edit_crop: f32,
) -> Result<DevelopedPhotoResult, String> {
    crate::workload_priority::run_in_background_photo_pool(move || {
        let start = Stopwatch::start();
        let (merged, ref_orientation) =
            merge_dng_burst_bytes_streaming(frames).map_err(|e| e.to_string())?;
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let sanitized = sanitize_recipe(recipe);
        let source_exif = extract_multi_frame_exif(frames, &sanitized, None);
        let (acquisition, make, model) =
            merged_dng_acquisition_and_camera(source_exif.as_ref(), None);
        let grading_recipe = sanitized.without_framing_matte();
        let framing = crate::capture::develop::recipe_framing_spec(&sanitized, edit_crop);
        let finishing = CaptureFinishing {
            framing,
            orientation: ref_orientation,
            output: OutputResolution::Native,
            gps: None,
            preview_exposure_match: None,
        };
        let plan = plan_finishing(merged.size, finishing).map_err(|e| e.to_string())?;
        let developed = develop_mosaic_with_ungraded_policy(
            &merged,
            &grading_recipe,
            stock_id,
            OutputGeometry::Finished(plan),
            UngradedPreviewPolicy::Omit,
        )
        .map_err(|e| e.to_string())?;
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let effective_stock = stock_id.or(sanitized.film_stock);
        let source_gps = source_exif.as_ref().and_then(|e| e.gps);
        let source_capture_time = frames
            .iter()
            .find_map(|f| crate::capture::exif_xmp::extract_capture_timestamp_from_photo(f));
        let xmp = crate::capture::exif_xmp::build_recipe_xmp_packet_with_gps(
            &sanitized,
            effective_stock,
            source_gps.as_ref(),
        )
        .map_err(|e| e.to_string())?;
        let options = DngExportOptions {
            cfa: merged.cfa,
            orientation: ref_orientation,
            default_crop: Some(plan.sensor_crop),
            xmp_packet: Some(xmp.into_bytes()),
            gps: source_gps,
            capture_time: source_capture_time,
            acquisition,
            make,
            model,
            ..DngExportOptions::default()
        }
        .with_mosaic_calibration(&merged);
        let prefer_jxl17 = frames.iter().all(|b| is_dng17_jxl_compressed(b));
        let dng_bytes =
            export_merged_burst_dng(&merged, &options, prefer_jxl17).map_err(|e| e.to_string())?;
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let source_caption = frames
            .iter()
            .find_map(|f| crate::capture::exif_xmp::extract_user_caption_from_photo_xmp(f));
        package_developed_photo_with_delivery_and_exif(
            developed,
            PhotoPackageTarget {
                recipe: &sanitized,
                stock_id,
                format,
                quality,
                dng_bytes: Some(dng_bytes),
                capture_time: source_capture_time,
                user_caption: source_caption.as_deref(),
                crop_factor: edit_crop,
            },
            source_exif.as_ref(),
            start,
        )
    })
}

/// Merges burst frames (DNG, Bayer slice, or heterogeneous) and develops the result.
pub(crate) fn merge_and_develop_burst_raw_impl(
    frames: &[Vec<u8>],
    width: u32,
    height: u32,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
) -> Result<DevelopedPhotoResult, String> {
    if frames.is_empty() {
        return Err("Burst frame list cannot be empty".to_string());
    }
    let edit_crop = crate::preview_buffer::active_edit_crop_factor();
    let _photo_guard = crate::workload_priority::PhotoDevelopmentGuard::enter();
    crate::workload_priority::run_in_background_photo_pool(move || {
        if frames.iter().all(|frame| is_tiff_container(frame)) {
            if let Ok(developed) = merge_and_develop_dng_frames(
                frames,
                recipe.clone(),
                stock_id,
                format,
                quality,
                edit_crop,
            ) {
                return Ok(developed);
            }
            return merge_and_develop_heterogeneous_frames(
                frames, recipe, stock_id, format, quality, edit_crop,
            )
            .map_err(|e| format!("Burst merge failed: {e}"));
        }
        if frames.iter().any(|frame| is_encoded_or_tiff_frame(frame)) {
            return merge_and_develop_heterogeneous_frames(
                frames, recipe, stock_id, format, quality, edit_crop,
            )
            .map_err(|e| format!("Burst merge failed: {e}"));
        }
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let slices: Vec<&[u8]> = frames.iter().map(Vec::as_slice).collect();
        let merged = merge_burst_frames(&slices, width, height)
            .map_err(|e| format!("Burst merge failed: {e}"))?
            .into_owned();
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        develop_bayer_raw_bytes_with_crop(BayerRawDevelopRequest {
            raw_bytes: merged,
            width,
            height,
            recipe,
            stock_id,
            format,
            jpeg_quality: quality,
            include_dng: true,
            edit_crop,
        })
    })
}

fn composite_homogeneous_raw_and_develop(
    mosaics: &[RawMosaic],
    raw_metadata: Option<&RawMetadataInfo>,
    source_exif: Option<&PhotoExifMetadata>,
    config: &MultiExposureConfig,
    request: &CompositeFramesRequest,
    edit_crop: f32,
) -> Option<Result<DevelopedPhotoResult, String>> {
    let start = Stopwatch::start();
    let merged = match composite_raw_mosaics(mosaics, config) {
        Ok(m) => m,
        Err(err) => {
            log::debug!("composite_raw_mosaics fallback to RGB composite: {err}");
            return None;
        }
    };
    let merged_orientation = mosaics
        .first()
        .map_or(TiffOrientation::TopLeft, RawMosaic::source_orientation);
    let sanitized = sanitize_recipe(request.recipe.clone());
    let (acquisition, make, model) = merged_dng_acquisition_and_camera(source_exif, raw_metadata);
    let grading_recipe = sanitized.without_framing_matte();
    let framing = crate::capture::develop::recipe_framing_spec(&sanitized, edit_crop);
    let finishing = CaptureFinishing {
        framing,
        orientation: merged_orientation,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    };
    let plan = match plan_finishing(merged.size, finishing) {
        Ok(p) => p,
        Err(err) => return Some(Err(err.to_string())),
    };
    let developed = match develop_mosaic_with_ungraded_policy(
        &merged,
        &grading_recipe,
        request.stock_id,
        OutputGeometry::Finished(plan),
        UngradedPreviewPolicy::Omit,
    ) {
        Ok(d) => d,
        Err(err) => return Some(Err(err.to_string())),
    };
    let effective_stock = request.stock_id.or(sanitized.film_stock);
    let source_gps = source_exif.and_then(|e| e.gps);
    let source_capture_time = request
        .frames
        .iter()
        .find_map(|f| crate::capture::exif_xmp::extract_capture_timestamp_from_photo(f));
    let xmp = match crate::capture::exif_xmp::build_recipe_xmp_packet_with_gps(
        &sanitized,
        effective_stock,
        source_gps.as_ref(),
    ) {
        Ok(packet) => packet,
        Err(err) => return Some(Err(err.to_string())),
    };
    let options = DngExportOptions {
        cfa: merged.cfa,
        orientation: merged_orientation,
        default_crop: Some(plan.sensor_crop),
        xmp_packet: Some(xmp.into_bytes()),
        gps: source_gps,
        capture_time: source_capture_time,
        acquisition,
        make,
        model,
        ..DngExportOptions::default()
    }
    .with_mosaic_calibration(&merged);
    let prefer_jxl17 = request.frames.iter().all(|b| is_dng17_jxl_compressed(b));
    let dng_bytes = match export_merged_burst_dng(&merged, &options, prefer_jxl17) {
        Ok(bytes) => bytes,
        Err(err) => return Some(Err(err.to_string())),
    };
    let source_caption = request
        .frames
        .iter()
        .find_map(|f| crate::capture::exif_xmp::extract_user_caption_from_photo_xmp(f));
    Some(package_developed_photo_with_delivery_and_exif(
        developed,
        PhotoPackageTarget {
            recipe: &sanitized,
            stock_id: request.stock_id,
            format: request.format,
            quality: request.quality,
            dng_bytes: Some(dng_bytes),
            capture_time: source_capture_time,
            user_caption: source_caption.as_deref(),
            crop_factor: edit_crop,
        },
        source_exif,
        start,
    ))
}

pub(super) fn composite_and_develop_frames_impl(
    request: CompositeFramesRequest,
) -> Result<DevelopedPhotoResult, String> {
    if request.frames.len() < 2 {
        return Err("Multi-exposure composite requires at least 2 frames".to_string());
    }
    let edit_crop = crate::preview_buffer::active_edit_crop_factor();
    let config = MultiExposureConfig {
        blend_mode: request.blend_mode,
        ev_compensation: if request.auto_ev {
            EvCompensationMode::Auto
        } else {
            EvCompensationMode::None
        },
        registration: RegistrationMode::None,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    };
    let _photo_guard = crate::workload_priority::PhotoDevelopmentGuard::enter();
    crate::workload_priority::run_in_background_photo_pool(move || {
        let sanitized = sanitize_recipe(request.recipe.clone());
        let source_exif = extract_multi_frame_exif(&request.frames, &sanitized, None);
        if let Some((mosaics, raw_metadata)) =
            try_decode_homogeneous_multi_exposure_mosaics(&request.frames)
            && let Some(raw_result) = composite_homogeneous_raw_and_develop(
                &mosaics,
                raw_metadata.as_ref(),
                source_exif.as_ref(),
                &config,
                &request,
                edit_crop,
            )
        {
            return raw_result;
        }
        let grading_recipe = sanitized.without_framing_matte();
        let rgb_frames = decode_aligned_multi_exposure_rgb_frames(&request.frames, &grading_recipe)
            .map_err(|e| format!("Composite decode failed: {e}"))?;
        let composited = composite_rgb_buffers(&rgb_frames, &config)
            .map_err(|e| format!("Composite blend failed: {e}"))?;
        let capture_time = request
            .frames
            .iter()
            .find_map(|f| crate::capture::exif_xmp::extract_capture_timestamp_from_photo(f));
        let user_caption = request
            .frames
            .iter()
            .find_map(|f| crate::capture::exif_xmp::extract_user_caption_from_photo_xmp(f));
        develop_rgb_cow_with_crop_and_exif(
            RgbDevelopCropParams {
                rgb_bytes: Cow::Owned(composited.pixels),
                width: composited.width,
                height: composited.height,
                recipe: request.recipe,
                stock_id: request.stock_id,
                format: request.format,
                quality: request.quality,
                crop_factor: edit_crop,
                capture_time,
                user_caption: user_caption.as_deref(),
            },
            source_exif.as_ref(),
        )
    })
}
