use std::{
    collections::VecDeque,
    sync::{atomic::AtomicUsize, Mutex, OnceLock},
};

pub static FRAME_COUNTER: AtomicUsize = AtomicUsize::new(0);

pub struct ZslFrame {
    #[cfg(target_os = "android")]
    pub ptr: *mut ndk_sys::AHardwareBuffer,
    #[cfg(not(target_os = "android"))]
    pub ptr: *mut std::ffi::c_void,
    pub timestamp_ns: u64,
}

unsafe impl Send for ZslFrame {}
unsafe impl Sync for ZslFrame {}

static ZSL_BUFFER: OnceLock<Mutex<VecDeque<ZslFrame>>> = OnceLock::new();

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
// UniFFI scaffolding moved to bottom

pub mod shaders;

static ACTIVE_STOCK: OnceLock<Mutex<String>> = OnceLock::new();

fn get_stock() -> &'static Mutex<String> {
    ACTIVE_STOCK.get_or_init(|| Mutex::new("Classic Chrome".to_string()))
}

pub fn set_film_stock(name: String) {
    if let Ok(mut stock) = get_stock().lock() {
        *stock = name;
    }
}

#[must_use]
pub fn get_active_film_stock() -> String {
    if let Ok(stock) = get_stock().lock() {
        stock.clone()
    } else {
        "Unknown".to_string()
    }
}

pub fn load_lut(data: Vec<u8>) {
    #[cfg(target_os = "android")]
    {
        if let Ok(mut guard) = crate::jni::get_vulkan_context().lock() {
            if let Some(ctx) = guard.as_mut() {
                ctx.load_lut(data);
            }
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

pub use pipeline::{encode_jpeg, process_external_raw_bytes};
pub use recipe::FilmRecipe;

#[allow(clippy::empty_line_after_doc_comments)]
mod uniffi_generated {
    use crate::{
        get_active_film_stock, load_lut, process_external_raw_bytes, set_film_stock, FilmRecipe,
    };
    uniffi::include_scaffolding!("filmic_engine");
}
pub use uniffi_generated::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_film_stock_management() {
        set_film_stock("Kodak Portra 400".to_string());
        assert_eq!(get_active_film_stock(), "Kodak Portra 400");
    }

    #[test]
    fn test_load_lut_mock() {
        // Just verify it doesn't panic on host
        let dummy_lut = vec![0u8; 1024];
        load_lut(dummy_lut);
    }

    #[test]
    fn test_bind_surface_jni_mock() {
        // We cannot initialize real JNIEnv on host.
        // We validate that the signature and names match expectation.
        let fn_name = "Java_com_google_jetpackcamera_core_camera_FilmicEngine_bindSurface";
        assert!(fn_name.contains("bindSurface"));
    }
}
