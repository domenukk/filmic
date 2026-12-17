mod frb_generated;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("Processing error")]
    ProcessingError,
}

pub mod api;
pub mod capture;
#[cfg(feature = "cli")]
pub mod cli;
pub mod color_science;
pub mod constants;
pub mod cpu_reference;
pub mod cpu_reference_overlays;
pub mod cpu_reference_spatial;
pub mod gpu_bayer_calibrate;
pub mod gpu_compute_kernels;
pub mod gpu_compute_pipeline;
pub mod gpu_conversions;
pub mod gpu_frame_transform;
#[cfg(not(target_arch = "wasm32"))]
pub mod vulkan;

pub mod shaders;

pub mod alignment;
#[cfg(not(target_arch = "wasm32"))]
pub mod jni;
pub mod native_video_bridge;
pub mod optics;
pub mod perf_trace;
pub mod pipeline;
pub mod presets;
pub mod preview_buffer;
pub mod recipe;
pub mod recipe_diff;
pub mod recipe_summary;
pub mod recipe_validation;
pub mod roll_character;
pub mod scopes;
pub mod synthetic_scenes;
pub mod tiling;
pub mod tone_curves;
pub mod video_pipeline;
pub mod web_preview;
pub mod workload_priority;
pub mod yuv_preview;

pub use api::{HardwareLogSource, develop_log_video_frame};
pub use capture::{
    af_tracking::{
        AfTrackingMode, AfTrackingRequest, AfTrackingUpdate, HardwareFaceRect, TrackedSubjectKind,
        evaluate_af_subject_tracking,
    },
    exif_xmp::{
        PhotoExifMetadata, embed_jpeg_exif_and_recipe_xmp, extract_recipe_from_photo_xmp,
        import_recipe_from_photo_file, parse_jpeg_exif_metadata,
    },
};
pub use color_science::{
    bleach_bypass::BleachBypassMode, cross_processing::CrossProcessMode, infrared::InfraredMode,
    solarization::SolarizationMode, toning::DarkroomToner, working_space::OutputColorSpace,
};
pub use optics::{
    AnamorphicCoating, AnamorphicDesqueeze, ApertureBladeCount, FramingAspectRatio,
    FramingMaskOpacity,
};
#[cfg(feature = "cli")]
pub use pipeline::batch;
pub use pipeline::{dng_inspect, encode_jpeg, export_dng, grading::is_gpu_warmup_in_progress};
pub use presets::{
    FilmFormatGauge, FilmStockCategory, FilmStockId, FilmStockPreset, ToneCurveSamples,
};
pub use recipe::{
    FilmRecipe, FocusPeakingColor, LensCorrectionMode, MonitoringOverlays, MonoContrastFilter,
    RecipeInputDomain, SensorLogMode, TonemapMode,
};
pub use recipe_diff::{ParameterDelta, ParameterDifference, RecipeDiff, compute_recipe_diff};
pub use roll_character::{FilmExpiry, PushPull, RollCharacter, apply_roll_character};
pub use scopes::{
    FrameScopes, RangefinderPatchState, SyntheticScenePreset, WaveformColumn,
    compute_central_patch_sharpness, compute_rangefinder_patch_state,
};
pub use synthetic_scenes::synthetic_scene_depth_meters;
pub use tiling::{TileGridPlan, TileRect, plan_tiles_from_binding_limit};
pub use video_pipeline::{
    LogTransferKind, Mp4ColrBox, VideoBenchmarkReport, VideoModeSpec, VideoTemporalSmoother,
    VideoTemporalState, benchmark_video_grading_mode, build_mp4_colr_box_10bit,
    default_180_degree_shutter_denominator, develop_log_clip_frames,
    develop_log_frame_10bit_to_graded_rgb8, encode_linear_srgb_to_aces_cct_10bit,
    grade_video_frame_rgb, next_video_frame_grain_seed, prepare_video_frame_recipe,
};

/// Default JPEG quality (0–100) used by the FFI still-capture entry point.
const DEFAULT_JPEG_QUALITY: u8 = 95;

/// FFI entry point: decodes and grades external RAW bytes, returning JPEG bytes.
///
/// This is a thin, foreign-language-friendly wrapper over
/// [`pipeline::process_external_raw_bytes`]; it fixes the output to a single
/// JPEG at `DEFAULT_JPEG_QUALITY` and flattens the rich pipeline error into
/// [`EngineError`].
///
/// # Errors
///
/// Returns [`EngineError::ProcessingError`] if decoding, GPU processing, or JPEG
/// encoding fails.
pub fn process_external_raw_bytes(
    file_bytes: Vec<u8>,
    recipe: FilmRecipe,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, EngineError> {
    native_video_bridge::c_abi::ffi_catch_unwind(
        "process_external_raw_bytes",
        Err(EngineError::ProcessingError),
        || {
            let output = pipeline::process_external_raw_bytes(
                file_bytes,
                recipe,
                width,
                height,
                DEFAULT_JPEG_QUALITY,
                pipeline::formats::OutputFormat::Jpeg,
            )
            .map_err(|e| {
                log::error!("process_external_raw_bytes failed: {e}");
                EngineError::ProcessingError
            })?;
            output.jpeg.ok_or(EngineError::ProcessingError)
        },
    )
}
