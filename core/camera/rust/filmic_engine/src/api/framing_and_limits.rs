//! FFI bindings for photo frames (`PhotoFrameStyle`, `PhotoFrameSpec`) and auto-exposure
//! guardrails (`AutoExposureLimits`, `BoundedExposureResult`).

pub use crate::capture::{
    exposure_limits::{
        AutoExposureLimits, AutoExposureReadoutInput, BoundedExposureResult, ExposureControlMode,
        MeteredExposureInput, SensorExposureCapabilities, StabilizedExposureReadout,
    },
    photo_frame::{PhotoFrameSpec, PhotoFrameStyle},
};
use crate::{
    capture::{
        develop::encode_finished_photo_with_gain_map,
        error::{CaptureError, CaptureErrorKind},
        exif_xmp::{
            PhotoEmbedMetadata, extract_capture_timestamp_from_photo, extract_source_photo_exif,
            extract_user_caption_from_photo_xmp,
        },
        finishing::JpegQuality,
        image_ops::decode_upright_rgb_from_encoded_bytes,
        photo_frame::{
            inject_filmic_border_comment, render_photo_frame, render_photo_frame_for_color_space,
        },
    },
    color_science::{
        filmic_hdr::{build_filmic_display_gain_map, sanitize_filmic_hdr_headroom},
        photo_encoder::PhotoDeliveryFormat,
    },
    presets::FilmStockId,
    recipe::{FilmRecipe, sanitize_recipe},
    scopes::{SyntheticScenePreset, encode_rgb_to_bmp},
};

/// Resolves effective [`AutoExposureLimits`] for [`ExposureControlMode`] (`Auto`,
/// `ShutterPriority`, `IsoPriority`, `Manual`) layered over the user's baseline AE guardrails.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn resolve_exposure_priority_limits(
    mode: ExposureControlMode,
    locked_shutter_s: f64,
    locked_iso: u32,
    guardrails: AutoExposureLimits,
) -> AutoExposureLimits {
    crate::capture::exposure_limits::resolve_exposure_priority_limits(
        mode,
        locked_shutter_s,
        locked_iso,
        guardrails,
    )
}

/// Solves for `(shutter_speed_s, iso)` preserving metered scene exposure while enforcing
/// [`AutoExposureLimits`] (`min_iso`, `max_iso`, `min_shutter_speed_s`, `1/f`, `max_shutter_speed_s`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn solve_bounded_auto_exposure(
    metered: MeteredExposureInput,
    sensor: SensorExposureCapabilities,
    limits: AutoExposureLimits,
) -> BoundedExposureResult {
    crate::capture::exposure_limits::solve_bounded_auto_exposure(metered, sensor, limits)
}

/// Computes scene-metered auto-exposure for a synthetic Calibration Bench scene with
/// `exposure_bias_ev` and [`AutoExposureLimits`].
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn metered_bench_auto_exposure(
    scene: SyntheticScenePreset,
    exposure_bias_ev: f32,
    focal_length_mm: f32,
    limits: AutoExposureLimits,
) -> BoundedExposureResult {
    crate::capture::exposure_limits::metered_bench_auto_exposure(
        scene,
        exposure_bias_ev,
        focal_length_mm,
        limits,
    )
}

/// Stabilizes live Auto-Exposure ISO and shutter speed readouts onto classic 1/3-stop
/// photographic scales with EV hysteresis, dwell-time damping, fast-pan response, and
/// strict [`AutoExposureLimits`] clamping.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn stabilize_auto_exposure_readout(
    input: AutoExposureReadoutInput,
) -> StabilizedExposureReadout {
    crate::capture::exposure_limits::stabilize_auto_exposure_readout(input)
}

/// Renders a photographic border (`GalleryWhite`, `ObsidianMatte`, `InstantCaption`, or
/// `FilmRebate35mm`) with Film Simulation & EXIF metadata around an encoded JPEG/`WebP`/JPEG XL/PNG/BMP
/// image, encoding in `format` (`Jpeg`, `Webp`, or `Jxl`) while preserving EXIF, capture timestamp,
/// `.filmic` XMP, color profile ICC, optional shoulder-only Filmic highlight headroom, and (for JPEG)
/// the `FILMIC-BORDER:` `COM` marker.
///
/// # Errors
///
/// Returns [`CaptureError`] if `quality` is invalid, decoding fails, or photo encoding fails.
#[flutter_rust_bridge::frb(sync)]
pub fn render_framed_photo(
    photo_bytes: Vec<u8>,
    spec: PhotoFrameSpec,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
) -> Result<Vec<u8>, CaptureError> {
    let validated_quality = JpegQuality::new(quality)?;
    if spec.style == PhotoFrameStyle::None {
        return Ok(photo_bytes);
    }
    let sanitized = sanitize_recipe(recipe);
    let mut exif = extract_source_photo_exif(&photo_bytes, &sanitized);
    let capture_time = extract_capture_timestamp_from_photo(&photo_bytes);
    let user_caption = extract_user_caption_from_photo_xmp(&photo_bytes);
    let target_space = sanitized.color_space;
    let upright_rgb =
        crate::capture::image_ops::decode_upright_rgb_for_color_space(&photo_bytes, target_space)?;
    let (framed, inner_rect) =
        render_photo_frame_for_color_space(&upright_rgb, &spec, target_space)?;
    exif.set_pixel_dimensions(framed.width, framed.height);
    let framed_gain_map = if sanitize_filmic_hdr_headroom(sanitized.hdr_headroom) > 0.0
        && matches!(format, PhotoDeliveryFormat::Jpeg | PhotoDeliveryFormat::Jxl)
    {
        build_filmic_display_gain_map(
            &upright_rgb.pixels,
            upright_rgb.width,
            upright_rgb.height,
            target_space,
            sanitized.hdr_headroom,
        )
        .and_then(|inner_gm| {
            inner_gm.embed_in_framed_canvas(framed.width, framed.height, inner_rect, 2)
        })
    } else {
        None
    };
    let effective_stock = stock_id.or(sanitized.film_stock);
    let encoded = encode_finished_photo_with_gain_map(
        &framed,
        format,
        validated_quality.get(),
        &PhotoEmbedMetadata {
            exif: &exif,
            capture_time,
            recipe: &sanitized,
            stock_id: effective_stock,
            user_caption: user_caption.as_deref(),
        },
        framed_gain_map.as_ref(),
    )?;
    match format {
        PhotoDeliveryFormat::Jpeg => Ok(inject_filmic_border_comment(&encoded, &spec)),
        PhotoDeliveryFormat::Webp | PhotoDeliveryFormat::Jxl => Ok(encoded),
    }
}

/// Renders a photographic border (`GalleryWhite`, `ObsidianMatte`, `InstantCaption`, or
/// `FilmRebate35mm`) with Film Simulation & EXIF metadata around an encoded JPEG/PNG/BMP image,
/// re-embedding EXIF, `.filmic` XMP, sRGB v2 ICC, and the `FILMIC-BORDER:` `COM` marker.
///
/// # Errors
///
/// Returns [`CaptureError`] if `jpeg_quality` is invalid, decoding fails, or JPEG encoding fails.
#[flutter_rust_bridge::frb(sync)]
pub fn render_framed_jpeg(
    jpeg_bytes: Vec<u8>,
    spec: PhotoFrameSpec,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    jpeg_quality: u8,
) -> Result<Vec<u8>, CaptureError> {
    render_framed_photo(
        jpeg_bytes,
        spec,
        recipe,
        stock_id,
        PhotoDeliveryFormat::Jpeg,
        jpeg_quality,
    )
}

/// Renders a photographic border (`GalleryWhite`, `ObsidianMatte`, `InstantCaption`, or
/// `FilmRebate35mm`) around a preview BMP or JPEG buffer and returns uncompressed 24-bit BMP bytes
/// for instant Darkroom previewing.
///
/// # Errors
///
/// Returns [`CaptureError`] if `preview_bytes` is empty or cannot be decoded.
#[flutter_rust_bridge::frb(sync)]
pub fn render_framed_preview_bmp(
    preview_bytes: Vec<u8>,
    spec: PhotoFrameSpec,
) -> Result<Vec<u8>, CaptureError> {
    if preview_bytes.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "preview_bytes cannot be empty",
        ));
    }
    let upright_rgb = decode_upright_rgb_from_encoded_bytes(&preview_bytes)?;
    let framed = render_photo_frame(&upright_rgb, &spec)?;
    Ok(encode_rgb_to_bmp(
        &framed.pixels,
        framed.width,
        framed.height,
    ))
}

/// Sets the active Darkroom / Film Lab non-destructive digital crop factor (`1.0..=8.0`) for
/// subsequent `develop_dng_bytes` and `develop_encoded_image_bytes` calls on the calling thread.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn set_active_edit_crop_factor(crop_factor: f32) -> f32 {
    crate::preview_buffer::set_active_edit_crop_factor(crop_factor)
}

/// Splices a `FILMIC-BORDER:<stock>|ROLL #<n>|<dx>` JPEG `COM` (`0xFFFE`) segment in Rust.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn inject_jpeg_border_comment_for_frame(
    jpeg_bytes: Vec<u8>,
    stock_name: String,
    roll_number: u32,
    dx_frame_label: String,
) -> Vec<u8> {
    crate::capture::inject_jpeg_border_comment_for_roll(
        &jpeg_bytes,
        &stock_name,
        roll_number,
        &dx_frame_label,
    )
}

/// Applies software shutter/ISO EV and high-ISO grain compensation in Rust when camera hardware
/// lacks manual control over one or both exposure axes.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn apply_software_manual_exposure(
    target: FilmRecipe,
    hw_handles_shutter: bool,
    hw_handles_iso: bool,
    native_stock_iso: u32,
    shutter_speed_s: f64,
) -> FilmRecipe {
    crate::capture::apply_software_manual_exposure_fallback(
        target,
        hw_handles_shutter,
        hw_handles_iso,
        native_stock_iso,
        shutter_speed_s,
    )
}

/// Computes the EV energy-conservation offset for a `frame_count` multi-exposure stack in Rust.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn multi_exposure_ev_offset(
    frame_count: u32,
    auto_ev: bool,
    blend_mode: crate::pipeline::multi_exposure::MultiExposureBlendMode,
) -> f64 {
    crate::capture::compute_multi_exposure_ev_offset(frame_count, auto_ev, blend_mode)
}
