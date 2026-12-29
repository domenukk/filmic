//! Per-clip video development session and its C ABI for native "develop after record"
//! pipelines (`S7`, `S7b`).
//!
//! Every platform records a clean (SDR) or Log negative with its hardware encoder and
//! afterwards decodes it frame by frame, hands each frame to a [`VideoDevelopSession`], and
//! re-encodes the graded result. SDR grading runs through
//! [`crate::video_pipeline::grade_video_frame_rgb_in_place`], while 10-bit `P010` Log negatives
//! run through direct hardware GPU `P010` decode+grade (`develop_p010_frame_to_bgra8`) or SIMD CPU
//! Log-to-`Linear Rec.2020` decode + `grade_scene_rec2020_plane_into_or_fallback` (the same
//! film-stock core as [`crate::video_pipeline::develop_log_frame_10bit_to_graded_rgb8`], photos,
//! and the live viewfinder, so clips match stills).
//!
//! Supported decoder outputs:
//! - `BGRA8` (Apple `kCVPixelFormatType_32BGRA`): SDR negatives.
//! - `P010` (Apple `x420`, Android/Windows P010): 10-bit 4:2:0 video-range `Y'CbCr` with
//!   samples in the high 10 bits of little-endian 16-bit words, BT.2020 matrix: Log
//!   negatives, keeping full 10-bit precision.
//!
//! Output is always `BGRA8` (alpha 255), which every platform encoder accepts.

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use wide::f32x8;

mod c_abi;
mod timeline;

pub(super) use c_abi::MAX_RAW_SLICE_BYTES;
#[cfg(not(target_os = "android"))]
pub(super) use c_abi::{byte_ranges_overlap, checked_slice, checked_slice_mut};
#[cfg(not(target_os = "android"))]
pub use c_abi::{
    filmic_build_log_display_cube, filmic_video_develop_begin, filmic_video_develop_bgra,
    filmic_video_develop_end, filmic_video_develop_last_error, filmic_video_develop_p010,
};
pub use timeline::VideoTrackTransform;
use timeline::{
    can_use_direct_p010_gpu, frame_has_orientation_sensitive_edits, resolve_log_timeline_frame,
    resolve_sdr_timeline_frame, session_requires_cpu_p010_buffers,
    session_requires_upright_scratch,
};

use super::decoded_frame::{
    apply_reframe_bilinear_rec2020_in_place, apply_reframe_bilinear_rgb8_in_place,
};
use crate::{
    capture::error::{CaptureError, CaptureErrorKind},
    constants::RGB_CHANNELS,
    gpu_compute_kernels::P010Rotation,
    gpu_compute_pipeline::{P010ChromaLayout, P010VideoFrameInput, ScratchRetentionGuard},
    pipeline::grading::{
        ensure_compute_pipeline_ready, grade_scene_rec2020_plane_into_or_fallback,
        is_hardware_gpu_device, try_get_compute_pipeline,
    },
    presets::{FilmStockId, preset_for_stock},
    recipe::{FilmRecipe, sanitize_recipe},
    video_pipeline::{
        LogDecodeLut, LogTransferKind, VideoGradeTimelineEnvelope, build_log_decode_lut,
        decode_log_linear_lanes_to_linear_rec2020, decode_log_rgb10_pixel_to_linear_rec2020,
        grade_video_frame_rgb_in_place, parse_video_timeline_from_json,
    },
};

const BGRA_CHANNELS: usize = 4;
pub(super) const EMPTY_JSON_OBJECT: &str = "{}";
const VIDEO_ENVELOPE_KEY_PREFIX: &str = "video_";
#[cfg(test)]
const BGRA_B: usize = 0;
#[cfg(test)]
const BGRA_G: usize = 1;
#[cfg(test)]
const BGRA_R: usize = 2;
#[cfg(test)]
const BGRA_A: usize = 3;
const OPAQUE_ALPHA: u8 = 0xFF;
const P010_BYTES_PER_SAMPLE: usize = 2;
const P010_SAMPLE_SHIFT: u32 = 6;
const CHROMA_SUBSAMPLE: usize = 2;
const CHROMA_PAIR_SAMPLES: usize = 2;
const MAX_10BIT_CODE: f32 = 1023.0;
const SIMD_LANES: usize = 8;
const CHROMA_PAIRS_PER_SIMD_BLOCK: usize = SIMD_LANES / CHROMA_SUBSAMPLE;

type P010LeSample = [u8; P010_BYTES_PER_SAMPLE];
type P010ChromaPair = [P010LeSample; CHROMA_PAIR_SAMPLES];
// BT.2020 non-constant-luminance, 10-bit video range (ITU-R BT.2020 / BT.2100).
const VIDEO_RANGE_Y_OFFSET_10BIT: f32 = 64.0;
const VIDEO_RANGE_Y_SCALE_10BIT: f32 = 876.0;
const VIDEO_RANGE_Y_MAX_10BIT: f32 = VIDEO_RANGE_Y_OFFSET_10BIT + VIDEO_RANGE_Y_SCALE_10BIT;
const VIDEO_RANGE_C_OFFSET_10BIT: f32 = 512.0;
const VIDEO_RANGE_C_SCALE_10BIT: f32 = 896.0;
const VIDEO_RANGE_C_MIN_10BIT: f32 = 64.0;
const VIDEO_RANGE_C_MAX_10BIT: f32 = 960.0;
const BT2020_KR: f32 = 0.2627;
const BT2020_KG: f32 = 0.6780;
const BT2020_KB: f32 = 0.0593;
const BT2020_R_CR: f32 = 1.4746;
const BT2020_G_CB: f32 = 0.164_553;
const BT2020_G_CR: f32 = 0.571_353;
const BT2020_B_CB: f32 = 1.8814;

/// Log curve of a negative, as sent by the platform recorders (`0` = SDR).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum NegativeTransfer {
    /// Clean SDR camera image (8-bit sRGB-like).
    Sdr = 0,
    /// `ACEScct` / AP1 (Filmic Log from RAW).
    AcesCct = 1,
    /// HLG10 / BT.2020.
    Hlg10 = 2,
    /// Apple Log / BT.2020.
    AppleLog = 3,
}

impl NegativeTransfer {
    /// Parses the C ABI code; unknown codes are rejected.
    #[must_use]
    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Sdr),
            1 => Some(Self::AcesCct),
            2 => Some(Self::Hlg10),
            3 => Some(Self::AppleLog),
            _ => None,
        }
    }

    fn log_kind(self) -> Option<LogTransferKind> {
        match self {
            Self::Sdr => None,
            Self::AcesCct => Some(LogTransferKind::AcesCctAp1),
            Self::Hlg10 => Some(LogTransferKind::Hlg10Bt2020),
            Self::AppleLog => Some(LogTransferKind::AppleLogBt2020),
        }
    }
}

/// Borrowed 10-bit `P010` luma (`Y`) and interleaved chroma (`UV`) planes with byte row strides.
#[derive(Debug, Clone, Copy)]
pub struct P010FramePlanes<'a> {
    /// 16-bit little-endian luma plane (`2` bytes per sample, top `10` bits active).
    pub y: &'a [u8],
    /// Byte stride between consecutive luma rows.
    pub y_stride: usize,
    /// 16-bit little-endian interleaved `CbCr` plane (`4:2:0`, `4` bytes per `CbCr` pair).
    pub uv: &'a [u8],
    /// Byte stride between consecutive chroma rows.
    pub uv_stride: usize,
}

/// Grades the frames of one clip with a base recipe, stock, and optional keyframe/reframe timeline.
#[derive(Debug)]
pub struct VideoDevelopSession {
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    timeline: Option<VideoGradeTimelineEnvelope>,
    track_transform: VideoTrackTransform,
    transfer: NegativeTransfer,
    width: u32,
    height: u32,
    rgb8: Vec<u8>,
    upright_rgb8: Vec<u8>,
    linear_rec2020: Vec<[f32; RGB_CHANNELS]>,
    upright_linear_rec2020: Vec<[f32; RGB_CHANNELS]>,
    log_lut: Option<Box<LogDecodeLut>>,
    last_error: String,
    scratch_retention: ScratchRetentionGuard,
}

fn has_direct_gpu_p010() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::pipeline::grading::has_hardware_gpu_adapter()
    }
    #[cfg(target_arch = "wasm32")]
    {
        false
    }
}

fn invalid(message: String) -> CaptureError {
    CaptureError::new(CaptureErrorKind::InvalidInput, message)
}

fn reserve_buf<T: Clone>(
    buf: &mut Vec<T>,
    needed: usize,
    init: T,
    (width, height): (u32, u32),
    label: &str,
) -> Result<(), CaptureError> {
    if buf.len() < needed {
        buf.try_reserve_exact(needed - buf.len()).map_err(|err| {
            invalid(format!(
                "video develop {label} allocation failed for {width}x{height}: {err}"
            ))
        })?;
        buf.resize(needed, init);
    }
    Ok(())
}

type SessionBuffers = (
    Vec<u8>,
    Vec<u8>,
    Vec<[f32; RGB_CHANNELS]>,
    Vec<[f32; RGB_CHANNELS]>,
    Option<Box<LogDecodeLut>>,
);

fn allocate_session_buffers(
    dims: (u32, u32),
    pixels: usize,
    rgb8_len: usize,
    log_kind: Option<LogTransferKind>,
    defer_p010_cpu_buffers: bool,
    needs_upright_scratch: bool,
) -> Result<SessionBuffers, CaptureError> {
    let mut rgb8 = Vec::new();
    if !defer_p010_cpu_buffers {
        reserve_buf(&mut rgb8, rgb8_len, 0, dims, "RGB")?;
    }
    let mut upright_rgb8 = Vec::new();
    let mut upright_linear_rec2020 = Vec::new();
    if needs_upright_scratch {
        reserve_buf(&mut upright_rgb8, rgb8_len, 0, dims, "upright RGB")?;
        if log_kind.is_some() {
            reserve_buf(
                &mut upright_linear_rec2020,
                pixels,
                [0.0; RGB_CHANNELS],
                dims,
                "upright linear plane",
            )?;
        }
    }
    let (linear_rec2020, log_lut) = match log_kind {
        Some(kind) if !defer_p010_cpu_buffers => {
            let mut plane = Vec::new();
            reserve_buf(
                &mut plane,
                pixels,
                [0.0; RGB_CHANNELS],
                dims,
                "linear plane",
            )?;
            (plane, Some(Box::new(build_log_decode_lut(kind))))
        }
        _ => (Vec::new(), None),
    };
    Ok((
        rgb8,
        upright_rgb8,
        linear_rec2020,
        upright_linear_rec2020,
        log_lut,
    ))
}

fn is_envelope_only_recipe_json(trimmed: &str) -> bool {
    struct EnvelopeOnlyObject(bool);
    impl<'de> serde::Deserialize<'de> for EnvelopeOnlyObject {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            struct KeyVisitor;
            impl<'de> serde::de::Visitor<'de> for KeyVisitor {
                type Value = bool;
                fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    f.write_str("a JSON object")
                }
                fn visit_map<A: serde::de::MapAccess<'de>>(
                    self,
                    mut map: A,
                ) -> Result<bool, A::Error> {
                    let mut all_envelope = true;
                    while let Some((key, _)) = map.next_entry::<String, serde::de::IgnoredAny>()? {
                        all_envelope &= key.starts_with(VIDEO_ENVELOPE_KEY_PREFIX);
                    }
                    Ok(all_envelope)
                }
            }
            deserializer.deserialize_map(KeyVisitor).map(Self)
        }
    }
    match serde_json::from_str::<EnvelopeOnlyObject>(trimmed) {
        Ok(EnvelopeOnlyObject(is_only)) => is_only,
        Err(err) => {
            log::debug!("is_envelope_only_recipe_json: payload is not a JSON object ({err})");
            false
        }
    }
}

#[inline]
fn for_each_row_chunk_mut<T, F>(slice: &mut [T], row_len: usize, f: F)
where
    T: Send,
    F: Fn((usize, &mut [T])) + Sync + Send,
{
    #[cfg(not(target_arch = "wasm32"))]
    {
        slice.par_chunks_exact_mut(row_len).enumerate().for_each(f);
    }
    #[cfg(target_arch = "wasm32")]
    {
        slice.chunks_exact_mut(row_len).enumerate().for_each(f);
    }
}

impl VideoDevelopSession {
    /// Creates a session for `width`×`height` frames graded with `recipe_json` (a `.filmic`
    /// recipe) and the optional `stock_name` (display name, code, slug, or enum name).
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] for zero dimensions, unparsable recipe
    /// JSON, or an unknown stock name.
    pub fn new(
        recipe_json: &str,
        stock_name: Option<&str>,
        transfer: NegativeTransfer,
        width: u32,
        height: u32,
    ) -> Result<Self, CaptureError> {
        Self::new_with_timeline(recipe_json, stock_name, transfer, width, height, None)
    }

    /// Creates a session from `recipe_json`, parsing both the base [`FilmRecipe`] and any embedded
    /// [`VideoGradeTimelineEnvelope`] (`video_grade_keyframes`, `video_crop_zoom`, `video_pan_x`,
    /// `video_pan_y`, trim/speed metadata).
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] for zero dimensions, unparsable recipe JSON, or
    /// an unknown stock name.
    pub fn from_recipe_json(
        recipe_json: &str,
        stock_name: Option<&str>,
        transfer: NegativeTransfer,
        width: u32,
        height: u32,
    ) -> Result<Self, CaptureError> {
        let timeline = parse_video_timeline_from_json(recipe_json.trim());
        Self::new_with_timeline(recipe_json, stock_name, transfer, width, height, timeline)
    }

    /// Creates a session for `width`×`height` frames graded with `recipe_json`, optional
    /// `stock_name`, and an explicit optional [`VideoGradeTimelineEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] for zero dimensions, unparsable recipe JSON, or
    /// an unknown stock name.
    pub fn new_with_timeline(
        recipe_json: &str,
        stock_name: Option<&str>,
        transfer: NegativeTransfer,
        width: u32,
        height: u32,
        timeline: Option<VideoGradeTimelineEnvelope>,
    ) -> Result<Self, CaptureError> {
        if width == 0 || height == 0 {
            return Err(invalid(format!(
                "video develop dimensions must be > 0, got {width}x{height}"
            )));
        }
        let stock_id = match stock_name.map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => Some(
                FilmStockId::from_name(name)
                    .ok_or_else(|| invalid(format!("unknown film stock '{name}'")))?,
            ),
            None => None,
        };
        let trimmed_recipe = recipe_json.trim();
        let recipe = if trimmed_recipe.is_empty()
            || trimmed_recipe == EMPTY_JSON_OBJECT
            || (stock_id.is_some() && is_envelope_only_recipe_json(trimmed_recipe))
        {
            stock_id.map_or_else(FilmRecipe::default, |id| preset_for_stock(id).recipe)
        } else {
            FilmRecipe::from_json(trimmed_recipe)
                .map_err(|err| invalid(format!("invalid recipe JSON: {err}")))?
        };
        let pixels = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| {
                invalid(format!(
                    "video develop dimensions overflow: {width}x{height}"
                ))
            })?;
        let rgb8_len = pixels
            .checked_mul(RGB_CHANNELS)
            .filter(|&bytes| bytes <= MAX_RAW_SLICE_BYTES)
            .ok_or_else(|| {
                invalid(format!(
                    "video develop RGB frame buffer overflow: {width}x{height}"
                ))
            })?;
        if transfer.log_kind().is_some()
            && pixels
                .checked_mul(size_of::<[f32; RGB_CHANNELS]>())
                .is_none_or(|bytes| bytes > MAX_RAW_SLICE_BYTES)
        {
            return Err(invalid(format!(
                "video develop linear Rec.2020 buffer overflow: {width}x{height}"
            )));
        }
        let track_transform = timeline
            .as_ref()
            .map_or(VideoTrackTransform::R0, |t| t.video_track_transform);
        let sanitized_recipe = sanitize_recipe(recipe);
        let needs_cpu_p010 =
            session_requires_cpu_p010_buffers(&sanitized_recipe, timeline.as_ref());
        let needs_upright_scratch =
            session_requires_upright_scratch(&sanitized_recipe, timeline.as_ref());
        let defer_p010_cpu_buffers =
            transfer.log_kind().is_some() && has_direct_gpu_p010() && !needs_cpu_p010;
        let (rgb8, upright_rgb8, linear_rec2020, upright_linear_rec2020, log_lut) =
            allocate_session_buffers(
                (width, height),
                pixels,
                rgb8_len,
                transfer.log_kind(),
                defer_p010_cpu_buffers,
                needs_upright_scratch,
            )?;
        let session_recipe = if transfer.log_kind().is_some() {
            sanitized_recipe.for_raw_input()
        } else {
            sanitized_recipe.for_rgb_input()
        };
        let scratch_retention = ScratchRetentionGuard::enter();
        Ok(Self {
            recipe: session_recipe,
            stock_id,
            timeline,
            track_transform,
            transfer,
            width,
            height,
            rgb8,
            upright_rgb8,
            linear_rec2020,
            upright_linear_rec2020,
            log_lut,
            last_error: String::new(),
            scratch_retention,
        })
    }

    /// Frame width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Frame height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Message of the last failed call (empty if none).
    #[must_use]
    pub fn last_error(&self) -> &str {
        &self.last_error
    }

    /// Returns `true` while this session keeps reusable GPU scratch buffers pinned across frames.
    #[must_use]
    pub const fn retains_gpu_scratch(&self) -> bool {
        self.scratch_retention.is_active()
    }

    /// Grades a `BGRA8` frame (`src_stride` bytes per row) into `dst` (`BGRA8`,
    /// `dst_stride` bytes per row). `frame_index` drives per-frame grain.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] if a buffer is too small for its stride, or
    /// if the session expects a Log (`P010`) negative.
    pub fn develop_bgra(
        &mut self,
        src: &[u8],
        src_stride: usize,
        dst: &mut [u8],
        dst_stride: usize,
        frame_index: u64,
    ) -> Result<(), CaptureError> {
        let result = self.develop_bgra_inner(src, src_stride, dst, dst_stride, frame_index);
        self.record(result)
    }

    /// Grades a `P010` frame (luma plane `planes.y`, interleaved chroma plane `planes.uv`) into
    /// `dst` (`BGRA8`). The session must have a Log transfer.
    ///
    /// # Errors
    ///
    /// Returns [`CaptureErrorKind::InvalidInput`] if a buffer is too small for its stride, or
    /// if the session is SDR.
    pub fn develop_p010(
        &mut self,
        planes: &P010FramePlanes<'_>,
        dst: &mut [u8],
        dst_stride: usize,
        frame_index: u64,
    ) -> Result<(), CaptureError> {
        let result = self.develop_p010_inner(planes, dst, dst_stride, frame_index);
        self.record(result)
    }

    fn record(&mut self, result: Result<(), CaptureError>) -> Result<(), CaptureError> {
        match &result {
            Ok(()) => self.last_error.clear(),
            Err(err) => self.last_error = err.to_string(),
        }
        result
    }

    fn row_bytes(&self, channels: usize) -> usize {
        (self.width as usize).saturating_mul(channels)
    }

    fn check_plane(
        &self,
        name: &str,
        buf_len: usize,
        stride: usize,
        row_bytes: usize,
        rows: usize,
    ) -> Result<(), CaptureError> {
        if stride < row_bytes {
            return Err(invalid(format!(
                "{name} plane stride {stride} smaller than row width {row_bytes} for {}x{}",
                self.width, self.height
            )));
        }
        let needed = stride
            .checked_mul(rows.saturating_sub(1))
            .and_then(|prefix| prefix.checked_add(row_bytes))
            .ok_or_else(|| {
                invalid(format!(
                    "{name} plane byte span overflow for {}x{} at stride {stride}",
                    self.width, self.height
                ))
            })?;
        if buf_len < needed {
            return Err(invalid(format!(
                "{name} plane too small for {}x{}: stride {stride}, {buf_len} bytes (need {needed})",
                self.width, self.height
            )));
        }
        Ok(())
    }

    fn grade_rgb8_and_write_bgra(
        &mut self,
        dst: &mut [u8],
        dst_stride: usize,
        bgra_row: usize,
        frame_index: u64,
    ) -> Result<(), CaptureError> {
        crate::workload_priority::yield_video_development_if_needed();
        let (interpolated, reframe) =
            resolve_sdr_timeline_frame(self.timeline.as_ref(), frame_index);
        let (frame_recipe, frame_stock) = interpolated
            .as_ref()
            .map_or((&self.recipe, self.stock_id), |(r, s)| (r, *s));
        let transform = self.track_transform;
        if !transform.is_identity() && frame_has_orientation_sensitive_edits(frame_recipe, reframe)
        {
            let rgb8_len = self.rgb8.len();
            reserve_buf(
                &mut self.upright_rgb8,
                rgb8_len,
                0,
                (self.width, self.height),
                "upright RGB",
            )?;
            let (dw, dh) = transform.oriented_dimensions(self.width, self.height);
            let upright = &mut self.upright_rgb8[..rgb8_len];
            transform.transform_pixels(
                self.rgb8.as_chunks::<RGB_CHANNELS>().0,
                self.width as usize,
                self.height as usize,
                upright.as_chunks_mut::<RGB_CHANNELS>().0,
            );
            if !reframe.is_identity() {
                apply_reframe_bilinear_rgb8_in_place(upright, dw, dh, reframe);
            }
            grade_video_frame_rgb_in_place(
                upright,
                dw,
                dh,
                frame_recipe,
                frame_stock,
                frame_index,
            )?;
            transform.inverse().transform_pixels(
                upright.as_chunks::<RGB_CHANNELS>().0,
                dw as usize,
                dh as usize,
                self.rgb8.as_chunks_mut::<RGB_CHANNELS>().0,
            );
        } else {
            if !reframe.is_identity() {
                apply_reframe_bilinear_rgb8_in_place(
                    &mut self.rgb8,
                    self.width,
                    self.height,
                    reframe,
                );
            }
            grade_video_frame_rgb_in_place(
                &mut self.rgb8,
                self.width,
                self.height,
                frame_recipe,
                frame_stock,
                frame_index,
            )?;
        }
        write_rgb_to_bgra(
            &self.rgb8,
            self.row_bytes(RGB_CHANNELS),
            dst,
            dst_stride,
            bgra_row,
        );
        Ok(())
    }

    fn develop_bgra_inner(
        &mut self,
        src: &[u8],
        src_stride: usize,
        dst: &mut [u8],
        dst_stride: usize,
        frame_index: u64,
    ) -> Result<(), CaptureError> {
        if self.transfer != NegativeTransfer::Sdr {
            return Err(invalid(
                "BGRA input is SDR-only; Log negatives must be decoded as P010".to_string(),
            ));
        }
        let rows = self.height as usize;
        let bgra_row = self.row_bytes(BGRA_CHANNELS);
        self.check_plane("source", src.len(), src_stride, bgra_row, rows)?;
        self.check_plane("destination", dst.len(), dst_stride, bgra_row, rows)?;

        let rgb_row = self.row_bytes(RGB_CHANNELS);
        for_each_row_chunk_mut(&mut self.rgb8, rgb_row, |(row_idx, rgb_row_buf)| {
            let src_row = &src[row_idx * src_stride..row_idx * src_stride + bgra_row];
            swizzle_bgra_row_to_rgb(src_row, rgb_row_buf);
        });
        self.grade_rgb8_and_write_bgra(dst, dst_stride, bgra_row, frame_index)
    }

    fn try_develop_p010_gpu(
        &self,
        planes: &P010FramePlanes<'_>,
        log_kind: LogTransferKind,
        frame_recipe: &FilmRecipe,
        frame_stock_id: Option<FilmStockId>,
        (dst, dst_stride): (&mut [u8], usize),
    ) -> bool {
        ensure_compute_pipeline_ready();
        let Some((pipeline, backend_name)) = try_get_compute_pipeline() else {
            return false;
        };
        if !is_hardware_gpu_device(pipeline.device()) {
            return false;
        }
        let mut effective_recipe = frame_recipe.for_raw_input();
        let (_resolved_stock_id, resolved_lut) =
            crate::pipeline::grading::extensions::resolve_stock_and_blended_lut(
                &mut effective_recipe,
                frame_stock_id,
                None,
            );
        let input = P010VideoFrameInput {
            width: self.width,
            height: self.height,
            y_plane: planes.y,
            y_stride: planes.y_stride,
            chroma: P010ChromaLayout::Interleaved {
                uv_plane: planes.uv,
                uv_stride: planes.uv_stride,
                trailing_cr: None,
                uv_swapped: false,
            },
            transfer: log_kind,
            full_range: false,
            bilinear_chroma: true,
            rotation: P010Rotation::Deg0,
            camera_hlg10_ootf: false,
            reframe: crate::video_pipeline::VideoFrameReframe::IDENTITY,
        };
        match pipeline.develop_p010_frame_to_bgra8(
            &input,
            &effective_recipe,
            resolved_lut.as_slice(),
            dst,
            dst_stride,
        ) {
            Ok(()) => {
                log::trace!(
                    "developed P010 log frame directly on GPU via {backend_name} ({}x{})",
                    self.width,
                    self.height
                );
                true
            }
            Err(err) => {
                log::warn!(
                    "Direct GPU P010 develop failed on {backend_name} ({}x{}), falling back to CPU decode: {err}",
                    self.width,
                    self.height
                );
                false
            }
        }
    }

    fn grade_linear_rec2020_and_write_bgra(
        &mut self,
        frame_recipe: &FilmRecipe,
        frame_stock_id: Option<FilmStockId>,
        dst: &mut [u8],
        dst_stride: usize,
        bgra_row: usize,
        frame_index: u64,
    ) {
        let execution_backend = grade_scene_rec2020_plane_into_or_fallback(
            &self.linear_rec2020,
            &mut self.rgb8,
            (self.width, self.height),
            frame_recipe,
            None,
            frame_stock_id,
            None,
        );
        log::trace!("developed P010 log frame {frame_index} via {execution_backend}");
        write_rgb_to_bgra(
            &self.rgb8,
            self.row_bytes(RGB_CHANNELS),
            dst,
            dst_stride,
            bgra_row,
        );
    }

    fn grade_upright_linear_rec2020_and_write_bgra(
        &mut self,
        frame_recipe: &FilmRecipe,
        frame_stock_id: Option<FilmStockId>,
        reframe: crate::video_pipeline::VideoFrameReframe,
        (dst, dst_stride, bgra_row): (&mut [u8], usize, usize),
        frame_index: u64,
    ) -> Result<(), CaptureError> {
        let (width, rows) = (self.width as usize, self.height as usize);
        let pixels = width.saturating_mul(rows);
        let rgb8_len = pixels.saturating_mul(RGB_CHANNELS);
        reserve_buf(
            &mut self.upright_linear_rec2020,
            pixels,
            [0.0; RGB_CHANNELS],
            (self.width, self.height),
            "upright linear plane",
        )?;
        reserve_buf(
            &mut self.upright_rgb8,
            rgb8_len,
            0,
            (self.width, self.height),
            "upright RGB",
        )?;
        let transform = self.track_transform;
        let (dw, dh) = transform.oriented_dimensions(self.width, self.height);
        let upright_lin = &mut self.upright_linear_rec2020[..pixels];
        let upright_rgb = &mut self.upright_rgb8[..rgb8_len];
        transform.transform_pixels(&self.linear_rec2020[..pixels], width, rows, upright_lin);
        if !reframe.is_identity() {
            apply_reframe_bilinear_rec2020_in_place(upright_lin, dw, dh, reframe);
        }
        let execution_backend = grade_scene_rec2020_plane_into_or_fallback(
            upright_lin,
            upright_rgb,
            (dw, dh),
            frame_recipe,
            None,
            frame_stock_id,
            None,
        );
        log::trace!("developed upright P010 log frame {frame_index} via {execution_backend}");
        transform.inverse().transform_pixels(
            upright_rgb.as_chunks::<RGB_CHANNELS>().0,
            dw as usize,
            dh as usize,
            self.rgb8[..rgb8_len].as_chunks_mut::<RGB_CHANNELS>().0,
        );
        write_rgb_to_bgra(
            &self.rgb8[..rgb8_len],
            self.row_bytes(RGB_CHANNELS),
            dst,
            dst_stride,
            bgra_row,
        );
        Ok(())
    }

    fn decode_p010_into_linear_rec2020(
        &mut self,
        planes: &P010FramePlanes<'_>,
        log_kind: LogTransferKind,
        (luma_row, chroma_row, chroma_rows): (usize, usize, usize),
    ) -> Result<(), CaptureError> {
        let width = self.width as usize;
        let pixels = width.saturating_mul(self.height as usize);
        let rgb8_len = pixels.saturating_mul(RGB_CHANNELS);
        reserve_buf(
            &mut self.rgb8,
            rgb8_len,
            0,
            (self.width, self.height),
            "RGB fallback",
        )?;
        reserve_buf(
            &mut self.linear_rec2020,
            pixels,
            [0.0; RGB_CHANNELS],
            (self.width, self.height),
            "linear plane fallback",
        )?;
        let lut = self
            .log_lut
            .get_or_insert_with(|| Box::new(build_log_decode_lut(log_kind)));
        let lut_ref: &LogDecodeLut = lut;
        let max_cy = chroma_rows.saturating_sub(1);
        for_each_row_chunk_mut(&mut self.linear_rec2020, width, |(row_idx, out_row)| {
            let y_row = &planes.y[row_idx * planes.y_stride..row_idx * planes.y_stride + luma_row];
            let cy0 = (row_idx / CHROMA_SUBSAMPLE).min(max_cy);
            let cy1 = (cy0 + 1).min(max_cy);
            let blend_vertical = (row_idx & 1) != 0 && cy1 != cy0;
            let uv_row0 = &planes.uv[cy0 * planes.uv_stride..cy0 * planes.uv_stride + chroma_row];
            let uv_row1 = &planes.uv[cy1 * planes.uv_stride..cy1 * planes.uv_stride + chroma_row];
            decode_p010_row_to_linear_rec2020_simd(
                y_row,
                (uv_row0, uv_row1, blend_vertical),
                log_kind,
                lut_ref,
                out_row,
            );
        });
        Ok(())
    }

    fn develop_p010_inner(
        &mut self,
        planes: &P010FramePlanes<'_>,
        dst: &mut [u8],
        dst_stride: usize,
        frame_index: u64,
    ) -> Result<(), CaptureError> {
        let Some(log_kind) = self.transfer.log_kind() else {
            return Err(invalid(
                "P010 input needs a Log transfer; SDR negatives must be decoded as BGRA"
                    .to_string(),
            ));
        };
        let width = self.width as usize;
        let rows = self.height as usize;
        let chroma_rows = rows.div_ceil(2);
        let luma_row = width * P010_BYTES_PER_SAMPLE;
        let chroma_row = width.div_ceil(2) * 2 * P010_BYTES_PER_SAMPLE;
        let bgra_row = self.row_bytes(BGRA_CHANNELS);
        self.check_plane("luma", planes.y.len(), planes.y_stride, luma_row, rows)?;
        self.check_plane(
            "chroma",
            planes.uv.len(),
            planes.uv_stride,
            chroma_row,
            chroma_rows,
        )?;
        self.check_plane("destination", dst.len(), dst_stride, bgra_row, rows)?;

        crate::workload_priority::yield_video_development_if_needed();
        let (frame_recipe, frame_stock_id, reframe) = resolve_log_timeline_frame(
            &self.recipe,
            self.stock_id,
            self.timeline.as_ref(),
            frame_index,
        );
        if can_use_direct_p010_gpu(&frame_recipe, reframe)
            && self.try_develop_p010_gpu(
                planes,
                log_kind,
                &frame_recipe,
                frame_stock_id,
                (dst, dst_stride),
            )
        {
            return Ok(());
        }
        self.decode_p010_into_linear_rec2020(
            planes,
            log_kind,
            (luma_row, chroma_row, chroma_rows),
        )?;
        if !self.track_transform.is_identity()
            && frame_has_orientation_sensitive_edits(&frame_recipe, reframe)
        {
            return self.grade_upright_linear_rec2020_and_write_bgra(
                &frame_recipe,
                frame_stock_id,
                reframe,
                (dst, dst_stride, bgra_row),
                frame_index,
            );
        }
        let pixels = width.saturating_mul(rows);
        if !reframe.is_identity() {
            apply_reframe_bilinear_rec2020_in_place(
                &mut self.linear_rec2020[..pixels],
                self.width,
                self.height,
                reframe,
            );
        }
        self.grade_linear_rec2020_and_write_bgra(
            &frame_recipe,
            frame_stock_id,
            dst,
            dst_stride,
            bgra_row,
            frame_index,
        );
        Ok(())
    }
}

#[inline]
const fn decode_p010_sample(sample: P010LeSample) -> u16 {
    u16::from_le_bytes(sample) >> P010_SAMPLE_SHIFT
}

/// Converts one full-range 10-bit `R'G'B'` (`[0..=1023]`) Log code triple to 10-bit video-range
/// ITU-R BT.2020 non-constant-luminance `[Y', Cb', Cr']` (`Y' in 64..=940`, `Cb'/Cr' in 64..=960`).
#[must_use]
pub fn rgb10_to_ycbcr10_video(rgb10: [u16; RGB_CHANNELS]) -> [u16; RGB_CHANNELS] {
    let r_norm = (f32::from(rgb10[0]) / MAX_10BIT_CODE).clamp(0.0, 1.0);
    let g_norm = (f32::from(rgb10[1]) / MAX_10BIT_CODE).clamp(0.0, 1.0);
    let b_norm = (f32::from(rgb10[2]) / MAX_10BIT_CODE).clamp(0.0, 1.0);
    let luma_norm = BT2020_KR * r_norm + BT2020_KG * g_norm + BT2020_KB * b_norm;
    let blue_diff = (b_norm - luma_norm) / BT2020_B_CB;
    let red_diff = (r_norm - luma_norm) / BT2020_R_CR;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to narrow 10-bit video range 64.0..=960.0 before cast"
    )]
    {
        let luma_code = (VIDEO_RANGE_Y_OFFSET_10BIT + luma_norm * VIDEO_RANGE_Y_SCALE_10BIT)
            .round()
            .clamp(VIDEO_RANGE_Y_OFFSET_10BIT, VIDEO_RANGE_Y_MAX_10BIT)
            as u16;
        let chroma_blue = (VIDEO_RANGE_C_OFFSET_10BIT + blue_diff * VIDEO_RANGE_C_SCALE_10BIT)
            .round()
            .clamp(VIDEO_RANGE_C_MIN_10BIT, VIDEO_RANGE_C_MAX_10BIT)
            as u16;
        let chroma_red = (VIDEO_RANGE_C_OFFSET_10BIT + red_diff * VIDEO_RANGE_C_SCALE_10BIT)
            .round()
            .clamp(VIDEO_RANGE_C_MIN_10BIT, VIDEO_RANGE_C_MAX_10BIT)
            as u16;
        [luma_code, chroma_blue, chroma_red]
    }
}

/// Converts one 10-bit video-range BT.2020 `Y'CbCr` sample to full-range 10-bit `R'G'B'` codes,
/// leaving the (Log) transfer encoding untouched.
#[must_use]
pub fn ycbcr10_video_to_rgb10(luma: u16, cb: u16, cr: u16) -> [u16; 3] {
    let luma_norm = (f32::from(luma) - VIDEO_RANGE_Y_OFFSET_10BIT) / VIDEO_RANGE_Y_SCALE_10BIT;
    let chroma_blue = (f32::from(cb) - VIDEO_RANGE_C_OFFSET_10BIT) / VIDEO_RANGE_C_SCALE_10BIT;
    let chroma_red = (f32::from(cr) - VIDEO_RANGE_C_OFFSET_10BIT) / VIDEO_RANGE_C_SCALE_10BIT;
    let to_code = |v: f32| -> u16 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to 0.0..=1023.0 before the cast"
        )]
        let code = (v * MAX_10BIT_CODE).round().clamp(0.0, MAX_10BIT_CODE) as u16;
        code
    };
    [
        to_code(luma_norm + BT2020_R_CR * chroma_red),
        to_code(luma_norm - BT2020_G_CB * chroma_blue - BT2020_G_CR * chroma_red),
        to_code(luma_norm + BT2020_B_CB * chroma_blue),
    ]
}

#[inline]
fn decode_chroma_pair_f32(pair: P010ChromaPair) -> [f32; CHROMA_PAIR_SAMPLES] {
    [
        f32::from(decode_p010_sample(pair[0])),
        f32::from(decode_p010_sample(pair[1])),
    ]
}

#[inline]
fn sample_vertical_chroma(
    uv0: &[P010ChromaPair],
    uv1: &[P010ChromaPair],
    cx: usize,
    blend_vertical: bool,
) -> [f32; CHROMA_PAIR_SAMPLES] {
    let idx = cx.min(uv0.len().saturating_sub(1));
    let top = decode_chroma_pair_f32(uv0[idx]);
    if !blend_vertical {
        return top;
    }
    let bot = decode_chroma_pair_f32(uv1[idx]);
    [f32::midpoint(top[0], bot[0]), f32::midpoint(top[1], bot[1])]
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0.0..=1023.0 before the cast"
)]
fn decode_p010_row_to_linear_rec2020_simd(
    y_row: &[u8],
    (uv_row0, uv_row1, blend_vertical): (&[u8], &[u8], bool),
    transfer: LogTransferKind,
    lut: &LogDecodeLut,
    out_row: &mut [[f32; RGB_CHANNELS]],
) {
    let (y_samples, _) = y_row.as_chunks::<P010_BYTES_PER_SAMPLE>();
    let (uv0_samples, _) = uv_row0.as_chunks::<P010_BYTES_PER_SAMPLE>();
    let (uv0_pairs, _) = uv0_samples.as_chunks::<CHROMA_PAIR_SAMPLES>();
    let (uv1_samples, _) = uv_row1.as_chunks::<P010_BYTES_PER_SAMPLE>();
    let (uv1_pairs, _) = uv1_samples.as_chunks::<CHROMA_PAIR_SAMPLES>();
    let max_cx = uv0_pairs.len().saturating_sub(1);

    let (y_blocks, y_rem) = y_samples.as_chunks::<SIMD_LANES>();
    let (out_blocks, out_rem) = out_row.as_chunks_mut::<SIMD_LANES>();

    let y_off_v = f32x8::splat(VIDEO_RANGE_Y_OFFSET_10BIT);
    let y_inv_scale_v = f32x8::splat(1.0 / VIDEO_RANGE_Y_SCALE_10BIT);
    let c_off_v = f32x8::splat(VIDEO_RANGE_C_OFFSET_10BIT);
    let c_inv_scale_v = f32x8::splat(1.0 / VIDEO_RANGE_C_SCALE_10BIT);
    let red_weight = f32x8::splat(BT2020_R_CR);
    let green_blue_weight = f32x8::splat(BT2020_G_CB);
    let green_red_weight = f32x8::splat(BT2020_G_CR);
    let blue_weight = f32x8::splat(BT2020_B_CB);
    let max_code_v = f32x8::splat(MAX_10BIT_CODE);
    let zero_v = f32x8::ZERO;

    for (blk_idx, (out_blk, y_blk)) in out_blocks.iter_mut().zip(y_blocks.iter()).enumerate() {
        let luma_v = f32x8::from(y_blk.map(|s| f32::from(decode_p010_sample(s))));
        let c_base = blk_idx * CHROMA_PAIRS_PER_SIMD_BLOCK;
        let [cb0, cr0] = sample_vertical_chroma(uv0_pairs, uv1_pairs, c_base, blend_vertical);
        let [cb1, cr1] = sample_vertical_chroma(uv0_pairs, uv1_pairs, c_base + 1, blend_vertical);
        let [cb2, cr2] = sample_vertical_chroma(uv0_pairs, uv1_pairs, c_base + 2, blend_vertical);
        let [cb3, cr3] = sample_vertical_chroma(uv0_pairs, uv1_pairs, c_base + 3, blend_vertical);
        let [cb4, cr4] = sample_vertical_chroma(
            uv0_pairs,
            uv1_pairs,
            (c_base + 4).min(max_cx),
            blend_vertical,
        );
        let chroma_blue_v = f32x8::from([
            cb0,
            f32::midpoint(cb0, cb1),
            cb1,
            f32::midpoint(cb1, cb2),
            cb2,
            f32::midpoint(cb2, cb3),
            cb3,
            f32::midpoint(cb3, cb4),
        ]);
        let chroma_red_v = f32x8::from([
            cr0,
            f32::midpoint(cr0, cr1),
            cr1,
            f32::midpoint(cr1, cr2),
            cr2,
            f32::midpoint(cr2, cr3),
            cr3,
            f32::midpoint(cr3, cr4),
        ]);

        let luma_norm = (luma_v - y_off_v) * y_inv_scale_v;
        let blue_diff = (chroma_blue_v - c_off_v) * c_inv_scale_v;
        let red_diff = (chroma_red_v - c_off_v) * c_inv_scale_v;

        let clamp_code = |v: f32x8| {
            (v * max_code_v)
                .round()
                .max(zero_v)
                .min(max_code_v)
                .to_array()
        };
        let r_arr = clamp_code(luma_norm + red_weight * red_diff);
        let g_arr =
            clamp_code(luma_norm - green_blue_weight * blue_diff - green_red_weight * red_diff);
        let b_arr = clamp_code(luma_norm + blue_weight * blue_diff);

        let r_lin = f32x8::from(r_arr.map(|c| lut[c as usize]));
        let g_lin = f32x8::from(g_arr.map(|c| lut[c as usize]));
        let b_lin = f32x8::from(b_arr.map(|c| lut[c as usize]));
        *out_blk = decode_log_linear_lanes_to_linear_rec2020(r_lin, g_lin, b_lin, transfer);
    }

    let rem_x_base = y_blocks.len() * SIMD_LANES;
    for (local_x, (out_px, &y_s)) in out_rem.iter_mut().zip(y_rem.iter()).enumerate() {
        let fx = rem_x_base + local_x;
        let cx0 = (fx / CHROMA_SUBSAMPLE).min(max_cx);
        let v0 = sample_vertical_chroma(uv0_pairs, uv1_pairs, cx0, blend_vertical);
        let [chroma_blue, chroma_red] = if (fx & 1) != 0 && cx0 < max_cx {
            let v1 = sample_vertical_chroma(uv0_pairs, uv1_pairs, cx0 + 1, blend_vertical);
            [f32::midpoint(v0[0], v1[0]), f32::midpoint(v0[1], v1[1])]
        } else {
            v0
        };
        let luma_norm = (f32::from(decode_p010_sample(y_s)) - VIDEO_RANGE_Y_OFFSET_10BIT)
            / VIDEO_RANGE_Y_SCALE_10BIT;
        let blue_diff = (chroma_blue - VIDEO_RANGE_C_OFFSET_10BIT) / VIDEO_RANGE_C_SCALE_10BIT;
        let red_diff = (chroma_red - VIDEO_RANGE_C_OFFSET_10BIT) / VIDEO_RANGE_C_SCALE_10BIT;
        let to_code = |v: f32| (v * MAX_10BIT_CODE).round().clamp(0.0, MAX_10BIT_CODE) as u16;
        let rgb10 = [
            to_code(luma_norm + BT2020_R_CR * red_diff),
            to_code(luma_norm - BT2020_G_CB * blue_diff - BT2020_G_CR * red_diff),
            to_code(luma_norm + BT2020_B_CB * blue_diff),
        ];
        *out_px = decode_log_rgb10_pixel_to_linear_rec2020(rgb10, transfer, lut);
    }
}

#[inline]
fn swizzle_bgra_row_to_rgb(src_bgra: &[u8], dst_rgb: &mut [u8]) {
    let (bgra_pixels, _) = src_bgra.as_chunks::<BGRA_CHANNELS>();
    let (rgb_pixels, _) = dst_rgb.as_chunks_mut::<RGB_CHANNELS>();
    let (bgra_blocks, bgra_rem) = bgra_pixels.as_chunks::<SIMD_LANES>();
    let (rgb_blocks, rgb_rem) = rgb_pixels.as_chunks_mut::<SIMD_LANES>();
    for (bgra_blk, rgb_blk) in bgra_blocks.iter().zip(rgb_blocks.iter_mut()) {
        *rgb_blk = bgra_blk.map(|[b, g, r, _]| [r, g, b]);
    }
    for (rgb, &[b, g, r, _]) in rgb_rem.iter_mut().zip(bgra_rem.iter()) {
        *rgb = [r, g, b];
    }
}

#[inline]
fn swizzle_rgb_row_to_bgra(src_rgb: &[u8], dst_bgra: &mut [u8]) {
    let (rgb_pixels, _) = src_rgb.as_chunks::<RGB_CHANNELS>();
    let (bgra_pixels, _) = dst_bgra.as_chunks_mut::<BGRA_CHANNELS>();
    let (rgb_blocks, rgb_rem) = rgb_pixels.as_chunks::<SIMD_LANES>();
    let (bgra_blocks, bgra_rem) = bgra_pixels.as_chunks_mut::<SIMD_LANES>();
    for (rgb_blk, bgra_blk) in rgb_blocks.iter().zip(bgra_blocks.iter_mut()) {
        *bgra_blk = rgb_blk.map(|[r, g, b]| [b, g, r, OPAQUE_ALPHA]);
    }
    for (bgra, &[r, g, b]) in bgra_rem.iter_mut().zip(rgb_rem.iter()) {
        *bgra = [b, g, r, OPAQUE_ALPHA];
    }
}

fn write_rgb_to_bgra(
    rgb: &[u8],
    rgb_row: usize,
    dst: &mut [u8],
    dst_stride: usize,
    bgra_row: usize,
) {
    let row_count = rgb.len() / rgb_row.max(1);
    let dst_len = row_count.saturating_mul(dst_stride).min(dst.len());
    let dst_slice = &mut dst[..dst_len];
    for_each_row_chunk_mut(dst_slice, dst_stride, |(row_idx, dst_stride_row)| {
        let rgb_row_buf = &rgb[row_idx * rgb_row..(row_idx + 1) * rgb_row];
        swizzle_rgb_row_to_bgra(rgb_row_buf, &mut dst_stride_row[..bgra_row]);
    });
}

#[cfg(test)]
mod tests;
