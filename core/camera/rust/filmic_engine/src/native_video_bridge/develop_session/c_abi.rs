//! Unwind-safe, pointer-validated C ABI entrypoints for [`super::VideoDevelopSession`] (`S7`,
//! `S7b`, `S63.2`).

#[cfg(not(target_os = "android"))]
use super::{EMPTY_JSON_OBJECT, NegativeTransfer, P010FramePlanes, VideoDevelopSession};
#[cfg(not(target_os = "android"))]
use crate::{
    native_video_bridge::c_abi::ffi_catch_unwind, video_pipeline::fill_log_display_cube_rgba,
};

/// Maximum legal byte length (`isize::MAX`) for `std::slice::from_raw_parts[_mut]`.
pub(in crate::native_video_bridge) const MAX_RAW_SLICE_BYTES: usize = isize::MAX as usize;

/// Returns `true` when `[a_addr, a_addr + a_bytes)` and `[b_addr, b_addr + b_bytes)` overlap.
#[cfg(not(target_os = "android"))]
#[inline]
#[must_use]
pub(in crate::native_video_bridge) fn byte_ranges_overlap(
    a_addr: usize,
    a_bytes: usize,
    b_addr: usize,
    b_bytes: usize,
) -> bool {
    a_bytes > 0
        && b_bytes > 0
        && a_addr < b_addr.saturating_add(b_bytes)
        && b_addr < a_addr.saturating_add(a_bytes)
}

/// Validates pointer non-nullness, alignment for `T`, and total byte size `<= isize::MAX`,
/// returning `&[]` for `len == 0` without passing an untrusted pointer to `from_raw_parts`.
///
/// # Safety
/// When `len > 0` and checks succeed, caller guarantees `ptr` points to `len` readable `T` values.
#[cfg(not(target_os = "android"))]
pub(in crate::native_video_bridge) unsafe fn checked_slice<'a, T>(
    ptr: *const T,
    len: usize,
) -> Option<&'a [T]> {
    if ptr.is_null() || !ptr.is_aligned() || len.checked_mul(size_of::<T>())? > MAX_RAW_SLICE_BYTES
    {
        return None;
    }
    if len == 0 {
        return Some(&[]);
    }
    // SAFETY: `ptr` is non-null, aligned for `T`, `len * size_of::<T>() <= isize::MAX`, and caller
    // guarantees `len` initialized readable elements of `T`.
    Some(unsafe { std::slice::from_raw_parts(ptr, len) })
}

/// Mutable counterpart to [`checked_slice`].
///
/// # Safety
/// When `len > 0` and checks succeed, caller guarantees exclusive access to `len` `T` values.
#[cfg(not(target_os = "android"))]
pub(in crate::native_video_bridge) unsafe fn checked_slice_mut<'a, T>(
    ptr: *mut T,
    len: usize,
) -> Option<&'a mut [T]> {
    if ptr.is_null() || !ptr.is_aligned() || len.checked_mul(size_of::<T>())? > MAX_RAW_SLICE_BYTES
    {
        return None;
    }
    if len == 0 {
        return Some(&mut []);
    }
    // SAFETY: `ptr` is non-null, aligned for `T`, `len * size_of::<T>() <= isize::MAX`, and caller
    // guarantees exclusive read/write access to `len` initialized elements of `T`.
    Some(unsafe { std::slice::from_raw_parts_mut(ptr, len) })
}

/// Reads a UTF-8 string from a (pointer, length) pair; null, zero-length, or oversized yields `None`.
///
/// # Safety
/// `ptr` must be valid for reads of `len` bytes when non-null and `len > 0`.
#[cfg(not(target_os = "android"))]
unsafe fn str_arg<'a>(ptr: *const u8, len: usize) -> Option<&'a str> {
    if ptr.is_null() || len == 0 {
        return None;
    }
    // SAFETY: Caller guarantees `ptr` is valid for reads of `len` bytes; `checked_slice` enforces
    // non-nullness and `len <= isize::MAX`.
    let bytes = unsafe { checked_slice(ptr, len) }?;
    match std::str::from_utf8(bytes) {
        Ok(s) => Some(s),
        Err(err) => {
            log::warn!("Invalid UTF-8 in video develop string argument: {err}");
            None
        }
    }
}

/// Starts a development session. Returns null on invalid arguments (bad dimensions,
/// recipe JSON, stock name, or transfer code); see `log` output for the reason.
///
/// `transfer`: `0` SDR, `1` `ACEScct`, `2` HLG10, `3` Log BT.2020.
///
/// # Safety
/// `recipe_json` must be valid for reads of `recipe_len` bytes, and `stock_name` for reads
/// of `stock_len` bytes (or be null). The returned pointer must be released exactly once with
/// [`filmic_video_develop_end`].
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_video_develop_begin(
    recipe_json: *const u8,
    recipe_len: usize,
    stock_name: *const u8,
    stock_len: usize,
    transfer: u32,
    width: u32,
    height: u32,
) -> *mut VideoDevelopSession {
    ffi_catch_unwind("filmic_video_develop_begin", std::ptr::null_mut(), || {
        // SAFETY: Caller guarantees the (pointer, length) pairs are valid.
        let recipe = unsafe { str_arg(recipe_json, recipe_len) }.unwrap_or(EMPTY_JSON_OBJECT);
        // SAFETY: As above.
        let stock = unsafe { str_arg(stock_name, stock_len) };
        let Some(transfer) = NegativeTransfer::from_code(transfer) else {
            log::warn!("filmic_video_develop_begin: unknown transfer code {transfer}");
            return std::ptr::null_mut();
        };
        match VideoDevelopSession::from_recipe_json(recipe, stock, transfer, width, height) {
            Ok(session) => Box::into_raw(Box::new(session)),
            Err(err) => {
                log::warn!("filmic_video_develop_begin: {err}");
                std::ptr::null_mut()
            }
        }
    })
}

/// Grades one `BGRA8` frame. Returns `false` on error (see
/// [`filmic_video_develop_last_error`]).
///
/// # Safety
/// `session` must come from [`filmic_video_develop_begin`] and not be used concurrently;
/// `src` must be valid for reads of `src_len` bytes and `dst` valid and non-overlapping for writes
/// of `dst_len` bytes.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_video_develop_bgra(
    session: *mut VideoDevelopSession,
    src: *const u8,
    src_len: usize,
    src_stride: usize,
    dst: *mut u8,
    dst_len: usize,
    dst_stride: usize,
    frame_index: u64,
) -> bool {
    ffi_catch_unwind("filmic_video_develop_bgra", false, || {
        if session.is_null()
            || !session.is_aligned()
            || byte_ranges_overlap(src.addr(), src_len, dst.addr(), dst_len)
        {
            return false;
        }
        // SAFETY: `src` and `dst` are validated for non-null, `<= isize::MAX`, and non-overlap.
        let (Some(src), Some(dst)) =
            (unsafe { (checked_slice(src, src_len), checked_slice_mut(dst, dst_len)) })
        else {
            return false;
        };
        // SAFETY: `session` is non-null and aligned; caller guarantees exclusive access to a live session.
        let session = unsafe { &mut *session };
        session
            .develop_bgra(src, src_stride, dst, dst_stride, frame_index)
            .is_ok()
    })
}

/// Grades one `P010` frame (Log negatives). Returns `false` on error (see
/// [`filmic_video_develop_last_error`]).
///
/// # Safety
/// `session` must come from [`filmic_video_develop_begin`] and not be used concurrently;
/// `y`/`uv` must be valid for reads of `y_len`/`uv_len` bytes and `dst` valid and non-overlapping
/// for writes of `dst_len` bytes.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_video_develop_p010(
    session: *mut VideoDevelopSession,
    y: *const u8,
    y_len: usize,
    y_stride: usize,
    uv: *const u8,
    uv_len: usize,
    uv_stride: usize,
    dst: *mut u8,
    dst_len: usize,
    dst_stride: usize,
    frame_index: u64,
) -> bool {
    ffi_catch_unwind("filmic_video_develop_p010", false, || {
        if session.is_null()
            || !session.is_aligned()
            || byte_ranges_overlap(y.addr(), y_len, dst.addr(), dst_len)
            || byte_ranges_overlap(uv.addr(), uv_len, dst.addr(), dst_len)
        {
            return false;
        }
        // SAFETY: Plane pointers are validated for non-null, `<= isize::MAX`, and non-overlap with `dst`.
        let (Some(y), Some(uv), Some(dst)) = (unsafe {
            (
                checked_slice(y, y_len),
                checked_slice(uv, uv_len),
                checked_slice_mut(dst, dst_len),
            )
        }) else {
            return false;
        };
        // SAFETY: `session` is non-null and aligned; caller guarantees exclusive access to a live session.
        let session = unsafe { &mut *session };
        let planes = P010FramePlanes {
            y,
            y_stride,
            uv,
            uv_stride,
        };
        session
            .develop_p010(&planes, dst, dst_stride, frame_index)
            .is_ok()
    })
}

/// Copies the last error message (UTF-8, not NUL-terminated) into `out` and returns the
/// number of bytes written.
///
/// # Safety
/// `session` must come from [`filmic_video_develop_begin`]; `out` must be valid for writes
/// of `out_cap` bytes.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_video_develop_last_error(
    session: *const VideoDevelopSession,
    out: *mut u8,
    out_cap: usize,
) -> usize {
    ffi_catch_unwind("filmic_video_develop_last_error", 0, || {
        if session.is_null() || !session.is_aligned() || out.is_null() || out_cap == 0 {
            return 0;
        }
        // SAFETY: `out` is validated non-null and bounded by `isize::MAX`; caller guarantees writability.
        let Some(out) = (unsafe { checked_slice_mut(out, out_cap) }) else {
            return 0;
        };
        // SAFETY: `session` is non-null and aligned; caller guarantees a live session.
        let session = unsafe { &*session };
        let msg = session.last_error().as_bytes();
        let n = msg.len().min(out_cap);
        out[..n].copy_from_slice(&msg[..n]);
        n
    })
}

/// Releases a session created by [`filmic_video_develop_begin`]. Null or misaligned pointers are ignored.
///
/// # Safety
/// `session` must be null or come from [`filmic_video_develop_begin`] and not be used afterwards.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_video_develop_end(session: *mut VideoDevelopSession) {
    ffi_catch_unwind("filmic_video_develop_end", (), || {
        if session.is_null() {
            return;
        }
        if !session.is_aligned() {
            log::error!("filmic_video_develop_end: rejected misaligned session pointer");
            return;
        }
        // SAFETY: Caller guarantees the aligned pointer came from `Box::into_raw` and is released once.
        drop(unsafe { Box::from_raw(session) });
    });
}

/// Fills `out_rgba` with the `edge³` Log → display cube of a Log `transfer` (the
/// [`filmic_video_develop_begin`] codes `1`–`3`): `RGBA` floats in 3D color-cube layout mapping
/// Log `R'G'B'` to the sRGB negative that development grades, so native live previews of Log
/// frames match the developed clip. Returns `false` for SDR or an unknown transfer, an unsupported
/// edge, or a buffer that is not `edge³ × 4` floats.
///
/// # Safety
/// `out_rgba` must be properly aligned and valid for writes of `out_len` `f32`s.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_build_log_display_cube(
    transfer: u32,
    edge: u32,
    out_rgba: *mut f32,
    out_len: usize,
) -> bool {
    ffi_catch_unwind("filmic_build_log_display_cube", false, || {
        let Some(kind) = NegativeTransfer::from_code(transfer).and_then(NegativeTransfer::log_kind)
        else {
            log::warn!("filmic_build_log_display_cube: transfer {transfer} has no Log curve");
            return false;
        };
        let Ok(edge) = usize::try_from(edge) else {
            log::warn!("filmic_build_log_display_cube: edge {edge} does not fit usize");
            return false;
        };
        if out_len == 0 {
            return false;
        }
        // SAFETY: `checked_slice_mut` verifies non-null, `f32` alignment, and `out_len * 4 <= isize::MAX`;
        // caller guarantees `out_rgba` is writable for `out_len` floats.
        let Some(out) = (unsafe { checked_slice_mut(out_rgba, out_len) }) else {
            return false;
        };
        match fill_log_display_cube_rgba(kind, edge, out) {
            Ok(()) => true,
            Err(err) => {
                log::warn!("filmic_build_log_display_cube: {err}");
                false
            }
        }
    })
}
