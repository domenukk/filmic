mod frb_generated;
#[cfg(not(target_arch = "wasm32"))]
uniffi::setup_scaffolding!("filmic_engine");
use std::{
    collections::VecDeque,
    sync::{Mutex, OnceLock},
};

#[derive(Debug)]
pub struct ZslFrame {
    #[cfg(target_os = "android")]
    pub guard: jni::HardwareBufferGuard,
    #[cfg(not(target_os = "android"))]
    pub ptr: *mut std::ffi::c_void,
    pub timestamp_ns: u64,
}

// SAFETY: ZslFrame's raw pointer is only accessed behind the ZSL_BUFFER Mutex,
// ensuring exclusive access. The AHardwareBuffer pointer remains valid for the
// lifetime of the frame (acquired via AHardwareBuffer_acquire, released on drop).
unsafe impl Send for ZslFrame {}
// SAFETY: Concurrent access to ZslFrame is synchronized via the global ZSL_BUFFER Mutex.
unsafe impl Sync for ZslFrame {}

static ZSL_BUFFER: OnceLock<Mutex<VecDeque<ZslFrame>>> = OnceLock::new();

#[derive(Debug, thiserror::Error)]
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Error))]
pub enum EngineError {
    #[error("Processing error")]
    ProcessingError,
}

/// Returns the global ZSL (Zero-Shutter-Lag) frame ring buffer, initializing it on first access.
#[must_use]
pub fn get_zsl_buffer() -> &'static Mutex<VecDeque<ZslFrame>> {
    ZSL_BUFFER.get_or_init(|| Mutex::new(VecDeque::with_capacity(10)))
}

/// Pops up to `count` frames from the back of the ZSL ring buffer.
///
/// Returns fewer frames than requested when the buffer contains insufficient entries.
#[must_use]
pub fn pop_burst_frames(count: usize) -> Vec<ZslFrame> {
    let mut buffer = match get_zsl_buffer().lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            log::warn!("ZSL buffer mutex was poisoned, recovering");
            poisoned.into_inner()
        }
    };
    let actual_count = count.min(buffer.len());
    let mut frames = Vec::with_capacity(actual_count);
    for _ in 0..actual_count {
        if let Some(frame) = buffer.pop_back() {
            frames.push(frame);
        }
    }
    frames
}

pub mod api;
pub mod capture;
pub mod color_science;
pub mod constants;
pub mod cpu_reference;
pub mod gpu_compute_kernels;
pub mod gpu_compute_pipeline;
#[cfg(not(target_arch = "wasm32"))]
pub mod vulkan;

pub mod shaders;

pub mod alignment;
#[cfg(not(target_arch = "wasm32"))]
pub mod jni;
pub mod pipeline;
pub mod presets;
pub mod recipe;
pub mod roll_character;
pub mod scopes;
pub mod synthetic_scenes;
pub mod tiling;
pub mod video_pipeline;

pub use capture::exif_xmp::{
    PhotoExifMetadata, embed_jpeg_exif_and_recipe_xmp, extract_recipe_from_photo_xmp,
    import_recipe_from_photo_file, parse_jpeg_exif_metadata,
};
pub use pipeline::{encode_jpeg, export_dng};
pub use presets::{FilmStockCategory, FilmStockId, FilmStockPreset, ToneCurveSamples};
pub use recipe::{FilmRecipe, MonoContrastFilter};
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
pub use api::{HardwareLogSource, develop_log_video_frame};

/// Default JPEG quality (0–100) used by the FFI still-capture entry point.
const DEFAULT_JPEG_QUALITY: u8 = 95;

/// FFI entry point: decodes and grades external RAW bytes, returning JPEG bytes.
///
/// This is a thin, foreign-language-friendly wrapper over
/// [`pipeline::process_external_raw_bytes`]; it fixes the output to a single
/// JPEG at [`DEFAULT_JPEG_QUALITY`] and flattens the rich pipeline error into
/// [`EngineError`].
///
/// # Errors
///
/// Returns [`EngineError::ProcessingError`] if decoding, GPU processing, or JPEG
/// encoding fails.
#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
pub fn process_external_raw_bytes(
    file_bytes: Vec<u8>,
    recipe: FilmRecipe,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, EngineError> {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_zsl_buffer_operations() {
        // Verify that the ZSL buffer can be initialized and basic operations work
        let buffer = get_zsl_buffer();
        let guard = buffer.lock().unwrap();
        // Verify it starts empty or can be accessed
        assert!(guard.len() <= guard.capacity());
        drop(guard);

        // Verify pop_burst_frames handles empty buffer gracefully
        let frames = pop_burst_frames(5);
        assert!(frames.is_empty());
    }
}
