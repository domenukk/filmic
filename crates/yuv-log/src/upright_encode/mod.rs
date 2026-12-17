//! Safe `wide::i32x8` weighted `RGB8` and upright-rotated (`0°`/`90°`/`180°`/`270°`) `YUV420`
//! (`NV12`, `NV21`, `I420`, 10-bit `P010`) encoders.
//!
//! Camera `Y'CbCr` -> encoder `Y'CbCr` conversion composes the fixed-point BT.601 camera decode
//! with the BT.709 limited-range 8-bit SDR or full-range 10-bit `P010` Log encoder weights into
//! a single affine fixed-point pass per component without an intermediate `RGB8` round-trip.

mod composed;
mod rgb;
mod weights;

use std::sync::{Mutex, PoisonError};

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;

pub use composed::UprightYuvEncoder;
pub use rgb::{RgbYuvEncodeRequest, RgbYuvRowEncoder, YuvResampleMode};
pub use weights::{
    CHROMA_SUBSAMPLING, ChromaPlacement, EncodedSample, P010_BIT_SHIFT, P010_BYTES_PER_SAMPLE,
    SAMPLE_BLOCK_BYTES, SIMD_LANES, SimdLanes, U_LOG_WEIGHTS, U_SDR_WEIGHTS, V_LOG_WEIGHTS,
    V_SDR_WEIGHTS, Y_LOG_WEIGHTS, Y_SDR_WEIGHTS, YuvWeights, compute_aspect_crop_window,
    saturate_u8, saturate_u16,
};

use crate::{
    UprightYuv420, Yuv420Sampler, YuvLogError, YuvPlane, YuvSampleFormat, YuvToRgbParams,
    cached_oriented_axis_luts,
};

#[cfg(test)]
mod tests;

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_ROWS_PER_TASK: usize = 8;

static UPRIGHT_ENCODE_POOL: Mutex<Option<UprightYuv420>> = Mutex::new(None);

/// Mutable destination byte plane with row and sample byte strides.
#[derive(Debug)]
pub struct YuvPlaneMut<'a> {
    /// Backing mutable plane bytes.
    pub data: &'a mut [u8],
    /// Byte distance between consecutive rows.
    pub row_stride: usize,
    /// Byte distance between consecutive samples in a row.
    pub pixel_stride: usize,
}

/// Safe mutable destination for encoded `U` (`Cb`) and `V` (`Cr`) chroma planes.
#[derive(Debug)]
pub enum ChromaTargetMut<'a> {
    /// Semi-planar / interleaved `U`/`V` buffer (`NV12`, `NV21`, `P010`, or strided hardware UV).
    Interleaved {
        /// Mutable interleaved chroma plane bytes.
        data: &'a mut [u8],
        /// Byte distance between consecutive chroma rows.
        row_stride: usize,
        /// Byte offsets and sample strides of `U` and `V` within each row.
        placement: ChromaPlacement,
    },
    /// Disjoint planar `U` and `V` buffers (`I420` or 3-plane strided `YUV_420_888`).
    Planar {
        /// Destination `U` (`Cb`) plane.
        u: YuvPlaneMut<'a>,
        /// Destination `V` (`Cr`) plane.
        v: YuvPlaneMut<'a>,
    },
}

/// Destination of a single encoded chroma row passed to [`YuvRowEncoder::chroma_row`].
#[derive(Debug)]
pub enum ChromaRowMut<'a> {
    /// `U` and `V` interleaved inside one row slice according to [`ChromaPlacement`].
    Interleaved(&'a mut [u8], ChromaPlacement),
    /// Disjoint planar `U` and `V` row slices.
    Planar {
        /// Mutable `U` (`Cb`) row bytes.
        u: &'a mut [u8],
        /// Mutable `V` (`Cr`) row bytes.
        v: &'a mut [u8],
        /// Byte stride between consecutive `U` samples.
        u_pixel_stride: usize,
        /// Byte stride between consecutive `V` samples.
        v_pixel_stride: usize,
    },
}

/// Interleaved chroma pair byte ordering for contiguous semi-planar buffers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SemiPlanarChromaOrder {
    /// `U` followed by `V` (`NV12` / `P010`).
    Uv,
    /// `V` followed by `U` (`NV21`).
    Vu,
}

impl SemiPlanarChromaOrder {
    /// Constructs the packed [`ChromaPlacement`] for `format`.
    #[must_use]
    pub const fn placement(self, format: YuvSampleFormat) -> ChromaPlacement {
        let pair_stride = CHROMA_SUBSAMPLING * format.bytes_per_sample();
        match self {
            Self::Uv => ChromaPlacement::semi_planar_uv(format, pair_stride),
            Self::Vu => ChromaPlacement::semi_planar_vu(format, pair_stride),
        }
    }
}

fn min_plane_bytes(
    rows: usize,
    cols: usize,
    row_stride: usize,
    pixel_stride: usize,
    offset: usize,
    bps: usize,
) -> Result<usize, YuvLogError> {
    if rows == 0 || cols == 0 {
        return Err(YuvLogError::InvalidDimensions(
            "destination YUV plane dimensions must be positive".to_owned(),
        ));
    }
    if pixel_stride < bps {
        return Err(YuvLogError::BufferMismatch(format!(
            "pixel_stride {pixel_stride} is smaller than bytes_per_sample {bps}"
        )));
    }
    let active_row = offset
        .checked_add((cols - 1).checked_mul(pixel_stride).ok_or_else(|| {
            YuvLogError::InvalidDimensions("destination row byte width overflow".to_owned())
        })?)
        .and_then(|v| v.checked_add(bps))
        .ok_or_else(|| {
            YuvLogError::InvalidDimensions("destination row byte width overflow".to_owned())
        })?;
    if row_stride < active_row {
        return Err(YuvLogError::BufferMismatch(format!(
            "row_stride {row_stride} is smaller than active row width {active_row}"
        )));
    }
    (rows - 1)
        .checked_mul(row_stride)
        .and_then(|base| base.checked_add(active_row))
        .ok_or_else(|| {
            YuvLogError::InvalidDimensions("destination plane byte extent overflow".to_owned())
        })
}

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_PLANE_BYTES: usize = 65_536 * 3;

fn for_each_plane_row_mut<F>(plane: &mut [u8], row_stride: usize, max_rows: usize, write_row: F)
where
    F: Fn(usize, &mut [u8]) + Sync + Send,
{
    let stride = row_stride.max(1);
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if max_rows.saturating_mul(stride) >= MIN_PARALLEL_PLANE_BYTES
        && max_rows >= MIN_ROWS_PER_TASK * 2
    {
        plane
            .par_chunks_mut(stride)
            .take(max_rows)
            .enumerate()
            .with_min_len(MIN_ROWS_PER_TASK)
            .for_each(|(index, row)| write_row(index, row));
        return;
    }
    plane
        .chunks_mut(stride)
        .take(max_rows)
        .enumerate()
        .for_each(|(index, row)| write_row(index, row));
}

fn validate_interleaved_chroma(
    data_len: usize,
    row_stride: usize,
    placement: ChromaPlacement,
    (ch, cw, bps): (usize, usize, usize),
) -> Result<(), YuvLogError> {
    let min_u = min_plane_bytes(
        ch,
        cw,
        row_stride,
        placement.u_pixel_stride,
        placement.u_offset,
        bps,
    )?;
    let min_v = min_plane_bytes(
        ch,
        cw,
        row_stride,
        placement.v_pixel_stride,
        placement.v_offset,
        bps,
    )?;
    let required_bytes = min_u.max(min_v);
    if data_len < required_bytes {
        return Err(YuvLogError::BufferMismatch(format!(
            "interleaved UV plane length {data_len} is smaller than required {required_bytes} bytes",
        )));
    }
    Ok(())
}

fn validate_planar_chroma(
    u: &YuvPlaneMut<'_>,
    v: &YuvPlaneMut<'_>,
    format: YuvSampleFormat,
    (ch, cw, bps): (usize, usize, usize),
) -> Result<(usize, usize), YuvLogError> {
    if u.pixel_stride == 0 || v.pixel_stride == 0 {
        return Err(YuvLogError::BufferMismatch(
            "planar chroma pixel_stride must be non-zero".to_owned(),
        ));
    }
    let u_ps = format.chroma_pixel_stride(u.pixel_stride);
    let v_ps = format.chroma_pixel_stride(v.pixel_stride);
    let min_u = min_plane_bytes(ch, cw, u.row_stride, u_ps, 0, bps)?;
    let min_v = min_plane_bytes(ch, cw, v.row_stride, v_ps, 0, bps)?;
    if u.data.len() < min_u || v.data.len() < min_v {
        return Err(YuvLogError::BufferMismatch(format!(
            "planar chroma buffers ({}, {}) shorter than required ({min_u}, {min_v})",
            u.data.len(),
            v.data.len()
        )));
    }
    Ok((u_ps, v_ps))
}

fn encode_planar_chroma_rows<E: YuvRowEncoder + ?Sized>(
    encoder: &E,
    u: &mut YuvPlaneMut<'_>,
    v: &mut YuvPlaneMut<'_>,
    ch: usize,
    (u_ps, v_ps): (usize, usize),
) {
    let write_row = |(uv_row, (u_row, v_row)): (usize, (&mut [u8], &mut [u8]))| {
        encoder.chroma_row(
            uv_row,
            ChromaRowMut::Planar {
                u: u_row,
                v: v_row,
                u_pixel_stride: u_ps,
                v_pixel_stride: v_ps,
            },
        );
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    u.data
        .par_chunks_mut(u.row_stride)
        .take(ch)
        .zip(v.data.par_chunks_mut(v.row_stride).take(ch))
        .enumerate()
        .with_min_len(MIN_ROWS_PER_TASK)
        .for_each(write_row);
    #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
    u.data
        .chunks_mut(u.row_stride)
        .take(ch)
        .zip(v.data.chunks_mut(v.row_stride).take(ch))
        .enumerate()
        .for_each(write_row);
}

/// Row-oriented YUV plane encoder shared by [`UprightYuvEncoder`] and [`RgbYuvRowEncoder`].
pub trait YuvRowEncoder: Sync {
    /// Destination luma width in pixels.
    fn dst_w(&self) -> usize;

    /// Destination luma height in pixels.
    fn dst_h(&self) -> usize;

    /// Encoded output sample format (`Sdr8` or `Log10`).
    fn format(&self) -> YuvSampleFormat;

    /// Encodes destination luma row `dy` into `row` (`pixel_stride` bytes between samples),
    /// skipping samples past `row.len()`.
    fn luma_row(&self, dy: usize, row: &mut [u8], pixel_stride: usize);

    /// Encodes destination chroma row `uv_row` (covering luma rows `2 * uv_row..=min(2 * uv_row +
    /// 1, dst_h - 1)`) into `out`, skipping samples past slice bounds.
    fn chroma_row(&self, uv_row: usize, out: ChromaRowMut<'_>);

    /// Number of 4:2:0 subsampled chroma rows (`ceil(dst_h / 2)`).
    fn chroma_rows(&self) -> usize {
        self.dst_h().div_ceil(CHROMA_SUBSAMPLING)
    }

    /// Validates and encodes all luma and chroma rows into `y_plane` and `chroma`.
    ///
    /// # Errors
    ///
    /// Returns [`YuvLogError::InvalidDimensions`] for zero/overflowing dimensions, and
    /// [`YuvLogError::BufferMismatch`] if any destination plane buffer or stride is undersized.
    fn encode_into_planes(
        &self,
        y_plane: &mut YuvPlaneMut<'_>,
        chroma: &mut ChromaTargetMut<'_>,
    ) -> Result<(), YuvLogError> {
        let format = self.format();
        let bps = format.bytes_per_sample();
        let (dst_w, dst_h) = (self.dst_w(), self.dst_h());
        let min_y = min_plane_bytes(
            dst_h,
            dst_w,
            y_plane.row_stride,
            y_plane.pixel_stride,
            0,
            bps,
        )?;
        if y_plane.data.len() < min_y {
            return Err(YuvLogError::BufferMismatch(format!(
                "Y plane length {} is smaller than required {min_y} bytes",
                y_plane.data.len()
            )));
        }
        let dims = (self.chroma_rows(), dst_w.div_ceil(CHROMA_SUBSAMPLING), bps);
        match chroma {
            ChromaTargetMut::Interleaved {
                data,
                row_stride,
                placement,
            } => {
                validate_interleaved_chroma(data.len(), *row_stride, *placement, dims)?;
                for_each_plane_row_mut(y_plane.data, y_plane.row_stride, dst_h, |dy, row| {
                    self.luma_row(dy, row, y_plane.pixel_stride);
                });
                let place = *placement;
                for_each_plane_row_mut(data, *row_stride, dims.0, |uv_row, row| {
                    self.chroma_row(uv_row, ChromaRowMut::Interleaved(row, place));
                });
            }
            ChromaTargetMut::Planar { u, v } => {
                let strides = validate_planar_chroma(u, v, format, dims)?;
                for_each_plane_row_mut(y_plane.data, y_plane.row_stride, dst_h, |dy, row| {
                    self.luma_row(dy, row, y_plane.pixel_stride);
                });
                encode_planar_chroma_rows(self, u, v, dims.0, strides);
            }
        }
        Ok(())
    }

    /// Encodes one contiguous semi-planar (`NV12` / `NV21` / `P010`) frame into `out_buf`,
    /// returning the exact byte count written.
    ///
    /// # Errors
    ///
    /// Returns [`YuvLogError::InvalidDimensions`] for zero/overflowing dimensions, and
    /// [`YuvLogError::BufferMismatch`] when `out_buf` is smaller than required.
    fn encode_into_semi_planar_buffer(
        &self,
        chroma_order: SemiPlanarChromaOrder,
        out_buf: &mut [u8],
    ) -> Result<usize, YuvLogError> {
        let format = self.format();
        let bps = format.bytes_per_sample();
        let (dst_w, dst_h) = (self.dst_w(), self.dst_h());
        let y_row_bytes = dst_w.checked_mul(bps).ok_or_else(|| {
            YuvLogError::InvalidDimensions("luma row byte size overflow".to_owned())
        })?;
        let y_bytes = y_row_bytes.checked_mul(dst_h).ok_or_else(|| {
            YuvLogError::InvalidDimensions("luma plane byte size overflow".to_owned())
        })?;
        let uv_row_bytes = dst_w
            .div_ceil(CHROMA_SUBSAMPLING)
            .checked_mul(CHROMA_SUBSAMPLING * bps)
            .ok_or_else(|| {
                YuvLogError::InvalidDimensions("chroma row byte size overflow".to_owned())
            })?;
        let uv_bytes = uv_row_bytes
            .checked_mul(self.chroma_rows())
            .ok_or_else(|| {
                YuvLogError::InvalidDimensions("chroma plane byte size overflow".to_owned())
            })?;
        let total = y_bytes.checked_add(uv_bytes).ok_or_else(|| {
            YuvLogError::InvalidDimensions("semi-planar frame byte size overflow".to_owned())
        })?;
        if out_buf.len() < total {
            return Err(YuvLogError::BufferMismatch(format!(
                "semi-planar buffer length {} is smaller than required {total} bytes",
                out_buf.len()
            )));
        }
        let (y_slice, uv_slice) = out_buf[..total].split_at_mut(y_bytes);
        let mut y_plane = YuvPlaneMut {
            data: y_slice,
            row_stride: y_row_bytes,
            pixel_stride: bps,
        };
        let mut chroma = ChromaTargetMut::Interleaved {
            data: uv_slice,
            row_stride: uv_row_bytes,
            placement: chroma_order.placement(format),
        };
        self.encode_into_planes(&mut y_plane, &mut chroma)?;
        Ok(total)
    }
}

fn with_gathered_upright<R>(
    [y, u, v]: [YuvPlane<'_>; 3],
    params: &YuvToRgbParams,
    format: YuvSampleFormat,
    encode: impl FnOnce(&UprightYuvEncoder<'_>) -> Result<R, YuvLogError>,
) -> Result<R, YuvLogError> {
    if params.src_width == 0
        || params.src_height == 0
        || params.target_width == 0
        || params.target_height == 0
    {
        return Err(YuvLogError::InvalidDimensions(format!(
            "YUV420 source/target dimensions must be positive (src={}x{}, dst={}x{})",
            params.src_width, params.src_height, params.target_width, params.target_height
        )));
    }
    if params.sensor_orientation_degrees.rem_euclid(90) != 0 {
        return Err(YuvLogError::InvalidDimensions(format!(
            "sensor_orientation_degrees must be a multiple of 90, got {}",
            params.sensor_orientation_degrees
        )));
    }
    if y.data.is_empty() || u.data.is_empty() || v.data.is_empty() {
        return Err(YuvLogError::BufferMismatch(
            "source YUV420 planes must be non-empty".to_owned(),
        ));
    }
    let (dst_w, dst_h) = (params.target_width as usize, params.target_height as usize);
    let luts = cached_oriented_axis_luts(params);
    let sampler = Yuv420Sampler::new(y, u, v, &luts, dst_w, dst_h).ok_or_else(|| {
        YuvLogError::BufferMismatch(
            "source YUV420 planes are shorter than required by sampling geometry".to_owned(),
        )
    })?;
    let mut upright = UPRIGHT_ENCODE_POOL
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .unwrap_or_default();
    let result = if sampler.gather_upright(dst_w, dst_h, &mut upright) {
        UprightYuvEncoder::new(&upright, format).and_then(|enc| encode(&enc))
    } else {
        Err(YuvLogError::BufferMismatch(
            "failed to gather upright YUV420 tiles".to_owned(),
        ))
    };
    *UPRIGHT_ENCODE_POOL
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(upright);
    result
}

/// Encodes pre-gathered [`UprightYuv420`] camera planes into `dst_y` and `dst_chroma`.
///
/// # Errors
///
/// Returns [`YuvLogError::InvalidDimensions`] or [`YuvLogError::BufferMismatch`] on invalid
/// source/destination sizes or strides.
pub fn encode_upright_yuv_to_planes(
    frame: &UprightYuv420,
    format: YuvSampleFormat,
    dst_y: &mut YuvPlaneMut<'_>,
    dst_chroma: &mut ChromaTargetMut<'_>,
) -> Result<(), YuvLogError> {
    UprightYuvEncoder::new(frame, format)?.encode_into_planes(dst_y, dst_chroma)
}

/// Encodes pre-gathered [`UprightYuv420`] camera planes into a contiguous semi-planar buffer
/// (`NV12` / `NV21` / `P010`), returning the exact byte count written.
///
/// # Errors
///
/// Returns [`YuvLogError::InvalidDimensions`] or [`YuvLogError::BufferMismatch`] on invalid
/// dimensions or undersized `out_buf`.
pub fn encode_upright_yuv_to_semi_planar_buffer(
    frame: &UprightYuv420,
    format: YuvSampleFormat,
    chroma_order: SemiPlanarChromaOrder,
    out_buf: &mut [u8],
) -> Result<usize, YuvLogError> {
    UprightYuvEncoder::new(frame, format)?.encode_into_semi_planar_buffer(chroma_order, out_buf)
}

/// Gathers rotated (`0°`/`90°`/`180°`/`270°`), mirrored, and center-cropped `YUV420` camera planes
/// `[y, u, v]` and encodes them directly into `dst_y` and `dst_chroma` (`NV12`, `NV21`, `I420`, or
/// 10-bit `P010`).
///
/// # Errors
///
/// Returns [`YuvLogError::InvalidDimensions`] for invalid dimensions or non-90° rotation, and
/// [`YuvLogError::BufferMismatch`] for undersized source or destination planes.
pub fn encode_yuv420_to_yuv_planes(
    planes: [YuvPlane<'_>; 3],
    params: &YuvToRgbParams,
    format: YuvSampleFormat,
    dst_y: &mut YuvPlaneMut<'_>,
    dst_chroma: &mut ChromaTargetMut<'_>,
) -> Result<(), YuvLogError> {
    with_gathered_upright(planes, params, format, |enc| {
        enc.encode_into_planes(dst_y, dst_chroma)
    })
}

/// Gathers rotated (`0°`/`90°`/`180°`/`270°`) `YUV420` camera planes `[y, u, v]` and encodes them
/// into one contiguous semi-planar (`NV12`, `NV21`, or 10-bit `P010`) buffer.
///
/// # Errors
///
/// Returns [`YuvLogError::InvalidDimensions`] or [`YuvLogError::BufferMismatch`] on invalid
/// geometry or undersized source/destination buffers.
pub fn encode_yuv420_to_semi_planar_buffer(
    planes: [YuvPlane<'_>; 3],
    params: &YuvToRgbParams,
    format: YuvSampleFormat,
    chroma_order: SemiPlanarChromaOrder,
    out_buf: &mut [u8],
) -> Result<usize, YuvLogError> {
    with_gathered_upright(planes, params, format, |enc| {
        enc.encode_into_semi_planar_buffer(chroma_order, out_buf)
    })
}

/// Encodes packed `RGB8` (`request`) into `dst_y` and `dst_chroma` (`NV12`, `NV21`, `I420`, or
/// 10-bit `P010`) using `0°` center-cropped nearest-neighbor sampling (bit-exact with the video
/// bridge CPU kernel).
///
/// # Errors
///
/// Returns [`YuvLogError::InvalidDimensions`] or [`YuvLogError::BufferMismatch`] on invalid
/// dimensions or undersized buffers.
pub fn encode_rgb8_to_yuv_planes(
    request: &RgbYuvEncodeRequest<'_>,
    dst_y: &mut YuvPlaneMut<'_>,
    dst_chroma: &mut ChromaTargetMut<'_>,
) -> Result<(), YuvLogError> {
    RgbYuvRowEncoder::new(request)?.encode_into_planes(dst_y, dst_chroma)
}

/// Encodes packed `RGB8` (`request`) with clockwise `rotation_degrees` (`0`/`90`/`180`/`270`) and
/// selectable [`YuvResampleMode`] (`Nearest` or `Bilinear`) into `dst_y` and `dst_chroma`.
///
/// # Errors
///
/// Returns [`YuvLogError::InvalidDimensions`] or [`YuvLogError::BufferMismatch`] on invalid
/// dimensions, non-90° rotation, or undersized buffers.
pub fn encode_rgb8_oriented_to_yuv_planes(
    request: &RgbYuvEncodeRequest<'_>,
    rotation_degrees: i32,
    resample: YuvResampleMode,
    dst_y: &mut YuvPlaneMut<'_>,
    dst_chroma: &mut ChromaTargetMut<'_>,
) -> Result<(), YuvLogError> {
    RgbYuvRowEncoder::new_with_options(request, rotation_degrees, resample)?
        .encode_into_planes(dst_y, dst_chroma)
}

/// Encodes packed `RGB8` (`request`) into a contiguous semi-planar (`NV12`, `NV21`, or 10-bit
/// `P010`) buffer, returning the byte count written.
///
/// # Errors
///
/// Returns [`YuvLogError::InvalidDimensions`] or [`YuvLogError::BufferMismatch`] on invalid
/// dimensions or undersized buffers.
pub fn encode_rgb8_to_semi_planar_buffer(
    request: &RgbYuvEncodeRequest<'_>,
    chroma_order: SemiPlanarChromaOrder,
    out_buf: &mut [u8],
) -> Result<usize, YuvLogError> {
    RgbYuvRowEncoder::new(request)?.encode_into_semi_planar_buffer(chroma_order, out_buf)
}

/// Encodes packed `RGB8` (`request`) with clockwise `rotation_degrees` (`0`/`90`/`180`/`270`) and
/// selectable [`YuvResampleMode`] into a contiguous semi-planar buffer.
///
/// # Errors
///
/// Returns [`YuvLogError::InvalidDimensions`] or [`YuvLogError::BufferMismatch`] on invalid
/// dimensions, non-90° rotation, or undersized buffers.
pub fn encode_rgb8_oriented_to_semi_planar_buffer(
    request: &RgbYuvEncodeRequest<'_>,
    rotation_degrees: i32,
    resample: YuvResampleMode,
    chroma_order: SemiPlanarChromaOrder,
    out_buf: &mut [u8],
) -> Result<usize, YuvLogError> {
    RgbYuvRowEncoder::new_with_options(request, rotation_degrees, resample)?
        .encode_into_semi_planar_buffer(chroma_order, out_buf)
}
