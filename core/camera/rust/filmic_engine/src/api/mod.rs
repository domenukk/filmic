//! Flutter Rust Bridge (`flutter_rust_bridge` v2.8.0) FFI API for the cross-platform Filmic Camera & Darkroom UI.
//!
//! Exposes the canonical Rust [`FilmRecipe`], [`FilmStockPreset`] catalog, `.cube` 3D LUT parser,
//! tone curve evaluator, real-time [`FrameScopes`] (RGB/Luma histograms, 64-column IRE waveform,
//! focus sharpness, AWB), live viewfinder frame pipeline (`FilmicComputePipeline`), and
//! RAW/DNG/Burst darkroom development pipeline.

use std::{io::Cursor, sync::Arc, time::Instant};

use serde::{Deserialize, Serialize};

use crate::{
    capture::{
        develop::{DevelopedImage, OutputGeometry, develop_mosaic, develop_raw_or_fallback},
        error::{CaptureError, CaptureErrorKind},
        transform::PixelSize,
    },
    constants::{
        COMPILED_KERNEL_COUNT, DEFAULT_DAYLIGHT_WB_COEFFS, EMBEDDED_LUT_COUNT, MILLIS_PER_SECOND,
        TIFF_BE_HEADER, TIFF_LE_HEADER, WB_GAIN_MAX, WB_GAIN_MIN,
    },
    cpu_reference::apply_preview_overlays_in_place,
    pipeline::{
        RgbBuffer,
        dng::{DngExportOptions, export_dng, export_dng_with_options},
        encode_jpeg,
        grading::{
            CPU_REFERENCE_BACKEND, get_or_init_compute_pipeline, grade_bayer_or_fallback,
            grade_rgb_or_fallback,
        },
        negative::{decode_raw_image, merge_mosaics, normalized_mosaic},
        raw::{demosaic_raw, merge_burst_frames},
    },
    presets::{
        CubeLut3D, CustomLutSummary, FilmStockId, FilmStockPreset, SHADER_BUFFER_LUT_DIM,
        ToneCurveSamples, all_film_stock_presets, preset_for_stock, resolve_active_lut_33,
        sample_tone_curves, set_active_custom_lut_33,
    },
    recipe::{FILMIC_FILE_EXTENSION, FilmRecipe, get_active_recipe, set_film_recipe},
    scopes::{
        AwbAlgorithm, AwbTelemetry, DEFAULT_SCOPE_MAX_DIM, FrameScopes, RECIPE_DEEP_LINK_PREFIX,
        RGB_CHANNELS, SyntheticScenePreset, compute_awb_telemetry, compute_frame_scopes,
        compute_frame_scopes_downscaled, downscale_rgb_for_scopes, encode_rgb_to_bmp,
        generate_synthetic_bayer_16bit_le, generate_synthetic_rgb_frame,
    },
};
pub use crate::{
    recipe::MonoContrastFilter,
    scopes::{
        RangefinderPatchState, compute_central_patch_sharpness, compute_rangefinder_patch_state,
    },
    synthetic_scenes::synthetic_scene_depth_meters,
};

pub mod capture;
pub mod manifest;
pub mod video;

pub use video::{HardwareLogSource, develop_log_video_frame};

/// Hardware and shader pipeline status reported by `filmic_engine`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineStatusInfo {
    /// Semantic version of `filmic_engine`.
    pub engine_version: String,
    /// Active compute backend description (`"Vulkan ComputeDevice"`, `"WebGPU (wgpu)"`, or `"CPU Reference"`).
    pub active_backend: String,
    /// Whether hardware/GPU compute acceleration is active.
    pub gpu_accelerated: bool,
    /// Number of compiled WGSL compute shader kernels.
    pub compiled_kernel_count: u32,
    /// Number of canonical film stock presets registered in Rust.
    pub film_stock_count: u32,
    /// Number of embedded `.cube` 3D LUTs compiled into the binary.
    pub embedded_lut_count: u32,
}

/// Extracted EXIF/CFA sensor metadata from a DNG or camera RAW file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawMetadataInfo {
    /// Camera manufacturer make string.
    pub make: String,
    /// Camera model string.
    pub model: String,
    /// Sensor image width in pixels.
    pub width: u32,
    /// Sensor image height in pixels.
    pub height: u32,
    /// Color Filter Array pattern name (e.g., `"RGGB"`).
    pub cfa_pattern: String,
    /// As-shot white balance multipliers `[R, G, B, E]`.
    pub wb_coeffs: Vec<f32>,
    /// Per-channel sensor black levels `[R, G1, G2, B]`.
    pub black_levels: Vec<u16>,
    /// Per-channel sensor white clipping levels `[R, G1, G2, B]`.
    pub white_levels: Vec<u16>,
}

/// Real-time graded viewfinder frame + scopes returned to the Flutter UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveViewfinderFrame {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Graded 24-bit BMP image bytes for zero-overhead `Image.memory` display.
    pub graded_bmp_bytes: Vec<u8>,
    /// Ungraded (sensor/linear sRGB) 24-bit BMP image bytes for Before/After split comparison.
    pub ungraded_bmp_bytes: Vec<u8>,
    /// Real-time 256-bin RGB/Luma histogram, 64-column IRE waveform, and focus/AWB telemetry.
    pub scopes: FrameScopes,
    /// Execution backend used for this frame.
    pub execution_backend: String,
    /// Frame grading latency in milliseconds.
    pub processing_time_ms: f32,
}

/// Output of developing a full-resolution photo or RAW/DNG buffer in the darkroom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DevelopedPhotoResult {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Graded JPEG bytes with embedded sRGB ICC profile.
    pub jpeg_bytes: Vec<u8>,
    /// Graded 24-bit BMP preview bytes for instant UI rendering.
    pub preview_bmp_bytes: Vec<u8>,
    /// Ungraded 24-bit BMP preview bytes for Before/After comparison.
    pub ungraded_bmp_bytes: Vec<u8>,
    /// Optional 16-bit uncompressed DNG RAW archival bytes.
    pub dng_bytes: Option<Vec<u8>>,
    /// Computed scopes and telemetry for the developed image.
    pub scopes: FrameScopes,
    /// Execution backend used (`"GPU (FilmicComputePipeline)"` or `"CPU Fallback"`).
    pub execution_backend: String,
    /// Total processing time in milliseconds.
    pub processing_time_ms: f32,
}

/// Clamps all numeric fields of a [`FilmRecipe`] to valid pipeline ranges and ensures
/// `color_matrix` has exactly 16 elements.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn sanitize_recipe(recipe: FilmRecipe) -> FilmRecipe {
    crate::recipe::sanitize_recipe(recipe)
}

/// Returns engine status, active GPU compute backend, and catalog counts.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn filmic_engine_info() -> EngineStatusInfo {
    let (active_backend, gpu_accelerated) = match get_or_init_compute_pipeline() {
        Ok((_, backend_name)) => (backend_name.clone(), true),
        Err(_) => (CPU_REFERENCE_BACKEND.to_string(), false),
    };
    let film_stock_count = u32::try_from(FilmStockId::all().len()).unwrap_or(0);
    EngineStatusInfo {
        engine_version: env!("CARGO_PKG_VERSION").to_string(),
        active_backend,
        gpu_accelerated,
        compiled_kernel_count: COMPILED_KERNEL_COUNT,
        film_stock_count,
        embedded_lut_count: EMBEDDED_LUT_COUNT,
    }
}

/// Returns all canonical built-in [`FilmStockPreset`]s.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn get_film_stock_presets() -> Vec<FilmStockPreset> {
    all_film_stock_presets()
}

/// Returns the canonical [`FilmStockPreset`] for a specific [`FilmStockId`].
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn get_preset_by_id(stock_id: FilmStockId) -> FilmStockPreset {
    preset_for_stock(stock_id)
}

/// Returns the default neutral [`FilmRecipe`].
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn get_default_recipe() -> FilmRecipe {
    FilmRecipe::default()
}

/// Returns the currently active [`FilmRecipe`] stored in the engine.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn get_active_engine_recipe() -> FilmRecipe {
    get_active_recipe().clone()
}

/// Updates the active [`FilmRecipe`] in the engine (sanitizing all fields to valid bounds)
/// and returns the sanitized recipe.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn set_active_engine_recipe(recipe: FilmRecipe) -> FilmRecipe {
    let sanitized = sanitize_recipe(recipe);
    set_film_recipe(sanitized.clone());
    sanitized
}

/// Serializes a [`FilmRecipe`] to pretty-printed JSON.
///
/// # Errors
///
/// Returns an error string if serialization fails.
#[flutter_rust_bridge::frb(sync)]
pub fn serialize_recipe_to_json(recipe: FilmRecipe) -> Result<String, String> {
    recipe.to_json().map_err(|e| e.to_string())
}

/// Deserializes and sanitizes a [`FilmRecipe`] from a `.filmic` JSON string, a `.filmic` file path,
/// or a `filmic://recipe?json=...` deep-link URL.
///
/// # Errors
///
/// Returns an error string if the `.filmic` content or path is invalid.
#[flutter_rust_bridge::frb(sync)]
pub fn deserialize_recipe_from_json(json_str: String) -> Result<FilmRecipe, String> {
    let trimmed = json_str.trim();
    if trimmed.starts_with(RECIPE_DEEP_LINK_PREFIX) {
        return decode_recipe_deep_link(trimmed.to_string());
    }
    if !trimmed.starts_with('{')
        && (trimmed.ends_with(FILMIC_FILE_EXTENSION) || std::path::Path::new(trimmed).is_file())
    {
        let loaded = FilmRecipe::load_from_file(trimmed).map_err(|e| e.to_string())?;
        return Ok(sanitize_recipe(loaded));
    }
    let recipe = FilmRecipe::from_json(trimmed).map_err(|e| e.to_string())?;
    Ok(sanitize_recipe(recipe))
}

/// Encodes a [`FilmRecipe`] into a shareable `filmic://recipe?json=...` deep-link URL.
///
/// # Errors
///
/// Returns an error string if JSON serialization fails.
#[flutter_rust_bridge::frb(sync)]
pub fn encode_recipe_deep_link(recipe: FilmRecipe) -> Result<String, String> {
    const HEX_DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let compact_json = serde_json::to_string(&recipe).map_err(|e| e.to_string())?;
    let mut encoded = String::with_capacity(RECIPE_DEEP_LINK_PREFIX.len() + compact_json.len() * 2);
    encoded.push_str(RECIPE_DEEP_LINK_PREFIX);
    for b in compact_json.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(b));
        } else {
            encoded.push('%');
            encoded.push(char::from(HEX_DIGITS[usize::from(b >> 4)]));
            encoded.push(char::from(HEX_DIGITS[usize::from(b & 0x0F)]));
        }
    }
    Ok(encoded)
}

/// Decodes and sanitizes a [`FilmRecipe`] from a `filmic://recipe?json=...` deep-link URL.
///
/// # Errors
///
/// Returns an error string if the URL scheme, query parameter, or JSON payload is invalid.
#[flutter_rust_bridge::frb(sync)]
pub fn decode_recipe_deep_link(url: String) -> Result<FilmRecipe, String> {
    let payload = url
        .trim()
        .strip_prefix(RECIPE_DEEP_LINK_PREFIX)
        .ok_or_else(|| format!("URL must start with '{RECIPE_DEEP_LINK_PREFIX}'"))?;
    let mut decoded_bytes = Vec::with_capacity(payload.len());
    let bytes = payload.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3])
                .map_err(|e| format!("Invalid percent encoding: {e}"))?;
            let val = u8::from_str_radix(hex, 16)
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
    let json_str =
        String::from_utf8(decoded_bytes).map_err(|e| format!("Invalid UTF-8 in URL: {e}"))?;
    let recipe = FilmRecipe::from_json(&json_str).map_err(|e| e.to_string())?;
    Ok(sanitize_recipe(recipe))
}

/// Parses, validates, and activates an Adobe/Iridas `.cube` 3D LUT file (or clears the active custom
/// LUT when `cube_text` is empty) and returns its [`CustomLutSummary`].
///
/// # Errors
///
/// Returns an error string if the `.cube` syntax or lattice count is invalid.
#[flutter_rust_bridge::frb(sync)]
pub fn parse_custom_cube_lut(cube_text: String) -> Result<CustomLutSummary, String> {
    if cube_text.trim().is_empty() {
        set_active_custom_lut_33(None);
        return Ok(CustomLutSummary {
            title: String::new(),
            dimension: 0,
            lattice_points: 0,
            domain_min: vec![0.0, 0.0, 0.0],
            domain_max: vec![1.0, 1.0, 1.0],
        });
    }
    let lut = CubeLut3D::parse(&cube_text)?;
    let dim =
        u32::try_from(lut.dimension).map_err(|_| "LUT dimension overflows u32".to_string())?;
    let resampled = lut.resample_rgba_floats(SHADER_BUFFER_LUT_DIM);
    set_active_custom_lut_33(Some(Arc::new(resampled)));
    Ok(CustomLutSummary {
        title: lut
            .title
            .unwrap_or_else(|| format!("Custom {dim}x{dim}x{dim} 3D LUT")),
        dimension: dim,
        lattice_points: dim * dim * dim,
        domain_min: lut.domain_min.to_vec(),
        domain_max: lut.domain_max.to_vec(),
    })
}

/// Evaluates the exact Rust/WGSL tone curve transfer functions (`master_luma`, `red`, `green`, `blue`)
/// across `num_points` evenly-spaced samples in `[0.0, 1.0]`.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn evaluate_recipe_tone_curves(recipe: FilmRecipe, num_points: u32) -> ToneCurveSamples {
    sample_tone_curves(&recipe, num_points)
}

/// Computes auto white balance (`estimated_temperature_k`, `estimated_tint`, and RGB channel gains)
/// from an 8-bit RGB buffer.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn calculate_frame_awb(
    rgb_bytes: Vec<u8>,
    width: u32,
    algorithm: AwbAlgorithm,
) -> AwbTelemetry {
    compute_awb_telemetry(&rgb_bytes, width, algorithm)
}

/// Computes full [`FrameScopes`] (256-bin RGB/Luma histograms, 64-column IRE waveform,
/// clipping ratios, focus sharpness, and AWB telemetry) for an 8-bit RGB buffer.
///
/// # Errors
///
/// Returns an error string if dimensions are zero or the buffer is smaller than `width * height * 3`.
#[flutter_rust_bridge::frb(sync)]
pub fn compute_live_scopes(
    rgb_bytes: Vec<u8>,
    width: u32,
    height: u32,
    awb_algorithm: AwbAlgorithm,
) -> Result<FrameScopes, String> {
    if width <= DEFAULT_SCOPE_MAX_DIM && height <= DEFAULT_SCOPE_MAX_DIM {
        return compute_frame_scopes(&rgb_bytes, width, height, awb_algorithm);
    }
    let expected_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| "RGB byte length overflow".to_string())?;
    if rgb_bytes.len() < expected_len {
        return Err(format!(
            "RGB buffer too small: got {} bytes, expected at least {expected_len}",
            rgb_bytes.len()
        ));
    }
    let mut scopes =
        compute_frame_scopes_downscaled(&rgb_bytes, width, height, DEFAULT_SCOPE_MAX_DIM);
    if awb_algorithm != AwbAlgorithm::WeightedGrayWorld {
        let (downscaled, dst_w, _) =
            downscale_rgb_for_scopes(&rgb_bytes, width, height, DEFAULT_SCOPE_MAX_DIM);
        let awb = compute_awb_telemetry(&downscaled, dst_w, awb_algorithm);
        scopes.estimated_temperature_k = awb.estimated_temperature_k;
        scopes.estimated_tint = awb.estimated_tint;
    }
    Ok(scopes)
}

/// Renders a live viewfinder frame from the synthetic camera sensor simulator, processes it
/// through the GPU [`FilmicComputePipeline`] (or CPU reference pipeline) with the active
/// [`FilmRecipe`] and optional [`FilmStockId`] 3D LUT, computes real-time [`FrameScopes`],
/// and applies diagnostic overlays (False Color, Zebra Stripes, Focus Peaking).
///
/// # Errors
///
/// Returns an error string if dimensions are invalid or frame processing fails.
// NOLINT: flutter_rust_bridge flat FFI entry point takes all viewfinder parameters directly.
#[expect(
    clippy::too_many_arguments,
    reason = "flutter_rust_bridge flat FFI entry point takes all viewfinder parameters directly"
)]
#[flutter_rust_bridge::frb(sync)]
pub fn render_live_viewfinder_frame(
    scene: SyntheticScenePreset,
    width: u32,
    height: u32,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    iso: u32,
    shutter_speed_s: f32,
    focus_distance_m: f32,
    time_sec: f32,
    use_bayer_raw_pipeline: bool,
) -> Result<LiveViewfinderFrame, String> {
    if width == 0 || height == 0 {
        return Err("Viewfinder width and height must be positive".to_string());
    }
    let start = Instant::now();
    let mut sanitized = sanitize_recipe(recipe);
    sanitized.time = time_sec;

    let ungraded_rgb = generate_synthetic_rgb_frame(
        scene,
        width,
        height,
        iso,
        shutter_speed_s,
        focus_distance_m,
        time_sec,
    );
    let ungraded_bmp_bytes = encode_rgb_to_bmp(&ungraded_rgb, width, height);

    let lut_arc = resolve_active_lut_33(stock_id);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);

    let mut grade_recipe = sanitized.clone();
    if grade_recipe.false_color_enabled {
        grade_recipe.grain_amount = 0.0;
    }

    let (mut graded_rgb, execution_backend) = if use_bayer_raw_pipeline {
        let raw_16 = generate_synthetic_bayer_16bit_le(
            scene,
            width,
            height,
            iso,
            shutter_speed_s,
            focus_distance_m,
            time_sec,
        );
        sanitized.is_raw = 1;
        grade_recipe.is_raw = 1;
        grade_bayer_or_fallback(
            &raw_16,
            &ungraded_rgb,
            width,
            height,
            &grade_recipe,
            lut_slice,
            stock_id,
        )
    } else {
        grade_rgb_or_fallback(
            &ungraded_rgb,
            width,
            height,
            &grade_recipe,
            lut_slice,
            stock_id,
        )
    };

    let scopes = compute_frame_scopes_downscaled(&graded_rgb, width, height, DEFAULT_SCOPE_MAX_DIM);

    if sanitized.false_color_enabled
        || sanitized.zebra_stripes_enabled
        || sanitized.peaking_sensitivity > 0.0
    {
        apply_preview_overlays_in_place(&mut graded_rgb, width, height, &sanitized);
    }

    let graded_bmp_bytes = encode_rgb_to_bmp(&graded_rgb, width, height);
    let processing_time_ms = start.elapsed().as_secs_f32() * MILLIS_PER_SECOND;

    Ok(LiveViewfinderFrame {
        width,
        height,
        graded_bmp_bytes,
        ungraded_bmp_bytes,
        scopes,
        execution_backend,
        processing_time_ms,
    })
}

/// Develops an 8-bit RGB image buffer through the Filmic GPU/CPU pipeline and encodes a
/// color-managed JPEG (embedded sRGB ICC profile) along with preview BMPs and [`FrameScopes`].
///
/// # Errors
///
/// Returns an error string if dimensions or buffer length are invalid or encoding fails.
#[flutter_rust_bridge::frb(sync)]
pub fn develop_rgb_image(
    rgb_bytes: Vec<u8>,
    width: u32,
    height: u32,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    jpeg_quality: u8,
) -> Result<DevelopedPhotoResult, String> {
    if width == 0 || height == 0 {
        return Err("Image dimensions must be positive".to_string());
    }
    let expected_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| "Dimension overflow".to_string())?;
    if rgb_bytes.len() != expected_len {
        return Err(format!(
            "RGB buffer size {} does not match {}x{}x3 ({expected_len})",
            rgb_bytes.len(),
            width,
            height
        ));
    }

    let start = Instant::now();
    let sanitized = sanitize_recipe(recipe);
    let ungraded_bmp_bytes = encode_rgb_to_bmp(&rgb_bytes, width, height);
    let lut_arc = resolve_active_lut_33(stock_id);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);

    let mut grade_recipe = sanitized.clone();
    if jpeg_quality == 0 && grade_recipe.false_color_enabled {
        grade_recipe.grain_amount = 0.0;
    }

    let (mut graded_rgb, execution_backend) = grade_rgb_or_fallback(
        &rgb_bytes,
        width,
        height,
        &grade_recipe,
        lut_slice,
        stock_id,
    );
    let scopes = compute_frame_scopes_downscaled(&graded_rgb, width, height, DEFAULT_SCOPE_MAX_DIM);

    let jpeg_bytes = if jpeg_quality == 0 {
        if sanitized.false_color_enabled
            || sanitized.zebra_stripes_enabled
            || sanitized.peaking_sensitivity > 0.0
        {
            apply_preview_overlays_in_place(&mut graded_rgb, width, height, &sanitized);
        }
        Vec::new()
    } else {
        let rgb_buf = RgbBuffer {
            width,
            height,
            pixels: graded_rgb.clone(),
        };
        encode_jpeg(&rgb_buf, jpeg_quality.clamp(1, 100))?
    };
    let preview_bmp_bytes = encode_rgb_to_bmp(&graded_rgb, width, height);

    Ok(DevelopedPhotoResult {
        width,
        height,
        jpeg_bytes,
        preview_bmp_bytes,
        ungraded_bmp_bytes,
        dng_bytes: None,
        scopes,
        execution_backend,
        processing_time_ms: start.elapsed().as_secs_f32() * MILLIS_PER_SECOND,
    })
}

/// Decodes an encoded image file (JPEG, PNG, WebP, TIFF) from memory and develops it
/// through the Filmic pipeline.
///
/// # Errors
///
/// Returns an error string if image decoding or grading fails.
#[flutter_rust_bridge::frb(sync)]
pub fn develop_encoded_image_bytes(
    encoded_bytes: Vec<u8>,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    jpeg_quality: u8,
) -> Result<DevelopedPhotoResult, String> {
    let img = image::load_from_memory(&encoded_bytes)
        .map_err(|e| format!("Failed to decode image bytes: {e}"))?;
    let rgb = img.to_rgb8();
    let width = rgb.width();
    let height = rgb.height();
    develop_rgb_image(
        rgb.into_raw(),
        width,
        height,
        recipe,
        stock_id,
        jpeg_quality,
    )
}

/// Develops an 8-bit or 16-bit LE Bayer RAW sensor buffer through the Filmic RAW pipeline
/// (`bayer_denoise` + Malvar-He-Cutler `demosaic` + `film_grade_image`) and optionally exports
/// an uncompressed 16-bit DNG archive alongside the graded JPEG.
///
/// # Errors
///
/// Returns an error string if buffer dimensions are invalid or RAW processing fails.
#[flutter_rust_bridge::frb(sync)]
pub fn develop_bayer_raw_bytes(
    raw_bytes: Vec<u8>,
    width: u32,
    height: u32,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    jpeg_quality: u8,
    include_dng: bool,
) -> Result<DevelopedPhotoResult, String> {
    if width == 0 || height == 0 {
        return Err("RAW dimensions must be positive".to_string());
    }
    let start = Instant::now();
    let mut sanitized = sanitize_recipe(recipe);
    sanitized.is_raw = 1;

    let mut ungraded = RgbBuffer::try_new_rgb(width, height).map_err(|e| e.to_string())?;
    let demosaiced_rgb = demosaic_raw(&raw_bytes, width, height, &mut ungraded)
        .map_err(|e| e.to_string())?
        .into_owned();
    ungraded.pixels = demosaiced_rgb;

    let lut_arc = resolve_active_lut_33(stock_id);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);
    let (graded_rgb, execution_backend) = grade_bayer_or_fallback(
        &raw_bytes,
        &ungraded.pixels,
        width,
        height,
        &sanitized,
        lut_slice,
        stock_id,
    );
    let developed = DevelopedImage {
        graded: RgbBuffer {
            width,
            height,
            pixels: graded_rgb,
        },
        ungraded,
        execution_backend,
    };
    let dng_bytes = if include_dng {
        let mut cursor = Cursor::new(Vec::new());
        export_dng(&mut cursor, &raw_bytes, width, height).map_err(|e| e.to_string())?;
        Some(cursor.into_inner())
    } else {
        None
    };
    package_developed_photo(developed, jpeg_quality, dng_bytes, start)
}

/// Encodes a development as JPEG + BMP previews with scopes (the Darkroom result shape).
fn package_developed_photo(
    developed: DevelopedImage,
    jpeg_quality: u8,
    dng_bytes: Option<Vec<u8>>,
    start: Instant,
) -> Result<DevelopedPhotoResult, String> {
    let DevelopedImage {
        graded,
        ungraded,
        execution_backend,
    } = developed;
    let scopes = compute_frame_scopes_downscaled(
        &graded.pixels,
        graded.width,
        graded.height,
        DEFAULT_SCOPE_MAX_DIM,
    );
    Ok(DevelopedPhotoResult {
        width: graded.width,
        height: graded.height,
        jpeg_bytes: encode_jpeg(&graded, jpeg_quality.clamp(1, 100))?,
        preview_bmp_bytes: encode_rgb_to_bmp(&graded.pixels, graded.width, graded.height),
        ungraded_bmp_bytes: encode_rgb_to_bmp(&ungraded.pixels, ungraded.width, ungraded.height),
        dng_bytes,
        scopes,
        execution_backend,
        processing_time_ms: start.elapsed().as_secs_f32() * MILLIS_PER_SECOND,
    })
}

/// Decodes a DNG/RAW file via `rawloader`, normalizes sensor black/white levels, and develops
/// it through the Filmic pipeline.
///
/// # Errors
///
/// Returns an error string if the DNG/RAW file cannot be decoded or processed.
#[flutter_rust_bridge::frb(sync)]
pub fn develop_dng_bytes(
    dng_bytes: Vec<u8>,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    jpeg_quality: u8,
) -> Result<DevelopedPhotoResult, String> {
    let start = Instant::now();
    let developed = develop_raw_or_fallback(
        &dng_bytes,
        &sanitize_recipe(recipe),
        stock_id,
        OutputGeometry::Stored,
    )
    .map_err(|e| e.to_string())?;
    package_developed_photo(developed, jpeg_quality, Some(dng_bytes), start)
}

/// Inspects EXIF/sensor metadata of a DNG or camera RAW file buffer.
///
/// # Errors
///
/// Returns an error string if neither `rawloader` nor fallback TIFF decoders can parse the buffer.
#[flutter_rust_bridge::frb(sync)]
pub fn inspect_raw_dng_bytes(dng_bytes: Vec<u8>) -> Result<RawMetadataInfo, String> {
    match decode_raw_image(&dng_bytes) {
        Ok(raw_image) => raw_metadata_from_image(&raw_image).map_err(|e| e.to_string()),
        Err(raw_err) => {
            log::warn!(
                "inspect_raw_dng_bytes rawloader decode failed ({raw_err}); attempting fallback TIFF inspection"
            );
            inspect_tiff_metadata(&dng_bytes).map_err(|tiff_err| {
                format!("Failed to parse RAW/DNG metadata: {raw_err}; fallback TIFF inspection failed: {tiff_err}")
            })
        }
    }
}

fn inspect_tiff_metadata(bytes: &[u8]) -> Result<RawMetadataInfo, String> {
    if let Ok(mut decoder) = tiff::decoder::Decoder::new(Cursor::new(bytes))
        && let Ok((width, height)) = decoder.dimensions()
    {
        let make = decoder
            .get_tag_ascii_string(tiff::tags::Tag::Make)
            .unwrap_or_else(|_| "Generic".to_string());
        let model = decoder
            .get_tag_ascii_string(tiff::tags::Tag::Model)
            .unwrap_or_else(|_| "Linear / ProRAW DNG".to_string());

        return Ok(RawMetadataInfo {
            make,
            model,
            width,
            height,
            cfa_pattern: "Linear / RGB".to_string(),
            wb_coeffs: DEFAULT_DAYLIGHT_WB_COEFFS.to_vec(),
            black_levels: vec![0, 0, 0, 0],
            white_levels: vec![u16::MAX, u16::MAX, u16::MAX, u16::MAX],
        });
    }

    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Tiff)
        .map_err(|e| format!("TIFF decode error: {e}"))?;
    Ok(RawMetadataInfo {
        make: "Generic".to_string(),
        model: "Linear / ProRAW DNG".to_string(),
        width: img.width(),
        height: img.height(),
        cfa_pattern: "Linear / RGB".to_string(),
        wb_coeffs: DEFAULT_DAYLIGHT_WB_COEFFS.to_vec(),
        black_levels: vec![0, 0, 0, 0],
        white_levels: vec![u16::MAX, u16::MAX, u16::MAX, u16::MAX],
    })
}

/// Sensor metadata of a decoded RAW image (white balance estimated when the file has none).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] if a dimension overflows `u32`.
pub(crate) fn raw_metadata_from_image(
    raw_image: &rawloader::RawImage,
) -> Result<RawMetadataInfo, CaptureError> {
    let to_u32 = |value: usize| {
        u32::try_from(value).map_err(|_| {
            CaptureError::new(
                CaptureErrorKind::Decode,
                format!("RAW dimension {value} overflows u32"),
            )
        })
    };
    Ok(RawMetadataInfo {
        make: raw_image.make.clone(),
        model: raw_image.model.clone(),
        width: to_u32(raw_image.width)?,
        height: to_u32(raw_image.height)?,
        cfa_pattern: raw_image.cfa.name.clone(),
        wb_coeffs: sanitize_or_estimate_wb_coeffs(raw_image),
        black_levels: raw_image.blacklevels.to_vec(),
        white_levels: raw_image.whitelevels.to_vec(),
    })
}

/// Epsilon threshold to detect uncalibrated or equal white balance multipliers.
const WB_EQUALITY_EPSILON: f32 = 1e-3;

// SAFETY-OF-CAST: u64 channel accumulator counts and sums are converted to f32 for WB ratio estimation.
#[expect(
    clippy::cast_precision_loss,
    reason = "u64 channel sums and pixel counts are converted to f32 for WB ratio estimation"
)]
pub(crate) fn sanitize_or_estimate_wb_coeffs(raw_image: &rawloader::RawImage) -> Vec<f32> {
    if raw_image.wb_coeffs.len() >= 3 {
        let r = raw_image.wb_coeffs[0];
        let g = raw_image.wb_coeffs[1];
        let b = raw_image.wb_coeffs[2];

        let is_finite_positive =
            r.is_finite() && g.is_finite() && b.is_finite() && r > 0.0 && g > 0.0 && b > 0.0;

        let is_uncalibrated = (r - 1.0).abs() < WB_EQUALITY_EPSILON
            && (g - 1.0).abs() < WB_EQUALITY_EPSILON
            && (b - 1.0).abs() < WB_EQUALITY_EPSILON
            || ((r - g).abs() < WB_EQUALITY_EPSILON && (b - g).abs() < WB_EQUALITY_EPSILON);

        if !is_finite_positive || is_uncalibrated {
            return DEFAULT_DAYLIGHT_WB_COEFFS.to_vec();
        }

        let r_mul = (r / g).clamp(WB_GAIN_MIN, WB_GAIN_MAX);
        let b_mul = (b / g).clamp(WB_GAIN_MIN, WB_GAIN_MAX);
        return vec![r_mul, 1.00, b_mul, 1.00];
    }

    if let rawloader::RawImageData::Integer(ref data) = raw_image.data
        && data.len() == raw_image.width * raw_image.height
        && !data.is_empty()
    {
        let mut sum_c = [0u64; 4];
        let mut cnt_c = [0u64; 4];
        for (idx, &sample) in data.iter().enumerate() {
            let y = idx / raw_image.width;
            let x = idx % raw_image.width;
            let ch = raw_image.cfa.color_at(y, x).min(3);
            sum_c[ch] += u64::from(sample);
            cnt_c[ch] += 1;
        }
        let r_mean = (sum_c[0] as f32 / (cnt_c[0].max(1) as f32)).max(1.0);
        let g_mean = (sum_c[1] as f32 / (cnt_c[1].max(1) as f32)).max(1.0);
        let b_mean = (sum_c[2] as f32 / (cnt_c[2].max(1) as f32)).max(1.0);
        let r_mul = (g_mean / r_mean).clamp(WB_GAIN_MIN, WB_GAIN_MAX);
        let b_mul = (g_mean / b_mean).clamp(WB_GAIN_MIN, WB_GAIN_MAX);
        let est_uncalibrated =
            (r_mul - 1.0).abs() < WB_EQUALITY_EPSILON && (b_mul - 1.0).abs() < WB_EQUALITY_EPSILON;
        if !est_uncalibrated {
            return vec![r_mul, 1.00, b_mul, 1.00];
        }
    }
    DEFAULT_DAYLIGHT_WB_COEFFS.to_vec()
}

/// Generates a 16-bit synthetic Bayer RAW frame from `scene` and exports it as a standards-compliant
/// DNG file with embedded CFA, DNGVersion, and WhiteLevel tags.
///
/// # Errors
///
/// Returns an error string if DNG encoding fails.
#[flutter_rust_bridge::frb(sync)]
pub fn export_synthetic_raw_dng(
    scene: SyntheticScenePreset,
    width: u32,
    height: u32,
    iso: u32,
    shutter_speed_s: f32,
    focus_distance_m: f32,
) -> Result<Vec<u8>, String> {
    let raw_16 = generate_synthetic_bayer_16bit_le(
        scene,
        width,
        height,
        iso,
        shutter_speed_s,
        focus_distance_m,
        0.0,
    );
    let mut cursor = Cursor::new(Vec::new());
    export_dng(&mut cursor, &raw_16, width, height).map_err(|e| e.to_string())?;
    Ok(cursor.into_inner())
}

/// Aligns and merges multiple burst RAW frames to boost SNR and develops the merged result.
///
/// # Errors
///
/// Returns an error string if `frames` is empty, frame sizes mismatch, or development fails.
#[flutter_rust_bridge::frb(sync)]
pub fn merge_and_develop_burst_raw(
    frames: Vec<Vec<u8>>,
    width: u32,
    height: u32,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    jpeg_quality: u8,
) -> Result<DevelopedPhotoResult, String> {
    if frames.is_empty() {
        return Err("Burst frame list cannot be empty".to_string());
    }
    if frames.iter().all(|frame| is_tiff_container(frame)) {
        return merge_and_develop_dng_frames(
            &frames,
            width,
            height,
            recipe,
            stock_id,
            jpeg_quality,
        )
        .map_err(|e| format!("Burst merge failed: {e}"));
    }
    let slices: Vec<&[u8]> = frames.iter().map(Vec::as_slice).collect();
    let merged = merge_burst_frames(slices, width, height)
        .map_err(|e| format!("Burst merge failed: {e}"))?
        .into_owned();
    develop_bayer_raw_bytes(merged, width, height, recipe, stock_id, jpeg_quality, true)
}

/// DNG and TIFF-based camera RAW files start with a TIFF byte-order header.
fn is_tiff_container(bytes: &[u8]) -> bool {
    bytes.starts_with(TIFF_LE_HEADER) || bytes.starts_with(TIFF_BE_HEADER)
}

/// Burst of DNG/RAW files: merged through the shared CFA-aware negative layer, developed in
/// stored geometry, and archived as a DNG carrying the merged mosaic's real CFA layout.
fn merge_and_develop_dng_frames(
    frames: &[Vec<u8>],
    width: u32,
    height: u32,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    jpeg_quality: u8,
) -> Result<DevelopedPhotoResult, String> {
    let start = Instant::now();
    let mosaics = frames
        .iter()
        .map(|frame| decode_raw_image(frame).and_then(normalized_mosaic))
        .collect::<Result<Vec<_>, CaptureError>>()
        .map_err(|e| e.to_string())?;
    let merged = merge_mosaics(mosaics).map_err(|e| e.to_string())?;
    if merged.size != (PixelSize { width, height }) {
        return Err(format!(
            "DNG burst is {:?}, caller expected {width}x{height}",
            merged.size
        ));
    }
    let developed = develop_mosaic(
        &merged,
        &sanitize_recipe(recipe),
        stock_id,
        OutputGeometry::Stored,
    )
    .map_err(|e| e.to_string())?;
    let mut cursor = Cursor::new(Vec::new());
    let options = DngExportOptions {
        cfa: merged.cfa,
        ..DngExportOptions::default()
    };
    export_dng_with_options(&mut cursor, &merged.to_le_bytes(), merged.size, &options)
        .map_err(|e| e.to_string())?;
    package_developed_photo(developed, jpeg_quality, Some(cursor.into_inner()), start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu_reference::cpu_grade_rgb_reference;

    #[test]
    fn test_filmic_engine_info_presets_and_recipe_roundtrip() {
        let info = filmic_engine_info();
        assert_eq!(info.compiled_kernel_count, COMPILED_KERNEL_COUNT);
        assert_eq!(info.film_stock_count, 10);
        assert_eq!(info.embedded_lut_count, EMBEDDED_LUT_COUNT);
        assert_eq!(get_film_stock_presets().len(), 10);

        let preset = get_preset_by_id(FilmStockId::Cinestill800T);
        let url = encode_recipe_deep_link(preset.recipe.clone()).expect("deep link encode");
        assert!(url.starts_with(RECIPE_DEEP_LINK_PREFIX));
        let decoded = decode_recipe_deep_link(url.clone()).expect("deep link decode");
        assert_eq!(decoded.name, preset.recipe.name);
        let via_deser = deserialize_recipe_from_json(url).expect("deser deep link");
        assert_eq!(via_deser.film_stock, preset.recipe.film_stock);

        let path = std::env::temp_dir().join("api_roundtrip_test.filmic");
        let path_str = path.to_str().expect("utf8 path");
        preset.recipe.save_to_file(path_str).expect("save .filmic");
        let from_file = deserialize_recipe_from_json(path_str.to_string()).expect("load .filmic");
        assert_eq!(from_file.name, preset.recipe.name);
        std::fs::remove_file(&path).expect("cleanup .filmic");
    }

    #[test]
    fn test_render_and_develop_bayer_dng_roundtrip() {
        let preset = get_preset_by_id(FilmStockId::Kodachrome64);
        let frame = render_live_viewfinder_frame(
            SyntheticScenePreset::ColorCheckerStudio,
            96,
            64,
            preset.recipe.clone(),
            Some(FilmStockId::Kodachrome64),
            200,
            1.0 / 125.0,
            1.2,
            0.25,
            false,
        )
        .expect("render_live_viewfinder_frame should succeed");
        assert_eq!(frame.width, 96);
        assert_eq!(&frame.graded_bmp_bytes[0..2], b"BM");
        assert_eq!(frame.scopes.luma_histogram.len(), 256);

        let raw_16 = generate_synthetic_bayer_16bit_le(
            SyntheticScenePreset::GoldenHourPortrait,
            64,
            48,
            100,
            1.0 / 125.0,
            1.2,
            0.0,
        );
        let developed = develop_bayer_raw_bytes(
            raw_16,
            64,
            48,
            preset.recipe.clone(),
            Some(FilmStockId::Kodachrome64),
            92,
            true,
        )
        .expect("develop_bayer_raw_bytes should succeed");
        assert!(developed.jpeg_bytes.starts_with(&[0xFF, 0xD8]));
        let dng = developed.dng_bytes.expect("DNG bytes should be generated");
        let meta = inspect_raw_dng_bytes(dng.clone()).expect("DNG metadata inspection");
        assert_eq!(meta.make, "Filmic");
        let redeveloped =
            develop_dng_bytes(dng, preset.recipe, Some(FilmStockId::Kodachrome64), 92)
                .expect("develop_dng_bytes should succeed");
        assert_eq!(redeveloped.width, 64);
    }

    #[test]
    fn test_cpu_grade_rgb_reference_and_preview_overlays() {
        const TEST_W: u32 = 16;
        const TEST_H: u32 = 16;
        let mut recipe = get_preset_by_id(FilmStockId::Kodachrome64).recipe;
        recipe.vignette_amount = 0.4;
        recipe.exposure_compensation = 0.5;
        let input = generate_synthetic_rgb_frame(
            SyntheticScenePreset::ColorCheckerStudio,
            TEST_W,
            TEST_H,
            200,
            1.0 / 125.0,
            1.2,
            0.0,
        );
        let mut graded = cpu_grade_rgb_reference(
            &input,
            TEST_W,
            TEST_H,
            &recipe,
            Some(FilmStockId::Kodachrome64),
        );
        assert_ne!(graded, input);
        for color_idx in 0..=3 {
            recipe.false_color_enabled = false;
            recipe.zebra_stripes_enabled = true;
            recipe.peaking_sensitivity = 0.95;
            recipe.peaking_color = color_idx;
            apply_preview_overlays_in_place(&mut graded, TEST_W, TEST_H, &recipe);
        }
        recipe.false_color_enabled = true;
        apply_preview_overlays_in_place(&mut graded, TEST_W, TEST_H, &recipe);
        let cleared = parse_custom_cube_lut(String::new()).expect("clear custom LUT");
        assert_eq!(cleared.dimension, 0);
    }
}
