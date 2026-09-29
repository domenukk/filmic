//! Flutter Rust Bridge (`flutter_rust_bridge` v2.8.0) FFI API for the cross-platform Filmic Camera & Darkroom UI.
//!
//! Exposes the canonical Rust [`FilmRecipe`], [`FilmStockPreset`] catalog, `.cube` 3D LUT parser,
//! tone curve evaluator, real-time [`FrameScopes`] (RGB/Luma histograms, 64-column IRE waveform,
//! focus sharpness, AWB), live viewfinder frame pipeline (`FilmicComputePipeline`), and
//! RAW/DNG/Burst darkroom development pipeline.

use std::{
    io::Cursor,
    sync::{Arc, OnceLock},
    time::Instant,
};

use serde::{Deserialize, Serialize};

use crate::{
    gpu_compute_kernels::FilmicComputePipeline,
    pipeline::{
        RgbBuffer, encode_jpeg,
        raw::{demosaic_raw, export_dng, merge_burst_frames},
    },
    presets::{
        CubeLut3D, CustomLutSummary, FilmStockId, FilmStockPreset, SHADER_BUFFER_LUT_DIM,
        ToneCurveSamples, all_film_stock_presets, evaluate_channel_curve_scalar,
        evaluate_master_curve_scalar, preset_for_stock, resolve_active_lut_33, sample_tone_curves,
        set_active_custom_lut_33,
    },
    recipe::{FILMIC_FILE_EXTENSION, FilmRecipe, get_active_recipe, set_film_recipe},
    scopes::{
        AwbAlgorithm, AwbTelemetry, FALSE_COLOR_CRUSH_MAX, FALSE_COLOR_HIGHLIGHT_MIN,
        FALSE_COLOR_MIDTONE_CENTER, FALSE_COLOR_MIDTONE_HALF_WIDTH, FALSE_COLOR_SHADOW_MAX,
        FALSE_COLOR_SHOULDER_MAX, FALSE_COLOR_SKIN_MAX, FALSE_COLOR_SKIN_MIN, FrameScopes,
        LUMA_B_COEFF as LUMA_B, LUMA_G_COEFF as LUMA_G, LUMA_R_COEFF as LUMA_R,
        PEAKING_SENSITIVITY_SCALE, RECIPE_DEEP_LINK_PREFIX, RGB_CHANNELS, SyntheticScenePreset,
        U8_MAX_F32, ZEBRA_LUMA_THRESHOLD, ZEBRA_STRIPE_PERIOD, ZEBRA_TIME_SPEED,
        compute_awb_telemetry, compute_frame_scopes, encode_rgb_to_bmp,
        generate_synthetic_bayer_16bit_le, generate_synthetic_rgb_frame,
    },
};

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

static COMPUTE_PIPELINE_CACHE: OnceLock<Result<(FilmicComputePipeline, String), String>> =
    OnceLock::new();

fn get_or_init_compute_pipeline() -> Result<&'static (FilmicComputePipeline, String), String> {
    COMPUTE_PIPELINE_CACHE
        .get_or_init(|| {
            #[cfg(not(target_arch = "wasm32"))]
            {
                if let Ok(vk_ctx) = gpu_compute::vulkan::Context::new() {
                    let device: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(vk_ctx);
                    if let Ok(pipeline) = FilmicComputePipeline::new(device) {
                        return Ok((pipeline, "Vulkan ComputeDevice (WGSL)".to_string()));
                    }
                }
                if let Ok(wgpu_dev) = gpu_compute::wgpu::WgpuDevice::new() {
                    let device: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(wgpu_dev);
                    if let Ok(pipeline) = FilmicComputePipeline::new(device) {
                        return Ok((pipeline, "WebGPU / wgpu ComputeDevice".to_string()));
                    }
                }
            }
            Err(
                "No synchronous GPU ComputeDevice available; using CPU reference pipeline"
                    .to_string(),
            )
        })
        .as_ref()
        .map_err(String::clone)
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
        Err(_) => ("CPU Reference Pipeline".to_string(), false),
    };
    let film_stock_count = u32::try_from(FilmStockId::all().len()).unwrap_or(0);
    EngineStatusInfo {
        engine_version: env!("CARGO_PKG_VERSION").to_string(),
        active_backend,
        gpu_accelerated,
        compiled_kernel_count: 6,
        film_stock_count,
        embedded_lut_count: 7,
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
    compute_frame_scopes(&rgb_bytes, width, height, awb_algorithm)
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
        grade_bayer_or_fallback(&raw_16, width, height, &grade_recipe, lut_slice, stock_id)?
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

    let scopes = compute_frame_scopes(&graded_rgb, width, height, AwbAlgorithm::WeightedGrayWorld)?;

    if sanitized.false_color_enabled
        || sanitized.zebra_stripes_enabled
        || sanitized.peaking_sensitivity > 0.0
    {
        apply_preview_overlays_in_place(&mut graded_rgb, width, height, &sanitized);
    }

    let graded_bmp_bytes = encode_rgb_to_bmp(&graded_rgb, width, height);
    let processing_time_ms = start.elapsed().as_secs_f32() * 1000.0;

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

    let (graded_rgb, execution_backend) =
        grade_rgb_or_fallback(&rgb_bytes, width, height, &sanitized, lut_slice, stock_id);
    let scopes = compute_frame_scopes(&graded_rgb, width, height, AwbAlgorithm::WeightedGrayWorld)?;
    let preview_bmp_bytes = encode_rgb_to_bmp(&graded_rgb, width, height);
    let rgb_buf = RgbBuffer {
        width,
        height,
        pixels: graded_rgb,
    };
    let jpeg_bytes = encode_jpeg(&rgb_buf, jpeg_quality.clamp(1, 100))?;

    Ok(DevelopedPhotoResult {
        width,
        height,
        jpeg_bytes,
        preview_bmp_bytes,
        ungraded_bmp_bytes,
        dng_bytes: None,
        scopes,
        execution_backend,
        processing_time_ms: start.elapsed().as_secs_f32() * 1000.0,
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

    let mut ungraded_buf = RgbBuffer::try_new_rgb(width, height).map_err(|e| e.to_string())?;
    let demosaiced_rgb = demosaic_raw(&raw_bytes, width, height, &mut ungraded_buf)
        .map_err(|e| e.to_string())?
        .into_owned();
    let ungraded_bmp_bytes =
        encode_rgb_to_bmp(&demosaiced_rgb, ungraded_buf.width, ungraded_buf.height);

    let lut_arc = resolve_active_lut_33(stock_id);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);

    let (graded_rgb, execution_backend) =
        grade_bayer_or_fallback(&raw_bytes, width, height, &sanitized, lut_slice, stock_id)?;
    let scopes = compute_frame_scopes(&graded_rgb, width, height, AwbAlgorithm::WeightedGrayWorld)?;
    let preview_bmp_bytes = encode_rgb_to_bmp(&graded_rgb, width, height);
    let rgb_buf = RgbBuffer {
        width,
        height,
        pixels: graded_rgb,
    };
    let jpeg_bytes = encode_jpeg(&rgb_buf, jpeg_quality.clamp(1, 100))?;

    let dng_bytes = if include_dng {
        let mut cursor = Cursor::new(Vec::new());
        export_dng(&mut cursor, &raw_bytes, width, height).map_err(|e| e.to_string())?;
        Some(cursor.into_inner())
    } else {
        None
    };

    Ok(DevelopedPhotoResult {
        width,
        height,
        jpeg_bytes,
        preview_bmp_bytes,
        ungraded_bmp_bytes,
        dng_bytes,
        scopes,
        execution_backend,
        processing_time_ms: start.elapsed().as_secs_f32() * 1000.0,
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
    let mut cursor = Cursor::new(&dng_bytes);
    let mut raw_image =
        rawloader::decode(&mut cursor).map_err(|e| format!("Failed to decode DNG/RAW: {e}"))?;
    let width =
        u32::try_from(raw_image.width).map_err(|_| "RAW width overflows u32".to_string())?;
    let height =
        u32::try_from(raw_image.height).map_err(|_| "RAW height overflows u32".to_string())?;

    let rawloader::RawImageData::Integer(ref mut data) = raw_image.data else {
        return Err("Floating-point DNG data is not supported".to_string());
    };
    crate::pipeline::raw::normalize_raw_image(
        raw_image.width,
        raw_image.height,
        &raw_image.cfa,
        &raw_image.blacklevels,
        &raw_image.whitelevels,
        data,
    );
    let raw_u8: Vec<u8> = bytemuck::cast_slice(data).to_vec();
    develop_bayer_raw_bytes(raw_u8, width, height, recipe, stock_id, jpeg_quality, false)
}

/// Inspects EXIF/sensor metadata of a DNG or camera RAW file buffer.
///
/// # Errors
///
/// Returns an error string if `rawloader` cannot parse the buffer.
#[flutter_rust_bridge::frb(sync)]
pub fn inspect_raw_dng_bytes(dng_bytes: Vec<u8>) -> Result<RawMetadataInfo, String> {
    let mut cursor = Cursor::new(&dng_bytes);
    let raw_image = rawloader::decode(&mut cursor)
        .map_err(|e| format!("Failed to parse RAW/DNG metadata: {e}"))?;
    let wb_coeffs = sanitize_or_estimate_wb_coeffs(&raw_image);
    let width =
        u32::try_from(raw_image.width).map_err(|_| "RAW width overflows u32".to_string())?;
    let height =
        u32::try_from(raw_image.height).map_err(|_| "RAW height overflows u32".to_string())?;
    Ok(RawMetadataInfo {
        make: raw_image.make,
        model: raw_image.model,
        width,
        height,
        cfa_pattern: raw_image.cfa.name,
        wb_coeffs,
        black_levels: raw_image.blacklevels.to_vec(),
        white_levels: raw_image.whitelevels.to_vec(),
    })
}

// SAFETY-OF-CAST: u64 channel accumulator counts and sums are converted to f32 for WB ratio estimation.
#[expect(
    clippy::cast_precision_loss,
    reason = "u64 channel sums and pixel counts are converted to f32 for WB ratio estimation"
)]
fn sanitize_or_estimate_wb_coeffs(raw_image: &rawloader::RawImage) -> Vec<f32> {
    if raw_image
        .wb_coeffs
        .iter()
        .take(3)
        .all(|c| c.is_finite() && *c > 0.0)
    {
        return raw_image.wb_coeffs.to_vec();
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
        let r_mul = (g_mean / r_mean).clamp(0.5, 4.0);
        let b_mul = (g_mean / b_mean).clamp(0.5, 4.0);
        return vec![r_mul, 1.00, b_mul, 1.00];
    }
    vec![2.04, 1.00, 1.62, 1.00]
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
    let slices: Vec<&[u8]> = frames.iter().map(Vec::as_slice).collect();
    let merged = merge_burst_frames(slices, width, height)
        .map_err(|e| format!("Burst merge failed: {e}"))?
        .into_owned();
    develop_bayer_raw_bytes(merged, width, height, recipe, stock_id, jpeg_quality, true)
}

fn grade_rgb_or_fallback(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> (Vec<u8>, String) {
    if let Ok((pipeline, backend_name)) = get_or_init_compute_pipeline()
        && let Ok(out) = pipeline.process_rgb(rgb_bytes, width, height, recipe, lut_floats)
    {
        return (out, backend_name.clone());
    }
    let graded = cpu_grade_rgb_reference(rgb_bytes, width, height, recipe, stock_id);
    (graded, "CPU Reference Pipeline".to_string())
}

fn grade_bayer_or_fallback(
    raw_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> Result<(Vec<u8>, String), String> {
    if let Ok((pipeline, backend_name)) = get_or_init_compute_pipeline()
        && let Ok(out) = pipeline.process(raw_bytes, width, height, recipe, lut_floats)
    {
        return Ok((out, backend_name.clone()));
    }
    let mut rgb_buf = RgbBuffer::try_new_rgb(width, height).map_err(|e| e.to_string())?;
    let demosaiced =
        demosaic_raw(raw_bytes, width, height, &mut rgb_buf).map_err(|e| e.to_string())?;
    let graded = cpu_grade_rgb_reference(&demosaiced, width, height, recipe, stock_id);
    Ok((graded, "CPU Reference Pipeline".to_string()))
}

// SAFETY-OF-CAST: Clamped [0.0, 1.0] RGB channels and bounded pixel coordinates are converted between usize/f32/u8.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1.0] RGB channels and bounded pixel coordinates are converted between usize, f32, and u8"
)]
fn cpu_grade_rgb_reference(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Vec<u8> {
    let img_w = width as usize;
    let img_h = height as usize;
    let mut out = vec![0u8; img_w * img_h * RGB_CHANNELS];
    let ev_gain = 2.0_f32.powf(recipe.exposure_compensation);
    let temp_factor = (recipe.temperature / 5500.0).clamp(0.5, 2.0);
    let tint_factor = (recipe.tint / 100.0).clamp(-0.5, 0.5);
    let awb_r = (1.0 / temp_factor).clamp(0.5, 2.0);
    let awb_g = (1.0 - tint_factor).clamp(0.5, 2.0);
    let awb_b = temp_factor.clamp(0.5, 2.0);
    let cm = recipe.color_matrix_array();
    let lut_opt = resolve_active_lut_33(stock_id);

    for py in 0..img_h {
        let v_coord = (py as f32 + 0.5) / img_h.max(1) as f32;
        for px in 0..img_w {
            let u_coord = (px as f32 + 0.5) / img_w.max(1) as f32;
            let idx = (py * img_w + px) * RGB_CHANNELS;
            let mut red = (f32::from(rgb_bytes[idx]) / U8_MAX_F32) * ev_gain * awb_r;
            let mut green = (f32::from(rgb_bytes[idx + 1]) / U8_MAX_F32) * ev_gain * awb_g;
            let mut blue = (f32::from(rgb_bytes[idx + 2]) / U8_MAX_F32) * ev_gain * awb_b;

            // Row-major 4x4 color matrix
            let mr = (cm[0] * red + cm[1] * green + cm[2] * blue + cm[3]).clamp(0.0, 1.0);
            let mg = (cm[4] * red + cm[5] * green + cm[6] * blue + cm[7]).clamp(0.0, 1.0);
            let mb = (cm[8] * red + cm[9] * green + cm[10] * blue + cm[11]).clamp(0.0, 1.0);

            // Master + per-channel curves
            red = evaluate_channel_curve_scalar(
                evaluate_master_curve_scalar(mr, recipe),
                recipe.curves_toe_r,
                recipe.curves_shoulder_r,
            );
            green = evaluate_channel_curve_scalar(
                evaluate_master_curve_scalar(mg, recipe),
                recipe.curves_toe_g,
                recipe.curves_shoulder_g,
            );
            blue = evaluate_channel_curve_scalar(
                evaluate_master_curve_scalar(mb, recipe),
                recipe.curves_toe_b,
                recipe.curves_shoulder_b,
            );

            // Saturation
            let luma = LUMA_R * red + LUMA_G * green + LUMA_B * blue;
            red = (luma + (red - luma) * recipe.saturation).clamp(0.0, 1.0);
            green = (luma + (green - luma) * recipe.saturation).clamp(0.0, 1.0);
            blue = (luma + (blue - luma) * recipe.saturation).clamp(0.0, 1.0);

            // Vignette
            if recipe.vignette_amount > 0.0 {
                let dist2 = (u_coord - 0.5).powi(2) + (v_coord - 0.5).powi(2);
                let vig = (1.0 - dist2 * recipe.vignette_amount * 2.2).clamp(0.0, 1.0);
                red *= vig;
                green *= vig;
                blue *= vig;
            }

            // Optional 33^3 LUT lookup
            if let Some(ref lut_data) = lut_opt {
                let dim = SHADER_BUFFER_LUT_DIM;
                let max_i = dim - 1;
                let lx = ((red * max_i as f32).round() as usize).min(max_i);
                let ly = ((green * max_i as f32).round() as usize).min(max_i);
                let lz = ((blue * max_i as f32).round() as usize).min(max_i);
                let base = ((lz * dim + ly) * dim + lx) * 4;
                if base + 2 < lut_data.len() {
                    red = lut_data[base].clamp(0.0, 1.0);
                    green = lut_data[base + 1].clamp(0.0, 1.0);
                    blue = lut_data[base + 2].clamp(0.0, 1.0);
                }
            }

            if recipe.grain_amount > 0.0 {
                let [gr, gg, gb] = apply_cpu_film_grain_pixel(
                    [red, green, blue],
                    (px, py),
                    recipe.grain_amount,
                    recipe.grain_roughness,
                    recipe.grain_color_correlation,
                    recipe.time,
                );
                red = gr;
                green = gg;
                blue = gb;
            }

            out[idx] = (red * U8_MAX_F32) as u8;
            out[idx + 1] = (green * U8_MAX_F32) as u8;
            out[idx + 2] = (blue * U8_MAX_F32) as u8;
        }
    }
    out
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "pixel coordinates and time seed are converted between usize, f32, and u32 for deterministic PRNG"
)]
fn apply_cpu_film_grain_pixel(
    rgb: [f32; 3],
    coords: (usize, usize),
    amount: f32,
    roughness: f32,
    color_correlation: f32,
    time_sec: f32,
) -> [f32; 3] {
    let luma = LUMA_R * rgb[0] + LUMA_G * rgb[1] + LUMA_B * rgb[2];
    let x_curve = luma - 0.35;
    let luma_scale =
        (-x_curve * x_curve * 3.5).exp() + 0.15 * (1.0 - (luma / 0.15).clamp(0.0, 1.0));
    let clump_div = (1.0 + roughness.max(0.0) * 1.35).clamp(1.0, 4.5);
    let sx = ((coords.0 as f32) / clump_div) as u32;
    let sy = ((coords.1 as f32) / clump_div) as u32;
    let seed = (time_sec * 60.0) as u32;
    let hash_channel = |salt: u32| -> f32 {
        let mut state = sx.wrapping_mul(1_597_334_677)
            ^ sy.wrapping_mul(3_812_015_801)
            ^ seed.wrapping_add(salt);
        state = state.wrapping_mul(0xed5a_d4bb);
        state ^= state >> 11;
        state = state.wrapping_mul(0xac4c_1b51);
        state ^= state >> 15;
        ((state as f32) / (u32::MAX as f32)) * 2.0 - 1.0
    };
    let nr = hash_channel(0x11);
    let ng = hash_channel(0x37);
    let nb = hash_channel(0x73);
    let shared = (nr + ng + nb) * 0.577_350_26;
    let corr = color_correlation.clamp(0.0, 1.0);
    let effective_amount = amount * (0.35 + 0.65 * amount.clamp(0.0, 1.0));
    let amp = effective_amount * luma_scale * 0.42;
    [
        (rgb[0] + (nr * (1.0 - corr) + shared * corr) * amp).clamp(0.0, 1.0),
        (rgb[1] + (ng * (1.0 - corr) + shared * corr) * amp).clamp(0.0, 1.0),
        (rgb[2] + (nb * (1.0 - corr) + shared * corr) * amp).clamp(0.0, 1.0),
    ]
}

// SAFETY-OF-CAST: Clamped [0.0, 255.0] luminance and pixel coordinates are converted between usize, f32, and u8.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] luminance and pixel coordinates are converted between usize, f32, and u8"
)]
fn apply_preview_overlays_in_place(
    rgb_bytes: &mut [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) {
    let img_w = width as usize;
    let img_h = height as usize;
    if img_w < 3 || img_h < 3 || rgb_bytes.len() < img_w * img_h * RGB_CHANNELS {
        return;
    }

    let source = rgb_bytes.to_vec();
    let luma_at = |px: usize, py: usize| -> f32 {
        let idx = (py * img_w + px) * RGB_CHANNELS;
        let red = f32::from(source[idx]) / U8_MAX_F32;
        let green = f32::from(source[idx + 1]) / U8_MAX_F32;
        let blue = f32::from(source[idx + 2]) / U8_MAX_F32;
        LUMA_R * red + LUMA_G * green + LUMA_B * blue
    };

    for py in 0..img_h {
        for px in 0..img_w {
            let idx = (py * img_w + px) * RGB_CHANNELS;
            let luma = luma_at(px, py);

            if recipe.false_color_enabled {
                let mut sum = 0.0f32;
                let mut count = 0.0f32;
                for sy in py.saturating_sub(2)..=(py + 2).min(img_h - 1) {
                    for sx in px.saturating_sub(2)..=(px + 2).min(img_w - 1) {
                        sum += luma_at(sx, sy);
                        count += 1.0;
                    }
                }
                let ire = sum / count;
                let fc = if ire < FALSE_COLOR_CRUSH_MAX {
                    [110u8, 30, 180] // <12% IRE crushed shadow purple
                } else if ire < FALSE_COLOR_SHADOW_MAX {
                    [20u8, 90, 220] // 12-24% IRE shadow toe blue
                } else if (ire - FALSE_COLOR_MIDTONE_CENTER).abs() < FALSE_COLOR_MIDTONE_HALF_WIDTH
                {
                    [30u8, 190, 70] // 42-54% IRE middle-gray green
                } else if (FALSE_COLOR_SKIN_MIN..=FALSE_COLOR_SKIN_MAX).contains(&ire) {
                    [235u8, 145, 60] // 64-74% IRE skin-tone amber/pink
                } else if (FALSE_COLOR_SKIN_MAX..=FALSE_COLOR_SHOULDER_MAX).contains(&ire) {
                    [240u8, 220, 40] // 74-84% IRE highlight shoulder yellow
                } else if ire > FALSE_COLOR_HIGHLIGHT_MIN {
                    [235u8, 35, 35] // >84% IRE highlight clip red
                } else {
                    let gray = (ire * U8_MAX_F32) as u8;
                    [gray, gray, gray]
                };
                rgb_bytes[idx..idx + 3].copy_from_slice(&fc);
                continue;
            }

            if recipe.zebra_stripes_enabled && luma > ZEBRA_LUMA_THRESHOLD {
                let stripe = ((px as f32 + py as f32 + recipe.time * ZEBRA_TIME_SPEED)
                    / ZEBRA_STRIPE_PERIOD)
                    .fract();
                if stripe > 0.5 {
                    rgb_bytes[idx..idx + 3].copy_from_slice(&[255, 32, 32]);
                }
            }

            if recipe.peaking_sensitivity > 0.0
                && px > 0
                && px + 1 < img_w
                && py > 0
                && py + 1 < img_h
            {
                let gx = luma_at(px + 1, py) - luma_at(px - 1, py);
                let gy = luma_at(px, py + 1) - luma_at(px, py - 1);
                let edge = (gx * gx + gy * gy).sqrt();
                let threshold =
                    1.0 - recipe.peaking_sensitivity.clamp(0.0, 1.0) * PEAKING_SENSITIVITY_SCALE;
                if edge > threshold {
                    let pk = match recipe.peaking_color {
                        0 => [255u8, 40, 40],  // Red
                        1 => [40u8, 255, 80],  // Green
                        2 => [60u8, 160, 255], // Blue
                        _ => [255u8, 220, 40], // Amber/Yellow
                    };
                    rgb_bytes[idx..idx + 3].copy_from_slice(&pk);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_filmic_engine_info_presets_and_recipe_roundtrip() {
        let info = filmic_engine_info();
        assert_eq!(info.compiled_kernel_count, 6);
        assert_eq!(info.film_stock_count, 10);
        assert_eq!(info.embedded_lut_count, 7);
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
