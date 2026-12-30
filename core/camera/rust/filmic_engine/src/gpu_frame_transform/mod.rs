//! Cross-platform GPU execution of YUV420/BGRA/RGB crop-scale, format conversion, Log encoding,
//! and video frame grading (`frame_transform.tmpl.wgsl`) on any [`gpu_compute::ComputeDevice`]
//! (Vulkan, Metal, DX12, and Browser/Native WebGPU).

mod dispatch;
#[cfg(test)]
mod tests;

use std::sync::Arc;

pub(crate) use dispatch::plan_gpu_rgb_to_semi_planar_encode;
use gpu_compute::{CommandStream, DeviceError, Result, TypedBuffer, layout::ShaderType};

use crate::{
    constants::RGB_CHANNELS,
    gpu_compute_kernels::{FilmicComputePipeline, embedded},
    yuv_preview::{
        BgraPlane, BgraPlaneMut, RgbPlane, RgbPlaneMut, YuvPlane, YuvToRgbParams,
        center_crop_window_coords,
    },
};

const WG_X: u32 = embedded::frame_transform::WORKGROUP_SIZE_X;
const WG_Y: u32 = embedded::frame_transform::WORKGROUP_SIZE_Y;
const THREADS_PER_WG: u32 = WG_X * WG_Y;
const MAX_WORKGROUPS_X: u32 = 1024;
const MIN_WORKGROUPS: u32 = 1;
pub(super) const MIN_ITEMS: u32 = 1;
pub(super) const MIN_DIMENSION: u32 = 1;
pub(super) const SINGLE_ROW_HEIGHT: u32 = 1;
const DEFAULT_PIXEL_STRIDE: u32 = 1;
pub(super) const BYTES_PER_U32: usize = 4;
const PIXELS_PER_RGB_GROUP: usize = 4;
const WORDS_PER_RGB_GROUP: usize = 3;
const MIN_SCRATCH_WORDS: usize = 1024;
pub(super) const MIN_ALLOC_WORDS: usize = 1;
pub(super) const NO_SRC_WORDS: usize = 0;
/// Width of the largest frame (UHD 4K video) whose transform scratch stays cached.
const MAX_CACHED_SCRATCH_FRAME_WIDTH: usize = 3840;
/// Height of the largest frame (UHD 4K video) whose transform scratch stays cached.
const MAX_CACHED_SCRATCH_FRAME_HEIGHT: usize = 2160;
/// Largest `frame_transform` scratch buffer (in `u32` words) kept alive between calls: one
/// packed RGB8 UHD frame. Per-frame video grading up to 4K (`gpu_grade_rgb_frame_in_place`)
/// therefore never reallocates GPU buffers, while one-off full-resolution still conversions
/// (12–48 MP BGRA) release their buffers instead of pinning them for the pipeline's lifetime.
const MAX_CACHED_SCRATCH_WORDS: usize =
    MAX_CACHED_SCRATCH_FRAME_WIDTH * MAX_CACHED_SCRATCH_FRAME_HEIGHT * RGB_CHANNELS / BYTES_PER_U32;
pub(super) const NO_FLAGS: u32 = 0;
pub(super) const ZERO_U32: u32 = 0;
pub(super) const ZERO_U8: u8 = 0;
pub(super) const NV12_WIDTH_ALIGNMENT: usize = 4;
pub(super) const CHROMA_SUBSAMPLE_ALIGNMENT: usize = 2;
pub(super) const NV12_LUMA_PIXELS_PER_WORD: u32 = 4;
pub(super) const P010_LUMA_PIXELS_PER_WORD: u32 = 2;

const FLAG_MIRROR_HORIZONTAL: u32 = 4;
pub(super) const FLAG_IS_HLG: u32 = 8;
pub(super) const FLAG_IS_ALREADY_LOG: u32 = 16;
/// `FrameTransformPushConstants::rot_and_flags` bit swapping semi-planar chroma pairs to `VU` (`NV21`).
pub const FLAG_SWAP_CHROMA_UV: u32 = 32;

/// Unified view-transform mode for `OP_VIDEO_GRADE_RGB` (`frame_transform_video_grade.tmpl.wgsl`).
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VideoGradeTonemapMode {
    /// Display-referred shoulder rolloff (`highlight_rolloff`).
    DisplayRolloff = 0,
    /// Academy ACES filmic curve (`tonemap_mode == 1`).
    Aces = 1,
    /// Reinhard highlight compression (`tonemap_mode == 2`).
    Reinhard = 2,
    /// Energy-conserving hue-preserving `Sigmoid` (`tonemap_mode == 3`).
    Sigmoid = 3,
    /// Parametric hyperbolic-power `AgX` with Inset/Outset (`is_raw == 1`).
    Agx = 4,
}

impl VideoGradeTonemapMode {
    /// Resolves the [`VideoGradeTonemapMode`] matching `recipe` (`tonemap_mode` & `is_raw`).
    #[must_use]
    pub const fn from_recipe(recipe: &crate::recipe::FilmRecipe) -> Self {
        match recipe.tonemap_mode {
            crate::recipe::TonemapMode::Aces => Self::Aces,
            crate::recipe::TonemapMode::Reinhard => Self::Reinhard,
            crate::recipe::TonemapMode::Sigmoid => Self::Sigmoid,
            crate::recipe::TonemapMode::AgX if recipe.is_raw.is_raw() => Self::Agx,
            crate::recipe::TonemapMode::AgX => Self::DisplayRolloff,
        }
    }
}

/// Strongly-typed operation mode for `src/shaders/frame_transform.tmpl.wgsl`.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameTransformOp {
    /// Converts `YUV_420_888` planes with rotation, mirror, and center crop into packed `RGB8`.
    Yuv420ToRgb = 0,
    /// Converts strided `BGRA8888` with rotation, mirror, and center crop into packed `RGB8`.
    BgraToRgb = 1,
    /// Center-crops and bilinearly scales strided `BGRA8888` into strided `BGRA8888`.
    CropScaleBgra = 2,
    /// Center-crops and bilinearly scales packed `RGB8` into packed `RGB8`.
    CropScaleRgb = 3,
    /// Applies full filmic video grading (log decode, WB, exposure, contrast, rolloff, saturation, grain) to `RGB8`.
    VideoGradeRgb = 4,
    /// Generates a deterministic smooth RGB gradient scene on the GPU.
    SyntheticSceneRgb = 6,
    /// Generates a deterministic 8-bar color + luma ramp test pattern on the GPU.
    TestPatternRgb = 7,
    /// Unpacks 32-bit `0xAARRGGBB` words into 3-byte `RGB8`.
    UnpackArgbToRgb = 8,
    /// Unpacks 4-byte `RGBA8` words into 3-byte `RGB8`.
    UnpackRgbaToRgb = 9,
    /// Crops, scales, and encodes `RGB8` into semi-planar 8-bit `NV12` (`BT.709` studio swing).
    RgbToNv12 = 10,
    /// Crops, scales, and encodes `RGB8` into semi-planar 10-bit `P010LE` (`ACEScct` + `BT.709`).
    RgbToP010 = 11,
    /// Decodes semi-planar 10-bit video-range `P010LE` (`BT.2020` + `ACEScct`/`HLG10`/`AppleLog`) into `sRGB8`.
    P010ToSrgb8 = 12,
    /// Evaluates the 16×12 portrait face saliency grid + 13×13 object tracking patch on the GPU.
    AfSaliencyGrid = 13,
}

impl FrameTransformOp {
    /// Returns the numeric shader `op_mode` code matching `frame_transform.tmpl.wgsl`.
    #[must_use]
    pub const fn code(self) -> u32 {
        self as u32
    }
}

pub const OP_YUV420_TO_RGB: u32 = FrameTransformOp::Yuv420ToRgb.code();
pub const OP_BGRA_TO_RGB: u32 = FrameTransformOp::BgraToRgb.code();
pub const OP_CROP_SCALE_BGRA: u32 = FrameTransformOp::CropScaleBgra.code();
pub const OP_CROP_SCALE_RGB: u32 = FrameTransformOp::CropScaleRgb.code();
pub const OP_VIDEO_GRADE_RGB: u32 = FrameTransformOp::VideoGradeRgb.code();
pub const OP_SYNTHETIC_SCENE_RGB: u32 = FrameTransformOp::SyntheticSceneRgb.code();
pub const OP_TEST_PATTERN_RGB: u32 = FrameTransformOp::TestPatternRgb.code();
pub const OP_UNPACK_ARGB_TO_RGB: u32 = FrameTransformOp::UnpackArgbToRgb.code();
pub const OP_UNPACK_RGBA_TO_RGB: u32 = FrameTransformOp::UnpackRgbaToRgb.code();
pub const OP_RGB_TO_NV12: u32 = FrameTransformOp::RgbToNv12.code();
pub const OP_RGB_TO_P010: u32 = FrameTransformOp::RgbToP010.code();
pub const OP_P010_TO_SRGB8: u32 = FrameTransformOp::P010ToSrgb8.code();
pub const OP_AF_SALIENCY_GRID: u32 = FrameTransformOp::AfSaliencyGrid.code();

/// Number of portrait face grid columns (`16`).
pub const AF_FACE_GRID_COLS: usize = 16;
/// Number of portrait face grid rows (`12`).
pub const AF_FACE_GRID_ROWS: usize = 12;
/// Total portrait face grid cells (`16 * 12 = 192`).
pub const AF_FACE_GRID_CELLS: usize = AF_FACE_GRID_COLS * AF_FACE_GRID_ROWS;
/// Number of object tracking search steps per axis (`13`).
pub const AF_OBJECT_SEARCH_STEPS: usize = 13;
/// Total object tracking search cells (`13 * 13 = 169`).
pub const AF_OBJECT_SEARCH_CELLS: usize = AF_OBJECT_SEARCH_STEPS * AF_OBJECT_SEARCH_STEPS;
/// Total AF saliency cells evaluated per GPU dispatch (`192 + 169 = 361`).
pub const AF_TOTAL_SALIENCY_CELLS: usize = AF_FACE_GRID_CELLS + AF_OBJECT_SEARCH_CELLS;
pub(super) const AF_FLOATS_PER_CELL: usize = 2;
pub(super) const AF_TOTAL_OUTPUT_WORDS: usize = AF_TOTAL_SALIENCY_CELLS * AF_FLOATS_PER_CELL;

/// Compact GPU/CPU autofocus saliency grid containing `[score, edge_gradient]` per cell.
#[derive(Debug, Clone)]
pub struct AfSaliencyGridOutput {
    /// `16 × 12` (`192`) portrait skin + edge saliency cells (`[score, edge]`).
    pub face_cells: [[f32; AF_FLOATS_PER_CELL]; AF_FACE_GRID_CELLS],
    /// `13 × 13` (`169`) anchor object patch similarity + edge cells (`[score, edge]`).
    pub object_cells: [[f32; AF_FLOATS_PER_CELL]; AF_OBJECT_SEARCH_CELLS],
}

pub(super) const P010_BYTES_PER_SAMPLE: usize = 2;
pub(super) const LOG_TRANSFER_ACESCCT_CODE: u32 = 1;
pub(super) const LOG_TRANSFER_HLG10_CODE: u32 = 2;
pub(super) const LOG_TRANSFER_APPLE_LOG_CODE: u32 = 3;

/// Clockwise sensor orientation in 90-degree quarter-turn increments.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SensorQuarterTurn {
    /// Upright (`0°`).
    Deg0 = 0,
    /// Rotated `90°` clockwise.
    Deg90 = 1,
    /// Rotated `180°` clockwise.
    Deg180 = 2,
    /// Rotated `270°` clockwise.
    Deg270 = 3,
}

impl SensorQuarterTurn {
    const FULL_CIRCLE_DEGREES: i32 = 360;
    const QUARTER_TURN_90_DEGREES: i32 = 90;
    const HALF_TURN_180_DEGREES: i32 = 180;
    const THREE_QUARTER_TURN_270_DEGREES: i32 = 270;

    /// Normalizes a sensor orientation angle in degrees to a [`SensorQuarterTurn`].
    #[must_use]
    pub const fn from_sensor_degrees(sensor_orientation_degrees: i32) -> Self {
        match sensor_orientation_degrees.rem_euclid(Self::FULL_CIRCLE_DEGREES) {
            Self::QUARTER_TURN_90_DEGREES => Self::Deg90,
            Self::HALF_TURN_180_DEGREES => Self::Deg180,
            Self::THREE_QUARTER_TURN_270_DEGREES => Self::Deg270,
            _ => Self::Deg0,
        }
    }

    /// Returns `true` when width and height are swapped (`90°` or `270°`).
    #[must_use]
    pub const fn is_transposed(self) -> bool {
        matches!(self, Self::Deg90 | Self::Deg270)
    }

    /// Returns `(upright_width, upright_height)` after applying the sensor orientation.
    #[must_use]
    pub const fn upright_dims(self, src_width: u32, src_height: u32) -> (u32, u32) {
        if self.is_transposed() {
            (src_height, src_width)
        } else {
            (src_width, src_height)
        }
    }

    /// Packs the 2-bit rotation code with `mirror_horizontal` into `rot_and_flags`.
    #[must_use]
    pub const fn pack_flags(self, mirror_horizontal: bool) -> u32 {
        let mirror_bit = if mirror_horizontal {
            FLAG_MIRROR_HORIZONTAL
        } else {
            NO_FLAGS
        };
        (self as u32) | mirror_bit
    }
}

/// 128-byte push constants block for `src/shaders/frame_transform.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct FrameTransformPushConstants {
    pub op_mode: u32,
    pub src_width: u32,
    pub src_height: u32,
    pub dst_width: u32,
    pub dst_height: u32,
    pub crop_x: u32,
    pub crop_w: u32,
    pub crop_y: u32,
    pub crop_h: u32,
    pub rot_and_flags: u32,
    pub y_row_stride: u32,
    pub y_pixel_stride: u32,
    pub u_offset: u32,
    pub u_row_stride: u32,
    pub u_pixel_stride: u32,
    pub v_offset: u32,
    pub v_row_stride: u32,
    pub v_pixel_stride: u32,
    pub y_max: u32,
    pub u_max: u32,
    pub v_max: u32,
    pub frame_seed: i32,
    pub exposure_ev: f32,
    pub contrast: f32,
    pub warmth: f32,
    pub tint: f32,
    pub saturation: f32,
    pub highlight_rolloff: f32,
    pub shadow_lift: f32,
    pub grain_amount: f32,
    pub total_items: u32,
    pub grid_stride_x: u32,
}

const _: () = {
    embedded::frame_transform::assert_push_constants::<FrameTransformPushConstants>();
};

/// Reusable GPU storage buffers for `frame_transform` dispatches.
pub(crate) struct CachedFrameTransformBuffers {
    pub(crate) src_words: TypedBuffer<u32>,
    pub(crate) dst_words: TypedBuffer<u32>,
}

impl CachedFrameTransformBuffers {
    #[inline]
    pub(crate) fn is_oversized(&self) -> bool {
        self.src_words.len() > MAX_CACHED_SCRATCH_WORDS
            || self.dst_words.len() > MAX_CACHED_SCRATCH_WORDS
    }
}

/// 2D compute dispatch dimensions for 1D-indexed `frame_transform` work items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DispatchGrid {
    pub(super) width_invocations: u32,
    pub(super) height_invocations: u32,
    pub(super) grid_stride_x: u32,
}

impl DispatchGrid {
    #[inline]
    pub(super) const fn for_items(total_items: u32) -> Self {
        let safe_items = if total_items < MIN_ITEMS {
            MIN_ITEMS
        } else {
            total_items
        };
        let raw_wg_x = safe_items.div_ceil(THREADS_PER_WG);
        let wg_x = if raw_wg_x < MIN_WORKGROUPS {
            MIN_WORKGROUPS
        } else if raw_wg_x > MAX_WORKGROUPS_X {
            MAX_WORKGROUPS_X
        } else {
            raw_wg_x
        };
        let grid_stride_x = wg_x * WG_X;
        let raw_height = safe_items.div_ceil(grid_stride_x);
        let height_invocations = if raw_height < MIN_WORKGROUPS {
            MIN_WORKGROUPS
        } else {
            raw_height
        };
        Self {
            width_invocations: grid_stride_x,
            height_invocations,
            grid_stride_x,
        }
    }
}

/// Word and byte layout for 4-pixel-per-group packed `RGB8` (`3` `u32` words per `4` RGB pixels).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RgbWordLayout {
    pub(super) total_groups: u32,
    pub(super) dst_words: usize,
    pub(super) total_rgb_bytes: usize,
}

impl RgbWordLayout {
    #[inline]
    pub(super) fn for_dimensions(width: u32, height: u32) -> Result<Self> {
        let total_pixels = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| DeviceError::Backend {
                message: format!("Frame dimensions overflow usize: {width}x{height}"),
            })?;
        let total_rgb_bytes =
            total_pixels
                .checked_mul(RGB_CHANNELS)
                .ok_or_else(|| DeviceError::Backend {
                    message: format!("RGB byte count overflow for {total_pixels} pixels"),
                })?;
        let total_groups = total_pixels
            .div_ceil(PIXELS_PER_RGB_GROUP)
            .max(MIN_ALLOC_WORDS);
        let total_groups_u32 = u32::try_from(total_groups).map_err(|e| DeviceError::Backend {
            message: format!("RGB group count exceeds u32: {e}"),
        })?;
        let dst_words = total_groups.saturating_mul(WORDS_PER_RGB_GROUP);
        Ok(Self {
            total_groups: total_groups_u32,
            dst_words,
            total_rgb_bytes,
        })
    }
}

#[inline]
pub(super) fn max_index_u32(byte_len: usize) -> u32 {
    u32::try_from(byte_len.saturating_sub(MIN_ALLOC_WORDS)).unwrap_or(ZERO_U32)
}

#[inline]
fn resolve_oriented_crop_and_flags(params: &YuvToRgbParams) -> ((u32, u32, u32, u32), u32) {
    let turn = SensorQuarterTurn::from_sensor_degrees(params.sensor_orientation_degrees);
    let (upright_w, upright_h) = turn.upright_dims(params.src_width, params.src_height);
    let crop = center_crop_window_coords(
        upright_w,
        upright_h,
        params.target_width,
        params.target_height,
        params.crop_factor,
    );
    (crop, turn.pack_flags(params.mirror_horizontal))
}

impl FilmicComputePipeline {
    pub(crate) fn acquire_or_grow_transform_scratch(
        &self,
        needed_src_words: usize,
        needed_dst_words: usize,
    ) -> Result<CachedFrameTransformBuffers> {
        let alloc_src = needed_src_words.max(MIN_ALLOC_WORDS);
        let alloc_dst = needed_dst_words.max(MIN_ALLOC_WORDS);
        let max_binding =
            usize::try_from(self.device.caps().max_storage_buffer_range).unwrap_or(usize::MAX);
        if alloc_src.saturating_mul(BYTES_PER_U32) > max_binding
            || alloc_dst.saturating_mul(BYTES_PER_U32) > max_binding
        {
            return Err(DeviceError::Backend {
                message: format!(
                    "frame_transform buffer exceeds max_storage_buffer_binding_size ({max_binding} B)"
                ),
            });
        }

        let taken = self
            .frame_transform_scratch
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();

        if let Some(mut existing) = taken {
            let needs_src = existing.src_words.len() < alloc_src;
            let needs_dst = existing.dst_words.len() < alloc_dst;
            if needs_src || needs_dst {
                // Invalidate before and after replacing buffers so neither a mid-growth allocation
                // error nor a newly allocated buffer reusing a freed handle can collide with cached
                // descriptors in pooled CommandStreams.
                self.invalidate_command_streams();
                if needs_src {
                    existing.src_words = TypedBuffer::<u32>::storage(
                        &self.device,
                        alloc_src.max(MIN_SCRATCH_WORDS),
                    )?;
                }
                if needs_dst {
                    existing.dst_words = TypedBuffer::<u32>::storage(
                        &self.device,
                        alloc_dst.max(MIN_SCRATCH_WORDS),
                    )?;
                }
                self.invalidate_command_streams();
            }
            Ok(existing)
        } else {
            Ok(CachedFrameTransformBuffers {
                src_words: TypedBuffer::<u32>::storage(
                    &self.device,
                    alloc_src.max(MIN_SCRATCH_WORDS),
                )?,
                dst_words: TypedBuffer::<u32>::storage(
                    &self.device,
                    alloc_dst.max(MIN_SCRATCH_WORDS),
                )?,
            })
        }
    }

    pub(crate) fn return_transform_scratch(&self, scratch: CachedFrameTransformBuffers) {
        if scratch.is_oversized() {
            drop(scratch);
            self.invalidate_command_streams();
            return;
        }
        let replaced = self
            .frame_transform_scratch
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .replace(scratch);
        if let Some(prev) = replaced {
            drop(prev);
            self.invalidate_command_streams();
        }
    }

    /// Appends a `frame_transform` compute dispatch directly into an open `stream`, allowing
    /// offline video developers to chain `OP_RGB_TO_NV12` / `NV21` after `rgb8_codec` inside one
    /// GPU submission with zero intermediate CPU `RGB8` readback.
    pub(crate) fn record_frame_transform_pass(
        &self,
        stream: &mut CommandStream,
        src_buf: &TypedBuffer<u32>,
        dst_buf: &TypedBuffer<u32>,
        mut pc: FrameTransformPushConstants,
    ) -> Result<()> {
        let kernel = self.kernels.frame_transform.kernel()?;
        let dispatch = DispatchGrid::for_items(pc.total_items);
        pc.grid_stride_x = dispatch.grid_stride_x;
        let grid = kernel.grid(dispatch.width_invocations, dispatch.height_invocations);
        stream.dispatch_pushed(kernel.as_ref(), grid, &[src_buf, dst_buf], &pc)
    }

    fn dispatch_and_readback_transform_scratch<R>(
        &self,
        scratch: CachedFrameTransformBuffers,
        needed_dst_words: usize,
        pc: FrameTransformPushConstants,
        readback: R,
    ) -> Result<()>
    where
        R: FnOnce(&[u8]),
    {
        let run_res = (|| -> Result<()> {
            if scratch.is_oversized() {
                let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
                self.record_frame_transform_pass(
                    &mut stream,
                    &scratch.src_words,
                    &scratch.dst_words,
                    pc,
                )?;
                self.submit_ephemeral_stream(stream)?;
            } else {
                let mut stream = self.acquire_recording_stream()?;
                self.record_frame_transform_pass(
                    &mut stream,
                    &scratch.src_words,
                    &scratch.dst_words,
                    pc,
                )?;
                self.submit_and_return_stream(stream)?;
            }

            scratch.dst_words.with_slice(|words| {
                let bytes: &[u8] = bytemuck::cast_slice(&words[..needed_dst_words]);
                readback(bytes);
            })
        })();
        self.return_transform_scratch(scratch);
        run_res
    }

    pub(super) fn execute_frame_transform_sync<U, R>(
        &self,
        needed_src_words: usize,
        needed_dst_words: usize,
        pc: FrameTransformPushConstants,
        upload: U,
        readback: R,
    ) -> Result<()>
    where
        U: FnOnce(&mut [u8]),
        R: FnOnce(&[u8]),
    {
        let scratch = self.acquire_or_grow_transform_scratch(needed_src_words, needed_dst_words)?;
        if needed_src_words > NO_SRC_WORDS
            && let Err(err) = scratch.src_words.with_mut_slice(|words| {
                let bytes: &mut [u8] = bytemuck::cast_slice_mut(&mut words[..needed_src_words]);
                upload(bytes);
            })
        {
            self.return_transform_scratch(scratch);
            return Err(err);
        }
        self.dispatch_and_readback_transform_scratch(scratch, needed_dst_words, pc, readback)
    }

    pub(super) fn execute_rgb_output_transform_sync<U>(
        &self,
        needed_src_words: usize,
        layout: RgbWordLayout,
        pc: FrameTransformPushConstants,
        dst_rgb: &mut [u8],
        upload: U,
    ) -> Result<()>
    where
        U: FnOnce(&mut [u8]),
    {
        self.execute_frame_transform_sync(
            needed_src_words,
            layout.dst_words,
            pc,
            upload,
            |out_bytes| {
                dst_rgb[..layout.total_rgb_bytes]
                    .copy_from_slice(&out_bytes[..layout.total_rgb_bytes]);
            },
        )
    }

    /// Executes a `frame_transform` compute pass asynchronously (compatible with `wasm32` WebGPU
    /// as well as native `WgpuDevice` and `Vulkan`).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer allocation, shader compilation, dispatch, or async readback fails.
    pub async fn execute_frame_transform_async(
        &self,
        src_bytes: &[u8],
        needed_dst_words: usize,
        out_byte_len: usize,
        mut pc: FrameTransformPushConstants,
    ) -> Result<Vec<u8>> {
        let needed_src_words = src_bytes.len().div_ceil(BYTES_PER_U32).max(MIN_ALLOC_WORDS);
        let src_buf = TypedBuffer::<u32>::storage_with(&self.device, needed_src_words, |words| {
            let dst_bytes: &mut [u8] = bytemuck::cast_slice_mut(words);
            dst_bytes[..src_bytes.len()].copy_from_slice(src_bytes);
        })?;
        let dst_buf =
            TypedBuffer::<u32>::storage(&self.device, needed_dst_words.max(MIN_ALLOC_WORDS))?;
        let kernel = self.kernels.frame_transform.kernel()?;
        let dispatch = DispatchGrid::for_items(pc.total_items);
        pc.grid_stride_x = dispatch.grid_stride_x;

        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        stream.dispatch_pushed(
            kernel.as_ref(),
            kernel.grid(dispatch.width_invocations, dispatch.height_invocations),
            &[&src_buf, &dst_buf],
            &pc,
        )?;
        #[cfg(not(target_arch = "wasm32"))]
        stream.submit_and_wait()?;
        #[cfg(target_arch = "wasm32")]
        stream.submit_async()?;

        let out_words = dst_buf.read_async(self.device.as_ref()).await?;
        drop(stream);
        let raw_bytes: &[u8] = bytemuck::cast_slice(&out_words);
        Ok(raw_bytes[..out_byte_len.min(raw_bytes.len())].to_vec())
    }

    /// Converts a `YUV_420_888` frame into `dst_rgb` (`target_width * target_height * 3`) on the GPU.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU execution fails.
    pub fn gpu_yuv420_to_rgb_into(
        &self,
        y: YuvPlane<'_>,
        u: YuvPlane<'_>,
        v: YuvPlane<'_>,
        params: &YuvToRgbParams,
        dst_rgb: &mut [u8],
    ) -> Result<()> {
        let (tw, th) = (params.target_width, params.target_height);
        let (sw, sh) = (params.src_width, params.src_height);
        let layout = RgbWordLayout::for_dimensions(tw, th)?;
        if dst_rgb.len() < layout.total_rgb_bytes
            || y.data.is_empty()
            || u.data.is_empty()
            || v.data.is_empty()
        {
            return Err(DeviceError::Backend {
                message: "Invalid YUV420 plane or destination buffer length".to_owned(),
            });
        }

        let ((cx, cw, cy, ch), flags) = resolve_oriented_crop_and_flags(params);

        let y_len = y.data.len();
        let u_len = u.data.len();
        let v_len = v.data.len();
        let u_offset = y_len;
        let v_offset = u_offset.saturating_add(u_len);
        let total_src_bytes = v_offset.saturating_add(v_len);
        let needed_src_words = total_src_bytes.div_ceil(BYTES_PER_U32).max(MIN_ALLOC_WORDS);

        let pc = FrameTransformPushConstants {
            op_mode: FrameTransformOp::Yuv420ToRgb.code(),
            src_width: sw,
            src_height: sh,
            dst_width: tw,
            dst_height: th,
            crop_x: cx,
            crop_w: cw,
            crop_y: cy,
            crop_h: ch,
            rot_and_flags: flags,
            y_row_stride: u32::try_from(y.row_stride).unwrap_or(u32::MAX),
            y_pixel_stride: u32::try_from(y.pixel_stride).unwrap_or(DEFAULT_PIXEL_STRIDE),
            u_offset: u32::try_from(u_offset).unwrap_or(u32::MAX),
            u_row_stride: u32::try_from(u.row_stride).unwrap_or(u32::MAX),
            u_pixel_stride: u32::try_from(u.pixel_stride).unwrap_or(DEFAULT_PIXEL_STRIDE),
            v_offset: u32::try_from(v_offset).unwrap_or(u32::MAX),
            v_row_stride: u32::try_from(v.row_stride).unwrap_or(u32::MAX),
            v_pixel_stride: u32::try_from(v.pixel_stride).unwrap_or(DEFAULT_PIXEL_STRIDE),
            y_max: max_index_u32(y_len),
            u_max: max_index_u32(u_len),
            v_max: max_index_u32(v_len),
            total_items: layout.total_groups,
            ..FrameTransformPushConstants::default()
        };

        self.execute_rgb_output_transform_sync(needed_src_words, layout, pc, dst_rgb, |src_buf| {
            src_buf[..y_len].copy_from_slice(y.data);
            src_buf[u_offset..u_offset + u_len].copy_from_slice(u.data);
            src_buf[v_offset..v_offset + v_len].copy_from_slice(v.data);
        })
    }

    /// Converts a strided `BGRA8888` buffer into `dst_rgb` (`target_width * target_height * 3`) on the GPU.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU execution fails.
    pub fn gpu_bgra_to_rgb_into(
        &self,
        src_bgra: &[u8],
        src_row_stride: usize,
        params: &YuvToRgbParams,
        dst_rgb: &mut [u8],
    ) -> Result<()> {
        let (tw, th) = (params.target_width, params.target_height);
        let (sw, sh) = (params.src_width, params.src_height);
        let layout = RgbWordLayout::for_dimensions(tw, th)?;
        let min_src_stride = (sw as usize).saturating_mul(BYTES_PER_U32);
        let min_src_bytes = (sh as usize)
            .saturating_sub(MIN_ALLOC_WORDS)
            .saturating_mul(src_row_stride)
            .saturating_add(min_src_stride);
        if src_row_stride < min_src_stride
            || src_bgra.len() < min_src_bytes
            || dst_rgb.len() < layout.total_rgb_bytes
        {
            return Err(DeviceError::Backend {
                message: "Invalid BGRA source or RGB destination buffer size".to_owned(),
            });
        }

        let ((cx, cw, cy, ch), flags) = resolve_oriented_crop_and_flags(params);
        let needed_src_words = min_src_bytes.div_ceil(BYTES_PER_U32).max(MIN_ALLOC_WORDS);

        let pc = FrameTransformPushConstants {
            op_mode: FrameTransformOp::BgraToRgb.code(),
            src_width: sw,
            src_height: sh,
            dst_width: tw,
            dst_height: th,
            crop_x: cx,
            crop_w: cw,
            crop_y: cy,
            crop_h: ch,
            rot_and_flags: flags,
            y_row_stride: u32::try_from(src_row_stride).unwrap_or(u32::MAX),
            y_max: max_index_u32(min_src_bytes),
            total_items: layout.total_groups,
            ..FrameTransformPushConstants::default()
        };

        self.execute_rgb_output_transform_sync(needed_src_words, layout, pc, dst_rgb, |src_buf| {
            src_buf[..min_src_bytes].copy_from_slice(&src_bgra[..min_src_bytes]);
        })
    }

    /// Center-crops (`crop_factor`) and bilinearly scales a strided `BGRA8888` buffer (`src`) into
    /// `dst` on the GPU.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU execution fails.
    pub fn gpu_crop_scale_bgra_into(
        &self,
        src: &BgraPlane<'_>,
        dst: &mut BgraPlaneMut<'_>,
        crop_factor: f64,
    ) -> Result<()> {
        let BgraPlane {
            data: src_bgra,
            width: src_width,
            height: src_height,
            row_stride: src_row_stride,
        } = *src;
        let dst_width = dst.width;
        let dst_height = dst.height;
        let dst_row_stride = dst.row_stride;
        let dst_bgra: &mut [u8] = dst.data;
        let min_src_row = (src_width as usize).saturating_mul(BYTES_PER_U32);
        let min_dst_row = (dst_width as usize).saturating_mul(BYTES_PER_U32);
        let min_src_len = (src_height as usize)
            .saturating_sub(MIN_ALLOC_WORDS)
            .saturating_mul(src_row_stride)
            .saturating_add(min_src_row);
        let min_dst_len = (dst_height as usize)
            .saturating_sub(MIN_ALLOC_WORDS)
            .saturating_mul(dst_row_stride)
            .saturating_add(min_dst_row);
        if src_row_stride < min_src_row
            || dst_row_stride < min_dst_row
            || src_bgra.len() < min_src_len
            || dst_bgra.len() < min_dst_len
        {
            return Err(DeviceError::Backend {
                message: "Invalid BGRA crop/scale buffer dimensions".to_owned(),
            });
        }

        let total_pixels = (dst_width as usize).saturating_mul(dst_height as usize);
        let total_items = u32::try_from(total_pixels).map_err(|e| DeviceError::Backend {
            message: format!("BGRA pixel count exceeds u32: {e}"),
        })?;
        let needed_src_words = min_src_len.div_ceil(BYTES_PER_U32).max(MIN_ALLOC_WORDS);
        let (cx, cw, cy, ch) =
            center_crop_window_coords(src_width, src_height, dst_width, dst_height, crop_factor);

        let pc = FrameTransformPushConstants {
            op_mode: FrameTransformOp::CropScaleBgra.code(),
            src_width,
            src_height,
            dst_width,
            dst_height,
            crop_x: cx,
            crop_w: cw,
            crop_y: cy,
            crop_h: ch,
            y_row_stride: u32::try_from(src_row_stride).unwrap_or(u32::MAX),
            y_pixel_stride: u32::try_from(dst_row_stride).unwrap_or(u32::MAX),
            y_max: max_index_u32(min_src_len),
            total_items,
            ..FrameTransformPushConstants::default()
        };

        self.execute_frame_transform_sync(
            needed_src_words,
            total_pixels,
            pc,
            |src_buf| {
                src_buf[..min_src_len].copy_from_slice(&src_bgra[..min_src_len]);
            },
            |out_bytes| {
                if dst_row_stride == min_dst_row {
                    let total_tight = total_pixels * BYTES_PER_U32;
                    dst_bgra[..total_tight].copy_from_slice(&out_bytes[..total_tight]);
                } else {
                    for row in 0..dst_height as usize {
                        let src_off = row * min_dst_row;
                        let dst_off = row * dst_row_stride;
                        dst_bgra[dst_off..dst_off + min_dst_row]
                            .copy_from_slice(&out_bytes[src_off..src_off + min_dst_row]);
                    }
                }
            },
        )
    }

    /// Center-crops (`crop_factor`) and bilinearly scales packed `RGB8` (`src`) into `dst` on the GPU.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU execution fails.
    pub fn gpu_crop_scale_rgb_into(
        &self,
        src: &RgbPlane<'_>,
        dst: &mut RgbPlaneMut<'_>,
        crop_factor: f64,
    ) -> Result<()> {
        let RgbPlane {
            data: src_rgb,
            width: src_width,
            height: src_height,
        } = *src;
        let dst_width = dst.width;
        let dst_height = dst.height;
        let dst_rgb: &mut [u8] = dst.data;
        let min_src_len = (src_width as usize)
            .saturating_mul(src_height as usize)
            .saturating_mul(RGB_CHANNELS);
        let layout = RgbWordLayout::for_dimensions(dst_width, dst_height)?;
        if src_rgb.len() < min_src_len || dst_rgb.len() < layout.total_rgb_bytes {
            return Err(DeviceError::Backend {
                message: "Invalid RGB crop/scale buffer dimensions".to_owned(),
            });
        }
        let needed_src_words = min_src_len.div_ceil(BYTES_PER_U32).max(MIN_ALLOC_WORDS);
        let (cx, cw, cy, ch) =
            center_crop_window_coords(src_width, src_height, dst_width, dst_height, crop_factor);

        let pc = FrameTransformPushConstants {
            op_mode: FrameTransformOp::CropScaleRgb.code(),
            src_width,
            src_height,
            dst_width,
            dst_height,
            crop_x: cx,
            crop_w: cw,
            crop_y: cy,
            crop_h: ch,
            y_max: max_index_u32(min_src_len),
            total_items: layout.total_groups,
            ..FrameTransformPushConstants::default()
        };

        self.execute_rgb_output_transform_sync(needed_src_words, layout, pc, dst_rgb, |src_buf| {
            src_buf[..min_src_len].copy_from_slice(&src_rgb[..min_src_len]);
        })
    }

    pub(super) fn execute_in_place_rgb_transform_sync(
        &self,
        rgb: &mut [u8],
        layout: RgbWordLayout,
        pc: FrameTransformPushConstants,
    ) -> Result<()> {
        let needed_src_words = layout
            .total_rgb_bytes
            .div_ceil(BYTES_PER_U32)
            .max(MIN_ALLOC_WORDS);
        let src_ref: &[u8] = &rgb[..layout.total_rgb_bytes];
        let scratch = self.acquire_or_grow_transform_scratch(needed_src_words, layout.dst_words)?;
        if let Err(err) = scratch.src_words.with_mut_slice(|words| {
            let bytes: &mut [u8] = bytemuck::cast_slice_mut(&mut words[..needed_src_words]);
            bytes[..layout.total_rgb_bytes].copy_from_slice(src_ref);
        }) {
            self.return_transform_scratch(scratch);
            return Err(err);
        }
        self.dispatch_and_readback_transform_scratch(scratch, layout.dst_words, pc, |out_bytes| {
            rgb[..layout.total_rgb_bytes].copy_from_slice(&out_bytes[..layout.total_rgb_bytes]);
        })
    }
}
