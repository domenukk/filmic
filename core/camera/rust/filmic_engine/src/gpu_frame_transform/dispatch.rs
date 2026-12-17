//! GPU video grading, Log encoding, synthetic scene generation, pixel unpacking, and
//! `NV12`/`P010` YUV encoding/decoding methods on [`FilmicComputePipeline`].

use gpu_compute::{DeviceError, Result};

use super::{
    AF_FACE_GRID_CELLS, AF_FLOATS_PER_CELL, AF_OBJECT_SEARCH_CELLS, AF_TOTAL_OUTPUT_WORDS,
    AF_TOTAL_SALIENCY_CELLS, AfSaliencyGridOutput, BYTES_PER_U32, CHROMA_SUBSAMPLE_ALIGNMENT,
    FLAG_IS_ALREADY_LOG, FLAG_IS_HLG, FLAG_SWAP_CHROMA_UV, FrameTransformOp,
    FrameTransformPushConstants, LOG_TRANSFER_ACESCCT_CODE, LOG_TRANSFER_APPLE_LOG_CODE,
    LOG_TRANSFER_HLG10_CODE, MIN_ALLOC_WORDS, MIN_DIMENSION, MIN_ITEMS, NO_FLAGS, NO_SRC_WORDS,
    NV12_LUMA_PIXELS_PER_WORD, NV12_WIDTH_ALIGNMENT, P010_BYTES_PER_SAMPLE,
    P010_LUMA_PIXELS_PER_WORD, RgbWordLayout, SINGLE_ROW_HEIGHT, ZERO_U8, ZERO_U32, max_index_u32,
};
use crate::{
    constants::RGB_CHANNELS,
    gpu_compute_kernels::FilmicComputePipeline,
    native_video_bridge::{
        NativeVideoGradeParams, YuvEncodeRequest, YuvSampleFormat, compute_aspect_crop_window,
        develop_session::P010FramePlanes,
    },
    yuv_preview::RgbPlaneMut,
};

pub(crate) struct GpuSemiPlanarEncodePlan {
    pub(crate) pc: FrameTransformPushConstants,
    pub(crate) dst_words: usize,
    pub(crate) frame_bytes: usize,
    pub(crate) required_rgb: usize,
}

pub(crate) fn plan_gpu_rgb_to_semi_planar_encode(
    (src_width, src_height): (u32, u32),
    (dst_width, dst_height): (u32, u32),
    format: YuvSampleFormat,
    swap_chroma_uv: bool,
) -> Result<GpuSemiPlanarEncodePlan> {
    let (src_w, src_h) = (src_width as usize, src_height as usize);
    let (dst_w, dst_h) = (dst_width as usize, dst_height as usize);
    if src_w == NO_SRC_WORDS
        || src_h == NO_SRC_WORDS
        || dst_w == NO_SRC_WORDS
        || dst_h == NO_SRC_WORDS
    {
        return Err(DeviceError::Backend {
            message: "Invalid zero dimension for GPU semi-planar YUV encode".to_owned(),
        });
    }
    if !dst_w.is_multiple_of(NV12_WIDTH_ALIGNMENT)
        || !dst_h.is_multiple_of(CHROMA_SUBSAMPLE_ALIGNMENT)
    {
        return Err(DeviceError::Backend {
            message:
                "GPU semi-planar YUV encode requires dst_width % 4 == 0 and dst_height % 2 == 0"
                    .to_owned(),
        });
    }
    let required_rgb = src_w
        .checked_mul(src_h)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| DeviceError::Backend {
            message: format!("RGB byte count overflow for {src_width}x{src_height}"),
        })?;
    let frame_bytes = format.semi_planar_frame_bytes(dst_w, dst_h);
    let dst_words = frame_bytes / BYTES_PER_U32;
    let total_items = u32::try_from(dst_words).map_err(|e| DeviceError::Backend {
        message: format!("YUV word count exceeds u32: {e}"),
    })?;
    let (op_mode, luma_words) = match format {
        YuvSampleFormat::Sdr8 => (
            FrameTransformOp::RgbToNv12,
            (dst_width * dst_height) / NV12_LUMA_PIXELS_PER_WORD,
        ),
        YuvSampleFormat::Log10 => (
            FrameTransformOp::RgbToP010,
            (dst_width * dst_height) / P010_LUMA_PIXELS_PER_WORD,
        ),
    };
    let crop_rect = compute_aspect_crop_window(src_w, src_h, dst_w, dst_h);
    let pc = FrameTransformPushConstants {
        op_mode: op_mode.code(),
        src_width,
        src_height,
        dst_width,
        dst_height,
        crop_x: u32::try_from(crop_rect.0).unwrap_or(ZERO_U32),
        crop_w: u32::try_from(crop_rect.2).unwrap_or(src_width),
        crop_y: u32::try_from(crop_rect.1).unwrap_or(ZERO_U32),
        crop_h: u32::try_from(crop_rect.3).unwrap_or(src_height),
        rot_and_flags: if swap_chroma_uv {
            FLAG_SWAP_CHROMA_UV
        } else {
            NO_FLAGS
        },
        u_offset: luma_words,
        y_max: u32::try_from(required_rgb.saturating_sub(MIN_ALLOC_WORDS)).unwrap_or(u32::MAX),
        total_items,
        ..FrameTransformPushConstants::default()
    };
    Ok(GpuSemiPlanarEncodePlan {
        pc,
        dst_words,
        frame_bytes,
        required_rgb,
    })
}

impl FilmicComputePipeline {
    /// Grades an `RGB8` video frame (`frame`) in place on the GPU (`OP_VIDEO_GRADE_RGB`).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU execution fails.
    pub fn gpu_grade_rgb_frame_in_place(
        &self,
        frame: &mut RgbPlaneMut<'_>,
        is_hlg: bool,
        params: &NativeVideoGradeParams,
        frame_seed: i32,
        is_already_log_encoded: bool,
    ) -> Result<()> {
        let width = frame.width;
        let height = frame.height;
        let rgb: &mut [u8] = frame.data;
        let layout = RgbWordLayout::for_dimensions(width, height)?;
        if rgb.len() < layout.total_rgb_bytes {
            return Err(DeviceError::Backend {
                message: "RGB buffer too small for gpu_grade_rgb_frame_in_place".to_owned(),
            });
        }
        let flags = (if is_hlg { FLAG_IS_HLG } else { NO_FLAGS })
            | (if is_already_log_encoded {
                FLAG_IS_ALREADY_LOG
            } else {
                NO_FLAGS
            });
        let pc = FrameTransformPushConstants {
            op_mode: FrameTransformOp::VideoGradeRgb.code(),
            src_width: width,
            src_height: height,
            dst_width: width,
            dst_height: height,
            rot_and_flags: flags,
            y_max: max_index_u32(layout.total_rgb_bytes),
            frame_seed,
            exposure_ev: params.exposure_ev,
            contrast: params.contrast,
            warmth: params.warmth,
            tint: params.tint,
            saturation: params.saturation,
            highlight_rolloff: params.highlight_rolloff,
            shadow_lift: params.shadow_lift,
            grain_amount: params.grain_amount,
            total_items: layout.total_groups,
            ..FrameTransformPushConstants::default()
        };
        self.execute_in_place_rgb_transform_sync(rgb, layout, pc)
    }

    fn gpu_generate_synthetic_rgb_into(
        &self,
        op: FrameTransformOp,
        out_rgb: &mut [u8],
        width: u32,
        height: u32,
    ) -> Result<()> {
        let safe_w = width.max(MIN_DIMENSION);
        let safe_h = height.max(MIN_DIMENSION);
        let layout = RgbWordLayout::for_dimensions(safe_w, safe_h)?;
        if out_rgb.len() < layout.total_rgb_bytes {
            return Err(DeviceError::Backend {
                message: "Output buffer too small for GPU synthetic RGB generation".to_owned(),
            });
        }
        let pc = FrameTransformPushConstants {
            op_mode: op.code(),
            src_width: safe_w,
            src_height: safe_h,
            dst_width: safe_w,
            dst_height: safe_h,
            total_items: layout.total_groups,
            ..FrameTransformPushConstants::default()
        };
        self.execute_rgb_output_transform_sync(NO_SRC_WORDS, layout, pc, out_rgb, |_| {})
    }

    /// Synthesizes a smooth RGB scene gradient (`OP_SYNTHETIC_SCENE_RGB`) on the GPU.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU execution fails.
    pub fn gpu_fill_synthetic_scene_rgb(
        &self,
        out_rgb: &mut [u8],
        width: u32,
        height: u32,
    ) -> Result<()> {
        self.gpu_generate_synthetic_rgb_into(
            FrameTransformOp::SyntheticSceneRgb,
            out_rgb,
            width,
            height,
        )
    }

    /// Synthesizes an 8-bar color + luma ramp test pattern (`OP_TEST_PATTERN_RGB`) on the GPU.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU execution fails.
    pub fn gpu_build_structured_test_pattern_rgb(
        &self,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>> {
        let safe_w = width.max(MIN_DIMENSION);
        let safe_h = height.max(MIN_DIMENSION);
        let layout = RgbWordLayout::for_dimensions(safe_w, safe_h)?;
        let mut out = vec![ZERO_U8; layout.total_rgb_bytes];
        self.gpu_generate_synthetic_rgb_into(
            FrameTransformOp::TestPatternRgb,
            &mut out,
            safe_w,
            safe_h,
        )?;
        Ok(out)
    }

    fn gpu_unpack_32bit_pixels_to_rgb(
        &self,
        src_bytes: &[u8],
        pixel_count: usize,
        op: FrameTransformOp,
        out_rgb: &mut [u8],
    ) -> Result<()> {
        let width =
            u32::try_from(pixel_count.max(MIN_ALLOC_WORDS)).map_err(|e| DeviceError::Backend {
                message: format!("32-bit pixel count exceeds u32: {e}"),
            })?;
        let layout = RgbWordLayout::for_dimensions(width, SINGLE_ROW_HEIGHT)?;
        if out_rgb.len() < layout.total_rgb_bytes {
            return Err(DeviceError::Backend {
                message: "Output buffer too small for 32-bit pixel unpack to RGB".to_owned(),
            });
        }
        let copy_len = pixel_count * BYTES_PER_U32;
        let needed_src_words = pixel_count.max(MIN_ALLOC_WORDS);
        let pc = FrameTransformPushConstants {
            op_mode: op.code(),
            src_width: width,
            src_height: SINGLE_ROW_HEIGHT,
            dst_width: width,
            dst_height: SINGLE_ROW_HEIGHT,
            y_max: width.saturating_sub(MIN_ITEMS),
            total_items: layout.total_groups,
            ..FrameTransformPushConstants::default()
        };
        self.execute_rgb_output_transform_sync(needed_src_words, layout, pc, out_rgb, |src_buf| {
            src_buf[..copy_len].copy_from_slice(&src_bytes[..copy_len]);
        })
    }

    /// Unpacks 32-bit `0xAARRGGBB` ints into 3-byte `RGB8` on the GPU (`OP_UNPACK_ARGB_TO_RGB`).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer sizes are invalid or GPU execution fails.
    pub fn gpu_unpack_argb_ints_to_rgb(&self, argb: &[i32], out_rgb: &mut [u8]) -> Result<()> {
        let argb_bytes: &[u8] = bytemuck::cast_slice(argb);
        self.gpu_unpack_32bit_pixels_to_rgb(
            argb_bytes,
            argb.len(),
            FrameTransformOp::UnpackArgbToRgb,
            out_rgb,
        )
    }

    /// Unpacks 4-byte `RGBA8` bytes into 3-byte `RGB8` on the GPU (`OP_UNPACK_RGBA_TO_RGB`).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer sizes are invalid or GPU execution fails.
    pub fn gpu_unpack_rgba_bytes_to_rgb(&self, rgba: &[u8], out_rgb: &mut [u8]) -> Result<()> {
        let pixel_count = rgba.len() / BYTES_PER_U32;
        self.gpu_unpack_32bit_pixels_to_rgb(
            rgba,
            pixel_count,
            FrameTransformOp::UnpackRgbaToRgb,
            out_rgb,
        )
    }

    /// Encodes packed `RGB8` into a semi-planar `NV12`/`NV21` (`Sdr8`) or `P010` (`Log10`, `UV` or
    /// `VU`) GPU buffer and passes the packed contiguous output bytes to `consume` (enabling
    /// zero-copy strided row scatters into `MediaCodec` `Image` planes).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are not word-aligned, `request.rgb` is too short,
    /// or GPU execution fails.
    pub fn gpu_encode_rgb_to_semi_planar_with<R>(
        &self,
        request: &YuvEncodeRequest<'_>,
        swap_chroma_uv: bool,
        consume: R,
    ) -> Result<()>
    where
        R: FnOnce(&[u8]),
    {
        let plan = plan_gpu_rgb_to_semi_planar_encode(
            (request.src_width, request.src_height),
            (request.dst_width, request.dst_height),
            request.format,
            swap_chroma_uv,
        )?;
        if request.rgb.len() < plan.required_rgb {
            return Err(DeviceError::Backend {
                message: "RGB buffer too small for gpu_encode_rgb_to_semi_planar_with".to_owned(),
            });
        }
        let needed_src_words = plan.required_rgb.div_ceil(BYTES_PER_U32);
        let req_rgb = plan.required_rgb;
        let frame_bytes = plan.frame_bytes;
        self.execute_frame_transform_sync(
            needed_src_words,
            plan.dst_words,
            plan.pc,
            |src_buf| {
                src_buf[..req_rgb].copy_from_slice(&request.rgb[..req_rgb]);
            },
            |out_bytes| {
                consume(&out_bytes[..frame_bytes]);
            },
        )
    }

    /// Encodes packed `RGB8` into a contiguous semi-planar `NV12` (`Sdr8`) or `P010` (`Log10`)
    /// buffer on the GPU (`OP_RGB_TO_NV12` / `OP_RGB_TO_P010`).
    ///
    /// Requires `dst_width` to be a multiple of 4 and `dst_height` to be even so Luma and Chroma
    /// rows align cleanly to 32-bit storage words.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are not word-aligned, buffers are too small, or GPU
    /// execution fails.
    pub fn gpu_encode_rgb_to_yuv_buffer(
        &self,
        request: &YuvEncodeRequest<'_>,
        expected_bytes: usize,
        out_buf: &mut [u8],
    ) -> Result<usize> {
        let plan = plan_gpu_rgb_to_semi_planar_encode(
            (request.src_width, request.src_height),
            (request.dst_width, request.dst_height),
            request.format,
            false,
        )?;
        if request.rgb.len() < plan.required_rgb {
            return Err(DeviceError::Backend {
                message: "Invalid dimensions or RGB buffer length for gpu_encode_rgb_to_yuv_buffer"
                    .to_owned(),
            });
        }
        let write_len = plan.frame_bytes.min(expected_bytes).min(out_buf.len());
        if write_len == NO_SRC_WORDS {
            return Ok(NO_SRC_WORDS);
        }
        self.gpu_encode_rgb_to_semi_planar_with(request, false, |frame| {
            out_buf[..write_len].copy_from_slice(&frame[..write_len]);
        })?;
        Ok(write_len)
    }

    /// Decodes a 10-bit `P010` video-range `BT.2020` Log frame (`planes`) into 8-bit display-referred
    /// `sRGB8` (`dst_srgb`) on the GPU (`OP_P010_TO_SRGB8`).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if plane sizes are invalid or GPU execution fails.
    pub fn gpu_p010_to_srgb8_into(
        &self,
        planes: &P010FramePlanes<'_>,
        width: u32,
        height: u32,
        transfer: crate::video_pipeline::LogTransferKind,
        dst_srgb: &mut [u8],
    ) -> Result<()> {
        let P010FramePlanes {
            y,
            y_stride,
            uv,
            uv_stride,
        } = *planes;
        let layout = RgbWordLayout::for_dimensions(width, height)?;
        let w = width as usize;
        let rows = height as usize;
        let chroma_rows = rows.div_ceil(CHROMA_SUBSAMPLE_ALIGNMENT);
        let luma_row = w.saturating_mul(P010_BYTES_PER_SAMPLE);
        let chroma_row = w
            .div_ceil(CHROMA_SUBSAMPLE_ALIGNMENT)
            .saturating_mul(CHROMA_SUBSAMPLE_ALIGNMENT)
            .saturating_mul(P010_BYTES_PER_SAMPLE);
        let min_y_len = y_stride
            .saturating_mul(rows.saturating_sub(MIN_ALLOC_WORDS))
            .saturating_add(luma_row);
        let min_uv_len = uv_stride
            .saturating_mul(chroma_rows.saturating_sub(MIN_ALLOC_WORDS))
            .saturating_add(chroma_row);
        if y_stride < luma_row
            || uv_stride < chroma_row
            || y.len() < min_y_len
            || uv.len() < min_uv_len
            || dst_srgb.len() < layout.total_rgb_bytes
        {
            return Err(DeviceError::Backend {
                message: "Invalid P010 plane strides or destination sRGB8 buffer length".to_owned(),
            });
        }
        let u_offset = min_y_len;
        let total_src_bytes = u_offset.saturating_add(min_uv_len);
        let needed_src_words = total_src_bytes.div_ceil(BYTES_PER_U32).max(MIN_ALLOC_WORDS);
        let transfer_code = match transfer {
            crate::video_pipeline::LogTransferKind::AcesCctAp1 => LOG_TRANSFER_ACESCCT_CODE,
            crate::video_pipeline::LogTransferKind::Hlg10Bt2020 => LOG_TRANSFER_HLG10_CODE,
            crate::video_pipeline::LogTransferKind::AppleLogBt2020 => LOG_TRANSFER_APPLE_LOG_CODE,
        };
        let pc = FrameTransformPushConstants {
            op_mode: FrameTransformOp::P010ToSrgb8.code(),
            src_width: width,
            src_height: height,
            dst_width: width,
            dst_height: height,
            rot_and_flags: transfer_code,
            y_row_stride: u32::try_from(y_stride).unwrap_or(u32::MAX),
            u_offset: u32::try_from(u_offset).unwrap_or(u32::MAX),
            u_row_stride: u32::try_from(uv_stride).unwrap_or(u32::MAX),
            y_max: max_index_u32(min_y_len),
            u_max: max_index_u32(min_uv_len),
            total_items: layout.total_groups,
            ..FrameTransformPushConstants::default()
        };
        self.execute_rgb_output_transform_sync(needed_src_words, layout, pc, dst_srgb, |src_buf| {
            src_buf[..min_y_len].copy_from_slice(&y[..min_y_len]);
            src_buf[u_offset..u_offset + min_uv_len].copy_from_slice(&uv[..min_uv_len]);
        })
    }

    /// Evaluates the `16 × 12` portrait face saliency grid and `13 × 13` object tracking patch on
    /// the GPU (`OP_AF_SALIENCY_GRID`), returning [`AfSaliencyGridOutput`].
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if the RGB buffer size is invalid or GPU execution fails.
    pub fn gpu_evaluate_af_saliency_grid(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        ref_point_norm: (f32, f32),
        anchor_point_norm: (f32, f32),
    ) -> Result<AfSaliencyGridOutput> {
        let layout = RgbWordLayout::for_dimensions(width, height)?;
        if rgb_bytes.len() < layout.total_rgb_bytes {
            return Err(DeviceError::Backend {
                message: "RGB buffer too small for gpu_evaluate_af_saliency_grid".to_owned(),
            });
        }
        let needed_src_words = layout
            .total_rgb_bytes
            .div_ceil(BYTES_PER_U32)
            .max(MIN_ALLOC_WORDS);
        let total_items = u32::try_from(AF_TOTAL_SALIENCY_CELLS).unwrap_or(ZERO_U32);
        let pc = FrameTransformPushConstants {
            op_mode: FrameTransformOp::AfSaliencyGrid.code(),
            src_width: width,
            src_height: height,
            dst_width: width,
            dst_height: height,
            y_max: max_index_u32(layout.total_rgb_bytes),
            exposure_ev: ref_point_norm.0,
            contrast: ref_point_norm.1,
            warmth: anchor_point_norm.0,
            tint: anchor_point_norm.1,
            total_items,
            ..FrameTransformPushConstants::default()
        };
        let mut grid_out = AfSaliencyGridOutput {
            face_cells: [[0.0; AF_FLOATS_PER_CELL]; AF_FACE_GRID_CELLS],
            object_cells: [[0.0; AF_FLOATS_PER_CELL]; AF_OBJECT_SEARCH_CELLS],
        };
        self.execute_frame_transform_sync(
            needed_src_words,
            AF_TOTAL_OUTPUT_WORDS,
            pc,
            |src_buf| {
                src_buf[..layout.total_rgb_bytes]
                    .copy_from_slice(&rgb_bytes[..layout.total_rgb_bytes]);
            },
            |out_bytes| {
                let floats: &[f32] =
                    bytemuck::cast_slice(&out_bytes[..AF_TOTAL_OUTPUT_WORDS * BYTES_PER_U32]);
                let (pairs, _) = floats.as_chunks::<AF_FLOATS_PER_CELL>();
                grid_out
                    .face_cells
                    .copy_from_slice(&pairs[..AF_FACE_GRID_CELLS]);
                grid_out.object_cells.copy_from_slice(
                    &pairs[AF_FACE_GRID_CELLS..AF_FACE_GRID_CELLS + AF_OBJECT_SEARCH_CELLS],
                );
            },
        )?;
        Ok(grid_out)
    }
}
