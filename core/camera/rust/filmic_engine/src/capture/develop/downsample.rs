//! GPU-first (`preview_downsample.tmpl.wgsl`) and `wide` SIMD + Rayon CPU area-box downsampling
//! helpers for [`super`] and [`crate::api`].

use wide::{f32x4, f32x8};

#[cfg(not(target_arch = "wasm32"))]
use crate::gpu_compute_kernels::RgbaPixel;
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        finishing::fit_long_edge,
        image_ops::rgb_size,
        transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
    },
    constants::RGB_CHANNELS,
    gpu_compute_kernels::{
        DownsampleCrop, DownsampleCropOrientSpec, DownsampleDims, FusedBayerFinishSpec,
        cpu_downsample_float_plane_to_rgb8,
    },
    pipeline::{RgbBuffer, grading::downsample_rgb8_gpu_or_simd},
};
#[cfg(not(target_arch = "wasm32"))]
const GPU_FLOAT_DOWNSAMPLE_MIN_PIXELS: u64 = 256 * 256;
const SIMD8_LANES: usize = 8;
const SIMD4_LANES: usize = 4;

/// Policy controlling whether [`super::develop_mosaic_with_ungraded_policy`] computes and reads
/// back an ungraded UI preview buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum UngradedPreviewPolicy {
    /// Compute and return the ungraded image (downscaled directly to `plan.preview_size` when
    /// [`super::OutputGeometry::Finished`] is used).
    #[default]
    Include,
    /// Skip computing, quantizing, or reading back any ungraded buffer (`0` bytes allocated).
    Omit,
}

impl UngradedPreviewPolicy {
    /// Returns `true` when the caller requested an ungraded output/preview buffer.
    #[must_use]
    pub const fn includes_ungraded(self) -> bool {
        matches!(self, Self::Include)
    }
}

/// Converts a [`PixelSize`] to [`DownsampleDims`].
#[must_use]
pub const fn to_downsample_dims(size: PixelSize) -> DownsampleDims {
    DownsampleDims::new(size.width, size.height)
}

/// Converts a [`PixelRect`] to [`DownsampleCrop`].
#[must_use]
pub const fn to_downsample_crop(rect: PixelRect) -> DownsampleCrop {
    DownsampleCrop {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    }
}

/// Builds a [`DownsampleCropOrientSpec`] from domain geometry types.
#[must_use]
pub const fn build_downsample_spec(
    src: PixelSize,
    crop: PixelRect,
    orientation: TiffOrientation,
    dst: PixelSize,
) -> DownsampleCropOrientSpec {
    DownsampleCropOrientSpec {
        src: to_downsample_dims(src),
        crop: to_downsample_crop(crop),
        dst: to_downsample_dims(dst),
        orientation_tag: orientation.tag_value() as u32,
    }
}

/// Builds a [`FusedBayerFinishSpec`] for single-submission GPU Bayer RAW development.
#[must_use]
pub const fn build_fused_bayer_finish_spec(
    crop: PixelRect,
    orientation: TiffOrientation,
    output_size: PixelSize,
    ungraded_size: Option<PixelSize>,
) -> FusedBayerFinishSpec {
    FusedBayerFinishSpec {
        crop: to_downsample_crop(crop),
        orientation_tag: orientation.tag_value() as u32,
        output_size: to_downsample_dims(output_size),
        ungraded_size: match ungraded_size {
            Some(sz) => Some(to_downsample_dims(sz)),
            None => None,
        },
    }
}

fn validate_non_upscaling_target(source: PixelSize, target: PixelSize) -> Result<(), CaptureError> {
    if target.is_empty()
        || source.is_empty()
        || target.width > source.width
        || target.height > source.height
    {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("refusing to resize {source:?} to {target:?} (empty or upscaling)"),
        ));
    }
    Ok(())
}

/// Crops, orients, and area-downsamples packed `RGB8` on the GPU (`preview_downsample`) or
/// bit-identical `wide` SIMD + Rayon CPU fallback.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if dimensions/crop are invalid or would upscale.
pub fn crop_orient_and_downsample_rgb_buffer(
    image: &RgbBuffer,
    crop: PixelRect,
    orientation: TiffOrientation,
    target: PixelSize,
) -> Result<RgbBuffer, CaptureError> {
    let source = rgb_size(image);
    let spec = build_downsample_spec(source, crop, orientation, target);
    let pixels = downsample_rgb8_gpu_or_simd(&image.pixels, spec)
        .map_err(|msg| CaptureError::new(CaptureErrorKind::InvalidInput, msg))?;
    Ok(RgbBuffer {
        width: target.width,
        height: target.height,
        pixels,
    })
}

/// Area-downsamples an upright [`RgbBuffer`] to `target` using the GPU `preview_downsample`
/// compute pass (when hardware GPU is active) or the bit-identical `wide` SIMD + Rayon CPU pass.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] when `target` is empty or larger than `image`.
pub fn downsample_rgb_buffer(
    image: &RgbBuffer,
    target: PixelSize,
) -> Result<RgbBuffer, CaptureError> {
    let source = rgb_size(image);
    validate_non_upscaling_target(source, target)?;
    if source == target {
        return Ok(image.clone());
    }
    crop_orient_and_downsample_rgb_buffer(
        image,
        PixelRect::full(source),
        TiffOrientation::TopLeft,
        target,
    )
}

/// Owned counterpart of [`downsample_rgb_buffer`], returning `image` with zero copy when its
/// dimensions already equal `target`.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] when `target` is empty or larger than `image`.
pub fn downsample_rgb_buffer_owned(
    image: RgbBuffer,
    target: PixelSize,
) -> Result<RgbBuffer, CaptureError> {
    let source = rgb_size(&image);
    validate_non_upscaling_target(source, target)?;
    if source == target {
        return Ok(image);
    }
    downsample_rgb_buffer(&image, target)
}

/// Area-downsamples a finished display-referred sRGB [`RgbBuffer`] into a UI preview thumbnail at
/// `target` using exact fractional area-weighted sRGB box filtering
/// ([`crate::capture::image_ops::downscaled_srgb_box`]).
///
/// Keeps UI preview thumbnail colors bit-faithful to the full-resolution JPEG across high-ISO
/// noisy shadows and heavy film grain without linear-light Jensen lift (`OETF(E[EOTF(X)]) > E[X]`)
/// or negative-lobe clipping bias near black.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] when `target` is empty or larger than `image`, or
/// [`CaptureErrorKind::Develop`] if resizing fails.
pub fn downsample_ui_preview_rgb_buffer(
    image: &RgbBuffer,
    target: PixelSize,
) -> Result<RgbBuffer, CaptureError> {
    crate::capture::image_ops::downscaled_srgb_box(image, target)
}

/// Owned counterpart of [`downsample_ui_preview_rgb_buffer`], returning `image` with zero copy
/// when its dimensions already equal `target`.
///
/// # Errors
///
/// See [`downsample_ui_preview_rgb_buffer`].
pub fn downsample_ui_preview_rgb_buffer_owned(
    image: RgbBuffer,
    target: PixelSize,
) -> Result<RgbBuffer, CaptureError> {
    let source = rgb_size(&image);
    validate_non_upscaling_target(source, target)?;
    if source == target {
        return Ok(image);
    }
    downsample_ui_preview_rgb_buffer(&image, target)
}

/// Crops, applies `orientation`, and area-downsamples a 32-bit `[f32; 3]` plane directly into an
/// 8-bit [`RgbBuffer`] of `target` size, dispatching GPU `preview_downsample` when a hardware GPU
/// is active above `GPU_FLOAT_DOWNSAMPLE_MIN_PIXELS` and falling back to SIMD + Rayon CPU.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `plane` or `spec` dimensions are inconsistent.
pub fn crop_orient_and_downsample_float_plane(
    plane: &[[f32; RGB_CHANNELS]],
    source: PixelSize,
    crop: PixelRect,
    orientation: TiffOrientation,
    target: PixelSize,
) -> Result<RgbBuffer, CaptureError> {
    let spec = build_downsample_spec(source, crop, orientation, target);
    #[cfg(not(target_arch = "wasm32"))]
    if source.pixel_count() >= GPU_FLOAT_DOWNSAMPLE_MIN_PIXELS
        && let Ok(src_pixels) = usize::try_from(source.pixel_count())
        && plane.len() >= src_pixels
        && let Some((pipeline, backend_name)) = crate::pipeline::grading::try_get_compute_pipeline()
        && crate::pipeline::grading::is_hardware_gpu_device(pipeline.device())
    {
        use rayon::prelude::*;
        let rgba: Vec<RgbaPixel> = plane[..src_pixels]
            .par_iter()
            .map(|&[r, g, b]| [r, g, b, 1.0])
            .collect();
        match pipeline.gpu_downsample_rgba_f32(&rgba, spec) {
            Ok(pixels) => {
                return Ok(RgbBuffer {
                    width: target.width,
                    height: target.height,
                    pixels,
                });
            }
            Err(err) => {
                log::warn!(
                    "GPU preview_downsample(RGBA32F) failed on {backend_name} ({source:?} -> {target:?}), falling back to CPU: {err}"
                );
            }
        }
    }
    let pixels = cpu_downsample_float_plane_to_rgb8(plane, spec)
        .map_err(|msg| CaptureError::new(CaptureErrorKind::InvalidInput, msg))?;
    Ok(RgbBuffer {
        width: target.width,
        height: target.height,
        pixels,
    })
}

#[inline]
fn sum_rgb_row_slice_simd(slice: &[[f32; RGB_CHANNELS]]) -> [f32; RGB_CHANNELS] {
    let mut r_sum = 0.0_f32;
    let mut g_sum = 0.0_f32;
    let mut b_sum = 0.0_f32;
    let mut i = 0_usize;

    if slice.len() >= SIMD8_LANES {
        let mut r_acc = f32x8::ZERO;
        let mut g_acc = f32x8::ZERO;
        let mut b_acc = f32x8::ZERO;
        while i + SIMD8_LANES <= slice.len() {
            let chunk = &slice[i..i + SIMD8_LANES];
            r_acc += f32x8::from([
                chunk[0][0],
                chunk[1][0],
                chunk[2][0],
                chunk[3][0],
                chunk[4][0],
                chunk[5][0],
                chunk[6][0],
                chunk[7][0],
            ]);
            g_acc += f32x8::from([
                chunk[0][1],
                chunk[1][1],
                chunk[2][1],
                chunk[3][1],
                chunk[4][1],
                chunk[5][1],
                chunk[6][1],
                chunk[7][1],
            ]);
            b_acc += f32x8::from([
                chunk[0][2],
                chunk[1][2],
                chunk[2][2],
                chunk[3][2],
                chunk[4][2],
                chunk[5][2],
                chunk[6][2],
                chunk[7][2],
            ]);
            i += SIMD8_LANES;
        }
        r_sum += r_acc.reduce_add();
        g_sum += g_acc.reduce_add();
        b_sum += b_acc.reduce_add();
    }

    if i + SIMD4_LANES <= slice.len() {
        let chunk = &slice[i..i + SIMD4_LANES];
        r_sum += f32x4::from([chunk[0][0], chunk[1][0], chunk[2][0], chunk[3][0]]).reduce_add();
        g_sum += f32x4::from([chunk[0][1], chunk[1][1], chunk[2][1], chunk[3][1]]).reduce_add();
        b_sum += f32x4::from([chunk[0][2], chunk[1][2], chunk[2][2], chunk[3][2]]).reduce_add();
        i += SIMD4_LANES;
    }

    for px in &slice[i..] {
        r_sum += px[0];
        g_sum += px[1];
        b_sum += px[2];
    }
    [r_sum, g_sum, b_sum]
}

fn box_downscale_float_plane_slice(
    plane: &[[f32; RGB_CHANNELS]],
    size: PixelSize,
    dst_size: PixelSize,
) -> Vec<[f32; RGB_CHANNELS]> {
    let src_w = u64::from(size.width);
    let src_h = u64::from(size.height);
    let dst_w = u64::from(dst_size.width);
    let dst_h = u64::from(dst_size.height);
    let in_cols = size.width as usize;
    let in_rows = size.height as usize;
    let out_cols = dst_size.width as usize;
    let out_rows = dst_size.height as usize;
    let mut downscaled = vec![[0.0_f32; RGB_CHANNELS]; out_cols.saturating_mul(out_rows)];
    let x_spans: Vec<(usize, usize)> = (0..out_cols)
        .map(|dst_x| {
            let dx = dst_x as u64;
            let x0 = usize::try_from((dx * src_w) / dst_w)
                .unwrap_or(0)
                .min(in_cols.saturating_sub(1));
            let x1 = usize::try_from(((dx + 1) * src_w).div_ceil(dst_w))
                .unwrap_or(in_cols)
                .min(in_cols)
                .max(x0 + 1);
            (x0, x1)
        })
        .collect();

    let process_row = |(dst_y, dst_row): (usize, &mut [[f32; RGB_CHANNELS]])| {
        let dy = dst_y as u64;
        let y0 = usize::try_from((dy * src_h) / dst_h)
            .unwrap_or(0)
            .min(in_rows.saturating_sub(1));
        let y1 = usize::try_from(((dy + 1) * src_h).div_ceil(dst_h))
            .unwrap_or(in_rows)
            .min(in_rows)
            .max(y0 + 1);
        let box_h = y1 - y0;
        for (&(x0, x1), slot) in x_spans.iter().zip(dst_row.iter_mut()) {
            let mut sum = [0.0_f32; RGB_CHANNELS];
            for sy in y0..y1 {
                let row_start = sy.saturating_mul(in_cols);
                let row_sum = sum_rgb_row_slice_simd(
                    &plane[row_start.saturating_add(x0)..row_start.saturating_add(x1)],
                );
                sum[0] += row_sum[0];
                sum[1] += row_sum[1];
                sum[2] += row_sum[2];
            }
            let sample_count = box_h.saturating_mul(x1 - x0).max(1);
            // SAFETY-OF-CAST: `sample_count >= 1` is a positive pixel-box count; `f32`'s
            // 24-bit significand (~1.67e7) represents box areas up to 4096x4096 exactly.
            #[expect(
                clippy::cast_precision_loss,
                reason = "bounded positive pixel box-filter area divisor"
            )]
            let inv_count = 1.0_f32 / (sample_count as f32);
            *slot = [sum[0] * inv_count, sum[1] * inv_count, sum[2] * inv_count];
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        downscaled
            .par_chunks_exact_mut(out_cols)
            .enumerate()
            .for_each(process_row);
    }
    #[cfg(target_arch = "wasm32")]
    {
        downscaled
            .chunks_exact_mut(out_cols)
            .enumerate()
            .for_each(process_row);
    }
    downscaled
}

/// Area-downsamples an upright `[f32; 3]` plane directly to `target` in linear float space
/// without allocating a full-resolution intermediate buffer.
pub(crate) fn downsample_float_plane_to_size(
    plane: &[[f32; RGB_CHANNELS]],
    source: PixelSize,
    target: PixelSize,
) -> Result<Vec<[f32; RGB_CHANNELS]>, CaptureError> {
    validate_non_upscaling_target(source, target)?;
    let expected = usize::try_from(source.pixel_count()).map_err(|_| {
        CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("float plane pixel count overflow for {source:?}"),
        )
    })?;
    if plane.len() < expected {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!(
                "float plane length {} shorter than {source:?} ({expected} pixels)",
                plane.len()
            ),
        ));
    }
    if source == target {
        return Ok(plane[..expected].to_vec());
    }
    Ok(box_downscale_float_plane_slice(
        &plane[..expected],
        source,
        target,
    ))
}

/// Area-downsamples an `[f32; 3]` plane so its long edge is at most `max_long_edge`, returning
/// `plane` unchanged when already within `max_long_edge`.
#[must_use]
pub(in crate::capture) fn downscale_float_plane_to_fit(
    plane: Vec<[f32; RGB_CHANNELS]>,
    size: PixelSize,
    max_long_edge: u32,
) -> (Vec<[f32; RGB_CHANNELS]>, PixelSize) {
    let dst_size = fit_long_edge(size, max_long_edge);
    if dst_size == size || dst_size.width == 0 || dst_size.height == 0 {
        return (plane, size);
    }
    let downscaled = box_downscale_float_plane_slice(&plane, size, dst_size);
    (downscaled, dst_size)
}

pub(super) fn downscale_and_orient_float_plane(
    plane: Vec<[f32; RGB_CHANNELS]>,
    size: PixelSize,
    orientation: TiffOrientation,
    max_long_edge: u32,
) -> Result<(Vec<[f32; RGB_CHANNELS]>, PixelSize), CaptureError> {
    let (downscaled_plane, downscaled_size) =
        downscale_float_plane_to_fit(plane, size, max_long_edge);
    if orientation == TiffOrientation::TopLeft {
        Ok((downscaled_plane, downscaled_size))
    } else {
        orient_region(
            &downscaled_plane,
            1,
            downscaled_size,
            PixelRect::full(downscaled_size),
            orientation,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simd_box_downscale_matches_scalar_reference_across_box_widths() {
        let src = PixelSize {
            width: 39,
            height: 27,
        };
        let plane: Vec<[f32; RGB_CHANNELS]> = (0..(src.width * src.height))
            .map(|idx| {
                #[expect(clippy::cast_precision_loss, reason = "small test index fits in f32")]
                let f = idx as f32 / 1053.0;
                [f, (1.0 - f) * 0.8, (f * 3.7).fract()]
            })
            .collect();
        for dst in [
            PixelSize {
                width: 19,
                height: 13,
            },
            PixelSize {
                width: 7,
                height: 5,
            },
            PixelSize {
                width: 3,
                height: 3,
            },
        ] {
            let simd = downsample_float_plane_to_size(&plane, src, dst).expect("simd box");
            assert_eq!(simd.len(), (dst.width * dst.height) as usize);
            let src_w = u64::from(src.width);
            let src_h = u64::from(src.height);
            let dst_w = u64::from(dst.width);
            let dst_h = u64::from(dst.height);
            for dy in 0..dst.height {
                let y0 = usize::try_from((u64::from(dy) * src_h) / dst_h).unwrap_or(0);
                let y1 = usize::try_from((u64::from(dy + 1) * src_h).div_ceil(dst_h))
                    .unwrap_or(src.height as usize)
                    .min(src.height as usize);
                for dx in 0..dst.width {
                    let x0 = usize::try_from((u64::from(dx) * src_w) / dst_w).unwrap_or(0);
                    let x1 = usize::try_from((u64::from(dx + 1) * src_w).div_ceil(dst_w))
                        .unwrap_or(src.width as usize)
                        .min(src.width as usize);
                    let mut sum = [0.0_f64; RGB_CHANNELS];
                    let mut cnt = 0_u64;
                    for sy in y0..y1 {
                        for sx in x0..x1 {
                            let px = plane[sy * src.width as usize + sx];
                            for ch in 0..RGB_CHANNELS {
                                sum[ch] += f64::from(px[ch]);
                            }
                            cnt += 1;
                        }
                    }
                    let got = simd[(dy * dst.width + dx) as usize];
                    for ch in 0..RGB_CHANNELS {
                        #[expect(
                            clippy::cast_precision_loss,
                            reason = "tiny box count fits in f64"
                        )]
                        let expected = sum[ch] / cnt as f64;
                        assert!(
                            (f64::from(got[ch]) - expected).abs() < 1.0e-5,
                            "box mismatch ({dst:?}) at ({dx},{dy}) ch={ch}: got={} expected={expected}",
                            got[ch]
                        );
                    }
                }
            }
        }
    }
}
