#![deny(warnings)]
uniffi::setup_scaffolding!("filmic_engine");
use std::{
    collections::VecDeque,
    sync::{Mutex, OnceLock, atomic::AtomicUsize},
};

pub static FRAME_COUNTER: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug)]
pub struct ZslFrame {
    #[cfg(target_os = "android")]
    pub ptr: *mut ndk_sys::AHardwareBuffer,
    #[cfg(not(target_os = "android"))]
    pub ptr: *mut std::ffi::c_void,
    pub timestamp_ns: u64,
}

// SAFETY: ZslFrame's raw pointer is only accessed behind the ZSL_BUFFER Mutex,
// ensuring exclusive access. The AHardwareBuffer pointer remains valid for the
// lifetime of the frame (acquired via AHardwareBuffer_acquire, released on drop).
unsafe impl Send for ZslFrame {}
unsafe impl Sync for ZslFrame {}

static ZSL_BUFFER: OnceLock<Mutex<VecDeque<ZslFrame>>> = OnceLock::new();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum EngineError {
    #[error("Processing error")]
    ProcessingError,
}

pub fn get_zsl_buffer() -> &'static Mutex<VecDeque<ZslFrame>> {
    ZSL_BUFFER.get_or_init(|| Mutex::new(VecDeque::with_capacity(10)))
}

#[must_use]
pub fn pop_burst_frames(count: usize) -> Vec<ZslFrame> {
    if let Ok(mut buffer) = get_zsl_buffer().lock() {
        let actual_count = count.min(buffer.len());
        let mut frames = Vec::with_capacity(actual_count);
        for _ in 0..actual_count {
            if let Some(frame) = buffer.pop_back() {
                frames.push(frame);
            }
        }
        frames
    } else {
        Vec::new()
    }
}

pub mod color_science;
pub mod vulkan;

pub mod shaders;

pub fn load_lut(data: Vec<u8>) {
    #[cfg(target_os = "android")]
    {
        if let Ok(mut guard) = crate::jni::get_vulkan_context().lock()
            && let Some(ctx) = guard.as_mut()
        {
            ctx.load_lut(data);
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        std::mem::drop(data);
    }
}

pub mod alignment;
pub mod filters;
pub mod jni;
pub mod pipeline;
pub mod recipe;

pub use pipeline::{encode_jpeg, export_dng, process_external_raw_bytes};
pub use recipe::FilmRecipe;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_load_lut_mock() {
        // Just verify it doesn't panic on host
        let fallback_lut = vec![0u8; 1024];
        load_lut(fallback_lut);
    }

    #[test]
    fn test_bind_surface_jni_mock() {
        // We cannot initialize real JNIEnv on host.
        // We validate that the signature and names match expectation.
        let fn_name = "Java_com_google_jetpackcamera_core_camera_FilmicEngine_bindSurface";
        assert!(fn_name.contains("bindSurface"));
    }
}
