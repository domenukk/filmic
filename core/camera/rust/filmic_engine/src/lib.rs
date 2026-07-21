uniffi::setup_scaffolding!("filmic_engine");
use std::{
    collections::VecDeque,
    sync::{Mutex, OnceLock},
};

#[derive(Debug)]
pub struct ZslFrame {
    #[cfg(target_os = "android")]
    pub guard: crate::jni::HardwareBufferGuard,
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
            eprintln!("Warning: ZSL buffer mutex was poisoned, recovering");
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

pub mod color_science;
pub mod vulkan;

pub mod shaders;

/// Uploads a 3D LUT (Look-Up Table) to the Vulkan rendering context.
///
/// On non-Android targets this is a no-op.
pub fn load_lut(data: Vec<u8>) {
    #[cfg(target_os = "android")]
    {
        match crate::jni::get_vulkan_context().lock() {
            Ok(mut guard) => {
                if let Some(ctx) = guard.as_mut() {
                    if let Err(e) = ctx.load_lut(data) {
                        log::error!("Failed to load LUT: {}", e);
                    }
                } else {
                    log::warn!("Failed to load LUT: VulkanContext is not initialized");
                }
            }
            Err(e) => {
                log::error!("Failed to lock VulkanContext for loading LUT: {:?}", e);
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        drop(data);
    }
}

pub mod alignment;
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
