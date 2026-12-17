//! Portable Android + host-JVM (`--features host-jni`) JNI entrypoint for high-resolution
//! off-thread Camera2 `Y`-plane QR code scanning without YUV→RGB conversion or extra copies.

use jni::{
    objects::{JClass, JObject},
    sys::jstring,
};

use super::{jni_boundary, preview_bridge::direct_buffer_slice};
use crate::capture::qr::scan_qr_from_y_plane;

/// Scans a direct `ByteBuffer` holding a Camera2 / YUV `Y`-plane for QR codes directly in Rust
/// (`rqrr`) with zero intermediate copy, returning a compact JSON-encoded
/// [`crate::capture::qr::QrScanDetection`] when found, or `null` otherwise.
#[unsafe(no_mangle)]
pub extern "system" fn Java_co_dmnk_filmic_FilmicNativePreviewBridge_scanQrFromYPlaneDirectNative(
    mut env: jni::EnvUnowned<'_>,
    _class: JClass<'_>,
    y_buffer: JObject<'_>,
    byte_limit: jni::sys::jint,
    width: jni::sys::jint,
    height: jni::sys::jint,
    row_stride: jni::sys::jint,
    pixel_stride: jni::sys::jint,
    rotation_degrees: jni::sys::jint,
    crop_factor: jni::sys::jdouble,
) -> jstring {
    jni_boundary!(env, std::ptr::null_mut(), {
        if y_buffer.is_null()
            || byte_limit <= 0
            || width <= 0
            || height <= 0
            || row_stride <= 0
            || pixel_stride <= 0
        {
            return std::ptr::null_mut();
        }
        // SAFETY: `y_buffer` is a caller-owned direct `ByteBuffer` held exclusively for the
        // duration of this synchronous JNI call (guarded by `qrScanInFlight` in Kotlin).
        let Some(raw_slice) = (unsafe { direct_buffer_slice(env, &y_buffer) }) else {
            return std::ptr::null_mut();
        };
        let limit = (byte_limit.cast_unsigned() as usize).min(raw_slice.len());
        let u8_slice = &raw_slice[..limit];
        let w = width.cast_unsigned();
        let h = height.cast_unsigned();
        let stride = row_stride.cast_unsigned() as usize;
        let px_stride = pixel_stride.cast_unsigned() as usize;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "camera zoom crop factor in [1.0, 32.0] fits cleanly in f32"
        )]
        let crop = if crop_factor.is_finite() && crop_factor > 1.0 {
            crop_factor as f32
        } else {
            1.0
        };
        let Some(detection) =
            scan_qr_from_y_plane(u8_slice, w, h, stride, px_stride, rotation_degrees, crop)
        else {
            return std::ptr::null_mut();
        };
        let json = match serde_json::to_string(&detection) {
            Ok(encoded) => encoded,
            Err(err) => {
                log::warn!("JNI scanQrFromYPlaneDirectNative JSON encode failed: {err}");
                return std::ptr::null_mut();
            }
        };
        match env.new_string(&json) {
            Ok(jstr) => jstr.into_raw(),
            Err(err) => {
                log::warn!("JNI scanQrFromYPlaneDirectNative new_string failed: {err}");
                std::ptr::null_mut()
            }
        }
    })
}
