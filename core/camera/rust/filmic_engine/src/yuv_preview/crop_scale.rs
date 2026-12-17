//! GPU-accelerated bilinear crop-scale for `BGRA8888` & `RGB8`, delegating CPU SIMD paths to
//! [`yuv_log`].

pub use yuv_log::{crop_scale_bgra_cpu_into, crop_scale_rgb_cpu_into};

use super::{BgraPlane, BgraPlaneMut, RgbPlane, RgbPlaneMut};
use crate::{
    constants::{RGB_CHANNELS, RGBA_CHANNELS},
    pipeline::grading::{is_hardware_gpu_device, try_get_compute_pipeline},
};

#[inline]
fn valid_bgra_crop_scale_bounds(src: &BgraPlane<'_>, dst: &BgraPlaneMut<'_>) -> bool {
    if src.width == 0 || src.height == 0 || dst.width == 0 || dst.height == 0 {
        return false;
    }
    let min_src_row = (src.width as usize).saturating_mul(RGBA_CHANNELS);
    let min_dst_row = (dst.width as usize).saturating_mul(RGBA_CHANNELS);
    if src.row_stride < min_src_row || dst.row_stride < min_dst_row {
        return false;
    }
    let min_src_len = (src.height as usize - 1)
        .saturating_mul(src.row_stride)
        .saturating_add(min_src_row);
    let min_dst_len = (dst.height as usize - 1)
        .saturating_mul(dst.row_stride)
        .saturating_add(min_dst_row);
    src.data.len() >= min_src_len && dst.data.len() >= min_dst_len
}

#[inline]
fn valid_rgb_crop_scale_bounds(
    src_len: usize,
    src_width: u32,
    src_height: u32,
    dst_len: usize,
    dst_width: u32,
    dst_height: u32,
) -> bool {
    if src_width == 0 || src_height == 0 || dst_width == 0 || dst_height == 0 {
        return false;
    }
    let min_src = (src_width as usize)
        .saturating_mul(RGB_CHANNELS)
        .saturating_mul(src_height as usize);
    let min_dst = (dst_width as usize)
        .saturating_mul(RGB_CHANNELS)
        .saturating_mul(dst_height as usize);
    src_len >= min_src && dst_len >= min_dst
}

/// Center-crops (`crop_factor`) and bilinearly scales a 32-bit `BGRA8888` buffer (`src`) into
/// `dst` on the GPU when a hardware GPU is active, or via [`yuv_log::crop_scale_bgra_cpu_into`].
#[must_use]
pub fn crop_scale_bgra_into(
    src: &BgraPlane<'_>,
    dst: &mut BgraPlaneMut<'_>,
    crop_factor: f64,
) -> bool {
    if !valid_bgra_crop_scale_bounds(src, dst) {
        return false;
    }
    if let Some((pipeline, _)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
        && pipeline
            .gpu_crop_scale_bgra_into(src, dst, crop_factor)
            .is_ok()
    {
        return true;
    }
    crop_scale_bgra_cpu_into(src, dst, crop_factor)
}

/// Center-crops (`crop_factor`) and bilinearly scales a packed 24-bit `RGB8` buffer (`src_rgb`)
/// into `dst_rgb` on the GPU when a hardware GPU is active, or via
/// [`yuv_log::crop_scale_rgb_cpu_into`].
#[must_use]
pub fn crop_scale_rgb_into(
    src_rgb: &[u8],
    src_width: u32,
    src_height: u32,
    dst_rgb: &mut [u8],
    dst_width: u32,
    dst_height: u32,
    crop_factor: f64,
) -> bool {
    if !valid_rgb_crop_scale_bounds(
        src_rgb.len(),
        src_width,
        src_height,
        dst_rgb.len(),
        dst_width,
        dst_height,
    ) {
        return false;
    }
    if let Some((pipeline, _)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
        && pipeline
            .gpu_crop_scale_rgb_into(
                &RgbPlane {
                    data: src_rgb,
                    width: src_width,
                    height: src_height,
                },
                &mut RgbPlaneMut {
                    data: dst_rgb,
                    width: dst_width,
                    height: dst_height,
                },
                crop_factor,
            )
            .is_ok()
    {
        return true;
    }
    crop_scale_rgb_cpu_into(
        src_rgb,
        src_width,
        src_height,
        dst_rgb,
        dst_width,
        dst_height,
        crop_factor,
    )
}
