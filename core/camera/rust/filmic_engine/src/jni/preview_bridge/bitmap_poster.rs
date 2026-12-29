//! Zero-copy Android `Bitmap` (`libjnigraphics.so` `AndroidBitmap_lockPixels`) poster and
//! timeline-scrubber BMP extraction entrypoint for `FilmicNativePreviewBridge`.
//!
//! Eliminates intermediate JVM `IntArray(dstW * dstH)` allocations and `Bitmap.getPixels` copies.

use std::{ffi::c_void, sync::OnceLock};

use jni::objects::{JClass, JObject};
use yuv_log::fit_dimensions_within;

use super::helpers::bytes_to_jbyte_array_or_null;
use crate::jni::jni_boundary;

const ANDROID_BITMAP_RESULT_SUCCESS: i32 = 0;
const ANDROID_BITMAP_FORMAT_RGBA_8888: i32 = 1;
const RGBA_BYTES_PER_PIXEL: usize = 4;
const RGB_BYTES_PER_PIXEL: usize = 3;
/// Android Bionic `RTLD_NOW | RTLD_LOCAL` (`<dlfcn.h>` differs between LP64 and LP32).
#[cfg(target_pointer_width = "64")]
const RTLD_NOW_LOCAL: core::ffi::c_int = 0x0002;
#[cfg(not(target_pointer_width = "64"))]
const RTLD_NOW_LOCAL: core::ffi::c_int = 0x0000;

#[repr(C)]
#[derive(Default)]
struct AndroidBitmapInfo {
    width: u32,
    height: u32,
    stride: u32,
    format: i32,
    flags: u32,
}

type GetInfoFn =
    unsafe extern "C" fn(*mut jni::sys::JNIEnv, jni::sys::jobject, *mut AndroidBitmapInfo) -> i32;
type LockPixelsFn =
    unsafe extern "C" fn(*mut jni::sys::JNIEnv, jni::sys::jobject, *mut *mut c_void) -> i32;
type UnlockPixelsFn = unsafe extern "C" fn(*mut jni::sys::JNIEnv, jni::sys::jobject) -> i32;

struct JniGraphicsFns {
    get_info: GetInfoFn,
    lock_pixels: LockPixelsFn,
    unlock_pixels: UnlockPixelsFn,
}

unsafe extern "C" {
    fn dlopen(filename: *const core::ffi::c_char, flags: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const core::ffi::c_char) -> *mut c_void;
}

fn load_jnigraphics() -> Option<&'static JniGraphicsFns> {
    static FNS: OnceLock<Option<JniGraphicsFns>> = OnceLock::new();
    FNS.get_or_init(|| {
        // SAFETY: `libjnigraphics.so` is an NDK system library present on every Android API level.
        let handle = unsafe { dlopen(c"libjnigraphics.so".as_ptr(), RTLD_NOW_LOCAL) };
        if handle.is_null() {
            log::warn!("FilmicNativePreview: dlopen(libjnigraphics.so) returned null");
            return None;
        }
        // SAFETY: Resolving documented NDK `AndroidBitmap_*` C ABI symbols from `libjnigraphics.so`.
        let (p_info, p_lock, p_unlock) = unsafe {
            (
                dlsym(handle, c"AndroidBitmap_getInfo".as_ptr()),
                dlsym(handle, c"AndroidBitmap_lockPixels".as_ptr()),
                dlsym(handle, c"AndroidBitmap_unlockPixels".as_ptr()),
            )
        };
        if p_info.is_null() || p_lock.is_null() || p_unlock.is_null() {
            log::warn!("FilmicNativePreview: missing AndroidBitmap_* symbols in libjnigraphics.so");
            return None;
        }
        // SAFETY: Verified non-null symbols match the exact NDK `<android/bitmap.h>` signatures.
        unsafe {
            Some(JniGraphicsFns {
                get_info: std::mem::transmute::<*mut c_void, GetInfoFn>(p_info),
                lock_pixels: std::mem::transmute::<*mut c_void, LockPixelsFn>(p_lock),
                unlock_pixels: std::mem::transmute::<*mut c_void, UnlockPixelsFn>(p_unlock),
            })
        }
    })
    .as_ref()
}

struct BitmapPixelLock<'a> {
    fns: &'a JniGraphicsFns,
    raw_env: *mut jni::sys::JNIEnv,
    raw_bitmap: jni::sys::jobject,
    pixels: *const u8,
}

impl Drop for BitmapPixelLock<'_> {
    fn drop(&mut self) {
        // SAFETY: `lock_pixels` succeeded for `(raw_env, raw_bitmap)` on this thread.
        let rc = unsafe { (self.fns.unlock_pixels)(self.raw_env, self.raw_bitmap) };
        if rc != ANDROID_BITMAP_RESULT_SUCCESS {
            log::warn!("FilmicNativePreview: AndroidBitmap_unlockPixels returned {rc}");
        }
    }
}

const POSTER_BLACK_GRID_STEPS: usize = 16;
const POSTER_BLACK_THRESHOLD: u8 = 12;
const BMP_FILE_HEADER_BYTES: usize = 14;
const BMP_INFO_HEADER_BYTES: usize = 40;
const BMP_TOTAL_HEADER_BYTES: usize = BMP_FILE_HEADER_BYTES + BMP_INFO_HEADER_BYTES;
const BMP_BITS_PER_PIXEL: u16 = 24;

fn is_rgba8888_strided_effectively_black(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    src_stride: usize,
) -> bool {
    let steps_x = POSTER_BLACK_GRID_STEPS.min(src_w);
    let steps_y = POSTER_BLACK_GRID_STEPS.min(src_h);
    for gy in 0..steps_y {
        let sy = (gy * src_h) / steps_y;
        let row_off = sy * src_stride;
        for gx in 0..steps_x {
            let sx = (gx * src_w) / steps_x;
            let off = row_off + sx * RGBA_BYTES_PER_PIXEL;
            if src[off] > POSTER_BLACK_THRESHOLD
                || src[off + 1] > POSTER_BLACK_THRESHOLD
                || src[off + 2] > POSTER_BLACK_THRESHOLD
            {
                return false;
            }
        }
    }
    true
}

fn downscale_rgba8888_to_bmp_bottom_up(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    src_stride: usize,
    dst_w: usize,
    dst_h: usize,
) -> Vec<u8> {
    let row_bytes = dst_w * RGB_BYTES_PER_PIXEL;
    let padded_row = (row_bytes + 3) & !3;
    let pixel_bytes = padded_row * dst_h;
    let total_bytes = BMP_TOTAL_HEADER_BYTES + pixel_bytes;
    let mut bmp = vec![0_u8; total_bytes];
    bmp[0] = b'B';
    bmp[1] = b'M';
    let file_size_u32 = u32::try_from(total_bytes).unwrap_or(u32::MAX);
    let header_u32 = u32::try_from(BMP_TOTAL_HEADER_BYTES).unwrap_or(54);
    let info_u32 = u32::try_from(BMP_INFO_HEADER_BYTES).unwrap_or(40);
    let w_i32 = i32::try_from(dst_w).unwrap_or(i32::MAX);
    let h_i32 = i32::try_from(dst_h).unwrap_or(i32::MAX);
    let img_u32 = u32::try_from(pixel_bytes).unwrap_or(u32::MAX);
    bmp[2..6].copy_from_slice(&file_size_u32.to_le_bytes());
    bmp[10..14].copy_from_slice(&header_u32.to_le_bytes());
    bmp[14..18].copy_from_slice(&info_u32.to_le_bytes());
    bmp[18..22].copy_from_slice(&w_i32.to_le_bytes());
    bmp[22..26].copy_from_slice(&h_i32.to_le_bytes());
    bmp[26..28].copy_from_slice(&1_u16.to_le_bytes());
    bmp[28..30].copy_from_slice(&BMP_BITS_PER_PIXEL.to_le_bytes());
    bmp[34..38].copy_from_slice(&img_u32.to_le_bytes());

    let src_x_offsets: Vec<usize> = (0..dst_w)
        .map(|dx| ((dx * src_w) / dst_w).min(src_w - 1) * RGBA_BYTES_PER_PIXEL)
        .collect();
    for dy in 0..dst_h {
        let sy = ((dy * src_h) / dst_h).min(src_h - 1);
        let src_row = &src[sy * src_stride..sy * src_stride + src_w * RGBA_BYTES_PER_PIXEL];
        let bmp_row_idx = dst_h - 1 - dy;
        let dst_off = BMP_TOTAL_HEADER_BYTES + bmp_row_idx * padded_row;
        let dst_row = &mut bmp[dst_off..dst_off + row_bytes];
        for (dx, &sx_off) in src_x_offsets.iter().enumerate() {
            let d = dx * RGB_BYTES_PER_PIXEL;
            dst_row[d] = src_row[sx_off + 2];
            dst_row[d + 1] = src_row[sx_off + 1];
            dst_row[d + 2] = src_row[sx_off];
        }
    }
    bmp
}

/// Locks an `android.graphics.Bitmap` (`RGBA_8888`) directly in native memory, downscales to fit
/// `max_edge × max_edge`, and returns a bottom-up BMP `byte[]`. When `reject_if_black == true` and
/// the frame is effectively solid black, returns an empty `byte[0]` (`null` on unsupported format).
#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_extractBitmapPosterBmpNative")]
#[must_use]
pub extern "system" fn java_extract_bitmap_poster_bmp<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    bitmap: JObject<'local>,
    max_edge: jni::sys::jint,
    reject_if_black: jni::sys::jboolean,
) -> jni::sys::jbyteArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        if bitmap.is_null() || max_edge <= 0 {
            return std::ptr::null_mut();
        }
        let Some(fns) = load_jnigraphics() else {
            return std::ptr::null_mut();
        };
        let raw_env = env.get_raw();
        let raw_bitmap = bitmap.as_raw();
        let mut info = AndroidBitmapInfo::default();
        // SAFETY: `raw_env` and `raw_bitmap` are live JNI handles for the current call frame.
        if unsafe { (fns.get_info)(raw_env, raw_bitmap, &raw mut info) }
            != ANDROID_BITMAP_RESULT_SUCCESS
            || info.format != ANDROID_BITMAP_FORMAT_RGBA_8888
            || info.width == 0
            || info.height == 0
        {
            return std::ptr::null_mut();
        }
        let src_w = info.width as usize;
        let src_h = info.height as usize;
        let src_stride = info.stride as usize;
        if src_stride < src_w.saturating_mul(RGBA_BYTES_PER_PIXEL) {
            return std::ptr::null_mut();
        }
        let Some(byte_len) = src_stride.checked_mul(src_h) else {
            return std::ptr::null_mut();
        };
        let mut raw_ptr: *mut c_void = std::ptr::null_mut();
        // SAFETY: Locking valid `RGBA_8888` bitmap; `BitmapPixelLock` guarantees unlock on drop.
        if unsafe { (fns.lock_pixels)(raw_env, raw_bitmap, &raw mut raw_ptr) }
            != ANDROID_BITMAP_RESULT_SUCCESS
            || raw_ptr.is_null()
        {
            return std::ptr::null_mut();
        }
        let lock = BitmapPixelLock {
            fns,
            raw_env,
            raw_bitmap,
            pixels: raw_ptr.cast::<u8>().cast_const(),
        };
        // SAFETY: `lock.pixels` is pinned and readable for `byte_len` bytes until `lock` drops.
        let src_bytes = unsafe { std::slice::from_raw_parts(lock.pixels, byte_len) };
        if reject_if_black != jni::sys::JNI_FALSE
            && is_rgba8888_strided_effectively_black(src_bytes, src_w, src_h, src_stride)
        {
            drop(lock);
            return bytes_to_jbyte_array_or_null(env, &[]);
        }
        let cap = max_edge.cast_unsigned();
        let (fitted_width, fitted_height) =
            fit_dimensions_within(info.width, info.height, cap, cap, 0);
        let dst_w = fitted_width.max(1) as usize;
        let dst_h = fitted_height.max(1) as usize;
        let bmp =
            downscale_rgba8888_to_bmp_bottom_up(src_bytes, src_w, src_h, src_stride, dst_w, dst_h);
        drop(lock);
        bytes_to_jbyte_array_or_null(env, &bmp)
    })
}
