//! Browser live viewfinder rendered directly with WebGPU.
//!
//! Each new camera frame is uploaded directly from the live `HTMLVideoElement` via
//! `copyExternalImageToTexture` (or `queue.write_texture` RGBA staging), graded by the
//! texture-mode `film_grade_image` kernel (overlays included), and blitted to the viewfinder
//! `<canvas>` surface. Nothing waits on the GPU: frames are only submitted, at most
//! [`plan::MAX_FRAMES_IN_FLIGHT`] at a time (newer frames are dropped rather than queued), and
//! the small frames that feed scopes, white balance and the rangefinder come back through
//! `mapAsync`.

pub mod plan;

#[cfg(target_arch = "wasm32")]
mod gpu;
#[cfg(target_arch = "wasm32")]
mod readback;
#[cfg(target_arch = "wasm32")]
mod renderer;
#[cfg(target_arch = "wasm32")]
mod video_gpu;
#[cfg(target_arch = "wasm32")]
mod video_media;
#[cfg(target_arch = "wasm32")]
mod worker_api;

#[cfg(target_arch = "wasm32")]
pub use renderer::{
    WebPreviewReadback, WebPreviewRenderer, wasm_compute_scaled_dimensions, wasm_pack_rgba8_to_rgb8,
};
#[cfg(target_arch = "wasm32")]
pub use video_gpu::WebVideoGpuGrader;
#[cfg(target_arch = "wasm32")]
pub use video_media::{
    WasmAudioStretchSession, WasmMp4Muxer, wasm_detect_mp4_log_transfer, wasm_encode_rgba8_to_bmp,
    wasm_grade_video_rgba_frame, wasm_parse_video_trim_range_json, wasm_resample_interleaved_f32,
    wasm_time_stretch_interleaved_f32,
};
#[cfg(target_arch = "wasm32")]
pub use worker_api::{
    WasmWorkerLoupeOutput, WasmWorkerPhotoOutput, wasm_worker_close_dng_preview_session,
    wasm_worker_composite_frames, wasm_worker_compute_preview_scopes,
    wasm_worker_develop_bayer_raw, wasm_worker_develop_dng, wasm_worker_develop_encoded,
    wasm_worker_develop_live_viewfinder, wasm_worker_develop_log_video_preview,
    wasm_worker_evaluate_af_subject_tracking, wasm_worker_export_synthetic_dng,
    wasm_worker_grade_dng_preview_session, wasm_worker_merge_burst,
    wasm_worker_open_dng_preview_session, wasm_worker_parse_custom_lut,
    wasm_worker_render_dng_full_res_roi_crop_bmp, wasm_worker_render_encoded_photo_roi_crop_bmp,
    wasm_worker_render_framed_photo, wasm_worker_render_simulated_viewfinder,
};
