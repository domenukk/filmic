//! Safe Android NDK logcat writer (`__android_log_write`) eliminating `printf` format-string UB
//! and preserving messages containing `%` format tokens or interior NUL bytes.

use std::ffi::{CStr, CString};

/// Default Android logcat tag for the Rust camera and Vulkan engine.
pub const DEFAULT_ANDROID_LOG_TAG: &CStr = c"RustFilmic";

/// Replacement byte substituted for any interior `0x00` byte so log messages are never dropped.
const INTERIOR_NUL_REPLACEMENT: u8 = b'?';

/// Converts an arbitrary Rust `&str` into a valid [`CString`] without panicking or dropping
/// messages that contain `%` format specifiers or interior NUL (`\0`) bytes.
#[must_use]
pub fn sanitize_android_log_cstring(msg: &str) -> CString {
    if let Ok(clean) = CString::new(msg) {
        return clean;
    }
    let mut bytes = Vec::with_capacity(msg.len());
    for &b in msg.as_bytes() {
        bytes.push(if b == 0 { INTERIOR_NUL_REPLACEMENT } else { b });
    }
    CString::new(bytes).unwrap_or_else(|_| c"<sanitized log message>".to_owned())
}

/// Writes `msg` literally to Android logcat under `tag` via `ndk_sys::__android_log_write`
/// (never interpreting `%` sequences as `printf` format specifiers).
#[cfg(target_os = "android")]
pub fn write_android_log_tagged(priority: ndk_sys::android_LogPriority, tag: &CStr, msg: &str) {
    let c_msg = sanitize_android_log_cstring(msg);
    // SAFETY: Both `tag` and `c_msg` are valid NUL-terminated C strings, and `__android_log_write`
    // writes `c_msg` as literal text rather than parsing printf format specifiers.
    unsafe {
        ndk_sys::__android_log_write(priority.0.cast_signed(), tag.as_ptr(), c_msg.as_ptr());
    }
}

/// Writes `msg` literally to Android logcat under [`DEFAULT_ANDROID_LOG_TAG`].
#[cfg(target_os = "android")]
pub fn write_android_log(priority: ndk_sys::android_LogPriority, msg: &str) {
    write_android_log_tagged(priority, DEFAULT_ANDROID_LOG_TAG, msg);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_cstring_preserves_percent_tokens_and_replaces_interior_nuls() {
        let with_percent = sanitize_android_log_cstring("100% GPU load: %s %n %x");
        assert_eq!(with_percent.to_str().unwrap(), "100% GPU load: %s %n %x");

        let with_interior_nul = sanitize_android_log_cstring("shader\0error\0tail");
        assert_eq!(with_interior_nul.to_str().unwrap(), "shader?error?tail");
    }
}
