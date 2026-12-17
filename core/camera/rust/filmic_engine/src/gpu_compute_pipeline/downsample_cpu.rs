//! Deterministic `wide` SIMD + Rayon CPU reference implementation of `preview_downsample.tmpl.wgsl`.
//!
//! Performs fused sub-rectangle cropping, 8-way dihedral TIFF orientation (`1..=8`), IEC 61966-2-1
//! linear-light area-box averaging (`sRGB -> linear -> box average -> sRGB`), and deterministic
//! 1-LSB 3-channel Roberts R2-TPDF dithering into packed 24-bit `RGB8`.

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use wide::f32x8;

use crate::{
    color_science::{
        iec_61966_2_1_eotf, iec_61966_2_1_oetf, quantize_rgb_tpdf_dither_lanes,
        quantize_rgb_tpdf_dither_scalar, srgb_u8_to_linear_lut,
    },
    constants::RGB_CHANNELS,
    gpu_compute_kernels::RgbaPixel,
};

const SIMD_LANES: usize = 8;
const MAX_BOX_SAMPLES_PER_AXIS: u32 = 64;
#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_DST_PIXELS: usize = 16_384;

pub const ORIENT_TOP_LEFT: u32 = 1;
pub const ORIENT_TOP_RIGHT: u32 = 2;
pub const ORIENT_BOTTOM_RIGHT: u32 = 3;
pub const ORIENT_BOTTOM_LEFT: u32 = 4;
pub const ORIENT_LEFT_TOP: u32 = 5;
pub const ORIENT_RIGHT_TOP: u32 = 6;
pub const ORIENT_RIGHT_BOTTOM: u32 = 7;
pub const ORIENT_LEFT_BOTTOM: u32 = 8;

/// 2D pixel dimensions for [`DownsampleCropOrientSpec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DownsampleDims {
    pub width: u32,
    pub height: u32,
}

impl DownsampleDims {
    /// Constructs 2D pixel dimensions `(width, height)`.
    #[must_use]
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// Total pixel count as `usize`, returning `None` on overflow or zero area.
    #[must_use]
    pub fn checked_non_empty_pixels(self) -> Option<usize> {
        if self.width == 0 || self.height == 0 {
            return None;
        }
        (self.width as usize).checked_mul(self.height as usize)
    }
}

/// Source crop rectangle `(x, y, width, height)` in stored coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DownsampleCrop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl DownsampleCrop {
    /// Full-frame crop covering `dims`.
    #[must_use]
    pub const fn full(dims: DownsampleDims) -> Self {
        Self {
            x: 0,
            y: 0,
            width: dims.width,
            height: dims.height,
        }
    }
}

/// Complete geometry specification for fused crop + dihedral orientation + linear box downsample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DownsampleCropOrientSpec {
    pub src: DownsampleDims,
    pub crop: DownsampleCrop,
    pub dst: DownsampleDims,
    /// TIFF orientation tag in `1..=8`.
    pub orientation_tag: u32,
}

impl DownsampleCropOrientSpec {
    /// Upright dimensions of `self.crop` after applying `self.orientation_tag`.
    #[must_use]
    pub const fn upright_dims(self) -> DownsampleDims {
        if self.orientation_tag >= ORIENT_LEFT_TOP && self.orientation_tag <= ORIENT_LEFT_BOTTOM {
            DownsampleDims::new(self.crop.height, self.crop.width)
        } else {
            DownsampleDims::new(self.crop.width, self.crop.height)
        }
    }

    /// Validates non-empty bounds, in-range crop, valid orientation (`1..=8`), and non-upscaling target.
    ///
    /// # Errors
    ///
    /// Returns a descriptive error string when any geometric invariant is violated.
    pub fn validate(self) -> Result<(usize, usize, DownsampleDims), String> {
        let Some(src_pixels) = self.src.checked_non_empty_pixels() else {
            return Err(format!(
                "source dimensions must be positive: {}x{}",
                self.src.width, self.src.height
            ));
        };
        let Some(dst_pixels) = self.dst.checked_non_empty_pixels() else {
            return Err(format!(
                "destination dimensions must be positive: {}x{}",
                self.dst.width, self.dst.height
            ));
        };
        if self.crop.width == 0
            || self.crop.height == 0
            || u64::from(self.crop.x) + u64::from(self.crop.width) > u64::from(self.src.width)
            || u64::from(self.crop.y) + u64::from(self.crop.height) > u64::from(self.src.height)
        {
            return Err(format!(
                "crop {:?} exceeds source {:?}",
                self.crop, self.src
            ));
        }
        if !(ORIENT_TOP_LEFT..=ORIENT_LEFT_BOTTOM).contains(&self.orientation_tag) {
            return Err(format!(
                "TIFF orientation tag {} is outside 1..=8",
                self.orientation_tag
            ));
        }
        let upright = self.upright_dims();
        if self.dst.width > upright.width || self.dst.height > upright.height {
            return Err(format!(
                "refusing to upscale upright {:?} to {:?}",
                upright, self.dst
            ));
        }
        Ok((src_pixels, dst_pixels, upright))
    }
}

#[inline]
const fn mul_div_floor(lhs: u32, scale: u32, divisor: u32) -> u32 {
    let quot = scale / divisor;
    let rem = scale % divisor;
    lhs * quot + (lhs * rem) / divisor
}

#[inline]
const fn mul_div_ceil(lhs: u32, scale: u32, divisor: u32) -> u32 {
    let quot = scale / divisor;
    let rem = scale % divisor;
    lhs * quot + (lhs * rem).div_ceil(divisor)
}

#[inline]
fn axis_box_bounds(dst_coord: u32, dst_extent: u32, upright_extent: u32) -> (u32, u32, u32) {
    let (u0, u1) = if dst_extent == upright_extent {
        (dst_coord, dst_coord + 1)
    } else {
        let lo = mul_div_floor(dst_coord, upright_extent, dst_extent).min(upright_extent - 1);
        let hi = mul_div_ceil(dst_coord + 1, upright_extent, dst_extent)
            .min(upright_extent)
            .max(lo + 1);
        (lo, hi)
    };
    let span = u1 - u0;
    let step = span.div_ceil(MAX_BOX_SAMPLES_PER_AXIS);
    (u0, u1, step)
}

#[inline]
const fn stored_coord_in_crop(
    ux: u32,
    uy: u32,
    crop_w: u32,
    crop_h: u32,
    orientation_tag: u32,
) -> (u32, u32) {
    let last_x = crop_w - 1;
    let last_y = crop_h - 1;
    match orientation_tag {
        ORIENT_TOP_RIGHT => (last_x - ux, uy),
        ORIENT_BOTTOM_RIGHT => (last_x - ux, last_y - uy),
        ORIENT_BOTTOM_LEFT => (ux, last_y - uy),
        ORIENT_LEFT_TOP => (uy, ux),
        ORIENT_RIGHT_TOP => (uy, last_y - ux),
        ORIENT_RIGHT_BOTTOM => (last_x - uy, last_y - ux),
        ORIENT_LEFT_BOTTOM => (last_x - uy, ux),
        _ => (ux, uy),
    }
}

#[inline]
const fn clamp_unit_f32(c: f32) -> f32 {
    if c >= 0.0 { c.min(1.0) } else { 0.0 }
}

#[inline]
#[expect(
    clippy::cast_precision_loss,
    reason = "bounded sample_count <= 4096 converts to f32 with zero precision loss"
)]
fn inv_sample_count(sample_count: u32) -> f32 {
    1.0_f32 / (sample_count.max(1) as f32)
}

#[inline]
fn evaluate_float_srgb_sample<F>(
    dx: u32,
    dy: u32,
    y_bounds: (u32, u32, u32),
    spec: DownsampleCropOrientSpec,
    upright: DownsampleDims,
    read_rgb: &F,
) -> [f32; RGB_CHANNELS]
where
    F: Fn(usize) -> [f32; RGB_CHANNELS] + Sync,
{
    let last_col = spec.src.width - 1;
    let last_row = spec.src.height - 1;
    let src_stride = spec.src.width as usize;

    if spec.dst == upright {
        let (lx, ly) = stored_coord_in_crop(
            dx,
            dy,
            spec.crop.width,
            spec.crop.height,
            spec.orientation_tag,
        );
        let col = (spec.crop.x + lx).min(last_col) as usize;
        let row = (spec.crop.y + ly).min(last_row) as usize;
        return read_rgb(row * src_stride + col).map(clamp_unit_f32);
    }

    let (uy0, uy1, step_y) = y_bounds;
    let (ux0, ux1, step_x) = axis_box_bounds(dx, spec.dst.width, upright.width);
    let mut sum_lin = [0.0_f32; RGB_CHANNELS];
    let mut sample_count = 0_u32;

    let mut uy = uy0;
    while uy < uy1 {
        let mut row_lin = [0.0_f32; RGB_CHANNELS];
        let mut ux = ux0;
        while ux < ux1 {
            let (lx, ly) = stored_coord_in_crop(
                ux,
                uy,
                spec.crop.width,
                spec.crop.height,
                spec.orientation_tag,
            );
            let col = (spec.crop.x + lx).min(last_col) as usize;
            let row = (spec.crop.y + ly).min(last_row) as usize;
            let px = read_rgb(row * src_stride + col);
            row_lin[0] += iec_61966_2_1_eotf(clamp_unit_f32(px[0]));
            row_lin[1] += iec_61966_2_1_eotf(clamp_unit_f32(px[1]));
            row_lin[2] += iec_61966_2_1_eotf(clamp_unit_f32(px[2]));
            sample_count += 1;
            ux += step_x;
        }
        sum_lin[0] += row_lin[0];
        sum_lin[1] += row_lin[1];
        sum_lin[2] += row_lin[2];
        uy += step_y;
    }
    let inv = inv_sample_count(sample_count);
    [
        iec_61966_2_1_oetf(sum_lin[0] * inv),
        iec_61966_2_1_oetf(sum_lin[1] * inv),
        iec_61966_2_1_oetf(sum_lin[2] * inv),
    ]
}

fn process_float_to_rgb8<F>(
    spec: DownsampleCropOrientSpec,
    upright: DownsampleDims,
    dst_pixels: usize,
    read_rgb: F,
) -> Vec<u8>
where
    F: Fn(usize) -> [f32; RGB_CHANNELS] + Sync,
{
    let dst_w = spec.dst.width as usize;
    let mut out = vec![0_u8; dst_pixels * RGB_CHANNELS];
    let (out_rgb, _) = out.as_chunks_mut::<RGB_CHANNELS>();

    let render_row = |(dy_usize, row): (usize, &mut [[u8; RGB_CHANNELS]])| {
        let dy = u32::try_from(dy_usize).unwrap_or(0);
        let dy_i32 = dy.cast_signed();
        let y_bounds = axis_box_bounds(dy, spec.dst.height, upright.height);
        let (blocks, rem) = row.as_chunks_mut::<SIMD_LANES>();
        for (blk_idx, blk) in blocks.iter_mut().enumerate() {
            let base_dx = u32::try_from(blk_idx * SIMD_LANES).unwrap_or(0);
            let avgs: [[f32; RGB_CHANNELS]; SIMD_LANES] = std::array::from_fn(|lane| {
                let lane_u32 = u32::try_from(lane).unwrap_or(0);
                evaluate_float_srgb_sample(
                    base_dx + lane_u32,
                    dy,
                    y_bounds,
                    spec,
                    upright,
                    &read_rgb,
                )
            });
            *blk = quantize_rgb_tpdf_dither_lanes(
                f32x8::from(avgs.map(|[r, _, _]| r)),
                f32x8::from(avgs.map(|[_, g, _]| g)),
                f32x8::from(avgs.map(|[_, _, b]| b)),
                base_dx.cast_signed(),
                dy_i32,
            );
        }
        let rem_base = u32::try_from(blocks.len() * SIMD_LANES).unwrap_or(0);
        for (idx, slot) in rem.iter_mut().enumerate() {
            let dx = rem_base + u32::try_from(idx).unwrap_or(0);
            let avg = evaluate_float_srgb_sample(dx, dy, y_bounds, spec, upright, &read_rgb);
            *slot = quantize_rgb_tpdf_dither_scalar(avg, (dx.cast_signed(), dy_i32));
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    if dst_pixels >= MIN_PARALLEL_DST_PIXELS {
        out_rgb
            .par_chunks_exact_mut(dst_w)
            .enumerate()
            .for_each(render_row);
        return out;
    }
    out_rgb
        .chunks_exact_mut(dst_w)
        .enumerate()
        .for_each(render_row);
    out
}

/// Deterministic `wide` SIMD + Rayon CPU reference for `preview_downsample` (`RGB8_INPUT = false`).
///
/// # Errors
///
/// Returns an error string when `spec` is invalid or `src_rgba` is smaller than `spec.src`.
pub fn cpu_downsample_rgba_f32_to_rgb8(
    src_rgba: &[RgbaPixel],
    spec: DownsampleCropOrientSpec,
) -> Result<Vec<u8>, String> {
    let (src_pixels, dst_pixels, upright) = spec.validate()?;
    if src_rgba.len() < src_pixels {
        return Err(format!(
            "RGBA32F buffer too small: got {} pixels, need {src_pixels}",
            src_rgba.len()
        ));
    }
    Ok(process_float_to_rgb8(spec, upright, dst_pixels, |idx| {
        let [r, g, b, _] = src_rgba[idx];
        [r, g, b]
    }))
}

/// Deterministic `wide` SIMD + Rayon linear box-downsample + orient directly from an `[f32; 3]` plane.
///
/// # Errors
///
/// Returns an error string when `spec` is invalid or `src_rgb` is smaller than `spec.src`.
pub fn cpu_downsample_float_plane_to_rgb8(
    src_rgb: &[[f32; RGB_CHANNELS]],
    spec: DownsampleCropOrientSpec,
) -> Result<Vec<u8>, String> {
    let (src_pixels, dst_pixels, upright) = spec.validate()?;
    if src_rgb.len() < src_pixels {
        return Err(format!(
            "float plane too small: got {} pixels, need {src_pixels}",
            src_rgb.len()
        ));
    }
    Ok(process_float_to_rgb8(spec, upright, dst_pixels, |idx| {
        src_rgb[idx]
    }))
}

#[inline]
fn sum_contiguous_rgb8_linear_slice(
    slice: &[[u8; RGB_CHANNELS]],
    lut: &[f32; 256],
) -> [f32; RGB_CHANNELS] {
    let (blocks, rem) = slice.as_chunks::<SIMD_LANES>();
    let mut r_acc = f32x8::ZERO;
    let mut g_acc = f32x8::ZERO;
    let mut b_acc = f32x8::ZERO;
    for blk in blocks {
        r_acc += f32x8::from(blk.map(|[r, _, _]| lut[usize::from(r)]));
        g_acc += f32x8::from(blk.map(|[_, g, _]| lut[usize::from(g)]));
        b_acc += f32x8::from(blk.map(|[_, _, b]| lut[usize::from(b)]));
    }
    let mut sum = [r_acc.reduce_add(), g_acc.reduce_add(), b_acc.reduce_add()];
    for &[r, g, b] in rem {
        sum[0] += lut[usize::from(r)];
        sum[1] += lut[usize::from(g)];
        sum[2] += lut[usize::from(b)];
    }
    sum
}

fn orient_rgb8_exact_1to1(
    src_px: &[[u8; RGB_CHANNELS]],
    spec: DownsampleCropOrientSpec,
    dst_pixels: usize,
) -> Vec<u8> {
    let src_stride = spec.src.width as usize;
    let dst_w = spec.dst.width as usize;
    let last_col = spec.src.width - 1;
    let last_row = spec.src.height - 1;
    let mut out = vec![0_u8; dst_pixels * RGB_CHANNELS];
    if spec.orientation_tag == ORIENT_TOP_LEFT && spec.crop == DownsampleCrop::full(spec.src) {
        let byte_len = out.len();
        let src_bytes: &[u8] = bytemuck::cast_slice(&src_px[..dst_pixels]);
        out.copy_from_slice(&src_bytes[..byte_len]);
        return out;
    }
    let (out_px, _) = out.as_chunks_mut::<RGB_CHANNELS>();
    let copy_row = |(dy_usize, row): (usize, &mut [[u8; RGB_CHANNELS]])| {
        let dy = u32::try_from(dy_usize).unwrap_or(0);
        if spec.orientation_tag == ORIENT_TOP_LEFT {
            let crop_row = (spec.crop.y + dy).min(last_row) as usize;
            let crop_col = spec.crop.x as usize;
            let row_start = crop_row * src_stride + crop_col;
            row.copy_from_slice(&src_px[row_start..row_start + dst_w]);
            return;
        }
        for (dx_usize, slot) in row.iter_mut().enumerate() {
            let dx = u32::try_from(dx_usize).unwrap_or(0);
            let (lx, ly) = stored_coord_in_crop(
                dx,
                dy,
                spec.crop.width,
                spec.crop.height,
                spec.orientation_tag,
            );
            let col_idx = (spec.crop.x + lx).min(last_col) as usize;
            let row_idx = (spec.crop.y + ly).min(last_row) as usize;
            *slot = src_px[row_idx * src_stride + col_idx];
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if dst_pixels >= MIN_PARALLEL_DST_PIXELS {
        out_px
            .par_chunks_exact_mut(dst_w)
            .enumerate()
            .for_each(copy_row);
        return out;
    }
    out_px
        .chunks_exact_mut(dst_w)
        .enumerate()
        .for_each(copy_row);
    out
}

#[inline]
fn accumulate_rgb8_linear_box_srgb(
    src_px: &[[u8; RGB_CHANNELS]],
    lut: &[f32; 256],
    dx: u32,
    y_bounds: (u32, u32, u32),
    spec: DownsampleCropOrientSpec,
    upright: DownsampleDims,
) -> [f32; RGB_CHANNELS] {
    let (uy0, uy1, step_y) = y_bounds;
    let (ux0, ux1, step_x) = axis_box_bounds(dx, spec.dst.width, upright.width);
    let src_stride = spec.src.width as usize;
    let last_col = spec.src.width - 1;
    let last_row = spec.src.height - 1;

    let mut sum_lin = [0.0_f32; RGB_CHANNELS];
    let mut count = 0_u32;

    if spec.orientation_tag == ORIENT_TOP_LEFT && step_x == 1 {
        let col_start = (spec.crop.x + ux0) as usize;
        let col_end = (spec.crop.x + ux1) as usize;
        let span_x = ux1 - ux0;
        let mut uy = uy0;
        while uy < uy1 {
            let row_idx = (spec.crop.y + uy).min(last_row) as usize;
            let row_base = row_idx * src_stride;
            let s = sum_contiguous_rgb8_linear_slice(
                &src_px[row_base + col_start..row_base + col_end],
                lut,
            );
            sum_lin[0] += s[0];
            sum_lin[1] += s[1];
            sum_lin[2] += s[2];
            count += span_x;
            uy += step_y;
        }
    } else {
        let mut uy = uy0;
        while uy < uy1 {
            let mut row_lin = [0.0_f32; RGB_CHANNELS];
            let mut ux = ux0;
            while ux < ux1 {
                let (lx, ly) = stored_coord_in_crop(
                    ux,
                    uy,
                    spec.crop.width,
                    spec.crop.height,
                    spec.orientation_tag,
                );
                let col_idx = (spec.crop.x + lx).min(last_col) as usize;
                let row_idx = (spec.crop.y + ly).min(last_row) as usize;
                let [r, g, b] = src_px[row_idx * src_stride + col_idx];
                row_lin[0] += lut[usize::from(r)];
                row_lin[1] += lut[usize::from(g)];
                row_lin[2] += lut[usize::from(b)];
                count += 1;
                ux += step_x;
            }
            sum_lin[0] += row_lin[0];
            sum_lin[1] += row_lin[1];
            sum_lin[2] += row_lin[2];
            uy += step_y;
        }
    }

    let inv = inv_sample_count(count);
    [
        iec_61966_2_1_oetf(sum_lin[0] * inv),
        iec_61966_2_1_oetf(sum_lin[1] * inv),
        iec_61966_2_1_oetf(sum_lin[2] * inv),
    ]
}

/// Deterministic `wide` SIMD + Rayon CPU reference for `preview_downsample` (`RGB8_INPUT = true`).
///
/// Preserves lossless `0`-LSB copy on `1:1` crop/orientation and performs IEC 61966-2-1 linear-light
/// area-box averaging + 1-LSB Roberts R2-TPDF dithering when downsampling (`<= 1` LSB vs GPU).
///
/// # Errors
///
/// Returns an error string when `spec` is invalid or `src_rgb` is smaller than `spec.src * 3`.
pub fn cpu_downsample_rgb8_to_rgb8(
    src_rgb: &[u8],
    spec: DownsampleCropOrientSpec,
) -> Result<Vec<u8>, String> {
    let (src_pixels, dst_pixels, upright) = spec.validate()?;
    let needed_src_bytes = src_pixels.saturating_mul(RGB_CHANNELS);
    if src_rgb.len() < needed_src_bytes {
        return Err(format!(
            "RGB8 buffer too small: got {} bytes, need {needed_src_bytes}",
            src_rgb.len()
        ));
    }
    let (src_px, _) = src_rgb[..needed_src_bytes].as_chunks::<RGB_CHANNELS>();
    if spec.dst == upright {
        return Ok(orient_rgb8_exact_1to1(src_px, spec, dst_pixels));
    }

    let lut = srgb_u8_to_linear_lut();
    let dst_w = spec.dst.width as usize;
    let mut out = vec![0_u8; dst_pixels * RGB_CHANNELS];
    let (out_px, _) = out.as_chunks_mut::<RGB_CHANNELS>();

    let render_row = |(dy_usize, row): (usize, &mut [[u8; RGB_CHANNELS]])| {
        let dy = u32::try_from(dy_usize).unwrap_or(0);
        let dy_i32 = dy.cast_signed();
        let y_bounds = axis_box_bounds(dy, spec.dst.height, upright.height);
        let (blocks, rem) = row.as_chunks_mut::<SIMD_LANES>();
        for (blk_idx, blk) in blocks.iter_mut().enumerate() {
            let base_dx = u32::try_from(blk_idx * SIMD_LANES).unwrap_or(0);
            let avgs: [[f32; RGB_CHANNELS]; SIMD_LANES] = std::array::from_fn(|lane| {
                let dx = base_dx + u32::try_from(lane).unwrap_or(0);
                accumulate_rgb8_linear_box_srgb(src_px, lut, dx, y_bounds, spec, upright)
            });
            *blk = quantize_rgb_tpdf_dither_lanes(
                f32x8::from(avgs.map(|[r, _, _]| r)),
                f32x8::from(avgs.map(|[_, g, _]| g)),
                f32x8::from(avgs.map(|[_, _, b]| b)),
                base_dx.cast_signed(),
                dy_i32,
            );
        }
        let rem_base = u32::try_from(blocks.len() * SIMD_LANES).unwrap_or(0);
        for (idx, slot) in rem.iter_mut().enumerate() {
            let dx = rem_base + u32::try_from(idx).unwrap_or(0);
            let avg = accumulate_rgb8_linear_box_srgb(src_px, lut, dx, y_bounds, spec, upright);
            *slot = quantize_rgb_tpdf_dither_scalar(avg, (dx.cast_signed(), dy_i32));
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    if dst_pixels >= MIN_PARALLEL_DST_PIXELS {
        out_px
            .par_chunks_exact_mut(dst_w)
            .enumerate()
            .for_each(render_row);
        return Ok(out);
    }
    out_px
        .chunks_exact_mut(dst_w)
        .enumerate()
        .for_each(render_row);
    Ok(out)
}
