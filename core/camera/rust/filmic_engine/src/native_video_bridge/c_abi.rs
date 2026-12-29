//! sRGB `.cube` 3D LUT export and unwind-safe C-ABI entrypoints for iOS/macOS Swift (`S7`, `S7b`,
//! `S16.3`, `S20.12`, `S63.2`).

use std::{any::Any, panic};

use super::{MAX_CUBE_DIM, MIN_CUBE_DIM};
#[cfg(not(target_os = "android"))]
use super::{
    NativeVideoGradeParams,
    develop_session::{MAX_RAW_SLICE_BYTES, byte_ranges_overlap, checked_slice, checked_slice_mut},
    fill_synthetic_scene_rgb, grade_rgb_frame_in_place, grade_rgb_frame_with_recipe_in_place,
    unpack_rgba_bytes_to_rgb,
};
#[cfg(not(target_os = "android"))]
use crate::constants::RGB_CHANNELS;
#[cfg(not(target_os = "android"))]
use crate::recipe::sanitize_recipe;
use crate::{
    color_science::aces_cct::{
        LutExportConfig, LutHeaderProfile, LutInputSpace, export_recipe_cube_lut,
    },
    presets::FilmStockId,
    recipe::FilmRecipe,
};

const DEFAULT_SRGB_LUT_TITLE: &str = "Filmic Recipe";
#[cfg(not(target_os = "android"))]
const SYNTHETIC_MP4_HEADER_FIELDS: usize = 5;
#[cfg(not(target_os = "android"))]
const FORMAT_TUPLE_WORDS: usize = 3;
#[cfg(not(target_os = "android"))]
const FALLBACK_PHYSICAL_FOCAL_MM: f64 = 0.0;
#[cfg(not(target_os = "android"))]
const EMPTY_JSON_OBJECT: &str = "{}";
#[cfg(not(target_os = "android"))]
const NONE_LOG_SOURCE: &str = "none";
const NON_STRING_PANIC_MSG: &str = "non-string panic payload";

/// Extracts a readable summary from a caught `catch_unwind` panic payload.
#[must_use]
pub(crate) fn panic_payload_message(payload: &(dyn Any + Send)) -> &str {
    if let Some(msg) = payload.downcast_ref::<&'static str>() {
        msg
    } else if let Some(msg) = payload.downcast_ref::<String>() {
        msg.as_str()
    } else {
        NON_STRING_PANIC_MSG
    }
}

/// Executes `f` behind a `catch_unwind` firewall so no Rust panic can ever unwind across an
/// `extern "C"` or FFI boundary (immediate UB / abort), logging caught panics and returning `fallback`.
pub fn ffi_catch_unwind<T, F: FnOnce() -> T>(fn_name: &'static str, fallback: T, f: F) -> T {
    match panic::catch_unwind(panic::AssertUnwindSafe(f)) {
        Ok(value) => value,
        Err(payload) => {
            log::error!(
                "Caught panic at FFI boundary `{fn_name}`: {}",
                panic_payload_message(payload.as_ref())
            );
            fallback
        }
    }
}

#[cfg(not(target_os = "android"))]
#[inline]
fn checked_rgb8_len(width: u32, height: u32) -> Option<usize> {
    (width > 0 && height > 0)
        .then_some(width as usize)?
        .checked_mul(height as usize)?
        .checked_mul(RGB_CHANNELS)
        .filter(|&bytes| bytes <= MAX_RAW_SLICE_BYTES)
}

#[cfg(not(target_os = "android"))]
unsafe fn slice_rgb8_or_none<'a>(
    ptr: *const u8,
    len: usize,
    width: u32,
    height: u32,
) -> Option<&'a [u8]> {
    let required = checked_rgb8_len(width, height).filter(|&req| len >= req)?;
    // SAFETY: Caller guarantees `ptr` is readable for `len >= required` bytes.
    unsafe { checked_slice(ptr, required) }
}

#[cfg(not(target_os = "android"))]
unsafe fn slice_rgb8_mut_or_none<'a>(
    ptr: *mut u8,
    len: usize,
    width: u32,
    height: u32,
) -> Option<&'a mut [u8]> {
    let required = checked_rgb8_len(width, height).filter(|&req| len >= req)?;
    // SAFETY: Caller guarantees `ptr` is exclusively valid for `len >= required` bytes.
    unsafe { checked_slice_mut(ptr, required) }
}

#[cfg(not(target_os = "android"))]
unsafe fn non_empty_in_out_slices<'a>(
    src_ptr: *const u8,
    src_len: usize,
    dst_ptr: *mut u8,
    dst_len: usize,
) -> Option<(&'a [u8], &'a mut [u8])> {
    if src_ptr.is_null()
        || dst_ptr.is_null()
        || src_len == 0
        || dst_len == 0
        || src_len > MAX_RAW_SLICE_BYTES
        || dst_len > MAX_RAW_SLICE_BYTES
        || byte_ranges_overlap(src_ptr.addr(), src_len, dst_ptr.addr(), dst_len)
    {
        return None;
    }
    // SAFETY: Both pointers are non-null, `u8`-aligned, bounded by `isize::MAX`, non-overlapping,
    // and valid for their respective lengths by caller contract.
    Some(unsafe {
        (
            std::slice::from_raw_parts(src_ptr, src_len),
            std::slice::from_raw_parts_mut(dst_ptr, dst_len),
        )
    })
}

#[cfg(not(target_os = "android"))]
unsafe fn c_utf8_str_or(ptr: *const u8, len: usize, default: &str) -> &str {
    if ptr.is_null() || len == 0 {
        return default;
    }
    // SAFETY: Caller guarantees `ptr` is valid for reads of `len` bytes.
    let Some(bytes) = (unsafe { checked_slice(ptr, len) }) else {
        return default;
    };
    std::str::from_utf8(bytes).unwrap_or(default)
}

#[cfg(not(target_os = "android"))]
unsafe fn copy_bytes_to_c_buffer(bytes: &[u8], out_ptr: *mut u8, out_cap: usize) -> usize {
    if out_ptr.is_null() || bytes.is_empty() || out_cap < bytes.len() {
        return 0;
    }
    // SAFETY: `out_ptr` is non-null, `bytes` is a freshly allocated Rust buffer disjoint from
    // `out_ptr`, and caller guarantees `out_ptr` is writable for `out_cap >= bytes.len()` bytes.
    let Some(dst) = (unsafe { checked_slice_mut(out_ptr, bytes.len()) }) else {
        return 0;
    };
    dst.copy_from_slice(bytes);
    bytes.len()
}

/// Evaluates `recipe` (and optional `stock_id`) through the unified unquantized 32-bit `f32`
/// point-wise color-science pipeline on an `N×N×N` sRGB identity lattice and formats a
/// standards-compliant 3D `.cube` LUT string (zero 8-bit quantization, all spatial effects
/// stripped).
#[must_use]
pub fn export_srgb_recipe_cube_lut(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dimension: u32,
) -> String {
    let dim = dimension.clamp(MIN_CUBE_DIM, MAX_CUBE_DIM) as usize;
    let trimmed = recipe.name.trim();
    let title_base = if trimmed.is_empty() {
        DEFAULT_SRGB_LUT_TITLE
    } else {
        trimmed
    };
    let safe_title: String = title_base
        .chars()
        .filter(|&c| c != '"' && c != '\n' && c != '\r')
        .collect();
    let config = LutExportConfig {
        input_space: LutInputSpace::Srgb,
        output_space: recipe.color_space,
        dimension: dim,
        title: format!("{safe_title} {dim}x{dim}x{dim}"),
        header_profile: LutHeaderProfile::Standard,
        sdr_headroom_stops: None,
    };
    match export_recipe_cube_lut(recipe, stock_id, &config) {
        Ok(cube) => cube,
        Err(err) => {
            log::error!("export_srgb_recipe_cube_lut failed (dim={dim}): {err}");
            String::new()
        }
    }
}

/// Unpacks 4-byte `RGBA8` pixels into 3-byte `RGB8` pixels in Rust.
///
/// # Safety
/// `rgba_ptr` must be valid for reads of `rgba_len` bytes, and `out_rgb_ptr` must be valid and
/// non-overlapping for writes of `out_rgb_len` bytes.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_unpack_rgba_to_rgb(
    rgba_ptr: *const u8,
    rgba_len: usize,
    out_rgb_ptr: *mut u8,
    out_rgb_len: usize,
) -> bool {
    ffi_catch_unwind("filmic_unpack_rgba_to_rgb", false, || {
        // SAFETY: Caller guarantees `rgba_ptr` and `out_rgb_ptr` are valid and non-overlapping.
        let Some((rgba, out_rgb)) =
            (unsafe { non_empty_in_out_slices(rgba_ptr, rgba_len, out_rgb_ptr, out_rgb_len) })
        else {
            return false;
        };
        unpack_rgba_bytes_to_rgb(rgba, out_rgb)
    })
}

/// Fills `out_rgb_ptr` (`width * height * 3`) with a synthetic gradient scene in Rust.
///
/// # Safety
/// `out_rgb_ptr` must be valid for writes of `out_rgb_len` bytes.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_fill_synthetic_scene_rgb(
    out_rgb_ptr: *mut u8,
    out_rgb_len: usize,
    width: u32,
    height: u32,
) -> bool {
    ffi_catch_unwind("filmic_fill_synthetic_scene_rgb", false, || {
        // SAFETY: Caller guarantees `out_rgb_ptr` is valid for writes of `out_rgb_len` bytes.
        let Some(out_rgb) =
            (unsafe { slice_rgb8_mut_or_none(out_rgb_ptr, out_rgb_len, width, height) })
        else {
            return false;
        };
        fill_synthetic_scene_rgb(out_rgb, width, height)
    })
}

/// Encodes an `RGB8` buffer (`width * height * 3`) into a 24-bit uncompressed top-down BMP
/// inside `out_bmp_ptr` (up to `out_bmp_cap` bytes), returning the number of BMP bytes written
/// (or `0` on failure).
///
/// # Safety
/// `rgb_ptr` must be valid for reads of `rgb_len` bytes, and `out_bmp_ptr` must be valid for
/// writes of `out_bmp_cap` bytes.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_encode_rgb_to_bmp(
    rgb_ptr: *const u8,
    rgb_len: usize,
    width: u32,
    height: u32,
    out_bmp_ptr: *mut u8,
    out_bmp_cap: usize,
) -> usize {
    ffi_catch_unwind("filmic_encode_rgb_to_bmp", 0, || {
        if out_bmp_ptr.is_null() || out_bmp_cap == 0 {
            return 0;
        }
        // SAFETY: Caller guarantees `rgb_ptr` is valid for `rgb_len` bytes.
        let Some(rgb) = (unsafe { slice_rgb8_or_none(rgb_ptr, rgb_len, width, height) }) else {
            return 0;
        };
        let bmp = crate::scopes::encode_rgb_to_bmp(rgb, width, height);
        // SAFETY: Caller guarantees `out_bmp_ptr` is valid for writes of `out_bmp_cap` bytes.
        unsafe { copy_bytes_to_c_buffer(&bmp, out_bmp_ptr, out_bmp_cap) }
    })
}

/// Converts a 32-bit `BGRA8888` camera buffer into a cropped, scaled, rotated, and optionally
/// mirrored `RGB8` buffer in a single `rayon`-parallel pass, and publishes it to the Rust
/// preview pool. When `dst_rgb_ptr` is null, writes directly into a pooled Rust preview buffer
/// without any intermediate copy.
///
/// # Safety
/// `src_ptr` must be valid for reads of `src_len` bytes, and if `dst_rgb_ptr` is non-null it
/// must be valid and non-overlapping for writes of `dst_rgb_len` bytes.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_bgra_to_rgb_and_publish(
    src_ptr: *const u8,
    src_len: usize,
    src_width: u32,
    src_height: u32,
    src_row_stride: usize,
    dst_rgb_ptr: *mut u8,
    dst_rgb_len: usize,
    target_width: u32,
    target_height: u32,
    sensor_orientation_degrees: i32,
    mirror_horizontal: bool,
    crop_factor: f64,
) -> bool {
    ffi_catch_unwind("filmic_bgra_to_rgb_and_publish", false, || {
        let params = crate::yuv_preview::YuvToRgbParams {
            src_width,
            src_height,
            target_width,
            target_height,
            sensor_orientation_degrees,
            mirror_horizontal,
            crop_factor,
        };
        let Some(required) = checked_rgb8_len(target_width, target_height) else {
            return false;
        };
        if dst_rgb_ptr.is_null() {
            if src_len == 0 {
                return false;
            }
            // SAFETY: Caller guarantees `src_ptr` is valid for reads of `src_len` bytes.
            let Some(src_bgra) = (unsafe { checked_slice(src_ptr, src_len) }) else {
                return false;
            };
            if !crate::yuv_preview::can_convert_bgra_to_rgb(
                src_bgra.len(),
                src_row_stride,
                &params,
                required,
            ) {
                return false;
            }
            let mut converted_ok = false;
            let published = crate::preview_buffer::update_native_preview_with(
                target_width,
                target_height,
                |dst| {
                    converted_ok = crate::yuv_preview::bgra_to_rgb_into(
                        src_bgra,
                        src_row_stride,
                        &params,
                        dst,
                    );
                },
            );
            return published && converted_ok;
        }
        if dst_rgb_len < required {
            return false;
        }
        // SAFETY: Caller guarantees `src_ptr` and `dst_rgb_ptr` are valid and non-overlapping.
        let Some((src_bgra, dst_rgb)) =
            (unsafe { non_empty_in_out_slices(src_ptr, src_len, dst_rgb_ptr, dst_rgb_len) })
        else {
            return false;
        };
        if !crate::yuv_preview::bgra_to_rgb_into(src_bgra, src_row_stride, &params, dst_rgb) {
            return false;
        }
        crate::preview_buffer::update_native_preview_rgb(
            &dst_rgb[..required],
            target_width,
            target_height,
        );
        true
    })
}

/// Center-crops (`crop_factor`) and bilinearly scales a 32-bit `BGRA8888` pixel buffer into
/// `dst_ptr` in parallel across rows in Rust.
///
/// # Safety
/// `src_ptr` must be valid for reads of `src_len` bytes, and `dst_ptr` must be valid and
/// non-overlapping for writes of `dst_len` bytes.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_crop_scale_bgra(
    src_ptr: *const u8,
    src_len: usize,
    src_width: u32,
    src_height: u32,
    src_row_stride: usize,
    dst_ptr: *mut u8,
    dst_len: usize,
    dst_width: u32,
    dst_height: u32,
    dst_row_stride: usize,
    crop_factor: f64,
) -> bool {
    ffi_catch_unwind("filmic_crop_scale_bgra", false, || {
        // SAFETY: Caller guarantees `src_ptr` and `dst_ptr` are valid and non-overlapping.
        let Some((src_bgra, dst_bgra)) =
            (unsafe { non_empty_in_out_slices(src_ptr, src_len, dst_ptr, dst_len) })
        else {
            return false;
        };
        crate::yuv_preview::crop_scale_bgra_into(
            &crate::yuv_preview::BgraPlane {
                data: src_bgra,
                width: src_width,
                height: src_height,
                row_stride: src_row_stride,
            },
            &mut crate::yuv_preview::BgraPlaneMut {
                data: dst_bgra,
                width: dst_width,
                height: dst_height,
                row_stride: dst_row_stride,
            },
            crop_factor,
        )
    })
}

/// Builds a standards-compliant, XML-escaped XMP sidecar XML document in Rust and writes the
/// UTF-8 bytes into `out_ptr` (up to `out_cap`), returning the number of bytes written.
///
/// # Safety
/// `recipe_json_ptr` (`recipe_json_len`), `log_source_ptr` (`log_source_len`), and `out_ptr`
/// (`out_cap`) must be valid for their respective byte lengths.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_build_video_xmp_sidecar(
    recipe_json_ptr: *const u8,
    recipe_json_len: usize,
    log_source_ptr: *const u8,
    log_source_len: usize,
    width: u32,
    height: u32,
    fps: u32,
    out_ptr: *mut u8,
    out_cap: usize,
) -> usize {
    ffi_catch_unwind("filmic_build_video_xmp_sidecar", 0, || {
        if out_ptr.is_null() || out_cap == 0 {
            return 0;
        }
        // SAFETY: Caller guarantees `recipe_json_ptr` is valid for `recipe_json_len` bytes.
        let recipe_json =
            unsafe { c_utf8_str_or(recipe_json_ptr, recipe_json_len, EMPTY_JSON_OBJECT) };
        // SAFETY: Caller guarantees `log_source_ptr` is valid for `log_source_len` bytes.
        let log_source = unsafe { c_utf8_str_or(log_source_ptr, log_source_len, NONE_LOG_SOURCE) };
        let xml = super::build_video_xmp_sidecar_xml(recipe_json, log_source, width, height, fps);
        // SAFETY: Caller guarantees `out_ptr` is valid for writes of `out_cap` bytes.
        unsafe { copy_bytes_to_c_buffer(xml.as_bytes(), out_ptr, out_cap) }
    })
}

/// Parses `recipe_json` in Rust (`NativeVideoGradeParams::from_recipe_json`) and grades `rgb_ptr`
/// in place in Rust.
///
/// # Safety
/// `rgb_ptr` (`rgb_len`) and `recipe_json_ptr` (`recipe_json_len`) must be valid and
/// non-overlapping for their respective byte lengths.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_grade_rgb_with_recipe_json(
    rgb_ptr: *mut u8,
    rgb_len: usize,
    width: u32,
    height: u32,
    recipe_json_ptr: *const u8,
    recipe_json_len: usize,
    is_hlg: bool,
    frame_seed: i32,
    is_already_log_encoded: bool,
) -> bool {
    ffi_catch_unwind("filmic_grade_rgb_with_recipe_json", false, || {
        let Some(required) = checked_rgb8_len(width, height) else {
            return false;
        };
        if !recipe_json_ptr.is_null()
            && byte_ranges_overlap(
                rgb_ptr.addr(),
                required,
                recipe_json_ptr.addr(),
                recipe_json_len,
            )
        {
            return false;
        }
        // SAFETY: Caller guarantees `rgb_ptr` is valid and non-overlapping for `rgb_len` bytes.
        let Some(rgb) = (unsafe { slice_rgb8_mut_or_none(rgb_ptr, rgb_len, width, height) }) else {
            return false;
        };
        // SAFETY: Caller guarantees `recipe_json_ptr` is valid and disjoint for `recipe_json_len`.
        let recipe_json = unsafe { c_utf8_str_or(recipe_json_ptr, recipe_json_len, "") };
        let trimmed = recipe_json.trim();
        if !trimmed.is_empty()
            && let Ok(parsed) = FilmRecipe::from_json(trimmed)
        {
            let sanitized = sanitize_recipe(parsed);
            return grade_rgb_frame_with_recipe_in_place(
                rgb,
                width,
                height,
                is_hlg,
                is_already_log_encoded,
                &sanitized,
                frame_seed,
            );
        }
        let params = NativeVideoGradeParams::from_recipe_json(recipe_json);
        grade_rgb_frame_in_place(
            rgb,
            width,
            height,
            is_hlg,
            &params,
            frame_seed,
            is_already_log_encoded,
        )
    })
}

/// Parses a synthetic MP4 header in Rust (`parse_synthetic_mp4_header_bytes`) and writes
/// `[width, height, fps, duration_ms, orientation_degrees]` into `out_fields_ptr` (`5` `i32`s).
///
/// # Safety
/// `bytes_ptr` must be valid for `bytes_len` bytes, and `out_fields_ptr` must be valid, properly
/// aligned, and non-overlapping for `5` `i32`s.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_parse_synthetic_mp4_header(
    bytes_ptr: *const u8,
    bytes_len: usize,
    out_fields_ptr: *mut i32,
) -> bool {
    ffi_catch_unwind("filmic_parse_synthetic_mp4_header", false, || {
        if bytes_len == 0
            || byte_ranges_overlap(
                bytes_ptr.addr(),
                bytes_len,
                out_fields_ptr.addr(),
                SYNTHETIC_MP4_HEADER_FIELDS * size_of::<i32>(),
            )
        {
            return false;
        }
        // SAFETY: Caller guarantees `bytes_ptr` is readable for `bytes_len` bytes.
        let Some(bytes) = (unsafe { checked_slice(bytes_ptr, bytes_len) }) else {
            return false;
        };
        // SAFETY: Caller guarantees `out_fields_ptr` is aligned and writable for 5 `i32` values.
        let Some(out) = (unsafe { checked_slice_mut(out_fields_ptr, SYNTHETIC_MP4_HEADER_FIELDS) })
        else {
            return false;
        };
        let Some(fields) = super::parse_synthetic_mp4_header_bytes(bytes) else {
            return false;
        };
        out.copy_from_slice(&fields);
        true
    })
}

/// Plans and benchmarks video recording modes in Rust from hardware format triples
/// (`formats_u32_ptr`: `format_count * 3` `u32` values `[width, height, max_fps]`), writing
/// `BENCHMARK_MODE_FIELD_COUNT` (`7`) `f64` values per mode into `out_entries_ptr`.
/// Returns the number of modes written.
///
/// # Safety
/// `formats_u32_ptr` (when non-null) must be aligned and valid for `format_count * 3` `u32`s, and
/// `out_entries_ptr` must be aligned and valid for `out_entries_len` `f64`s.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_plan_and_benchmark_video_modes(
    formats_u32_ptr: *const u32,
    format_count: usize,
    can_export_4k: bool,
    can_export_1080p: bool,
    can_export_720p: bool,
    out_entries_ptr: *mut f64,
    out_entries_len: usize,
) -> usize {
    ffi_catch_unwind("filmic_plan_and_benchmark_video_modes", 0, || {
        if out_entries_len == 0 {
            return 0;
        }
        let formats: Vec<(u32, u32, u32)> = if formats_u32_ptr.is_null() || format_count == 0 {
            Vec::new()
        } else {
            let Some(total_words) = format_count.checked_mul(FORMAT_TUPLE_WORDS) else {
                return 0;
            };
            // SAFETY: `total_words` is overflow-checked and `checked_slice` verifies alignment and
            // byte size `<= isize::MAX`; caller guarantees `formats_u32_ptr` is readable.
            let Some(raw) = (unsafe { checked_slice(formats_u32_ptr, total_words) }) else {
                return 0;
            };
            raw.as_chunks::<FORMAT_TUPLE_WORDS>()
                .0
                .iter()
                .map(|&[w, h, fps]| (w, h, fps))
                .collect()
        };
        // SAFETY: `checked_slice_mut` verifies non-null, `f64` alignment, and byte size bound;
        // caller guarantees `out_entries_ptr` is exclusively writable for `out_entries_len` `f64`s.
        let Some(out_entries) = (unsafe { checked_slice_mut(out_entries_ptr, out_entries_len) })
        else {
            return 0;
        };
        super::plan_and_benchmark_video_modes(
            &formats,
            can_export_4k,
            can_export_1080p,
            can_export_720p,
            out_entries,
        )
    })
}

/// Computes aspect-preserving output dimensions `(target_width, target_height)` fitting an
/// upright frame (`src_width × src_height` rotated by `sensor_orientation_degrees`) within
/// `max_width × max_height` without upscaling.
///
/// # Safety
/// `out_width_ptr` and `out_height_ptr` must be valid, distinct, aligned, non-null pointers to `u32`.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_fit_dimensions_within(
    src_width: u32,
    src_height: u32,
    max_width: u32,
    max_height: u32,
    sensor_orientation_degrees: i32,
    out_width_ptr: *mut u32,
    out_height_ptr: *mut u32,
) -> bool {
    ffi_catch_unwind("filmic_fit_dimensions_within", false, || {
        if out_width_ptr.is_null()
            || out_height_ptr.is_null()
            || !out_width_ptr.is_aligned()
            || !out_height_ptr.is_aligned()
            || std::ptr::eq(out_width_ptr, out_height_ptr)
        {
            return false;
        }
        let (w, h) = crate::yuv_preview::fit_dimensions_within(
            src_width,
            src_height,
            max_width,
            max_height,
            sensor_orientation_degrees,
        );
        // SAFETY: Both pointers were verified non-null, `u32`-aligned, and non-aliasing.
        unsafe {
            out_width_ptr.write(w);
            out_height_ptr.write(h);
        }
        true
    })
}

/// Computes the physical focal length (`mm`) from a 35 mm-equivalent focal length and sensor
/// dimensions (`sensor_width_mm × sensor_height_mm`).
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub extern "C" fn filmic_focal_length_from_equivalent_mm(
    equivalent_focal_mm: f64,
    sensor_width_mm: f64,
    sensor_height_mm: f64,
) -> f64 {
    ffi_catch_unwind(
        "filmic_focal_length_from_equivalent_mm",
        FALLBACK_PHYSICAL_FOCAL_MM,
        || {
            crate::capture::lens::focal_length_from_equivalent_mm(
                equivalent_focal_mm,
                sensor_width_mm,
                sensor_height_mm,
            )
        },
    )
}

/// Marks foreground video recording active or inactive in the shared Rust workload priority
/// coordinator (`workload_priority`), pausing or resuming background photo and video development.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub extern "C" fn filmic_set_video_recording_active(active: bool) {
    ffi_catch_unwind("filmic_set_video_recording_active", (), || {
        crate::workload_priority::set_video_recording_active(active);
    });
}

/// Marks foreground still capture active or inactive in the shared Rust workload priority
/// coordinator (`workload_priority`), pausing or resuming background photo and video development.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub extern "C" fn filmic_set_still_capture_active(active: bool) {
    ffi_catch_unwind("filmic_set_still_capture_active", (), || {
        crate::workload_priority::set_still_capture_active(active);
    });
}

/// Updates the shared Rust live-viewfinder thermal throttling hint from native platform thermal /
/// camera system pressure monitors (never alters still photo capture or video recording).
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub extern "C" fn filmic_set_live_preview_thermal_throttled(throttled: bool) {
    ffi_catch_unwind("filmic_set_live_preview_thermal_throttled", (), || {
        crate::workload_priority::set_live_preview_thermal_throttled(throttled);
    });
}

/// Returns the active closed-loop adaptive live viewfinder resolution scale (`[0.5, 1.0]`) driven
/// by measured Rust live-preview frame times (never alters captured stills or recorded video).
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub extern "C" fn filmic_live_preview_adaptive_scale() -> f32 {
    ffi_catch_unwind("filmic_live_preview_adaptive_scale", 1.0, || {
        crate::workload_priority::live_preview_adaptive_resolution_scale()
    })
}

/// Resets the closed-loop adaptive live viewfinder resolution controller back to full (`1.0`)
/// scale when a preview stream is reconfigured or stopped.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub extern "C" fn filmic_reset_live_preview_adaptive_scale() {
    ffi_catch_unwind("filmic_reset_live_preview_adaptive_scale", (), || {
        crate::workload_priority::reset_live_preview_adaptive_scale();
    });
}

/// Returns `true` when background video clip development should pause so foreground recording,
/// foreground still capture, or queued photo development can use all CPU/GPU/codec resources.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub extern "C" fn filmic_should_pause_video_development() -> bool {
    ffi_catch_unwind("filmic_should_pause_video_development", false, || {
        crate::workload_priority::should_pause_video_development()
    })
}

/// Blocks the calling background video-development thread on the Rust `Condvar` until video
/// development is allowed or `timeout_ms` elapses. Returns `true` when video development may
/// proceed, or `false` if still paused after `timeout_ms` or if an internal error occurred.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub extern "C" fn filmic_wait_until_video_development_allowed(timeout_ms: u32) -> bool {
    ffi_catch_unwind("filmic_wait_until_video_development_allowed", false, || {
        crate::workload_priority::wait_until_video_development_allowed(timeout_ms)
    })
}

/// Transfers ownership of a Rust-allocated PCM16 buffer across the C ABI.
///
/// # Safety
///
/// `out_ptr` and `out_len` must be non-null, properly aligned, and writable.
#[cfg(not(target_os = "android"))]
unsafe fn write_pcm16_out_box(samples: Vec<i16>, out_ptr: *mut *mut i16, out_len: *mut usize) {
    if samples.is_empty() {
        // SAFETY: caller guarantees `out_ptr` and `out_len` are valid writable pointers.
        unsafe {
            *out_ptr = std::ptr::null_mut();
            *out_len = 0;
        }
        return;
    }
    let boxed: Box<[i16]> = samples.into_boxed_slice();
    let len = boxed.len();
    let raw = Box::into_raw(boxed).cast::<i16>();
    // SAFETY: caller guarantees `out_ptr` and `out_len` are valid writable pointers.
    unsafe {
        *out_ptr = raw;
        *out_len = len;
    }
}

/// Creates a stateful zero-seam `tonband` PCM16 audio time-stretch session (`0.25..=4.0`).
/// Returns an opaque non-zero handle on success, or `0` when arguments are invalid.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub extern "C" fn filmic_audio_stretch_session_create(
    sample_rate_hz: u32,
    channels: u32,
    speed: f64,
) -> u64 {
    ffi_catch_unwind("filmic_audio_stretch_session_create", 0, || {
        match crate::video_pipeline::create_audio_stretch_session(
            sample_rate_hz,
            channels as usize,
            speed,
        ) {
            Ok(handle) => handle,
            Err(err) => {
                log::warn!("c_abi: filmic_audio_stretch_session_create failed: {err}");
                0
            }
        }
    })
}

/// Pushes interleaved PCM16 samples into an active `tonband` audio time-stretch session.
///
/// On success writes a Rust-owned output slice into `(*out_ptr, *out_len)` (or `(null, 0)` while
/// lookahead buffers prime); any non-null buffer must be freed with
/// [`filmic_audio_stretch_pcm16_free`].
///
/// # Safety
///
/// `out_ptr` and `out_len` must be valid, writable, non-null pointers. When `in_len > 0`,
/// `in_ptr` must reference at least `in_len` readable, aligned `i16` values.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_audio_stretch_session_push_pcm16(
    handle: u64,
    in_ptr: *const i16,
    in_len: usize,
    out_ptr: *mut *mut i16,
    out_len: *mut usize,
) -> bool {
    ffi_catch_unwind("filmic_audio_stretch_session_push_pcm16", false, || {
        if out_ptr.is_null() || out_len.is_null() {
            return false;
        }
        // SAFETY: checked non-null; caller upholds alignment and writability.
        unsafe {
            *out_ptr = std::ptr::null_mut();
            *out_len = 0;
        }
        let input: &[i16] = if in_len == 0 {
            &[]
        } else if in_ptr.is_null()
            || !in_ptr.is_aligned()
            || in_len.saturating_mul(size_of::<i16>()) > MAX_RAW_SLICE_BYTES
        {
            return false;
        } else {
            // SAFETY: non-null, aligned, bounded, and caller guarantees `in_len` readable elements.
            unsafe { std::slice::from_raw_parts(in_ptr, in_len) }
        };
        match crate::video_pipeline::push_audio_stretch_session_pcm16(handle, input) {
            Ok(out) => {
                // SAFETY: validated non-null and writable above.
                unsafe { write_pcm16_out_box(out, out_ptr, out_len) };
                true
            }
            Err(err) => {
                log::warn!("c_abi: filmic_audio_stretch_session_push_pcm16 failed: {err}");
                false
            }
        }
    })
}

/// Flushes remaining buffered frames from an active `tonband` audio time-stretch session.
///
/// Any non-null buffer written to `(*out_ptr, *out_len)` must be freed with
/// [`filmic_audio_stretch_pcm16_free`].
///
/// # Safety
///
/// `out_ptr` and `out_len` must be valid, writable, non-null pointers.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_audio_stretch_session_flush_pcm16(
    handle: u64,
    out_ptr: *mut *mut i16,
    out_len: *mut usize,
) -> bool {
    ffi_catch_unwind("filmic_audio_stretch_session_flush_pcm16", false, || {
        if out_ptr.is_null() || out_len.is_null() {
            return false;
        }
        // SAFETY: checked non-null; caller upholds alignment and writability.
        unsafe {
            *out_ptr = std::ptr::null_mut();
            *out_len = 0;
        }
        match crate::video_pipeline::flush_audio_stretch_session_pcm16(handle) {
            Ok(out) => {
                // SAFETY: validated non-null and writable above.
                unsafe { write_pcm16_out_box(out, out_ptr, out_len) };
                true
            }
            Err(err) => {
                log::warn!("c_abi: filmic_audio_stretch_session_flush_pcm16 failed: {err}");
                false
            }
        }
    })
}

/// Dynamically updates playback speed (`0.25..=4.0`) on an active `tonband` stretch session.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub extern "C" fn filmic_audio_stretch_session_set_speed(handle: u64, speed: f64) -> bool {
    ffi_catch_unwind("filmic_audio_stretch_session_set_speed", false, || {
        match crate::video_pipeline::set_audio_stretch_session_speed(handle, speed) {
            Ok(()) => true,
            Err(err) => {
                log::warn!("c_abi: filmic_audio_stretch_session_set_speed failed: {err}");
                false
            }
        }
    })
}

/// Destroys a `tonband` audio time-stretch session handle and releases its internal buffers.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub extern "C" fn filmic_audio_stretch_session_destroy(handle: u64) {
    ffi_catch_unwind("filmic_audio_stretch_session_destroy", (), || {
        if handle != 0 && !crate::video_pipeline::destroy_audio_stretch_session(handle) {
            log::debug!("c_abi: filmic_audio_stretch_session_destroy unknown handle {handle}");
        }
    });
}

/// Frees a PCM16 output buffer previously returned by
/// [`filmic_audio_stretch_session_push_pcm16`] or [`filmic_audio_stretch_session_flush_pcm16`].
///
/// # Safety
///
/// When `ptr` is non-null and `len > 0`, `(ptr, len)` must be the exact pair returned by a single
/// successful push/flush call and must not be freed more than once.
#[cfg(not(target_os = "android"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn filmic_audio_stretch_pcm16_free(ptr: *mut i16, len: usize) {
    ffi_catch_unwind("filmic_audio_stretch_pcm16_free", (), || {
        if !ptr.is_null() && len > 0 {
            let slice_ptr = std::ptr::slice_from_raw_parts_mut(ptr, len);
            // SAFETY: caller guarantees `(ptr, len)` originated from `Box<[i16]>` in `write_pcm16_out_box`.
            drop(unsafe { Box::from_raw(slice_ptr) });
        }
    });
}
