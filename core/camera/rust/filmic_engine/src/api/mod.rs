//! Flutter Rust Bridge (`flutter_rust_bridge` v2.13.0) FFI API for the cross-platform Filmic Camera & Darkroom UI.
//!
//! Exposes the canonical Rust [`FilmRecipe`], [`FilmStockPreset`] catalog, `.cube` 3D LUT parser,
//! tone curve evaluator, real-time [`FrameScopes`] (RGB/Luma histograms, 64-column IRE waveform,
//! focus sharpness, AWB), live viewfinder frame pipeline (`FilmicComputePipeline`), and
//! RAW/DNG/Burst darkroom development pipeline.

use std::{borrow::Cow, io::Cursor};

use serde::{Deserialize, Serialize};

pub use crate::{
    capture::photo_frame::PhotoFrameStyle,
    color_science::{
        bleach_bypass::BleachBypassMode, cross_processing::CrossProcessMode,
        infrared::InfraredMode, solarization::SolarizationMode, toning::DarkroomToner,
        working_space::OutputColorSpace,
    },
    optics::{
        AnamorphicCoating, AnamorphicDesqueeze, ApertureBladeCount, FramingAspectRatio,
        FramingMaskOpacity,
    },
    presets::FilmFormatGauge,
    recipe::{
        AutoSolveKind, AutoSolveResult, ColorBalanceThreeWay, FilmSimLook, FilmicDocumentFormat,
        FocusPeakingColor, HighlightReconstructConfig, HighlightReconstructMode,
        LensCorrectionMode, LocalAdjustmentLayer, LocalMaskKind, MagicMaskSeed, ModifierBlendMode,
        ModifierCardinality, ModifierId, ModifierKind, ModifierMediaSupport, ModifierStageScope,
        MonitoringOverlays, MonoContrastFilter, NegativeDevelopState, RecipeCopyCategory,
        RecipeInputDomain, SensorLogMode, SpotHealMode, SpotHealStroke, TargetedColorSlice,
        TonemapMode,
    },
    scopes::{
        RangefinderPatchState, compute_central_patch_sharpness, compute_rangefinder_patch_state,
    },
    synthetic_scenes::synthetic_scene_depth_meters,
};
use crate::{
    color_science::photo_encoder::PhotoDeliveryFormat,
    constants::{COMPILED_KERNEL_COUNT, EMBEDDED_LUT_COUNT},
    pipeline::{
        dng::export_dng,
        grading::{
            CPU_REFERENCE_BACKEND, prewarm_compute_pipeline_async, try_get_compute_pipeline,
        },
    },
    presets::{
        ActiveCustomLut, CubeLut3D, CustomLutSummary, FilmStockId, FilmStockPreset,
        ToneCurveSamples, all_film_stock_presets, preset_for_stock, sample_tone_curves,
        set_active_custom_lut,
    },
    recipe::{FILMIC_FILE_EXTENSION, FilmRecipe, get_active_recipe, set_film_recipe},
    scopes::{
        FrameScopes, RECIPE_DEEP_LINK_PREFIX, SyntheticScenePreset,
        generate_synthetic_bayer_16bit_le,
    },
};
#[cfg(test)]
use crate::{
    constants::{LIVE_PREVIEW_GRADED_ONLY_QUALITY, LIVE_PREVIEW_SCOPE_MAX_DIM},
    pipeline::RgbBuffer,
    scopes::encode_rgb_to_bmp,
};

pub mod capture;
mod darkroom_develop;
mod darkroom_dng_develop;
mod develop_helpers;
pub mod dng_preview_session;
pub mod framing_and_limits;
pub mod gpu_cache;
pub mod grading_tools;
pub mod loupe_roi;
pub mod lut_export;
pub mod manifest;
pub mod qr_and_cards;
mod raw_metadata;
pub mod ssot_camera;
pub mod ssot_recipe;
pub mod video;
pub mod viewfinder;

use darkroom_develop::{
    develop_bayer_raw_bytes_with_crop_impl, develop_dng_bytes_impl,
    develop_encoded_image_bytes_impl, try_develop_tiff_bayer_raw_impl,
};
#[cfg(target_arch = "wasm32")]
pub(crate) use darkroom_dng_develop::develop_dng_bytes_wasm_worker;
use develop_helpers::percent_decode_query_component;
pub(crate) use develop_helpers::{
    PhotoPackageTarget, RgbDevelopCropParams, compute_viewfinder_scopes_for_recipe,
    develop_rgb_cow_with_crop,
};
pub use dng_preview_session::*;
pub use grading_tools::*;
pub use loupe_roi::*;
pub use lut_export::*;
pub(crate) use raw_metadata::{
    StagedDngStamp, export_dng_to_bytes_with_recipe, finalize_staged_dng_file,
    inspect_raw_dng_slice, raw_metadata_from_image, stamp_recipe_xmp_into_dng_bytes,
    try_inspect_linear_raw_dng_metadata,
};
pub use ssot_camera::*;
pub use ssot_recipe::*;
pub use video::{
    HardwareLogSource, KeyframeEasing, develop_log_video_frame, evaluate_keyframe_easing,
    lerp_film_recipe_with_easing,
};
pub use viewfinder::*;

use crate::constants::{
    QUERY_KEY_DESCRIPTION, QUERY_KEY_EXPLANATION, QUERY_KEY_JSON, RECIPE_DEEP_LINK_SCHEME_PREFIX,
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
    let (active_backend, gpu_accelerated) = match try_get_compute_pipeline() {
        Some((_, backend_name)) => (backend_name.to_string(), true),
        None => (CPU_REFERENCE_BACKEND.to_string(), false),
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
    prewarm_compute_pipeline_async();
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
/// a `filmic://recipe?json=...` deep link, or a clickable `https://<host>/?recipe=...` web URL.
///
/// # Errors
///
/// Returns an error string if the `.filmic` content, URL, or path is invalid.
#[flutter_rust_bridge::frb(sync)]
pub fn deserialize_recipe_from_json(json_str: String) -> Result<FilmRecipe, String> {
    let trimmed = json_str.trim();
    if crate::recipe::extract_recipe_link_query(trimmed, RECIPE_DEEP_LINK_SCHEME_PREFIX).is_some() {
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

/// Encodes a [`FilmRecipe`] into a compact, 0-ULP sparse-delta `filmic://recipe?json=...` deep-link URL.
///
/// # Errors
///
/// Returns an error string if JSON serialization fails.
#[flutter_rust_bridge::frb(sync)]
pub fn encode_recipe_deep_link(recipe: FilmRecipe) -> Result<String, String> {
    let sparse_json = crate::recipe::to_sparse_link_json(&recipe).map_err(|e| e.to_string())?;
    let encoded_json = crate::recipe::percent_encode_rfc3986(&sparse_json);
    Ok(format!("{RECIPE_DEEP_LINK_PREFIX}{encoded_json}"))
}

/// Encodes a [`FilmRecipe`] into a clickable `https://<host>/?recipe=...` web share URL anchored at
/// `base_url` so anyone opening the link in a browser immediately loads the Film Sim.
///
/// # Errors
///
/// Returns an error string if `base_url` is not an `http(s)://` URL or serialization fails.
#[flutter_rust_bridge::frb(sync)]
pub fn encode_recipe_web_share_url(base_url: String, recipe: FilmRecipe) -> Result<String, String> {
    crate::recipe::build_web_share_url(&base_url, &recipe)
}

/// Decodes and sanitizes a [`FilmRecipe`] from a `filmic://recipe?json=...` deep link, a clickable
/// `https://<host>/?recipe=...` web URL, or a multi-line message containing either link.
///
/// # Errors
///
/// Returns an error string if the URL scheme, query parameter, or JSON payload is invalid.
#[flutter_rust_bridge::frb(sync)]
pub fn decode_recipe_deep_link(url: String) -> Result<FilmRecipe, String> {
    let query = crate::recipe::extract_recipe_link_query(&url, RECIPE_DEEP_LINK_SCHEME_PREFIX)
        .ok_or_else(|| format!("URL must contain '{RECIPE_DEEP_LINK_PREFIX}' or '?recipe='"))?;

    let mut json_payload: Option<String> = None;
    let mut explanation_override: Option<String> = None;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (raw_key, raw_val) = pair
            .split_once('=')
            .ok_or_else(|| format!("Malformed query parameter '{pair}' in recipe deep link"))?;
        let key = percent_decode_query_component(raw_key)?;
        let val = percent_decode_query_component(raw_val)?;
        match key.as_str() {
            QUERY_KEY_JSON | crate::recipe::sparse_link::QUERY_KEY_RECIPE => {
                json_payload = Some(val);
            }
            QUERY_KEY_EXPLANATION => {
                if !val.trim().is_empty() {
                    explanation_override = Some(val.trim().to_string());
                }
            }
            QUERY_KEY_DESCRIPTION => {
                if explanation_override.is_none() && !val.trim().is_empty() {
                    explanation_override = Some(val.trim().to_string());
                }
            }
            _ => {}
        }
    }

    let json_str = json_payload
        .ok_or_else(|| format!("Deep link missing '{QUERY_KEY_JSON}' query parameter"))?;
    let mut recipe = FilmRecipe::from_json(&json_str).map_err(|e| e.to_string())?;
    if let Some(explanation) = explanation_override {
        recipe.description = explanation;
    }
    Ok(sanitize_recipe(recipe))
}

/// Blends an Adobe/Iridas `.cube` 1D, 3D, or combined 1D+3D LUT text linearly toward its domain
/// identity lattice in Rust using `wide::f64x4` SIMD.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn blend_cube_lut_text_strength(cube_text: String, strength: f64) -> String {
    cube_lut::blend_cube_lut_text_strength(&cube_text, strength)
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
        set_active_custom_lut(None)?;
        return Ok(CustomLutSummary {
            title: String::new(),
            dimension: 0,
            lattice_points: 0,
            domain_min: vec![0.0, 0.0, 0.0],
            domain_max: vec![1.0, 1.0, 1.0],
        });
    }
    let lut = CubeLut3D::parse(&cube_text).map_err(|e| e.to_string())?;
    let dim =
        u32::try_from(lut.dimension).map_err(|_| "LUT dimension overflows u32".to_string())?;
    set_active_custom_lut(Some(ActiveCustomLut::from_cube_lut(&lut)))?;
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
    let points = if num_points == 0 {
        crate::presets::default_curve_sample_points()
    } else {
        num_points
    };
    sample_tone_curves(&recipe, points)
}

/// Develops an 8-bit RGB image buffer through the Filmic GPU/CPU pipeline and encodes a
/// color-managed JPEG (embedded sRGB ICC profile) along with preview BMPs and [`FrameScopes`].
///
/// When `rgb_bytes` is empty during live camera preview, reads directly from the zero-copy
/// native preview buffer pool (`crate::preview_buffer::latest_native_preview_rgb`).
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
    let edit_crop = crate::preview_buffer::active_edit_crop_factor();
    if rgb_bytes.is_empty() {
        if let Some(native_arc) = crate::preview_buffer::latest_native_preview_rgb(width, height) {
            return develop_rgb_cow_with_crop(
                Cow::Borrowed(native_arc.as_slice()),
                width,
                height,
                recipe,
                stock_id,
                jpeg_quality,
                edit_crop,
            );
        }
        if let Some((latest_w, latest_h, native_arc)) =
            crate::preview_buffer::latest_native_preview_rgb_any()
        {
            return develop_rgb_cow_with_crop(
                Cow::Borrowed(native_arc.as_slice()),
                latest_w,
                latest_h,
                recipe,
                stock_id,
                jpeg_quality,
                edit_crop,
            );
        }
    }
    develop_rgb_cow_with_crop(
        Cow::Owned(rgb_bytes),
        width,
        height,
        recipe,
        stock_id,
        jpeg_quality,
        edit_crop,
    )
}

/// Decodes an encoded image file (JPEG, PNG, WebP, TIFF) from memory, orients its stored
/// pixels to upright via any embedded EXIF `Orientation` tag, and develops it through the
/// Filmic pipeline.
///
/// Reuses the cached decoded RGB buffer when `encoded_bytes` matches the previously decoded
/// image (or when `encoded_bytes` is empty during interactive Darkroom / Film Lab slider scrubbing).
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
    develop_encoded_image_bytes_with_format(
        encoded_bytes,
        recipe,
        stock_id,
        PhotoDeliveryFormat::Jpeg,
        jpeg_quality,
    )
}

/// Decodes an encoded image file (JPEG, PNG, WebP, TIFF) from memory, orients its stored
/// pixels to upright, develops it through the Filmic pipeline, and encodes in `format`
/// (`PhotoDeliveryFormat::Jpeg` or `PhotoDeliveryFormat::Webp`).
///
/// # Errors
///
/// Returns an error string if image decoding, grading, or encoding fails.
#[flutter_rust_bridge::frb(sync)]
pub fn develop_encoded_image_bytes_with_format(
    encoded_bytes: Vec<u8>,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
) -> Result<DevelopedPhotoResult, String> {
    develop_encoded_image_bytes_impl(&encoded_bytes, recipe, stock_id, format, quality)
}

/// Input bundle for delivery-format-aware in-memory Bayer RAW development.
#[derive(Debug, Clone)]
pub struct BayerRawDevelopInput {
    /// Packed 8-bit or 16-bit LE Bayer samples (or an embedded TIFF/DNG buffer).
    pub raw_bytes: Vec<u8>,
    /// Sensor width in pixels.
    pub width: u32,
    /// Sensor height in pixels.
    pub height: u32,
    /// Active grading recipe.
    pub recipe: FilmRecipe,
    /// Optional built-in film stock identifier.
    pub stock_id: Option<FilmStockId>,
    /// Output photo container format (`Jpeg` or `Webp`).
    pub format: PhotoDeliveryFormat,
    /// Output compression quality (`1..=100`).
    pub quality: u8,
    /// Whether to archive a DNG negative in [`DevelopedPhotoResult::dng_bytes`].
    pub include_dng: bool,
}

pub(crate) struct BayerRawDevelopRequest {
    pub(crate) raw_bytes: Vec<u8>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) recipe: FilmRecipe,
    pub(crate) stock_id: Option<FilmStockId>,
    pub(crate) format: PhotoDeliveryFormat,
    pub(crate) jpeg_quality: u8,
    pub(crate) include_dng: bool,
    pub(crate) edit_crop: f32,
}

/// Develops an 8-bit or 16-bit LE Bayer RAW sensor buffer through the Filmic RAW pipeline
/// (`bayer_denoise` + Malvar-He-Cutler `demosaic` + `film_grade_image`) and optionally exports
/// a 16-bit DNG archive alongside the graded JPEG.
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
    develop_bayer_raw_bytes_with_format(BayerRawDevelopInput {
        raw_bytes,
        width,
        height,
        recipe,
        stock_id,
        format: PhotoDeliveryFormat::Jpeg,
        quality: jpeg_quality,
        include_dng,
    })
}

/// Develops an in-memory Bayer RAW sensor buffer in the requested [`PhotoDeliveryFormat`]
/// (`Jpeg` or `Webp`) and optionally archives a 16-bit DNG negative.
///
/// # Errors
///
/// Returns an error string if buffer dimensions are invalid, RAW processing fails, or encoding fails.
#[flutter_rust_bridge::frb(sync)]
pub fn develop_bayer_raw_bytes_with_format(
    input: BayerRawDevelopInput,
) -> Result<DevelopedPhotoResult, String> {
    let edit_crop = crate::preview_buffer::active_edit_crop_factor();
    develop_bayer_raw_bytes_with_crop(BayerRawDevelopRequest {
        raw_bytes: input.raw_bytes,
        width: input.width,
        height: input.height,
        recipe: input.recipe,
        stock_id: input.stock_id,
        format: input.format,
        jpeg_quality: input.quality,
        include_dng: input.include_dng,
        edit_crop,
    })
}

fn try_develop_tiff_bayer_raw(
    raw_bytes: &[u8],
    sanitized: &FilmRecipe,
    grading_recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    edit_crop: f32,
) -> Option<crate::capture::develop::DevelopedImage> {
    try_develop_tiff_bayer_raw_impl(raw_bytes, sanitized, grading_recipe, stock_id, edit_crop)
}

pub(crate) fn develop_bayer_raw_bytes_with_crop(
    request: BayerRawDevelopRequest,
) -> Result<DevelopedPhotoResult, String> {
    develop_bayer_raw_bytes_with_crop_impl(request)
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
    develop_dng_bytes_with_format(
        dng_bytes,
        recipe,
        stock_id,
        PhotoDeliveryFormat::Jpeg,
        jpeg_quality,
    )
}

/// Decodes a DNG/RAW file via `rawloader`, develops it through the Filmic pipeline, and encodes
/// the delivered image in `format` (`PhotoDeliveryFormat::Jpeg` or `PhotoDeliveryFormat::Webp`).
///
/// # Errors
///
/// Returns an error string if the DNG/RAW file cannot be decoded, processed, or encoded.
#[flutter_rust_bridge::frb(sync)]
pub fn develop_dng_bytes_with_format(
    dng_bytes: Vec<u8>,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
) -> Result<DevelopedPhotoResult, String> {
    develop_dng_bytes_impl(dng_bytes, recipe, stock_id, format, quality)
}

/// Inspects EXIF/sensor metadata of a DNG or camera RAW file buffer.
///
/// # Errors
///
/// Returns an error string if neither `rawloader` nor fallback TIFF decoders can parse the buffer.
#[flutter_rust_bridge::frb(sync)]
pub fn inspect_raw_dng_bytes(dng_bytes: Vec<u8>) -> Result<RawMetadataInfo, String> {
    inspect_raw_dng_slice(&dng_bytes)
}

/// Generates a 16-bit synthetic Bayer RAW frame from `scene` and exports it as a standards-compliant
/// DNG file with embedded CFA, `DNGVersion`, and `WhiteLevel` tags.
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

/// Aligns and merges multiple burst RAW or encoded frames to boost SNR and develops the merged result.
///
/// Supports homogeneous DNG bursts, uncompressed Bayer slices, and heterogeneous multi-resolution
/// or mixed-format (DNG / JPEG / BMP / PNG) frame sets by resampling secondary frames to match
/// the primary frame's dimensions.
///
/// # Errors
///
/// Returns an error string if `frames` is empty, frame buffers cannot be decoded, or development fails.
#[flutter_rust_bridge::frb(sync)]
pub fn merge_and_develop_burst_raw(
    frames: Vec<Vec<u8>>,
    width: u32,
    height: u32,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    jpeg_quality: u8,
) -> Result<DevelopedPhotoResult, String> {
    merge_and_develop_burst_raw_with_format(
        frames,
        width,
        height,
        recipe,
        stock_id,
        PhotoDeliveryFormat::Jpeg,
        jpeg_quality,
    )
}

/// Aligns and merges multiple burst RAW or encoded frames to boost SNR and develops the merged
/// result in `format` (`PhotoDeliveryFormat::Jpeg` or `PhotoDeliveryFormat::Webp`).
///
/// # Errors
///
/// Returns an error string if `frames` is empty, frame buffers cannot be decoded, or development fails.
#[flutter_rust_bridge::frb(sync)]
pub fn merge_and_develop_burst_raw_with_format(
    frames: Vec<Vec<u8>>,
    width: u32,
    height: u32,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
) -> Result<DevelopedPhotoResult, String> {
    let normalized = crate::pipeline::negative::normalize_burst_raw_frames(frames, width, height);
    capture::merge_and_develop_burst_raw_impl(
        &normalized,
        width,
        height,
        recipe,
        stock_id,
        format,
        quality,
    )
}

/// Discovered Windows Media Foundation / `DirectShow` camera device exposed over FRB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrbWindowsCameraDevice {
    pub friendly_name: String,
    pub alternative_name: Option<String>,
    pub lens_facing: crate::capture::orientation::LensFacing,
}

impl From<crate::capture::windows_camera::WindowsCameraDeviceDescriptor>
    for FrbWindowsCameraDevice
{
    fn from(value: crate::capture::windows_camera::WindowsCameraDeviceDescriptor) -> Self {
        Self {
            friendly_name: value.friendly_name,
            alternative_name: value.alternative_name,
            lens_facing: value.lens_facing,
        }
    }
}

/// Supported pixel/codec format and resolution on a Windows camera device exposed over FRB.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrbWindowsCameraFormat {
    pub codec_or_pixel_format: String,
    pub width: u32,
    pub height: u32,
    pub max_fps: f32,
}

impl From<crate::capture::windows_camera::WindowsCameraFormatDescriptor>
    for FrbWindowsCameraFormat
{
    fn from(value: crate::capture::windows_camera::WindowsCameraFormatDescriptor) -> Self {
        Self {
            codec_or_pixel_format: value.codec_or_pixel_format,
            width: value.width,
            height: value.height,
            max_fps: value.max_fps,
        }
    }
}

impl From<FrbWindowsCameraFormat>
    for crate::capture::windows_camera::WindowsCameraFormatDescriptor
{
    fn from(value: FrbWindowsCameraFormat) -> Self {
        Self {
            codec_or_pixel_format: value.codec_or_pixel_format,
            width: value.width,
            height: value.height,
            max_fps: value.max_fps,
        }
    }
}

/// Classifies Windows camera [`crate::capture::orientation::LensFacing`] from its friendly name.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn classify_windows_camera_lens_facing(
    name: String,
) -> crate::capture::orientation::LensFacing {
    crate::capture::windows_camera::classify_windows_camera_lens_facing(&name)
}

/// Parses Windows `DirectShow` device list output into [`FrbWindowsCameraDevice`] descriptors.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn parse_windows_camera_device_list(output: String) -> Vec<FrbWindowsCameraDevice> {
    crate::capture::windows_camera::parse_windows_camera_device_list(&output)
        .into_iter()
        .map(FrbWindowsCameraDevice::from)
        .collect()
}

/// Parses Windows `Win32_PnPEntity` camera names into deduplicated [`FrbWindowsCameraDevice`] records.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn parse_windows_pnp_camera_list(output: String) -> Vec<FrbWindowsCameraDevice> {
    crate::capture::windows_camera::parse_windows_pnp_camera_list(&output)
        .into_iter()
        .map(FrbWindowsCameraDevice::from)
        .collect()
}

/// Parses Windows `DirectShow` format/resolution lines into [`FrbWindowsCameraFormat`] records.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn parse_windows_camera_format_options(output: String) -> Vec<FrbWindowsCameraFormat> {
    crate::capture::windows_camera::parse_windows_camera_format_options(&output)
        .into_iter()
        .map(FrbWindowsCameraFormat::from)
        .collect()
}

/// Selects the highest-resolution Windows camera format (preferring `mjpeg` on pixel-count ties).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn select_best_windows_camera_format(
    options: Vec<FrbWindowsCameraFormat>,
) -> FrbWindowsCameraFormat {
    let domain: Vec<crate::capture::windows_camera::WindowsCameraFormatDescriptor> = options
        .into_iter()
        .map(crate::capture::windows_camera::WindowsCameraFormatDescriptor::from)
        .collect();
    FrbWindowsCameraFormat::from(
        crate::capture::windows_camera::select_best_windows_camera_format(&domain),
    )
}

#[cfg(test)]
mod api_tests;
