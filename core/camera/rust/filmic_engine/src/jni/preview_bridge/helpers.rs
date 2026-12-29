//! Shared zero-copy JNI buffer/array/string helpers for `FilmicNativePreviewBridge`.

use jni::objects::JObject;

const MAX_JNI_BUFFER_BYTES: usize = isize::MAX as usize;
const MAX_JNI_RGB_POOL_BYTES: usize = 16 * 1024 * 1024;

static JNI_RGB_POOL: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

/// Reads a direct `ByteBuffer`'s backing memory as a byte slice.
///
/// # Safety
/// The returned slice borrows the Java buffer's memory; the caller must not use it after the
/// buffer (or its owning `android.media.Image`) is released.
pub(in crate::jni) unsafe fn direct_buffer_slice<'a>(
    env: &mut jni::Env<'_>,
    buffer: &JObject<'_>,
) -> Option<&'a [u8]> {
    let (addr, len) = direct_buffer_raw_mut(env, buffer)?;
    // SAFETY: `addr` is non-null, `len` is in `1..=isize::MAX`, and both belong to a live direct
    // ByteBuffer held open by the caller for the duration of this JNI call.
    Some(unsafe { std::slice::from_raw_parts(addr, len) })
}

pub(in crate::jni) fn direct_buffer_raw_mut(
    env: &jni::Env<'_>,
    buffer: &JObject<'_>,
) -> Option<(*mut u8, usize)> {
    if buffer.is_null() {
        return None;
    }
    let Ok(byte_buffer) = env.as_cast::<jni::objects::JByteBuffer<'_>>(buffer) else {
        return None;
    };
    let Ok(addr) = env.get_direct_buffer_address(&byte_buffer) else {
        return None;
    };
    let Ok(len) = env.get_direct_buffer_capacity(&byte_buffer) else {
        return None;
    };
    if addr.is_null() || len == 0 || len > MAX_JNI_BUFFER_BYTES {
        return None;
    }
    Some((addr, len))
}

pub(in crate::jni) fn write_u8_slice_to_jbyte_array(
    env: &jni::Env<'_>,
    dst: &jni::objects::JByteArray<'_>,
    bytes: &[u8],
) -> bool {
    let signed: &[i8] = bytemuck::cast_slice(bytes);
    dst.set_region(env, 0, signed).is_ok()
}

pub(in crate::jni) fn bytes_to_jbyte_array_or_null(
    env: &mut jni::Env<'_>,
    bytes: &[u8],
) -> jni::sys::jbyteArray {
    match env.byte_array_from_slice(bytes) {
        Ok(arr) => arr.into_raw(),
        Err(err) => {
            log::warn!("FilmicNativePreview: byte_array_from_slice failed: {err}");
            std::ptr::null_mut()
        }
    }
}

pub(super) fn i32_slice_to_jint_array_or_null(
    env: &mut jni::Env<'_>,
    ints: &[i32],
) -> jni::sys::jintArray {
    let Ok(arr) = env.new_int_array(ints.len()) else {
        return std::ptr::null_mut();
    };
    if let Err(err) = arr.set_region(env, 0, ints) {
        log::warn!("FilmicNativePreview: JIntArray::set_region failed: {err}");
        return std::ptr::null_mut();
    }
    arr.into_raw()
}

fn return_rgb_pool_buf(buf: Vec<u8>) {
    if buf.capacity() > MAX_JNI_RGB_POOL_BYTES {
        return;
    }
    let mut guard = JNI_RGB_POOL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if guard.capacity() < buf.capacity() {
        *guard = buf;
    }
}

pub(in crate::jni) fn with_pooled_rgb_jbyte_array<R>(
    env: &jni::Env<'_>,
    src: &jni::objects::JByteArray<'_>,
    f: impl FnOnce(&mut [u8]) -> R,
) -> Option<R> {
    if src.is_null() {
        return None;
    }
    let len = match src.len(env) {
        Ok(l) => l,
        Err(err) => {
            log::warn!("FilmicNativePreview: failed to get JByteArray length: {err}");
            return None;
        }
    };
    let mut buf = std::mem::take(
        &mut *JNI_RGB_POOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    buf.resize(len, 0);
    let signed: &mut [i8] = bytemuck::cast_slice_mut(&mut buf[..len]);
    if let Err(err) = src.get_region(env, 0, signed) {
        log::warn!("FilmicNativePreview: JByteArray::get_region failed: {err}");
        return_rgb_pool_buf(buf);
        return None;
    }
    let out = f(&mut buf);
    return_rgb_pool_buf(buf);
    Some(out)
}

pub(super) fn mutate_rgb_jbyte_array_in_place(
    env: &jni::Env<'_>,
    rgb_bytes: &jni::objects::JByteArray<'_>,
    width: jni::sys::jint,
    height: jni::sys::jint,
    mutate: impl FnOnce(&mut [u8], u32, u32) -> bool,
) -> jni::sys::jboolean {
    if rgb_bytes.is_null() || width <= 0 || height <= 0 {
        return jni::sys::JNI_FALSE;
    }
    let ok = with_pooled_rgb_jbyte_array(env, rgb_bytes, |vec| {
        mutate(vec, width.cast_unsigned(), height.cast_unsigned())
            && write_u8_slice_to_jbyte_array(env, rgb_bytes, vec)
    })
    .unwrap_or(false);
    if ok {
        jni::sys::JNI_TRUE
    } else {
        jni::sys::JNI_FALSE
    }
}

/// Maps the JNI `is10BitLog` flag onto the encoder's sample format.
pub(in crate::jni) fn jni_yuv_sample_format(
    is_10bit_log: jni::sys::jboolean,
) -> crate::native_video_bridge::YuvSampleFormat {
    crate::native_video_bridge::YuvSampleFormat::from_is_10bit_log(
        is_10bit_log != jni::sys::JNI_FALSE,
    )
}

/// Byte capacity of one contiguous semi-planar frame, capped at the caller's `expected_bytes`.
pub(in crate::jni) fn yuv_frame_capacity(
    format: crate::native_video_bridge::YuvSampleFormat,
    dst_width: jni::sys::jint,
    dst_height: jni::sys::jint,
    expected_bytes: usize,
) -> usize {
    format
        .semi_planar_frame_bytes(
            dst_width.cast_unsigned() as usize,
            dst_height.cast_unsigned() as usize,
        )
        .min(expected_bytes)
}

pub(in crate::jni) fn jstring_to_rust(
    env: &mut jni::Env<'_>,
    s: &jni::objects::JString<'_>,
) -> String {
    if s.is_null() {
        return String::new();
    }
    match s.try_to_string(env) {
        Ok(text) => text,
        Err(err) => {
            log::warn!("FilmicNativePreview: failed to read JString: {err}");
            String::new()
        }
    }
}
