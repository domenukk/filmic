//! Native `YUV_420_888` and `BGRA8888` → `RGB8` / `BGRA8888` preview & video conversion (`S20.12`),
//! executing on hardware GPU (`frame_transform.tmpl.wgsl`) with [`yuv_log`] SIMD + Rayon fallback.

mod crop_scale;

pub use crop_scale::{
    crop_scale_bgra_cpu_into, crop_scale_bgra_into, crop_scale_rgb_cpu_into, crop_scale_rgb_into,
};
pub use yuv_log::{
    BgraPlane, BgraPlaneMut, BilinearAxisLuts, BilinearTap, OrientedAxisLuts, RgbPlane,
    RgbPlaneMut, U_TO_B_FP, U_TO_G_FP, UprightYuv420, V_TO_G_FP, V_TO_R_FP, Yuv420Sampler,
    YuvPlane, YuvToRgbParams, bgra_to_rgb_cpu_into, cached_bilinear_axis_luts,
    cached_oriented_axis_luts, can_convert_bgra_to_rgb, center_crop_window_coords,
    decode_upright_yuv_to_rgb, fit_dimensions_within, oriented_source_xy, sample_yuv420,
    yuv_to_rgb_scalar, yuv_to_rgb_simd, yuv420_to_rgb_cpu_into,
};

#[cfg(test)]
use crate::constants::RGBA_CHANNELS;
use crate::{
    constants::RGB_CHANNELS,
    pipeline::grading::{is_hardware_gpu_device, try_get_compute_pipeline},
};

/// Source/target pixel-count ratio above which YUV420 conversion uses the sparse CPU gather.
const CPU_SPARSE_GATHER_MIN_DOWNSCALE_RATIO: u64 = 2;
const UNSCALED_CROP_TOLERANCE: f64 = 1.0e-4;
const FULL_TURN_DEGREES: i32 = 360;

#[inline]
fn valid_yuv420_bounds(
    y: &YuvPlane<'_>,
    u: &YuvPlane<'_>,
    v: &YuvPlane<'_>,
    params: &YuvToRgbParams,
    dst_len: usize,
) -> bool {
    let (tw, th) = (params.target_width, params.target_height);
    let (sw, sh) = (params.src_width, params.src_height);
    if tw == 0 || th == 0 || sw == 0 || sh == 0 {
        return false;
    }
    let min_dst = (tw as usize)
        .saturating_mul(RGB_CHANNELS)
        .saturating_mul(th as usize);
    dst_len >= min_dst && !y.data.is_empty() && !u.data.is_empty() && !v.data.is_empty()
}

#[inline]
fn is_unscaled_upright_bgra_repack(params: &YuvToRgbParams) -> bool {
    params.src_width == params.target_width
        && params.src_height == params.target_height
        && params
            .sensor_orientation_degrees
            .rem_euclid(FULL_TURN_DEGREES)
            == 0
        && !params.mirror_horizontal
        && (!params.crop_factor.is_finite() || params.crop_factor <= 1.0 + UNSCALED_CROP_TOLERANCE)
}

/// Converts a `YUV_420_888` frame into `dst` (`target_width * target_height * 3` `RGB8` bytes).
#[must_use]
pub fn yuv420_to_rgb_into(
    y: YuvPlane<'_>,
    u: YuvPlane<'_>,
    v: YuvPlane<'_>,
    params: &YuvToRgbParams,
    dst: &mut [u8],
) -> bool {
    if !valid_yuv420_bounds(&y, &u, &v, params, dst.len()) {
        return false;
    }
    let src_pixels = u64::from(params.src_width) * u64::from(params.src_height);
    let dst_pixels = u64::from(params.target_width) * u64::from(params.target_height);
    let prefer_cpu_sparse_gather =
        src_pixels > dst_pixels.saturating_mul(CPU_SPARSE_GATHER_MIN_DOWNSCALE_RATIO);
    if !prefer_cpu_sparse_gather
        && let Some((pipeline, _)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
        && pipeline
            .gpu_yuv420_to_rgb_into(y, u, v, params, dst)
            .is_ok()
    {
        return true;
    }
    yuv420_to_rgb_cpu_into(y, u, v, params, dst)
}

/// Converts a 32-bit `BGRA8888` buffer (`src_bgra`, `src_row_stride`) into packed `RGB8` `dst_rgb`.
#[must_use]
pub fn bgra_to_rgb_into(
    src_bgra: &[u8],
    src_row_stride: usize,
    params: &YuvToRgbParams,
    dst_rgb: &mut [u8],
) -> bool {
    if !can_convert_bgra_to_rgb(src_bgra.len(), src_row_stride, params, dst_rgb.len()) {
        return false;
    }
    if !is_unscaled_upright_bgra_repack(params)
        && let Some((pipeline, _)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
        && pipeline
            .gpu_bgra_to_rgb_into(src_bgra, src_row_stride, params, dst_rgb)
            .is_ok()
    {
        return true;
    }
    bgra_to_rgb_cpu_into(src_bgra, src_row_stride, params, dst_rgb)
}

#[cfg(test)]
mod tests;
