//! Non-FFI Darkroom development implementations for encoded images (wide-gamut `Display P3`
//! & `sRGB`) and unheadered/TIFF Bayer RAW buffers.
//!
//! NOTE: Never declare `const` items inside `src/api/**` (`flutter_rust_bridge` 2.8 exports every
//! `const` in `src/api/**` as a broken getter); import constants from domain modules instead.

use std::borrow::Cow;

pub(super) use super::darkroom_dng_develop::{
    develop_dng_bytes_impl, grade_display_srgb_dng_preview_plane,
    grade_scene_linear_dng_preview_plane,
};
use super::{
    BayerRawDevelopRequest, DevelopedPhotoResult, PhotoPackageTarget, RgbDevelopCropParams,
    compute_viewfinder_scopes_for_recipe,
    develop_helpers::{
        demosaic_bayer_buffer_f32, develop_rgb_cow_with_crop_and_exif,
        package_developed_photo_with_delivery, package_developed_photo_with_delivery_and_exif,
        recycle_live_preview_scratch, take_live_preview_scratch,
        try_develop_cropped_encoded_live_preview,
    },
    export_dng_to_bytes_with_recipe, sanitize_recipe, stamp_recipe_xmp_into_dng_bytes,
    viewfinder::apply_preview_overlays_if_enabled,
};
use crate::{
    capture::{
        develop::{
            DevelopedImage, develop_imported_photo_with_framing, develop_raw_with_framing,
            recipe_framing_spec,
        },
        exif_xmp::{
            PhotoExifMetadata, extract_gps_from_photo_xmp, overlay_source_bytes_capture_exif,
        },
        image_ops::{
            active_recipe_crop_rect, crop_float_plane_to_recipe_framing, crop_rgb_to_recipe_framing,
        },
        transform::{PixelSize, TiffOrientation, orient_region},
    },
    color_science::{OutputColorSpace, photo_encoder::PhotoDeliveryFormat},
    constants::{
        LIVE_PREVIEW_GRADED_ONLY_QUALITY, LIVE_PREVIEW_NO_JPEG_QUALITY, LIVE_PREVIEW_SCOPE_MAX_DIM,
        RGB_CHANNELS, Stopwatch, TIFF_BE_HEADER, TIFF_LE_HEADER,
    },
    cpu_reference::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, WaveletScaleMode,
        rec2020_science::WorkingSpaceMode,
    },
    cpu_reference_overlays::PreclipGamutSource,
    pipeline::{
        RgbBuffer,
        dng_opcode::DngNoiseModel,
        grading::{
            grade_display_rec2020_plane_into_or_fallback,
            grade_display_rec2020_plane_owned_with_noise_or_fallback,
            grade_float_plane_owned_or_fallback,
        },
        negative::run_vst_wavelet_denoise_gpu_or_simd_in_place,
        raw::quantize_rgb_float_plane,
    },
    presets::{FilmStockId, resolve_active_lut},
    preview_buffer::CachedPhotoBuffers,
    recipe::FilmRecipe,
    scopes::{compute_central_patch_sharpness, encode_rgb_to_bmp},
};

fn extract_encoded_source_exif(
    encoded_bytes: &[u8],
    sanitized: &FilmRecipe,
) -> Option<PhotoExifMetadata> {
    if encoded_bytes.is_empty() {
        return None;
    }
    let mut exif = PhotoExifMetadata::from_recipe_and_camera(sanitized, None, None);
    let overlaid = overlay_source_bytes_capture_exif(encoded_bytes, &mut exif);
    if exif.gps.is_none() {
        exif.gps = extract_gps_from_photo_xmp(encoded_bytes);
    }
    (overlaid || exif.gps.is_some()).then_some(exif)
}

fn develop_wide_gamut_encoded_live_preview(
    cached: &CachedPhotoBuffers,
    disp_2020_preview: &[[f32; 3]],
    sanitized: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    edit_crop: f32,
    skip_ungraded_bmp: bool,
    start: Stopwatch,
) -> DevelopedPhotoResult {
    crate::workload_priority::note_live_preview_frame();
    let grade_recipe = sanitized.for_live_preview();
    let preview_w = cached.preview_width;
    let preview_h = cached.preview_height;
    let (framed_w, framed_h, framed_plane_cow) = crop_float_plane_to_recipe_framing(
        disp_2020_preview,
        preview_w,
        preview_h,
        sanitized,
        edit_crop,
    );
    let (clean_w, clean_h, clean_srgb_cow): (u32, u32, Cow<'_, [u8]>) = if let Some(rect) =
        active_recipe_crop_rect(preview_w, preview_h, sanitized, edit_crop)
        && rect.width > 0
        && rect.height > 0
        && let Ok((cropped_pixels, oriented)) = orient_region(
            cached.srgb_preview.as_slice(),
            RGB_CHANNELS,
            PixelSize {
                width: preview_w,
                height: preview_h,
            },
            rect,
            TiffOrientation::TopLeft,
        ) {
        (oriented.width, oriented.height, Cow::Owned(cropped_pixels))
    } else {
        (
            preview_w,
            preview_h,
            Cow::Borrowed(cached.srgb_preview.as_slice()),
        )
    };
    let lut_arc = resolve_active_lut(stock_id).map(|l| l.floats);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);
    let graded_len = (framed_w as usize)
        .saturating_mul(framed_h as usize)
        .saturating_mul(RGB_CHANNELS);
    let mut graded_rgb = take_live_preview_scratch(graded_len);
    let execution_backend = grade_display_rec2020_plane_into_or_fallback(
        &framed_plane_cow,
        &mut graded_rgb,
        (framed_w, framed_h),
        &grade_recipe,
        lut_slice,
        stock_id,
        None,
    );
    let mut scopes = compute_viewfinder_scopes_for_recipe(
        &graded_rgb,
        framed_w,
        framed_h,
        sanitized,
        LIVE_PREVIEW_SCOPE_MAX_DIM,
    );
    let preclip = PreclipGamutSource::FloatPlane {
        plane: &framed_plane_cow,
        working_space: WorkingSpaceMode::DisplayRec2020,
    };
    if clean_w == framed_w && clean_h == framed_h {
        scopes.focus_sharpness_score =
            compute_central_patch_sharpness(&clean_srgb_cow, framed_w, framed_h);
        apply_preview_overlays_if_enabled(
            &mut graded_rgb,
            preclip,
            Some(&clean_srgb_cow),
            framed_w,
            framed_h,
            sanitized,
        );
    } else {
        apply_preview_overlays_if_enabled(
            &mut graded_rgb,
            preclip,
            None,
            framed_w,
            framed_h,
            sanitized,
        );
    }
    let ungraded_bmp_bytes = if skip_ungraded_bmp {
        Vec::new()
    } else {
        encode_rgb_to_bmp(&clean_srgb_cow, clean_w, clean_h)
    };
    let preview_bmp_bytes = encode_rgb_to_bmp(&graded_rgb, framed_w, framed_h);
    recycle_live_preview_scratch(graded_rgb);
    DevelopedPhotoResult {
        width: framed_w,
        height: framed_h,
        jpeg_bytes: Vec::new(),
        preview_bmp_bytes,
        ungraded_bmp_bytes,
        dng_bytes: None,
        scopes,
        execution_backend,
        processing_time_ms: start.elapsed_ms(),
    }
}

fn develop_cached_wide_gamut_plane_export(
    cached: &CachedPhotoBuffers,
    disp_2020: &[[f32; 3]],
    sanitized: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    edit_crop: f32,
) -> DevelopedImage {
    let (framed_w, framed_h, framed_plane_cow) = crop_float_plane_to_recipe_framing(
        disp_2020,
        cached.width,
        cached.height,
        sanitized,
        edit_crop,
    );
    let ungraded = crop_rgb_to_recipe_framing(
        RgbBuffer {
            width: cached.width,
            height: cached.height,
            pixels: (*cached.srgb_pixels).clone(),
        },
        sanitized,
        edit_crop,
    );
    let lut_arc = resolve_active_lut(stock_id).map(|l| l.floats);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);
    let grade_recipe = sanitized.without_framing_matte();
    let (graded_rgb, execution_backend) = grade_display_rec2020_plane_owned_with_noise_or_fallback(
        framed_plane_cow.into_owned(),
        framed_w,
        framed_h,
        &grade_recipe,
        lut_slice,
        stock_id,
        None,
    );
    DevelopedImage::from_full(
        RgbBuffer {
            width: framed_w,
            height: framed_h,
            pixels: graded_rgb,
        },
        ungraded,
        execution_backend,
    )
}

#[derive(Clone, Copy)]
struct EncodedExportDelivery<'a> {
    sanitized: &'a FilmRecipe,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
    edit_crop: f32,
    start: Stopwatch,
}

fn develop_wide_gamut_encoded_export(
    encoded_bytes: &[u8],
    cached: &CachedPhotoBuffers,
    disp_2020_opt: Option<&[[f32; 3]]>,
    delivery: EncodedExportDelivery<'_>,
) -> Result<DevelopedPhotoResult, String> {
    let _photo_guard = crate::workload_priority::PhotoDevelopmentGuard::enter();
    let source_exif = if encoded_bytes.is_empty() {
        cached.source_exif.clone()
    } else {
        extract_encoded_source_exif(encoded_bytes, delivery.sanitized)
            .or_else(|| cached.source_exif.clone())
    };
    let developed = match (
        encoded_bytes.is_empty() || cached.is_plain_8bit_p3,
        disp_2020_opt,
    ) {
        (true, Some(disp_2020)) => develop_cached_wide_gamut_plane_export(
            cached,
            disp_2020,
            delivery.sanitized,
            delivery.stock_id,
            delivery.edit_crop,
        ),
        _ => develop_imported_photo_with_framing(
            encoded_bytes,
            &delivery.sanitized.without_framing_matte(),
            delivery.stock_id,
            recipe_framing_spec(delivery.sanitized, delivery.edit_crop),
        )
        .map_err(|e| e.to_string())?,
    };
    crate::workload_priority::yield_photo_development_if_foreground_active();
    package_developed_photo_with_delivery_and_exif(
        developed,
        PhotoPackageTarget {
            recipe: delivery.sanitized,
            stock_id: delivery.stock_id,
            format: delivery.format,
            quality: delivery.quality,
            dng_bytes: None,
            capture_time: cached.capture_time,
            user_caption: cached.user_caption.as_deref(),
            crop_factor: delivery.edit_crop,
        },
        source_exif.as_ref(),
        delivery.start,
    )
}

pub(super) fn develop_encoded_image_bytes_impl(
    encoded_bytes: &[u8],
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
) -> Result<DevelopedPhotoResult, String> {
    let start = Stopwatch::start();
    let cached = crate::preview_buffer::decode_or_reuse_cached_photo(encoded_bytes)
        .map_err(|e| e.to_string())?;
    let edit_crop = crate::preview_buffer::active_edit_crop_factor();
    let is_live_preview =
        quality == LIVE_PREVIEW_NO_JPEG_QUALITY || quality == LIVE_PREVIEW_GRADED_ONLY_QUALITY;
    let skip_ungraded_bmp = quality == LIVE_PREVIEW_GRADED_ONLY_QUALITY;

    if let Some(ref disp_2020_arc) = cached.wide_gamut_display_rec2020 {
        let sanitized = sanitize_recipe(recipe);
        if is_live_preview {
            let preview_plane = cached
                .wide_gamut_preview_rec2020
                .as_deref()
                .map_or(disp_2020_arc.as_slice(), Vec::as_slice);
            return Ok(develop_wide_gamut_encoded_live_preview(
                &cached,
                preview_plane,
                &sanitized,
                stock_id,
                edit_crop,
                skip_ungraded_bmp,
                start,
            ));
        }
        return develop_wide_gamut_encoded_export(
            encoded_bytes,
            &cached,
            Some(disp_2020_arc),
            EncodedExportDelivery {
                sanitized: &sanitized,
                stock_id,
                format,
                quality,
                edit_crop,
                start,
            },
        );
    }

    let output_space = recipe.color_space;
    if !is_live_preview && !encoded_bytes.is_empty() && output_space == OutputColorSpace::DisplayP3
    {
        let sanitized = sanitize_recipe(recipe);
        return develop_wide_gamut_encoded_export(
            encoded_bytes,
            &cached,
            None,
            EncodedExportDelivery {
                sanitized: &sanitized,
                stock_id,
                format,
                quality,
                edit_crop,
                start,
            },
        );
    }

    develop_srgb_encoded_bytes(
        encoded_bytes,
        &cached,
        recipe,
        stock_id,
        format,
        quality,
        (edit_crop, is_live_preview),
    )
}

fn develop_srgb_encoded_bytes(
    encoded_bytes: &[u8],
    cached: &CachedPhotoBuffers,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
    (edit_crop, is_live_preview): (f32, bool),
) -> Result<DevelopedPhotoResult, String> {
    let recipe = if is_live_preview {
        let sanitized = sanitize_recipe(recipe);
        if let Some(res) = try_develop_cropped_encoded_live_preview(
            cached.srgb_pixels.as_slice(),
            cached.width,
            cached.height,
            &sanitized,
            edit_crop,
            stock_id,
            quality,
        ) {
            return res;
        }
        sanitized
    } else {
        recipe
    };
    let source_exif = if is_live_preview {
        None
    } else if encoded_bytes.is_empty() {
        cached.source_exif.clone()
    } else {
        let sanitized = sanitize_recipe(recipe.clone());
        extract_encoded_source_exif(encoded_bytes, &sanitized)
            .or_else(|| cached.source_exif.clone())
    };
    if is_live_preview {
        return develop_rgb_cow_with_crop_and_exif(
            RgbDevelopCropParams {
                rgb_bytes: Cow::Borrowed(cached.srgb_preview.as_slice()),
                width: cached.preview_width,
                height: cached.preview_height,
                recipe,
                stock_id,
                format,
                quality,
                crop_factor: edit_crop,
                capture_time: None,
                user_caption: None,
            },
            None,
        );
    }
    develop_rgb_cow_with_crop_and_exif(
        RgbDevelopCropParams {
            rgb_bytes: Cow::Borrowed(cached.srgb_pixels.as_slice()),
            width: cached.width,
            height: cached.height,
            recipe,
            stock_id,
            format,
            quality,
            crop_factor: edit_crop,
            capture_time: cached.capture_time,
            user_caption: cached.user_caption.as_deref(),
        },
        source_exif.as_ref(),
    )
}

pub(super) fn try_develop_tiff_bayer_raw_impl(
    raw_bytes: &[u8],
    sanitized: &FilmRecipe,
    grading_recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    edit_crop: f32,
) -> Option<DevelopedImage> {
    if !raw_bytes.starts_with(TIFF_LE_HEADER) && !raw_bytes.starts_with(TIFF_BE_HEADER) {
        return None;
    }
    match develop_raw_with_framing(
        raw_bytes,
        grading_recipe,
        stock_id,
        recipe_framing_spec(sanitized, edit_crop),
    ) {
        Ok(dev) => Some(dev),
        Err(err) => {
            log::debug!("try_develop_tiff_bayer_raw fallback to unheadered Bayer path: {err}");
            None
        }
    }
}

fn grade_unheadered_bayer_plane(
    demosaiced_f32: Vec<[f32; 3]>,
    (actual_width, actual_height): (u32, u32),
    sanitized: &FilmRecipe,
    grading_recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    edit_crop: f32,
    scale_mode: WaveletScaleMode,
) -> DevelopedImage {
    let (framed_width, framed_height, mut framed_plane) = match crop_float_plane_to_recipe_framing(
        &demosaiced_f32,
        actual_width,
        actual_height,
        sanitized,
        edit_crop,
    ) {
        (w, h, Cow::Owned(cropped)) => (w, h, cropped),
        (_w, _h, Cow::Borrowed(_)) => (actual_width, actual_height, demosaiced_f32),
    };
    let ungraded = RgbBuffer {
        width: framed_width,
        height: framed_height,
        pixels: quantize_rgb_float_plane(&framed_plane),
    };
    let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
        grading_recipe,
        Some(DngNoiseModel::from_iso(sanitized.iso)),
        stock_id,
        scale_mode,
    );
    let post_vst_recipe = if vst_cfg.is_active() {
        run_vst_wavelet_denoise_gpu_or_simd_in_place(
            &mut framed_plane,
            framed_width,
            framed_height,
            &vst_cfg,
        );
        FilmRecipe {
            denoise_luma: 0.0,
            denoise_chroma: 0.0,
            ..grading_recipe.clone()
        }
    } else {
        grading_recipe.clone()
    };
    let lut_arc = resolve_active_lut(stock_id).map(|l| l.floats);
    let (graded_rgb, execution_backend) = grade_float_plane_owned_or_fallback(
        framed_plane,
        framed_width,
        framed_height,
        &post_vst_recipe,
        lut_arc.as_deref().map(Vec::as_slice),
        stock_id,
    );
    crate::workload_priority::yield_photo_development_if_foreground_active();
    DevelopedImage::from_full(
        RgbBuffer {
            width: framed_width,
            height: framed_height,
            pixels: graded_rgb,
        },
        ungraded,
        execution_backend,
    )
}

pub(super) fn develop_bayer_raw_bytes_with_crop_impl(
    request: BayerRawDevelopRequest,
) -> Result<DevelopedPhotoResult, String> {
    let BayerRawDevelopRequest {
        raw_bytes,
        width,
        height,
        recipe,
        stock_id,
        format,
        jpeg_quality,
        include_dng,
        edit_crop,
    } = request;
    if width == 0 || height == 0 {
        return Err("RAW dimensions must be positive".to_string());
    }
    let _photo_guard = crate::workload_priority::PhotoDevelopmentGuard::enter();
    let start = Stopwatch::start();
    let sanitized = sanitize_recipe(recipe);
    let grading_recipe = sanitized.without_framing_matte();

    if let Some(developed) = super::try_develop_tiff_bayer_raw(
        &raw_bytes,
        &sanitized,
        &grading_recipe,
        stock_id,
        edit_crop,
    ) {
        crate::workload_priority::yield_photo_development_if_foreground_active();
        let source_exif = extract_encoded_source_exif(&raw_bytes, &sanitized);
        let capture_time =
            crate::capture::exif_xmp::extract_capture_timestamp_from_photo(&raw_bytes);
        let user_caption =
            crate::capture::exif_xmp::extract_user_caption_from_photo_xmp(&raw_bytes);
        let dng_bytes =
            include_dng.then(|| stamp_recipe_xmp_into_dng_bytes(raw_bytes, &sanitized, stock_id));
        return package_developed_photo_with_delivery_and_exif(
            developed,
            PhotoPackageTarget {
                recipe: &sanitized,
                stock_id,
                format,
                quality: jpeg_quality,
                dng_bytes,
                capture_time,
                user_caption: user_caption.as_deref(),
                crop_factor: edit_crop,
            },
            source_exif.as_ref(),
            start,
        );
    }

    let (demosaiced_f32, actual_width, actual_height) =
        demosaic_bayer_buffer_f32(&raw_bytes, width, height, &sanitized, &grading_recipe)?;
    crate::workload_priority::yield_photo_development_if_foreground_active();
    let scale_mode = if jpeg_quality <= LIVE_PREVIEW_GRADED_ONLY_QUALITY {
        WaveletScaleMode::Preview3Scale
    } else {
        crate::cpu_reference::capture_wavelet_scale_mode_for_recipe(&grading_recipe)
    };
    let developed = grade_unheadered_bayer_plane(
        demosaiced_f32,
        (actual_width, actual_height),
        &sanitized,
        &grading_recipe,
        stock_id,
        edit_crop,
        scale_mode,
    );
    let dng_bytes = if include_dng {
        Some(export_dng_to_bytes_with_recipe(
            &raw_bytes, width, height, &sanitized, stock_id,
        )?)
    } else {
        None
    };
    package_developed_photo_with_delivery(
        developed,
        PhotoPackageTarget {
            recipe: &sanitized,
            stock_id,
            format,
            quality: jpeg_quality,
            dng_bytes,
            capture_time: None,
            user_caption: None,
            crop_factor: edit_crop,
        },
        start,
    )
}
