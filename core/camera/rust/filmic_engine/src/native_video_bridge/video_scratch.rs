//! Reusable double-buffered native pool for zero-clone video recording & clip development in Rust.

use std::sync::{Mutex, MutexGuard, OnceLock};

use super::{
    RawYuvPlanes, YuvEncodeRequest, YuvSampleFormat, encode_rgb_to_bmp_bottom_up,
    encode_rgb_to_yuv_buffer, encode_rgb_to_yuv_planes_raw, encode_yuv420_to_yuv_buffer,
    encode_yuv420_to_yuv_planes_raw, set_active_video_grade_recipe,
};
use crate::{
    constants::RGB_CHANNELS,
    presets::{FilmStockId, preset_for_stock},
    recipe::FilmRecipe,
    yuv_preview::{YuvPlane, YuvToRgbParams, yuv420_to_rgb_cpu_into},
};

#[derive(Clone, Copy)]
struct StagedYuvMeta {
    y_row_stride: usize,
    y_pixel_stride: usize,
    u_row_stride: usize,
    u_pixel_stride: usize,
    v_row_stride: usize,
    v_pixel_stride: usize,
    shared_uv_ranges: Option<(usize, usize, usize, usize)>,
    params: YuvToRgbParams,
    capture_nanos: i64,
}

/// Capture timestamp recorded for frames staged without one ([`stage_yuv_for_video`]).
pub const UNKNOWN_CAPTURE_NANOS: i64 = -1;

/// Raw camera plane bytes of one staged frame.
#[derive(Default)]
struct YuvFrameBuffers {
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

/// A materialized camera frame: its planes plus strides, geometry, and capture time.
struct EncodeYuvFrame {
    planes: YuvFrameBuffers,
    meta: StagedYuvMeta,
}

impl EncodeYuvFrame {
    fn yuv_planes(&self) -> (YuvPlane<'_>, YuvPlane<'_>, YuvPlane<'_>) {
        let m = &self.meta;
        let (u_data, v_data) = if let Some((u0, u1, v0, v1)) = m.shared_uv_ranges {
            (&self.planes.u[u0..u1], &self.planes.u[v0..v1])
        } else {
            (self.planes.u.as_slice(), self.planes.v.as_slice())
        };
        (
            YuvPlane {
                data: &self.planes.y,
                row_stride: m.y_row_stride,
                pixel_stride: m.y_pixel_stride,
            },
            YuvPlane {
                data: u_data,
                row_stride: m.u_row_stride,
                pixel_stride: m.u_pixel_stride,
            },
            YuvPlane {
                data: v_data,
                row_stride: m.v_row_stride,
                pixel_stride: m.v_pixel_stride,
            },
        )
    }

    const fn has_target_size(&self, width: u32, height: u32) -> bool {
        self.meta.params.target_width == width && self.meta.params.target_height == height
    }
}

#[derive(Default)]
struct NativeVideoRecordScratch {
    graded_width: u32,
    graded_height: u32,
    graded_rgb: Vec<u8>,
    staging_rgb: Vec<u8>,
    staged_y: Vec<u8>,
    staged_u: Vec<u8>,
    staged_v: Vec<u8>,
    staged_yuv_meta: Option<StagedYuvMeta>,
    /// Newest materialized camera frame. While `Some`, it is the source of truth for the encode
    /// path ([`encode_latest_graded_video_to_yuv_planes_raw`] encodes it straight into the
    /// encoder planes); `graded_rgb` is only refreshed from it on demand (posters, RGB fallback).
    encode_yuv: Option<EncodeYuvFrame>,
    /// `graded_rgb` lags `encode_yuv` and must be refreshed before it is read.
    graded_rgb_stale: bool,
    /// Bumped whenever `encode_yuv` is replaced or invalidated, so a frame checked out by the
    /// encoder is only checked back in if it is still the newest one.
    encode_yuv_generation: u64,
    /// Recycled plane buffers, so staging never reallocates multi-megabyte planes per frame.
    spare_yuv: YuvFrameBuffers,
    encode_width: u32,
    encode_height: u32,
    encode_rgb: Vec<u8>,
    first_poster_width: u32,
    first_poster_height: u32,
    first_poster_rgb: Vec<u8>,
    cached_recipe: Option<CachedVideoRecipeSlot>,
}

type CachedVideoRecipeSlot = (
    String,
    String,
    FilmRecipe,
    Option<FilmStockId>,
    Option<crate::video_pipeline::VideoGradeTimelineEnvelope>,
);

impl NativeVideoRecordScratch {
    /// Drops the materialized camera frame (keeping its buffers for reuse) because `graded_rgb`
    /// is about to be overwritten by another producer.
    fn invalidate_encode_yuv(&mut self) {
        if let Some(frame) = self.encode_yuv.take() {
            self.spare_yuv = frame.planes;
        }
        self.graded_rgb_stale = false;
        self.encode_yuv_generation = self.encode_yuv_generation.wrapping_add(1);
    }

    /// Converts `encode_yuv` into `graded_rgb` if it is stale. Returns `false` when the
    /// conversion failed or the frame is currently checked out by the encoder.
    fn refresh_graded_rgb(&mut self) -> bool {
        if !self.graded_rgb_stale {
            return true;
        }
        let Some(frame) = self.encode_yuv.as_ref() else {
            return false;
        };
        let params = frame.meta.params;
        let required = (params.target_width as usize)
            .saturating_mul(params.target_height as usize)
            .saturating_mul(RGB_CHANNELS);
        let mut rgb = std::mem::take(&mut self.staging_rgb);
        rgb.resize(required, 0);
        let (y, u, v) = frame.yuv_planes();
        if !yuv420_to_rgb_cpu_into(y, u, v, &params, &mut rgb) {
            self.staging_rgb = rgb;
            return false;
        }
        self.staging_rgb = std::mem::replace(&mut self.graded_rgb, rgb);
        self.graded_width = params.target_width;
        self.graded_height = params.target_height;
        self.graded_rgb_stale = false;
        true
    }

    fn cache_first_poster_if_empty(&mut self, width: u32, height: u32) {
        if self.first_poster_rgb.is_empty() {
            self.first_poster_width = width;
            self.first_poster_height = height;
            self.first_poster_rgb.extend_from_slice(&self.graded_rgb);
        }
    }
}

static NATIVE_VIDEO_SCRATCH: OnceLock<Mutex<NativeVideoRecordScratch>> = OnceLock::new();

fn lock_video_scratch() -> MutexGuard<'static, NativeVideoRecordScratch> {
    match NATIVE_VIDEO_SCRATCH
        .get_or_init(|| Mutex::new(NativeVideoRecordScratch::default()))
        .lock()
    {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Resets the native video recording poster/frame scratch state at the start of a recording.
pub fn reset_native_video_recording_scratch() {
    let mut guard = lock_video_scratch();
    guard.graded_width = 0;
    guard.graded_height = 0;
    guard.graded_rgb.clear();
    guard.staging_rgb.clear();
    guard.staged_y.clear();
    guard.staged_u.clear();
    guard.staged_v.clear();
    guard.staged_yuv_meta = None;
    guard.invalidate_encode_yuv();
    guard.encode_width = 0;
    guard.encode_height = 0;
    guard.encode_rgb.clear();
    guard.first_poster_width = 0;
    guard.first_poster_height = 0;
    guard.first_poster_rgb.clear();
    guard.cached_recipe = None;
    drop(guard);
    set_active_video_grade_recipe(None);
}

/// Stages a Camera2 `YUV_420_888` frame into `NATIVE_VIDEO_SCRATCH` without touching
/// `NATIVE_PREVIEW_POOL.latest` and without running destructive 8-bit AP1+HLG rotation
/// (`S22.1`, `S22.2`).
///
/// Copies only the raw YUV plane slices under the lock (~0.35 ms on `cameraHandler`) into
/// recycled buffers (no per-frame allocation). All pixel work runs off the camera thread on
/// `videoEncodeExecutor`, which encodes the planes straight into the hardware encoder input
/// ([`encode_latest_graded_video_to_yuv_planes_raw`]), so `cameraHandler` never contends on the
/// Vulkan GPU mutex.
#[must_use]
pub fn stage_yuv_for_video(
    y: YuvPlane<'_>,
    u: YuvPlane<'_>,
    v: YuvPlane<'_>,
    params: &YuvToRgbParams,
) -> bool {
    stage_yuv_for_video_at(y, u, v, params, UNKNOWN_CAPTURE_NANOS)
}

/// [`stage_yuv_for_video`] that also records the frame's `capture_nanos`, so the encode worker
/// can stamp the frame it actually encodes ([`materialize_staged_video_frame`]) instead of a
/// timestamp read separately (which a newer frame staged in between would invalidate).
#[must_use]
pub fn stage_yuv_for_video_at(
    y: YuvPlane<'_>,
    u: YuvPlane<'_>,
    v: YuvPlane<'_>,
    params: &YuvToRgbParams,
    capture_nanos: i64,
) -> bool {
    let (tw, th) = (params.target_width, params.target_height);
    let (sw, sh) = (params.src_width, params.src_height);
    if tw == 0
        || th == 0
        || sw == 0
        || sh == 0
        || y.data.is_empty()
        || u.data.is_empty()
        || v.data.is_empty()
        || y.row_stride == 0
        || y.pixel_stride == 0
        || u.row_stride == 0
        || u.pixel_stride == 0
        || v.row_stride == 0
        || v.pixel_stride == 0
    {
        return false;
    }
    let mut guard = lock_video_scratch();
    let scratch = &mut *guard;
    scratch.staged_y.resize(y.data.len(), 0);
    scratch.staged_y.copy_from_slice(y.data);
    let u_addr = u.data.as_ptr() as usize;
    let v_addr = v.data.as_ptr() as usize;
    let shared_uv_ranges = if v_addr == u_addr.wrapping_add(1) {
        let total = u.data.len().max(1 + v.data.len());
        scratch.staged_u.resize(total, 0);
        scratch.staged_u[..u.data.len()].copy_from_slice(y_or_uv(u.data));
        if total > u.data.len() {
            let tail_start = u.data.len() - 1;
            scratch.staged_u[u.data.len()..total].copy_from_slice(&v.data[tail_start..]);
        }
        Some((0, u.data.len(), 1, 1 + v.data.len()))
    } else if u_addr == v_addr.wrapping_add(1) {
        let total = v.data.len().max(1 + u.data.len());
        scratch.staged_u.resize(total, 0);
        scratch.staged_u[..v.data.len()].copy_from_slice(y_or_uv(v.data));
        if total > v.data.len() {
            let tail_start = v.data.len() - 1;
            scratch.staged_u[v.data.len()..total].copy_from_slice(&u.data[tail_start..]);
        }
        Some((1, 1 + u.data.len(), 0, v.data.len()))
    } else {
        scratch.staged_u.resize(u.data.len(), 0);
        scratch.staged_u.copy_from_slice(u.data);
        scratch.staged_v.resize(v.data.len(), 0);
        scratch.staged_v.copy_from_slice(v.data);
        None
    };
    scratch.staged_yuv_meta = Some(StagedYuvMeta {
        y_row_stride: y.row_stride,
        y_pixel_stride: y.pixel_stride,
        u_row_stride: u.row_stride,
        u_pixel_stride: u.pixel_stride,
        v_row_stride: v.row_stride,
        v_pixel_stride: v.pixel_stride,
        shared_uv_ranges,
        params: *params,
        capture_nanos,
    });
    true
}

#[inline]
const fn y_or_uv(slice: &[u8]) -> &[u8] {
    slice
}

/// Makes the most recently staged camera frame (if any) the scratch's encode source and returns
/// its capture timestamp. Returns `None` when no new frame was staged since the last call (the
/// encode worker should not re-encode the previous frame).
///
/// Only swaps plane buffers (no pixel conversion): `encode_latest_graded_video_to_yuv_*` then
/// encode the planes directly, and `graded_rgb` is derived lazily (first-frame poster, poster
/// and RGB fallbacks).
///
/// Staging and this call are each atomic under the scratch lock, so the returned timestamp
/// always belongs to the pixels subsequently encoded by `encode_scratch_*` on the same thread.
#[must_use]
pub fn materialize_staged_video_frame() -> Option<i64> {
    materialize_staged_yuv()
}

fn materialize_staged_yuv() -> Option<i64> {
    let mut guard = lock_video_scratch();
    let scratch = &mut *guard;
    let meta = scratch.staged_yuv_meta.take()?;
    // Swap planes instead of converting: the staged buffers become the encode frame, and the
    // previous encode frame's buffers (or the spares) become the next staging buffers.
    let mut planes = scratch.encode_yuv.take().map_or_else(
        || std::mem::take(&mut scratch.spare_yuv),
        |frame| frame.planes,
    );
    std::mem::swap(&mut planes.y, &mut scratch.staged_y);
    std::mem::swap(&mut planes.u, &mut scratch.staged_u);
    std::mem::swap(&mut planes.v, &mut scratch.staged_v);
    scratch.encode_yuv = Some(EncodeYuvFrame { planes, meta });
    scratch.graded_rgb_stale = true;
    scratch.encode_yuv_generation = scratch.encode_yuv_generation.wrapping_add(1);
    if scratch.first_poster_rgb.is_empty() && scratch.refresh_graded_rgb() {
        scratch.cache_first_poster_if_empty(meta.params.target_width, meta.params.target_height);
    }
    Some(meta.capture_nanos)
}

fn parse_video_recipe_and_stock(
    recipe_json: &str,
    stock_name: Option<&str>,
) -> (FilmRecipe, Option<FilmStockId>) {
    let explicit_stock = stock_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .and_then(FilmStockId::from_name);
    let default_recipe =
        || explicit_stock.map_or_else(FilmRecipe::default, |sid| preset_for_stock(sid).recipe);
    let trimmed = recipe_json.trim();
    let recipe = if trimmed.is_empty() {
        default_recipe()
    } else {
        FilmRecipe::from_json_with_fallback_stock(trimmed, explicit_stock)
            .unwrap_or_else(|_| default_recipe())
    };
    let stock_id = explicit_stock.or(recipe.film_stock);
    (recipe, stock_id)
}

pub(crate) fn resolve_video_frame_recipe_and_stock_cached(
    recipe_json: &str,
    stock_name: Option<&str>,
    frame_index: u64,
) -> (FilmRecipe, Option<FilmStockId>) {
    let trimmed_json = recipe_json.trim();
    let trimmed_stock = stock_name.map_or("", str::trim);
    {
        let guard = lock_video_scratch();
        if let Some((ref cached_json, ref cached_stock, ref recipe, stock_id, ref timeline)) =
            guard.cached_recipe
            && cached_json == trimmed_json
            && cached_stock == trimmed_stock
        {
            if let Some(env) = timeline
                && let Some(interpolated) =
                    crate::video_pipeline::evaluate_video_timeline_for_frame(env, frame_index)
            {
                return interpolated;
            }
            return (recipe.clone(), stock_id);
        }
    }
    let (recipe, stock_id) = parse_video_recipe_and_stock(recipe_json, stock_name);
    let timeline = crate::video_pipeline::parse_video_timeline_from_json(trimmed_json);
    let resolved = timeline
        .as_ref()
        .and_then(|env| crate::video_pipeline::evaluate_video_timeline_for_frame(env, frame_index))
        .unwrap_or_else(|| (recipe.clone(), stock_id));
    let mut guard = lock_video_scratch();
    guard.cached_recipe = Some((
        trimmed_json.to_string(),
        trimmed_stock.to_string(),
        recipe,
        stock_id,
        timeline,
    ));
    resolved
}

pub(crate) fn resolve_video_frame_reframe_cached(
    recipe_json: &str,
    stock_name: Option<&str>,
    frame_index: u64,
) -> crate::video_pipeline::VideoFrameReframe {
    let trimmed_json = recipe_json.trim();
    let trimmed_stock = stock_name.map_or("", str::trim);
    let guard = lock_video_scratch();
    if let Some((ref cached_json, ref cached_stock, _, _, ref timeline)) = guard.cached_recipe
        && cached_json == trimmed_json
        && cached_stock == trimmed_stock
    {
        return timeline
            .as_ref()
            .map_or(crate::video_pipeline::VideoFrameReframe::IDENTITY, |env| {
                crate::video_pipeline::evaluate_video_reframe_for_frame(env, frame_index)
            });
    }
    drop(guard);
    crate::video_pipeline::parse_video_timeline_from_json(trimmed_json)
        .map_or(crate::video_pipeline::VideoFrameReframe::IDENTITY, |env| {
            crate::video_pipeline::evaluate_video_reframe_for_frame(&env, frame_index)
        })
}

/// Grades an 8-bit `RGB8` buffer in place through the full film-stock recipe pipeline
/// ([`crate::video_pipeline::grade_video_frame_rgb`] with 33³ 3D LUTs, color matrix, curves,
/// HSL, split toning, halation, and grain; `S22.1`).
pub fn grade_rgb_with_recipe_in_place(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    recipe_json: &str,
    stock_name: Option<&str>,
    frame_index: u64,
) -> bool {
    let required = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(RGB_CHANNELS);
    if width == 0 || height == 0 || rgb.len() < required {
        return false;
    }
    crate::workload_priority::yield_video_development_if_needed();
    let (recipe, stock_id) =
        resolve_video_frame_recipe_and_stock_cached(recipe_json, stock_name, frame_index);
    let reframe = resolve_video_frame_reframe_cached(recipe_json, stock_name, frame_index);
    if !reframe.is_identity() {
        super::decoded_frame::apply_reframe_bilinear_rgb8_in_place(
            &mut rgb[..required],
            width,
            height,
            reframe,
        );
    }
    crate::video_pipeline::grade_video_frame_rgb_in_place(
        &mut rgb[..required],
        width,
        height,
        &recipe,
        stock_id,
        frame_index,
    )
    .is_ok()
}

/// Returns a copy of the latest staged/graded RGB buffer in `NATIVE_VIDEO_SCRATCH`.
#[must_use]
pub fn latest_graded_video_scratch_rgb() -> Option<(u32, u32, Vec<u8>)> {
    materialize_staged_yuv();
    let mut guard = lock_video_scratch();
    guard.refresh_graded_rgb();
    if guard.graded_width == 0 || guard.graded_height == 0 || guard.graded_rgb.is_empty() {
        None
    } else {
        Some((
            guard.graded_width,
            guard.graded_height,
            guard.graded_rgb.clone(),
        ))
    }
}

/// Copies the encode source into the pooled `encode_rgb` buffer (refreshing it from the
/// materialized camera frame first). Like [`checkout_encode_yuv_frame`], never materializes.
fn checkout_encode_scratch_rgb() -> Option<(u32, u32, Vec<u8>)> {
    let mut guard = lock_video_scratch();
    let scratch = &mut *guard;
    scratch.refresh_graded_rgb();
    if scratch.graded_width == 0 || scratch.graded_height == 0 || scratch.graded_rgb.is_empty() {
        return None;
    }
    scratch.encode_width = scratch.graded_width;
    scratch.encode_height = scratch.graded_height;
    let mut encode_buf = std::mem::take(&mut scratch.encode_rgb);
    encode_buf.resize(scratch.graded_rgb.len(), 0);
    encode_buf.copy_from_slice(&scratch.graded_rgb);
    Some((scratch.encode_width, scratch.encode_height, encode_buf))
}

/// Checks the materialized camera frame out of the scratch for a fused `YUV_420_888` →
/// encoder-plane encode, if it was staged at exactly the encode size. The camera thread keeps
/// staging into separate buffers meanwhile; return the frame with [`checkin_encode_yuv_frame`].
///
/// Deliberately does not materialize: the encode worker calls
/// [`materialize_staged_video_frame`] first and stamps the frame with the timestamp it returns.
/// Materializing again here could swap in a frame staged in between, encoding it under the
/// previous frame's timestamp (one dropped and one duplicated frame: judder).
fn checkout_encode_yuv_frame(dst_width: u32, dst_height: u32) -> Option<(EncodeYuvFrame, u64)> {
    let mut guard = lock_video_scratch();
    if guard
        .encode_yuv
        .as_ref()
        .is_some_and(|frame| frame.has_target_size(dst_width, dst_height))
    {
        let generation = guard.encode_yuv_generation;
        guard.encode_yuv.take().map(|frame| (frame, generation))
    } else {
        None
    }
}

fn checkin_encode_yuv_frame(frame: EncodeYuvFrame, generation: u64) {
    let mut guard = lock_video_scratch();
    if guard.encode_yuv.is_none() && guard.encode_yuv_generation == generation {
        guard.encode_yuv = Some(frame);
    } else {
        // A newer frame was materialized, or another producer replaced `graded_rgb`, while
        // this one was being encoded: keep only its buffers.
        guard.spare_yuv = frame.planes;
    }
}

fn checkin_encode_scratch_rgb(encode_buf: Vec<u8>) {
    let mut guard = lock_video_scratch();
    if guard.encode_rgb.capacity() < encode_buf.capacity() {
        guard.encode_rgb = encode_buf;
    }
}

/// Writes the most recently materialized video frame from `NATIVE_VIDEO_SCRATCH` directly into
/// the hardware encoder's `YUV_420_888` or `P010` planes without any `ByteArray` crossing JNI.
///
/// A camera frame staged at the encode size is converted straight from its `YUV_420_888`
/// planes into the encoder planes in one pass ([`encode_yuv420_to_yuv_planes_raw`]), outside
/// the `NATIVE_VIDEO_SCRATCH` mutex. Other sources (graded `RGB8` frames) copy `graded_rgb` into
/// `encode_rgb` under the mutex and encode it after releasing it (`S22.1`).
///
/// Does not materialize newly staged frames; call [`materialize_staged_video_frame`] first.
///
/// # Safety
/// Each plane's `ptr` must be valid for writes within `0..len` for the duration of this call.
#[must_use]
pub unsafe fn encode_latest_graded_video_to_yuv_planes_raw(
    dst_width: u32,
    dst_height: u32,
    format: YuvSampleFormat,
    planes: RawYuvPlanes,
) -> bool {
    if let Some((frame, generation)) = checkout_encode_yuv_frame(dst_width, dst_height) {
        let (y, u, v) = frame.yuv_planes();
        // SAFETY: Caller upholds plane pointer validity.
        let ok =
            unsafe { encode_yuv420_to_yuv_planes_raw(y, u, v, &frame.meta.params, format, planes) };
        checkin_encode_yuv_frame(frame, generation);
        if ok {
            return true;
        }
        // Fused path rejected the frame (e.g. unusual plane bounds): use the clamping RGB path.
    }
    let Some((src_w, src_h, encode_buf)) = checkout_encode_scratch_rgb() else {
        return false;
    };
    let request = YuvEncodeRequest {
        rgb: &encode_buf,
        src_width: src_w,
        src_height: src_h,
        dst_width,
        dst_height,
        format,
    };
    // SAFETY: Caller upholds plane pointer validity.
    let ok = unsafe { encode_rgb_to_yuv_planes_raw(&request, planes) };
    checkin_encode_scratch_rgb(encode_buf);
    ok
}

/// Writes the most recently materialized video frame from `NATIVE_VIDEO_SCRATCH` into a
/// contiguous `NV12` / `P010` byte buffer (`out_buf`), returning the number of bytes written.
/// Like [`encode_latest_graded_video_to_yuv_planes_raw`], does not materialize.
#[must_use]
pub fn encode_latest_graded_video_to_yuv_buffer(
    dst_width: u32,
    dst_height: u32,
    expected_bytes: usize,
    format: YuvSampleFormat,
    out_buf: &mut [u8],
) -> usize {
    if let Some((frame, generation)) = checkout_encode_yuv_frame(dst_width, dst_height) {
        let (y, u, v) = frame.yuv_planes();
        let written = encode_yuv420_to_yuv_buffer(
            y,
            u,
            v,
            &frame.meta.params,
            format,
            expected_bytes,
            out_buf,
        );
        checkin_encode_yuv_frame(frame, generation);
        if written > 0 {
            return written;
        }
    }
    let Some((src_w, src_h, encode_buf)) = checkout_encode_scratch_rgb() else {
        return 0;
    };
    let request = YuvEncodeRequest {
        rgb: &encode_buf,
        src_width: src_w,
        src_height: src_h,
        dst_width,
        dst_height,
        format,
    };
    let written = encode_rgb_to_yuv_buffer(&request, expected_bytes, out_buf);
    checkin_encode_scratch_rgb(encode_buf);
    written
}

/// Encodes the recorded poster frame stored in `NATIVE_VIDEO_SCRATCH` into a 24-bit bottom-up BMP,
/// or returns `None` if no frame was recorded into the native scratch pool.
#[must_use]
pub fn encode_scratch_poster_bmp_bottom_up() -> Option<Vec<u8>> {
    materialize_staged_yuv();
    let mut guard = lock_video_scratch();
    guard.refresh_graded_rgb();
    if !guard.first_poster_rgb.is_empty()
        && guard.first_poster_width > 0
        && guard.first_poster_height > 0
    {
        Some(encode_rgb_to_bmp_bottom_up(
            &guard.first_poster_rgb,
            guard.first_poster_width,
            guard.first_poster_height,
        ))
    } else if !guard.graded_rgb.is_empty() && guard.graded_width > 0 && guard.graded_height > 0 {
        Some(encode_rgb_to_bmp_bottom_up(
            &guard.graded_rgb,
            guard.graded_width,
            guard.graded_height,
        ))
    } else {
        None
    }
}
