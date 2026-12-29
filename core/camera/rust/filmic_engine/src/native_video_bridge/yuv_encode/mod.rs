//! `YUV_420_888`, `NV12`, `NV21`, and 10-bit `P010` plane encoding for the native video bridge,
//! delegating safe `wide::i32x8` SIMD kernels to [`yuv_log`] with optional hardware GPU dispatch.

use yuv_log::{
    ChromaPlacement, ChromaTargetMut, SemiPlanarChromaOrder, YuvLogError, YuvPlaneMut,
    encode_rgb8_to_semi_planar_buffer, encode_rgb8_to_yuv_planes,
    encode_yuv420_to_semi_planar_buffer, encode_yuv420_to_yuv_planes,
};
pub use yuv_log::{YuvSampleFormat, compute_aspect_crop_window};

use crate::{
    pipeline::grading::{is_hardware_gpu_device, try_get_compute_pipeline},
    yuv_preview::{YuvPlane, YuvToRgbParams},
};

const GPU_YUV_WIDTH_ALIGN: u32 = 4;
const GPU_YUV_HEIGHT_ALIGN: u32 = 2;
const CHROMA_SUBSAMPLE: usize = 2;

/// Validated non-aliasing semi-planar (`NV12`, `NV21`, or `P010` `UV`/`VU`) destination layout
/// extracted from [`RawYuvPlanes`] for direct hardware-GPU strided row scatters.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ResolvedSemiPlanarTarget {
    pub(crate) dst_width: usize,
    pub(crate) dst_height: usize,
    pub(crate) bytes_per_sample: usize,
    pub(crate) swap_chroma_uv: bool,
    y_ptr: *mut u8,
    y_len: usize,
    y_stride: usize,
    uv_ptr: *mut u8,
    uv_len: usize,
    uv_stride: usize,
}

/// Validates that `planes` represents a writable, non-overlapping, `4×2`-aligned semi-planar
/// `NV12` (`CbCr`), `NV21` (`CrCb`), or `P010` (`UV`/`VU`) destination (including 1-sample-short
/// trailing chroma slices returned by Android `MediaCodec.getInputImage`).
pub(crate) fn resolve_semi_planar_raw_target(
    (dst_width, dst_height): (u32, u32),
    format: YuvSampleFormat,
    planes: RawYuvPlanes,
) -> Option<ResolvedSemiPlanarTarget> {
    if dst_width == 0
        || dst_height == 0
        || !dst_width.is_multiple_of(GPU_YUV_WIDTH_ALIGN)
        || !dst_height.is_multiple_of(GPU_YUV_HEIGHT_ALIGN)
        || !planes.y.is_writable()
        || !planes.u.is_writable()
    {
        return None;
    }
    let bps = format.bytes_per_sample();
    if planes.y.pixel_stride != bps {
        return None;
    }
    let (w, h) = (dst_width as usize, dst_height as usize);
    let ch = h / CHROMA_SUBSAMPLE;
    let row_bytes = w.checked_mul(bps)?;
    let pair_stride = CHROMA_SUBSAMPLE * bps;
    if planes.y.row_stride < row_bytes || planes.u.row_stride < row_bytes {
        return None;
    }
    let y_needed = planes
        .y
        .row_stride
        .checked_mul(h.saturating_sub(1))?
        .checked_add(row_bytes)?;
    if planes.y.len < y_needed {
        return None;
    }
    let uv_needed = planes
        .u
        .row_stride
        .checked_mul(ch.saturating_sub(1))?
        .checked_add(row_bytes)?;
    let v_plane = planes.v.filter(RawYuvPlane::is_writable);
    let (uv_ptr, uv_len, swap_chroma_uv) = match v_plane {
        None => {
            if format.chroma_pixel_stride(planes.u.pixel_stride) != pair_stride
                || planes.u.len < uv_needed
            {
                return None;
            }
            (planes.u.ptr, planes.u.len, false)
        }
        Some(vp) => {
            if !planes.u.overlaps(&vp)
                || planes.u.row_stride != vp.row_stride
                || format.chroma_pixel_stride(planes.u.pixel_stride) != pair_stride
                || format.chroma_pixel_stride(vp.pixel_stride) != pair_stride
            {
                return None;
            }
            let (u_addr, v_addr) = (planes.u.ptr.addr(), vp.ptr.addr());
            let span_end = planes.u.end_addr().max(vp.end_addr());
            if v_addr == u_addr.wrapping_add(bps) {
                let len = span_end.saturating_sub(u_addr);
                if len < uv_needed {
                    return None;
                }
                (planes.u.ptr, len, false)
            } else if u_addr == v_addr.wrapping_add(bps) {
                let len = span_end.saturating_sub(v_addr);
                if len < uv_needed {
                    return None;
                }
                (vp.ptr, len, true)
            } else {
                return None;
            }
        }
    };
    let uv_raw = RawYuvPlane {
        ptr: uv_ptr,
        len: uv_len,
        row_stride: planes.u.row_stride,
        pixel_stride: pair_stride,
    };
    if planes.y.overlaps(&uv_raw) {
        return None;
    }
    Some(ResolvedSemiPlanarTarget {
        dst_width: w,
        dst_height: h,
        bytes_per_sample: bps,
        swap_chroma_uv,
        y_ptr: planes.y.ptr,
        y_len: planes.y.len,
        y_stride: planes.y.row_stride,
        uv_ptr,
        uv_len,
        uv_stride: planes.u.row_stride,
    })
}

/// Copies a tightly packed semi-planar GPU readback buffer (`Y` followed by interleaved `UV`/`VU`)
/// into `target`, preserving row-stride padding and handling 1-sample-short trailing chroma tails.
///
/// # Safety
/// `target` must have been constructed from live, exclusively writable, disjoint plane buffers.
pub(crate) unsafe fn scatter_semi_planar_frame_into_target(
    contiguous_yuv: &[u8],
    target: ResolvedSemiPlanarTarget,
) {
    let row_bytes = target.dst_width * target.bytes_per_sample;
    let luma_total = row_bytes * target.dst_height;
    let ch = target.dst_height / CHROMA_SUBSAMPLE;
    let chroma_total = row_bytes * ch;
    if contiguous_yuv.len() < luma_total + chroma_total {
        return;
    }
    let (src_y, src_uv) = contiguous_yuv[..luma_total + chroma_total].split_at(luma_total);
    // SAFETY: Caller guarantees `y_ptr..y_ptr+y_len` and `uv_ptr..uv_ptr+uv_len` are valid and disjoint.
    let (dst_y, dst_uv) = unsafe {
        (
            std::slice::from_raw_parts_mut(target.y_ptr, target.y_len),
            std::slice::from_raw_parts_mut(target.uv_ptr, target.uv_len),
        )
    };
    if target.y_stride == row_bytes {
        dst_y[..luma_total].copy_from_slice(src_y);
    } else {
        for row in 0..target.dst_height {
            let s0 = row * row_bytes;
            let d0 = row * target.y_stride;
            dst_y[d0..d0 + row_bytes].copy_from_slice(&src_y[s0..s0 + row_bytes]);
        }
    }
    if target.uv_stride == row_bytes && dst_uv.len() >= chroma_total {
        dst_uv[..chroma_total].copy_from_slice(src_uv);
    } else {
        for row in 0..ch {
            let s0 = row * row_bytes;
            let d0 = row * target.uv_stride;
            let copy_len = row_bytes.min(dst_uv.len().saturating_sub(d0));
            dst_uv[d0..d0 + copy_len].copy_from_slice(&src_uv[s0..s0 + copy_len]);
        }
    }
}

/// Source frame, destination size, and sample format of one `RGB8 -> YUV` encode.
pub type YuvEncodeRequest<'a> = yuv_log::RgbYuvEncodeRequest<'a>;

/// Destination plane descriptor for [`encode_rgb_to_yuv_planes`].
#[derive(Debug)]
pub struct YuvWritePlane<'a> {
    pub data: &'a mut [u8],
    pub row_stride: usize,
    pub pixel_stride: usize,
}

impl YuvWritePlane<'_> {
    fn as_raw(&mut self) -> RawYuvPlane {
        RawYuvPlane {
            ptr: self.data.as_mut_ptr(),
            len: self.data.len(),
            row_stride: self.row_stride,
            pixel_stride: self.pixel_stride,
        }
    }
}

/// Raw pointer destination plane descriptor for [`encode_rgb_to_yuv_planes_raw`].
///
/// Used by JNI `DirectByteBuffer` plane writes where Android `Image.Plane[1]` (`U`) and
/// `Image.Plane[2]` (`V`) may point into the same underlying semi-planar (`NV12`/`NV21`/`P010`)
/// buffer offset by 1 or 2 bytes, so creating two `&mut [u8]` slices would violate Rust's
/// non-aliasing rule.
#[derive(Clone, Copy, Debug)]
pub struct RawYuvPlane {
    pub ptr: *mut u8,
    pub len: usize,
    pub row_stride: usize,
    pub pixel_stride: usize,
}

impl RawYuvPlane {
    fn is_writable(&self) -> bool {
        !self.ptr.is_null() && self.len > 0
    }

    fn end_addr(&self) -> usize {
        self.ptr.addr().saturating_add(self.len)
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.ptr.addr() < other.end_addr() && other.ptr.addr() < self.end_addr()
    }

    /// # Safety
    /// `self.ptr` must be valid for writes within `0..len` for `'a`, and no other live reference
    /// may alias that range.
    unsafe fn as_mut_slice<'a>(self) -> &'a mut [u8] {
        // SAFETY: Upheld by the caller per this function's contract.
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

/// Destination planes of [`encode_rgb_to_yuv_planes_raw`].
#[derive(Clone, Copy, Debug)]
pub struct RawYuvPlanes {
    pub y: RawYuvPlane,
    pub u: RawYuvPlane,
    /// `None` when `V` samples are interleaved inside the `U` buffer.
    pub v: Option<RawYuvPlane>,
}

/// Single mutable byte span covering interleaved `U`/`V` samples plus their placement in it.
struct InterleavedChromaSpan {
    base: *mut u8,
    len: usize,
    placement: ChromaPlacement,
}

impl InterleavedChromaSpan {
    fn resolve(
        format: YuvSampleFormat,
        u_plane: RawYuvPlane,
        v_plane: Option<RawYuvPlane>,
    ) -> Self {
        let u_pixel_stride = format.chroma_pixel_stride(u_plane.pixel_stride);
        let Some(v_plane) = v_plane else {
            return Self {
                base: u_plane.ptr,
                len: u_plane.len,
                placement: ChromaPlacement::semi_planar_uv(format, u_pixel_stride),
            };
        };
        let (u_addr, v_addr) = (u_plane.ptr.addr(), v_plane.ptr.addr());
        let base_addr = u_addr.min(v_addr);
        Self {
            base: if u_addr <= v_addr {
                u_plane.ptr
            } else {
                v_plane.ptr
            },
            len: u_plane.end_addr().max(v_plane.end_addr()) - base_addr,
            placement: ChromaPlacement {
                u_offset: u_addr - base_addr,
                v_offset: v_addr - base_addr,
                u_pixel_stride,
                v_pixel_stride: format.chroma_pixel_stride(v_plane.pixel_stride),
            },
        }
    }
}

/// Resolves raw `Y`/`U`/`V` destination plane pointers into non-aliasing mutable slices
/// (`YuvPlaneMut` + `ChromaTargetMut`) and delegates encoding to `encode`.
///
/// # Safety
/// Each plane's `ptr` must be valid for writes within `0..len` for the duration of this call,
/// and `planes.y` must not overlap `planes.u` or `planes.v`.
unsafe fn with_raw_yuv_targets(
    format: YuvSampleFormat,
    planes: RawYuvPlanes,
    encode: impl FnOnce(&mut YuvPlaneMut<'_>, &mut ChromaTargetMut<'_>) -> Result<(), YuvLogError>,
) -> bool {
    if !planes.y.is_writable() || !planes.u.is_writable() || planes.y.overlaps(&planes.u) {
        return false;
    }
    let v_plane = planes.v.filter(RawYuvPlane::is_writable);
    if v_plane.is_some_and(|vp| planes.y.overlaps(&vp)) {
        return false;
    }
    // SAFETY: Caller guarantees `planes.y` is writable and disjoint from the chroma planes (checked above).
    let y_data = unsafe { planes.y.as_mut_slice() };
    let mut y_target = YuvPlaneMut {
        data: y_data,
        row_stride: planes.y.row_stride,
        pixel_stride: planes.y.pixel_stride,
    };
    let result = if let Some(v_disjoint) = v_plane.filter(|vp| !planes.u.overlaps(vp)) {
        // SAFETY: Caller guarantees both planes are writable and disjoint, so slices never alias.
        let (u_data, v_data) = unsafe { (planes.u.as_mut_slice(), v_disjoint.as_mut_slice()) };
        let mut chroma = ChromaTargetMut::Planar {
            u: YuvPlaneMut {
                data: u_data,
                row_stride: planes.u.row_stride,
                pixel_stride: planes.u.pixel_stride,
            },
            v: YuvPlaneMut {
                data: v_data,
                row_stride: v_disjoint.row_stride,
                pixel_stride: v_disjoint.pixel_stride,
            },
        };
        encode(&mut y_target, &mut chroma)
    } else {
        if v_plane.is_some_and(|vp| vp.row_stride != planes.u.row_stride) {
            return false;
        }
        let span = InterleavedChromaSpan::resolve(format, planes.u, v_plane);
        // SAFETY: One mutable slice covers both interleaved planes, avoiding aliasing `&mut`.
        let uv_data = unsafe { std::slice::from_raw_parts_mut(span.base, span.len) };
        let mut chroma = ChromaTargetMut::Interleaved {
            data: uv_data,
            row_stride: planes.u.row_stride,
            placement: span.placement,
        };
        encode(&mut y_target, &mut chroma)
    };
    match result {
        Ok(()) => true,
        Err(err) => {
            log::debug!("yuv_log plane encode rejected input: {err}");
            false
        }
    }
}

/// Encodes a camera `YUV_420_888` frame (`y`, `u`, `v`) straight into hardware encoder planes,
/// applying the crop / zoom / rotation / mirroring of `params` (output size
/// `params.target_width × params.target_height`) in one composed fixed-point pass via [`yuv_log`].
///
/// Returns `false` without writing for empty sizes or planes, or when a sampled index would lie
/// outside its plane; callers then fall back to the (index-clamping) two-pass path.
///
/// # Safety
/// Each plane's `ptr` must be valid for writes within `0..len` for the duration of this call.
#[must_use]
pub unsafe fn encode_yuv420_to_yuv_planes_raw(
    y: YuvPlane<'_>,
    u: YuvPlane<'_>,
    v: YuvPlane<'_>,
    params: &YuvToRgbParams,
    format: YuvSampleFormat,
    planes: RawYuvPlanes,
) -> bool {
    // SAFETY: Upheld by the caller per this function's contract.
    unsafe {
        with_raw_yuv_targets(format, planes, |dst_y, dst_chroma| {
            encode_yuv420_to_yuv_planes([y, u, v], params, format, dst_y, dst_chroma)
        })
    }
}

/// [`encode_yuv420_to_yuv_planes_raw`] into one contiguous semi-planar `NV12` / `P010` buffer,
/// returning the bytes written (at most `expected_bytes`).
#[must_use]
pub fn encode_yuv420_to_yuv_buffer(
    y: YuvPlane<'_>,
    u: YuvPlane<'_>,
    v: YuvPlane<'_>,
    params: &YuvToRgbParams,
    format: YuvSampleFormat,
    expected_bytes: usize,
    out_buf: &mut [u8],
) -> usize {
    let cap = expected_bytes.min(out_buf.len());
    if cap == 0 {
        return 0;
    }
    match encode_yuv420_to_semi_planar_buffer(
        [y, u, v],
        params,
        format,
        SemiPlanarChromaOrder::Uv,
        &mut out_buf[..cap],
    ) {
        Ok(written) => written,
        Err(err) => {
            log::debug!("yuv_log::encode_yuv420_to_semi_planar_buffer rejected input: {err}");
            0
        }
    }
}

/// Converts `request.rgb` into `YUV_420_888` or 10-bit `P010` planes via [`yuv_log`],
/// constructing non-aliasing slices for both planar (`I420`) and interleaved (`NV12`/`NV21`/`P010`)
/// hardware buffers.
///
/// Returns `false` without writing when a size is zero, `rgb` is too short, or the `Y` or `U`
/// plane is empty.
///
/// # Safety
/// Each plane's `ptr` must be valid for writes within `0..len` for the duration of this call.
#[must_use]
pub unsafe fn encode_rgb_to_yuv_planes_raw(
    request: &YuvEncodeRequest<'_>,
    planes: RawYuvPlanes,
) -> bool {
    if let Some(target) = resolve_semi_planar_raw_target(
        (request.dst_width, request.dst_height),
        request.format,
        planes,
    ) && let Some((pipeline, _)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
    {
        match pipeline.gpu_encode_rgb_to_semi_planar_with(request, target.swap_chroma_uv, |frame| {
            // SAFETY: `target` was validated against caller-upheld `planes`.
            unsafe { scatter_semi_planar_frame_into_target(frame, target) };
        }) {
            Ok(()) => return true,
            Err(err) => log::debug!("GPU semi-planar YUV plane encode fallback: {err}"),
        }
    }
    // SAFETY: Upheld by the caller per this function's contract.
    unsafe {
        with_raw_yuv_targets(request.format, planes, |dst_y, dst_chroma| {
            encode_rgb8_to_yuv_planes(request, dst_y, dst_chroma)
        })
    }
}

/// Converts `request.rgb` into `YUV_420_888` or 10-bit `P010` planes backed by Rust slices.
#[must_use]
pub fn encode_rgb_to_yuv_planes(
    request: &YuvEncodeRequest<'_>,
    y_plane: &mut YuvWritePlane<'_>,
    u_plane: &mut YuvWritePlane<'_>,
    v_plane: Option<&mut YuvWritePlane<'_>>,
) -> bool {
    let planes = RawYuvPlanes {
        y: y_plane.as_raw(),
        u: u_plane.as_raw(),
        v: v_plane.map(YuvWritePlane::as_raw),
    };
    // SAFETY: Every raw plane comes from a live, exclusively borrowed slice with its real length.
    unsafe { encode_rgb_to_yuv_planes_raw(request, planes) }
}

/// Converts `request.rgb` into a contiguous semi-planar `NV12` (8-bit) or `P010` (10-bit LE)
/// frame, writing at most `expected_bytes` into `out_buf` and returning the bytes written.
///
/// Executes on the GPU (`OP_RGB_TO_NV12` / `OP_RGB_TO_P010`) when a hardware GPU is active and
/// `dst_width` is a multiple of 4 (`dst_height` even), falling back to CPU otherwise.
#[must_use]
pub fn encode_rgb_to_yuv_buffer(
    request: &YuvEncodeRequest<'_>,
    expected_bytes: usize,
    out_buf: &mut [u8],
) -> usize {
    if request.dst_width != 0
        && request.dst_height != 0
        && request.dst_width.is_multiple_of(GPU_YUV_WIDTH_ALIGN)
        && request.dst_height.is_multiple_of(GPU_YUV_HEIGHT_ALIGN)
        && let Some((pipeline, _)) = try_get_compute_pipeline()
        && is_hardware_gpu_device(pipeline.device())
        && let Ok(written) = pipeline.gpu_encode_rgb_to_yuv_buffer(request, expected_bytes, out_buf)
    {
        return written;
    }
    encode_rgb_to_yuv_buffer_cpu(request, expected_bytes, out_buf)
}

/// CPU implementation of [`encode_rgb_to_yuv_buffer`] delegating to [`yuv_log`].
#[must_use]
pub fn encode_rgb_to_yuv_buffer_cpu(
    request: &YuvEncodeRequest<'_>,
    expected_bytes: usize,
    out_buf: &mut [u8],
) -> usize {
    let cap = expected_bytes.min(out_buf.len());
    if cap == 0 {
        return 0;
    }
    match encode_rgb8_to_semi_planar_buffer(request, SemiPlanarChromaOrder::Uv, &mut out_buf[..cap])
    {
        Ok(written) => written,
        Err(err) => {
            log::debug!("yuv_log::encode_rgb8_to_semi_planar_buffer rejected input: {err}");
            0
        }
    }
}

#[cfg(test)]
mod tests;
