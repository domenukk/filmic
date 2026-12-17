//! Non-FFI internal helpers for live viewfinder scratch recycling, RGB/RAW cropping,
//! Bayer float-plane demosaicing, and darkroom photo packaging.
//!
//! NOTE: Never declare `const` items inside `src/api/**` (`flutter_rust_bridge` 2.8 exports every
//! `const` in `src/api/**` as a broken getter); import constants from domain modules instead.

use std::borrow::Cow;

use super::{
    DevelopedPhotoResult, checked_rgb_byte_len, sanitize_recipe,
    viewfinder::apply_preview_overlays_with_clean_source,
};
use crate::{
    capture::{
        develop::{
            DevelopedImage, downsample_rgb_buffer_owned, downsample_ui_preview_rgb_buffer_owned,
            encode_finished_photo_with_gain_map, encode_preview_thumbnail,
        },
        exif_xmp::{
            CaptureTimestamp, PhotoEmbedMetadata, PhotoExifMetadata,
            extract_capture_timestamp_from_photo, extract_gps_from_photo_xmp,
            extract_user_caption_from_photo_xmp, overlay_source_bytes_capture_exif,
        },
        finishing::{
            AspectFrame, FramingSpec, MIN_CROP_FACTOR, PREVIEW_LONG_EDGE_PX, display_crop_rect,
            fit_long_edge,
        },
        image_ops::{active_recipe_crop_rect, crop_rgb_to_recipe_framing, rgb_size},
        transform::{PixelSize, TiffOrientation, orient_region},
    },
    color_science::photo_encoder::PhotoDeliveryFormat,
    constants::{
        BYTES_PER_U16, HEX_RADIX, LIVE_PREVIEW_GRADED_ONLY_QUALITY,
        LIVE_PREVIEW_MAX_RETAINED_SCRATCH_BYTES, LIVE_PREVIEW_NO_JPEG_QUALITY,
        LIVE_PREVIEW_SCOPE_MAX_DIM, LIVE_PREVIEW_TEXTURE_SCOPE_QUALITY,
        LIVE_PREVIEW_TEXTURE_THUMB_MAX_DIM, RGB_CHANNELS, Stopwatch,
    },
    pipeline::{
        RgbBuffer,
        grading::{
            grade_rgb_cpu_only_into, grade_rgb_live_preview_into_or_fallback, grade_rgb_or_fallback,
        },
        raw::{DemosaicedFloatPlane, demosaic_raw_f32_with_recipe},
    },
    presets::{FilmStockId, resolve_active_lut},
    recipe::FilmRecipe,
    scopes::{
        DEFAULT_SCOPE_MAX_DIM, FrameScopes, compute_central_patch_sharpness,
        compute_cropped_frame_scopes_downscaled, compute_frame_scopes_downscaled,
        encode_rgb_to_bmp,
    },
};

pub(super) fn percent_decode_query_component(encoded: &str) -> Result<String, String> {
    let bytes = encoded.as_bytes();
    let mut decoded_bytes = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err("Truncated percent escape in deep link".to_string());
            }
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3])
                .map_err(|e| format!("Invalid percent encoding: {e}"))?;
            let val = u8::from_str_radix(hex, HEX_RADIX)
                .map_err(|e| format!("Invalid hex escape '%{hex}': {e}"))?;
            decoded_bytes.push(val);
            i += 3;
        } else if bytes[i] == b'+' {
            decoded_bytes.push(b' ');
            i += 1;
        } else {
            decoded_bytes.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(decoded_bytes).map_err(|e| format!("Invalid UTF-8 in URL: {e}"))
}

/// Graded RGB buffer recycled across live viewfinder frames so steady-state preview grading
/// performs no per-frame heap allocation for the graded image.
static LIVE_PREVIEW_GRADED_SCRATCH: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
static LIVE_PREVIEW_THUMB_SRC_SCRATCH: std::sync::Mutex<Vec<u8>> =
    std::sync::Mutex::new(Vec::new());

/// Monotonic frame counter driving per-frame film grain animation on non-Vulkan / bitmap live
/// camera viewfinder previews (`develop_rgb_image`).
static LIVE_PREVIEW_GRAIN_FRAME_COUNTER: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

#[derive(Clone, Copy, PartialEq, Eq)]
enum LivePreviewGrainMode {
    Animated,
    Static,
}

/// Takes the recycled live-preview scratch buffer (leaving an empty, non-allocated `Vec` behind)
/// and sizes it to `len` bytes, reusing its existing capacity whenever possible.
pub(super) fn take_live_preview_scratch(len: usize) -> Vec<u8> {
    let mut buffer = std::mem::take(
        &mut *LIVE_PREVIEW_GRADED_SCRATCH
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    buffer.resize(len, 0);
    buffer
}

/// Returns `buffer` to the live-preview scratch pool unless it exceeds the retention cap.
pub(super) fn recycle_live_preview_scratch(buffer: Vec<u8>) {
    if buffer.capacity() <= LIVE_PREVIEW_MAX_RETAINED_SCRATCH_BYTES {
        *LIVE_PREVIEW_GRADED_SCRATCH
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = buffer;
    }
}

pub(crate) fn compute_viewfinder_scopes_for_recipe(
    graded_rgb: &[u8],
    width: u32,
    height: u32,
    sanitized: &FilmRecipe,
    max_scope_dim: u32,
) -> FrameScopes {
    let ratio = sanitized.framing_mask;
    if ratio != crate::optics::FramingAspectRatio::OpenGate
        && let Ok(rect) = display_crop_rect(
            PixelSize { width, height },
            FramingSpec {
                crop_factor: MIN_CROP_FACTOR,
                aspect: AspectFrame::from_framing_aspect_ratio(ratio),
            },
        )
    {
        return compute_cropped_frame_scopes_downscaled(
            graded_rgb,
            width,
            height,
            rect,
            max_scope_dim,
        );
    }
    compute_frame_scopes_downscaled(graded_rgb, width, height, max_scope_dim)
}

fn develop_live_preview_rgb(
    rgb_bytes: &[u8],
    (width, height): (u32, u32),
    sanitized: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    skip_ungraded_bmp: bool,
    grain_mode: LivePreviewGrainMode,
    start: Stopwatch,
) -> DevelopedPhotoResult {
    crate::workload_priority::note_live_preview_frame();
    let mut grade_recipe = match grain_mode {
        LivePreviewGrainMode::Animated => sanitized
            .for_realtime_vulkan_preview(
                crate::workload_priority::is_live_preview_thermal_throttled(),
            )
            .without_preview_overlays(),
        LivePreviewGrainMode::Static => sanitized.for_live_preview().without_preview_overlays(),
    };
    if grain_mode == LivePreviewGrainMode::Animated {
        let frame_idx =
            LIVE_PREVIEW_GRAIN_FRAME_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        crate::video_pipeline::advance_recipe_grain_seed(&mut grade_recipe, frame_idx);
    }
    let lut_arc = resolve_active_lut(stock_id).map(|l| l.floats);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);
    let mut graded_rgb = take_live_preview_scratch(rgb_bytes.len());
    let grade_start = Stopwatch::start();
    let execution_backend = grade_rgb_live_preview_into_or_fallback(
        rgb_bytes,
        &mut graded_rgb,
        (width, height),
        &grade_recipe,
        lut_slice,
        stock_id,
    );
    crate::perf_trace::record("grade_total", grade_start.elapsed_ms_f64());
    let scopes_start = Stopwatch::start();
    let mut scopes = compute_viewfinder_scopes_for_recipe(
        &graded_rgb,
        width,
        height,
        sanitized,
        LIVE_PREVIEW_SCOPE_MAX_DIM,
    );
    scopes.focus_sharpness_score = compute_central_patch_sharpness(rgb_bytes, width, height);
    crate::perf_trace::record("scopes", scopes_start.elapsed_ms_f64());
    apply_preview_overlays_with_clean_source(
        &mut graded_rgb,
        Some(rgb_bytes),
        width,
        height,
        sanitized,
    );
    let bmp_start = Stopwatch::start();
    let ungraded_bmp_bytes = if skip_ungraded_bmp {
        Vec::new()
    } else {
        encode_rgb_to_bmp(rgb_bytes, width, height)
    };
    let preview_bmp_bytes = encode_rgb_to_bmp(&graded_rgb, width, height);
    recycle_live_preview_scratch(graded_rgb);
    crate::perf_trace::record("bmp_encode", bmp_start.elapsed_ms_f64());
    let total_ms = start.elapsed_ms_f64();
    crate::perf_trace::record("total", total_ms);
    crate::perf_trace::end_frame();
    if grain_mode == LivePreviewGrainMode::Animated {
        crate::workload_priority::record_live_preview_frame_ms(total_ms);
    }
    DevelopedPhotoResult {
        width,
        height,
        jpeg_bytes: Vec::new(),
        preview_bmp_bytes,
        ungraded_bmp_bytes,
        dng_bytes: None,
        scopes,
        execution_backend,
        processing_time_ms: start.elapsed_ms(),
    }
}

fn grade_downscaled_live_preview_thumb_into(
    rgb_bytes: &[u8],
    (width, height): (u32, u32),
    thumb_size: PixelSize,
    thumb_graded: &mut Vec<u8>,
    grade_recipe: &FilmRecipe,
    lut_slice: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> String {
    let thumb_len = (thumb_size.width as usize)
        .saturating_mul(thumb_size.height as usize)
        .saturating_mul(RGB_CHANNELS);
    let mut thumb_src = std::mem::take(
        &mut *LIVE_PREVIEW_THUMB_SRC_SCRATCH
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    thumb_src.resize(thumb_len, 0);
    let scaled = crate::yuv_preview::crop_scale_rgb_cpu_into(
        rgb_bytes,
        width,
        height,
        &mut thumb_src,
        thumb_size.width,
        thumb_size.height,
        f64::from(MIN_CROP_FACTOR),
    );
    let (src_slice, src_dims) = if scaled {
        (thumb_src.as_slice(), (thumb_size.width, thumb_size.height))
    } else {
        thumb_graded.resize(rgb_bytes.len(), 0);
        (rgb_bytes, (width, height))
    };
    let backend = grade_rgb_cpu_only_into(
        src_slice,
        thumb_graded,
        src_dims,
        grade_recipe,
        lut_slice,
        stock_id,
    );
    if thumb_src.capacity() <= LIVE_PREVIEW_MAX_RETAINED_SCRATCH_BYTES {
        *LIVE_PREVIEW_THUMB_SRC_SCRATCH
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = thumb_src;
    }
    backend
}

fn develop_texture_scope_live_preview_rgb(
    rgb_bytes: &[u8],
    (width, height): (u32, u32),
    sanitized: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    start: Stopwatch,
) -> DevelopedPhotoResult {
    // Deliberately does NOT call `note_live_preview_frame()`: this scope/thumbnail tick runs
    // 100% on CPU while zero-copy `FlutterTexture` presents on its independent Vulkan WSI queue,
    // so background video clip development (`FilmicComputePipeline`) is never stalled.
    let grade_recipe = sanitized
        .for_live_scope_thumbnail()
        .without_preview_overlays();
    let lut_arc = resolve_active_lut(stock_id).map(|l| l.floats);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);
    let thumb_size = fit_long_edge(
        PixelSize { width, height },
        LIVE_PREVIEW_TEXTURE_THUMB_MAX_DIM,
    );
    let thumb_len = (thumb_size.width as usize)
        .saturating_mul(thumb_size.height as usize)
        .saturating_mul(RGB_CHANNELS);
    let mut thumb_graded = take_live_preview_scratch(thumb_len);
    let grade_start = Stopwatch::start();
    let execution_backend = if thumb_size.width == width && thumb_size.height == height {
        grade_rgb_cpu_only_into(
            rgb_bytes,
            &mut thumb_graded,
            (width, height),
            &grade_recipe,
            lut_slice,
            stock_id,
        )
    } else {
        grade_downscaled_live_preview_thumb_into(
            rgb_bytes,
            (width, height),
            thumb_size,
            &mut thumb_graded,
            &grade_recipe,
            lut_slice,
            stock_id,
        )
    };
    let graded_dims = if thumb_graded.len() == thumb_len {
        (thumb_size.width, thumb_size.height)
    } else {
        (width, height)
    };
    crate::perf_trace::record("grade_total", grade_start.elapsed_ms_f64());
    let scopes_start = Stopwatch::start();
    let mut scopes = compute_viewfinder_scopes_for_recipe(
        &thumb_graded,
        graded_dims.0,
        graded_dims.1,
        sanitized,
        LIVE_PREVIEW_SCOPE_MAX_DIM,
    );
    scopes.focus_sharpness_score = compute_central_patch_sharpness(rgb_bytes, width, height);
    crate::perf_trace::record("scopes", scopes_start.elapsed_ms_f64());
    let bmp_start = Stopwatch::start();
    let preview_bmp_bytes = encode_rgb_to_bmp(&thumb_graded, graded_dims.0, graded_dims.1);
    recycle_live_preview_scratch(thumb_graded);
    crate::perf_trace::record("bmp_encode", bmp_start.elapsed_ms_f64());
    crate::perf_trace::record("total", start.elapsed_ms_f64());
    crate::perf_trace::end_frame();
    DevelopedPhotoResult {
        width,
        height,
        jpeg_bytes: Vec::new(),
        preview_bmp_bytes,
        ungraded_bmp_bytes: Vec::new(),
        dng_bytes: None,
        scopes,
        execution_backend,
        processing_time_ms: start.elapsed_ms(),
    }
}

pub(crate) struct RgbDevelopCropParams<'a> {
    pub(crate) rgb_bytes: Cow<'a, [u8]>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) recipe: FilmRecipe,
    pub(crate) stock_id: Option<FilmStockId>,
    pub(crate) format: PhotoDeliveryFormat,
    pub(crate) quality: u8,
    pub(crate) crop_factor: f32,
    pub(crate) capture_time: Option<CaptureTimestamp>,
    pub(crate) user_caption: Option<&'a str>,
}

pub(crate) fn develop_rgb_cow_with_crop(
    rgb_bytes: Cow<'_, [u8]>,
    width: u32,
    height: u32,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    jpeg_quality: u8,
    crop_factor: f32,
) -> Result<DevelopedPhotoResult, String> {
    develop_rgb_cow_with_crop_exif_and_grain_mode(
        RgbDevelopCropParams {
            rgb_bytes,
            width,
            height,
            recipe,
            stock_id,
            format: PhotoDeliveryFormat::Jpeg,
            quality: jpeg_quality,
            crop_factor,
            capture_time: None,
            user_caption: None,
        },
        None,
        LivePreviewGrainMode::Animated,
    )
}

pub(crate) fn develop_rgb_cow_with_crop_and_exif(
    params: RgbDevelopCropParams<'_>,
    source_exif: Option<&PhotoExifMetadata>,
) -> Result<DevelopedPhotoResult, String> {
    develop_rgb_cow_with_crop_exif_and_grain_mode(params, source_exif, LivePreviewGrainMode::Static)
}

fn develop_rgb_cow_with_crop_exif_and_grain_mode(
    params: RgbDevelopCropParams<'_>,
    source_exif: Option<&PhotoExifMetadata>,
    grain_mode: LivePreviewGrainMode,
) -> Result<DevelopedPhotoResult, String> {
    let RgbDevelopCropParams {
        rgb_bytes,
        width,
        height,
        recipe,
        stock_id,
        format,
        quality,
        crop_factor,
        capture_time,
        user_caption,
    } = params;
    if width == 0 || height == 0 {
        return Err("Image dimensions must be positive".to_string());
    }
    let expected_len = checked_rgb_byte_len(width, height)?;
    if rgb_bytes.len() != expected_len {
        return Err(format!(
            "RGB buffer size {} does not match {}x{}x3 ({expected_len})",
            rgb_bytes.len(),
            width,
            height
        ));
    }

    let start = Stopwatch::start();
    let sanitized = sanitize_recipe(recipe);

    if quality == LIVE_PREVIEW_TEXTURE_SCOPE_QUALITY {
        return Ok(develop_texture_scope_live_preview_rgb(
            &rgb_bytes,
            (width, height),
            &sanitized,
            stock_id,
            start,
        ));
    }

    let is_live_preview =
        quality == LIVE_PREVIEW_NO_JPEG_QUALITY || quality == LIVE_PREVIEW_GRADED_ONLY_QUALITY;
    let skip_ungraded_bmp = quality == LIVE_PREVIEW_GRADED_ONLY_QUALITY;

    if is_live_preview {
        return Ok(develop_live_preview_rgb(
            &rgb_bytes,
            (width, height),
            &sanitized,
            stock_id,
            skip_ungraded_bmp,
            grain_mode,
            start,
        ));
    }

    let _photo_guard = crate::workload_priority::PhotoDevelopmentGuard::enter();
    let ungraded = crop_rgb_to_recipe_framing(
        RgbBuffer {
            width,
            height,
            pixels: rgb_bytes.into_owned(),
        },
        &sanitized,
        crop_factor,
    );
    let lut_arc = resolve_active_lut(stock_id).map(|l| l.floats);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);
    let grade_recipe = sanitized.without_framing_matte();

    let (graded_rgb, execution_backend) = grade_rgb_or_fallback(
        &ungraded.pixels,
        ungraded.width,
        ungraded.height,
        &grade_recipe,
        lut_slice,
        stock_id,
    );
    crate::workload_priority::yield_photo_development_if_foreground_active();

    let developed = DevelopedImage::from_full(
        RgbBuffer {
            width: ungraded.width,
            height: ungraded.height,
            pixels: graded_rgb,
        },
        ungraded,
        execution_backend,
    );
    package_developed_photo_with_delivery_and_exif(
        developed,
        PhotoPackageTarget {
            recipe: &sanitized,
            stock_id,
            format,
            quality,
            dng_bytes: None,
            capture_time,
            user_caption,
            crop_factor,
        },
        source_exif,
        start,
    )
}

pub(super) fn try_develop_cropped_encoded_live_preview(
    pixels: &[u8],
    width: u32,
    height: u32,
    sanitized: &FilmRecipe,
    edit_crop: f32,
    stock_id: Option<FilmStockId>,
    jpeg_quality: u8,
) -> Option<Result<DevelopedPhotoResult, String>> {
    let rect = active_recipe_crop_rect(width, height, sanitized, edit_crop)?;
    if rect.width == 0 || rect.height == 0 {
        return None;
    }
    let (cropped_pixels, oriented) = match orient_region(
        pixels,
        RGB_CHANNELS,
        PixelSize { width, height },
        rect,
        TiffOrientation::TopLeft,
    ) {
        Ok(cropped) => cropped,
        Err(err) => {
            log::warn!(
                "try_develop_cropped_encoded_live_preview fallback to uncropped slice: {err}"
            );
            return None;
        }
    };
    let target = fit_long_edge(oriented, PREVIEW_LONG_EDGE_PX);
    let preview_buf = match downsample_rgb_buffer_owned(
        RgbBuffer {
            width: oriented.width,
            height: oriented.height,
            pixels: cropped_pixels,
        },
        target,
    ) {
        Ok(buf) => buf,
        Err(err) => {
            log::warn!("try_develop_cropped_encoded_live_preview downsample failed: {err}");
            return None;
        }
    };
    Some(develop_rgb_cow_with_crop_exif_and_grain_mode(
        RgbDevelopCropParams {
            rgb_bytes: Cow::Owned(preview_buf.pixels),
            width: preview_buf.width,
            height: preview_buf.height,
            recipe: sanitized.without_framing_matte(),
            stock_id,
            format: PhotoDeliveryFormat::Jpeg,
            quality: jpeg_quality,
            crop_factor: MIN_CROP_FACTOR,
            capture_time: None,
            user_caption: None,
        },
        None,
        LivePreviewGrainMode::Static,
    ))
}

pub(super) fn demosaic_bayer_buffer_f32(
    raw_bytes: &[u8],
    width: u32,
    height: u32,
    sanitized: &FilmRecipe,
    grading_recipe: &FilmRecipe,
) -> Result<DemosaicedFloatPlane, String> {
    let expected_16bit = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(BYTES_PER_U16);
    if raw_bytes.len() == expected_16bit {
        let plane = crate::gpu_bayer_calibrate::demosaic_rggb_f32_gpu_or_fallback(
            raw_bytes,
            width,
            height,
            grading_recipe,
        )
        .map_err(|e| e.to_string())?;
        Ok((plane, width, height))
    } else {
        demosaic_raw_f32_with_recipe(
            raw_bytes,
            width,
            height,
            sanitized.black_level,
            sanitized.dpc_threshold,
            sanitized.gic_threshold,
        )
        .map_err(|e| e.to_string())
    }
}

pub(crate) struct PhotoPackageTarget<'a> {
    pub(crate) recipe: &'a FilmRecipe,
    pub(crate) stock_id: Option<FilmStockId>,
    pub(crate) format: PhotoDeliveryFormat,
    pub(crate) quality: u8,
    pub(crate) dng_bytes: Option<Vec<u8>>,
    pub(crate) capture_time: Option<CaptureTimestamp>,
    pub(crate) user_caption: Option<&'a str>,
    pub(crate) crop_factor: f32,
}

/// Encodes a development as a full-size JPEG or WebP (`target.format`) plus compact q84 JPEG
/// preview / ungraded thumbnails with scopes, preserving any camera EXIF (`FNumber`,
/// `ApertureValue`, `MaxApertureValue`, optics) present in `target.dng_bytes`.
pub(crate) fn package_developed_photo_with_delivery(
    developed: DevelopedImage,
    target: PhotoPackageTarget<'_>,
    start: Stopwatch,
) -> Result<DevelopedPhotoResult, String> {
    package_developed_photo_with_delivery_and_exif(developed, target, None, start)
}

fn resolve_package_exif(
    recipe: &FilmRecipe,
    dng_bytes: Option<&[u8]>,
    source_exif_override: Option<&PhotoExifMetadata>,
    crop_factor: f32,
    (output_width, output_height): (u32, u32),
) -> PhotoExifMetadata {
    let mut exif = if let Some(override_exif) = source_exif_override {
        override_exif.clone()
    } else {
        let mut base = PhotoExifMetadata::from_recipe_and_camera(recipe, None, None);
        if let Some(dng) = dng_bytes {
            let _overlaid = overlay_source_bytes_capture_exif(dng, &mut base);
            if base.gps.is_none() {
                base.gps = extract_gps_from_photo_xmp(dng);
            }
        }
        base
    };
    exif.orientation = crate::capture::exif_xmp::DEFAULT_DEVELOPED_ORIENTATION;
    exif.apply_digital_crop(crop_factor);
    exif.set_pixel_dimensions(output_width, output_height);
    exif
}

pub(crate) fn package_developed_photo_with_delivery_and_exif(
    developed: DevelopedImage,
    target: PhotoPackageTarget<'_>,
    source_exif_override: Option<&PhotoExifMetadata>,
    start: Stopwatch,
) -> Result<DevelopedPhotoResult, String> {
    let DevelopedImage {
        graded,
        ungraded,
        execution_backend,
        precomputed_preview,
        finished_display_crop_size: _,
        scene_gain_map,
    } = developed;
    let PhotoPackageTarget {
        recipe,
        stock_id,
        format,
        quality,
        dng_bytes,
        capture_time,
        user_caption,
        crop_factor,
    } = target;
    let output_width = graded.width;
    let output_height = graded.height;
    let scopes = compute_frame_scopes_downscaled(
        &graded.pixels,
        output_width,
        output_height,
        DEFAULT_SCOPE_MAX_DIM,
    );
    let exif = resolve_package_exif(
        recipe,
        dng_bytes.as_deref(),
        source_exif_override,
        crop_factor,
        (output_width, output_height),
    );
    let resolved_capture_time = capture_time.or_else(|| {
        dng_bytes
            .as_deref()
            .and_then(extract_capture_timestamp_from_photo)
    });
    let extracted_dng_caption = if user_caption.is_none() {
        dng_bytes
            .as_deref()
            .and_then(extract_user_caption_from_photo_xmp)
    } else {
        None
    };
    let resolved_caption = user_caption.or(extracted_dng_caption.as_deref());
    let embed = PhotoEmbedMetadata {
        exif: &exif,
        capture_time: resolved_capture_time,
        recipe,
        stock_id,
        user_caption: resolved_caption,
    };
    let jpeg_bytes = encode_finished_photo_with_gain_map(
        &graded,
        format,
        quality.clamp(1, 100),
        &embed,
        scene_gain_map.as_ref(),
    )
    .map_err(|e| e.to_string())?;
    let preview_size = fit_long_edge(
        PixelSize {
            width: output_width,
            height: output_height,
        },
        PREVIEW_LONG_EDGE_PX,
    );
    let graded_preview = match precomputed_preview {
        Some(prev) if rgb_size(&prev) == preview_size => prev,
        _ => downsample_ui_preview_rgb_buffer_owned(graded, preview_size)
            .map_err(|e| e.to_string())?,
    };
    let thumbnail = |image: &RgbBuffer| {
        encode_preview_thumbnail(&image.pixels, image.width, image.height)
            .map_err(|e| e.to_string())
    };
    let ungraded_bmp_bytes = if ungraded.pixels.is_empty() {
        Vec::new()
    } else {
        let ungraded_preview = downsample_ui_preview_rgb_buffer_owned(ungraded, preview_size)
            .map_err(|e| e.to_string())?;
        thumbnail(&ungraded_preview)?
    };
    Ok(DevelopedPhotoResult {
        width: output_width,
        height: output_height,
        jpeg_bytes,
        preview_bmp_bytes: thumbnail(&graded_preview)?,
        ungraded_bmp_bytes,
        dng_bytes,
        scopes,
        execution_backend,
        processing_time_ms: start.elapsed_ms(),
    })
}
