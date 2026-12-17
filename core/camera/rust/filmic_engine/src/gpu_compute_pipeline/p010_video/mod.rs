//! Direct GPU 10-bit `P010` (`Y'CbCr 4:2:0` bilinear chroma + `ACEScct`/`HLG10`/`AppleLog`)
//! decode chained straight into `SceneLinearRec2020` `film_grade_image` and `BGRA8` readback,
//! supporting both single-submission untiled frames and mobile-safe tiled sub-regions.

mod planes;

use std::sync::{Arc, PoisonError};

use gpu_compute::{CommandStream, ComputeKernel, Result, TypedBuffer};
use planes::{
    backend_err, check_plane_span, estimate_p010_global_airlight, plan_p010_tile_rois,
    write_tile_rgb_words_to_bgra, write_tile_rgb_words_to_rgb8,
};

use super::{
    FilmicComputePipeline,
    scene_linear::{resolve_recipe_stock_id, suppress_post_vst_nlm},
    scratch::{
        CachedRgbScratchBuffers, GradeKernelMode, HalationBlurPass, InvalidateStreamsOnError,
        ScratchGradeDispatch,
    },
    vst_wavelet::CachedVstWaveletScratch,
};
use crate::{
    color_science::TiledAirlightOverrideGuard,
    constants::RGB_CHANNELS,
    cpu_reference::wavelet_denoise::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, WaveletScaleMode,
    },
    gpu_compute_kernels::{
        FilmSimUniforms, P010ChromaOrder, P010DecodeParams, P010DecodeUniforms, P010LogTransfer,
        P010Rotation, copy_planar_uv10_into_u32_words, copy_plane_bytes_into_u32_words,
        create_push_constants,
    },
    gpu_frame_transform::plan_gpu_rgb_to_semi_planar_encode,
    native_video_bridge::YuvSampleFormat,
    optics::BackprojectedSourceRoi,
    recipe::FilmRecipe,
    tiling::{TileRect, requires_tiling},
    video_pipeline::{LogTransferKind, VideoFrameReframe},
};

const BGRA_CHANNELS: usize = 4;
const P010_BYTES_PER_SAMPLE: usize = 2;
const CHROMA_SUBSAMPLE: usize = 2;
const CHROMA_PAIR_BYTES: usize = 4;
const BYTES_PER_U32: u64 = 4;
const VIDEO_FAST_3SCALE_MAX_CHROMA_DENOISE: f32 = 0.15;

/// Chroma storage layout of a 10-bit `Y'CbCr 4:2:0` frame handed to GPU `P010` development.
#[derive(Debug, Clone, Copy)]
pub enum P010ChromaLayout<'a> {
    /// Semi-planar interleaved `CbCr` (`uv_swapped == false`) or `CrCb` (`uv_swapped == true`,
    /// `pixel_stride == 4`). `trailing_cr` supplies the final 2-byte companion sample when
    /// Android's `Image.Plane` primary chroma slice ends 2 bytes before the last pair completes.
    Interleaved {
        uv_plane: &'a [u8],
        uv_stride: usize,
        trailing_cr: Option<[u8; 2]>,
        /// `true` when interleaved pairs are ordered `CrCb` instead of standard `P010` `CbCr`.
        uv_swapped: bool,
    },
    /// Planar 10-bit `U` and `V` (`pixel_stride == 2`), packed directly into the GPU `UV` buffer.
    Planar {
        u_plane: &'a [u8],
        u_stride: usize,
        v_plane: &'a [u8],
        v_stride: usize,
    },
}

/// Borrowed 10-bit `P010` video frame planes and color-transfer configuration for direct GPU
/// development via [`FilmicComputePipeline::develop_p010_frame_to_bgra8`],
/// [`FilmicComputePipeline::develop_p010_frame_to_rgb8`], or
/// [`FilmicComputePipeline::develop_p010_frame_to_nv12`].
#[derive(Debug, Clone, Copy)]
pub struct P010VideoFrameInput<'a> {
    pub width: u32,
    pub height: u32,
    pub y_plane: &'a [u8],
    pub y_stride: usize,
    pub chroma: P010ChromaLayout<'a>,
    pub transfer: LogTransferKind,
    pub full_range: bool,
    pub bilinear_chroma: bool,
    pub rotation: P010Rotation,
    pub camera_hlg10_ootf: bool,
    /// Subpixel upright crop & pan reframe applied bilinearly in `Linear Rec.2020`.
    pub reframe: VideoFrameReframe,
}

/// Reusable GPU upload buffers for 10-bit `P010` `Y` and `UV` planes so multi-frame clip
/// development executes with zero per-frame `VkBuffer` / `VkDeviceMemory` churn.
pub(crate) struct CachedP010UploadScratch {
    y_buf: TypedBuffer<u32>,
    uv_buf: TypedBuffer<u32>,
    y_cap_words: usize,
    uv_cap_words: usize,
}

#[derive(Clone, Copy)]
struct ValidatedP010Layout {
    upright_dims: (u32, u32),
    y_stride_u32: u32,
    uv_stride_u32: u32,
    y_needed: usize,
    uv_needed: usize,
    y_words: usize,
    uv_words: usize,
}

enum P010OutputTarget<'a> {
    Bgra8 {
        dst: &'a mut [u8],
        stride: usize,
    },
    Rgb8 {
        dst: &'a mut [u8],
    },
    ChainedNv12 {
        dst_dims: (u32, u32),
        swap_chroma_uv: bool,
        consume: &'a mut dyn FnMut(&[u8]),
    },
}

struct P010DispatchEnv<'a> {
    input: &'a P010VideoFrameInput<'a>,
    layout: ValidatedP010Layout,
    y_buf: &'a TypedBuffer<u32>,
    uv_buf: &'a TypedBuffer<u32>,
    grade_recipe: FilmRecipe,
    lut_floats: Option<&'a [f32]>,
    vst_cfg: WaveletDenoiseConfig,
    blur: HalationBlurPass,
    base_u: FilmSimUniforms,
    kernel_mode: GradeKernelMode,
    multi_tile: bool,
}

impl FilmicComputePipeline {
    fn acquire_or_grow_p010_upload_scratch(
        &self,
        y_words: usize,
        uv_words: usize,
    ) -> Result<CachedP010UploadScratch> {
        let existing = self
            .p010_upload_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(scratch) = existing {
            if scratch.y_cap_words >= y_words && scratch.uv_cap_words >= uv_words {
                return Ok(scratch);
            }
            // Invalidate pooled command streams before dropping old buffer handles (ABA safety).
            let mut guard = InvalidateStreamsOnError::armed(self);
            drop(scratch);
            self.invalidate_command_streams();
            guard.disarm();
        }
        let y_cap = y_words.max(1);
        let uv_cap = uv_words.max(1);
        Ok(CachedP010UploadScratch {
            y_buf: TypedBuffer::<u32>::storage(&self.device, y_cap)?,
            uv_buf: TypedBuffer::<u32>::storage(&self.device, uv_cap)?,
            y_cap_words: y_cap,
            uv_cap_words: uv_cap,
        })
    }

    fn return_p010_upload_scratch(&self, scratch: CachedP010UploadScratch) {
        let mut slot = self
            .p010_upload_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let replaced = slot.replace(scratch);
        drop(slot);
        if replaced.is_some() {
            self.invalidate_command_streams();
        }
    }

    pub(super) fn trim_p010_upload_scratch(&self) -> bool {
        let max_y_words = self.max_retained_scratch_pixels().div_ceil(2).max(1);
        let mut slot = self
            .p010_upload_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(ref s) = *slot
            && s.y_cap_words > max_y_words
        {
            *slot = None;
            return true;
        }
        false
    }

    fn validate_p010_input(
        &self,
        input: &P010VideoFrameInput<'_>,
        output: &P010OutputTarget<'_>,
    ) -> Result<ValidatedP010Layout> {
        Self::ensure_positive_dimensions(input.width, input.height)?;
        let _px = Self::calculate_pixel_count(input.width, input.height)?;
        let (w, h) = (input.width as usize, input.height as usize);
        let (uv_w, uv_h) = (w.div_ceil(CHROMA_SUBSAMPLE), h.div_ceil(CHROMA_SUBSAMPLE));
        let y_needed = check_plane_span(
            "luma",
            input.y_plane.len(),
            input.y_stride,
            w * P010_BYTES_PER_SAMPLE,
            h,
        )?;
        let (uv_stride_effective, uv_needed) = match input.chroma {
            P010ChromaLayout::Interleaved {
                uv_plane,
                uv_stride,
                trailing_cr,
                ..
            } => {
                let effective_len =
                    uv_plane
                        .len()
                        .saturating_add(if trailing_cr.is_some() { 2 } else { 0 });
                let needed = check_plane_span(
                    "chroma",
                    effective_len,
                    uv_stride,
                    uv_w * CHROMA_PAIR_BYTES,
                    uv_h,
                )?;
                (uv_stride, needed)
            }
            P010ChromaLayout::Planar {
                u_plane,
                u_stride,
                v_plane,
                v_stride,
            } => {
                let _u = check_plane_span("U", u_plane.len(), u_stride, uv_w * 2, uv_h)?;
                let _v = check_plane_span("V", v_plane.len(), v_stride, uv_w * 2, uv_h)?;
                let packed_stride = uv_w * CHROMA_PAIR_BYTES;
                (packed_stride, packed_stride * uv_h)
            }
        };
        let upright_dims = input.rotation.upright_dimensions(input.width, input.height);
        let (out_w, out_h) = (upright_dims.0 as usize, upright_dims.1 as usize);
        let limit = self.effective_max_storage_binding_bytes();
        match output {
            P010OutputTarget::Bgra8 { dst, stride } => {
                let _dst = check_plane_span(
                    "BGRA8 dst",
                    dst.len(),
                    *stride,
                    out_w * BGRA_CHANNELS,
                    out_h,
                )?;
            }
            P010OutputTarget::Rgb8 { dst } => {
                let row_b = out_w * RGB_CHANNELS;
                let _dst = check_plane_span("RGB8 dst", dst.len(), row_b, row_b, out_h)?;
            }
            P010OutputTarget::ChainedNv12 {
                dst_dims,
                swap_chroma_uv,
                ..
            } => {
                if requires_tiling(upright_dims.0, upright_dims.1, limit) {
                    return Err(backend_err(
                        "develop_p010_frame_to_nv12 requires untiled frame".to_owned(),
                    ));
                }
                let _plan = plan_gpu_rgb_to_semi_planar_encode(
                    upright_dims,
                    *dst_dims,
                    YuvSampleFormat::Sdr8,
                    *swap_chroma_uv,
                )?;
            }
        }
        let y_stride_u32 =
            u32::try_from(input.y_stride).map_err(|e| backend_err(format!("Y stride u32: {e}")))?;
        let uv_stride_u32 = u32::try_from(uv_stride_effective)
            .map_err(|e| backend_err(format!("UV stride u32: {e}")))?;
        let y_words = y_needed.div_ceil(4).max(1);
        let uv_words = uv_needed.div_ceil(4).max(1);
        let y_b = (y_words as u64).saturating_mul(BYTES_PER_U32);
        let uv_b = (uv_words as u64).saturating_mul(BYTES_PER_U32);
        if y_b > limit || uv_b > limit {
            return Err(backend_err(format!(
                "P010 planes ({y_b}/{uv_b} B) exceed limit {limit} B"
            )));
        }
        Ok(ValidatedP010Layout {
            upright_dims,
            y_stride_u32,
            uv_stride_u32,
            y_needed,
            uv_needed,
            y_words,
            uv_words,
        })
    }

    fn upload_p010_planes(
        input: &P010VideoFrameInput<'_>,
        layout: ValidatedP010Layout,
        upload: &CachedP010UploadScratch,
    ) -> Result<()> {
        upload.y_buf.with_mut_slice(|dst| {
            copy_plane_bytes_into_u32_words(&input.y_plane[..layout.y_needed], None, dst);
        })?;
        let (uv_w, uv_h) = (
            (input.width as usize).div_ceil(CHROMA_SUBSAMPLE),
            (input.height as usize).div_ceil(CHROMA_SUBSAMPLE),
        );
        upload.uv_buf.with_mut_slice(|dst| match input.chroma {
            P010ChromaLayout::Interleaved {
                uv_plane,
                trailing_cr,
                ..
            } => {
                if let Some(tail) = trailing_cr
                    && uv_plane.len() < layout.uv_needed
                {
                    let head = uv_plane.len().min(layout.uv_needed.saturating_sub(2));
                    copy_plane_bytes_into_u32_words(&uv_plane[..head], Some(&tail), dst);
                } else {
                    copy_plane_bytes_into_u32_words(&uv_plane[..layout.uv_needed], None, dst);
                }
            }
            P010ChromaLayout::Planar {
                u_plane,
                u_stride,
                v_plane,
                v_stride,
            } => {
                copy_planar_uv10_into_u32_words(
                    u_plane,
                    u_stride,
                    v_plane,
                    v_stride,
                    (uv_w, uv_h),
                    dst,
                );
            }
        })
    }

    #[cfg_attr(
        target_arch = "wasm32",
        expect(clippy::unused_self, reason = "uses submit_stream_sync on native")
    )]
    fn submit_p010_step(&self, stream: &mut CommandStream) -> Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.submit_stream_sync(stream)
        }
        #[cfg(target_arch = "wasm32")]
        {
            stream.submit_async()
        }
    }

    fn record_p010_tile_passes<'a>(
        &'a self,
        stream: &mut CommandStream,
        p010_kernel: &dyn ComputeKernel,
        env: &P010DispatchEnv<'a>,
        (tile, roi): (TileRect, BackprojectedSourceRoi),
        (scratch, vst): (
            &mut CachedRgbScratchBuffers,
            Option<&CachedVstWaveletScratch>,
        ),
    ) -> Result<super::scratch::CheckedOutLutRef<'a>> {
        let src_dims = (roi.src_w, roi.src_h);
        let tile_u = if env.multi_tile {
            env.base_u
                .with_tile_context(
                    tile.padded_x,
                    tile.padded_y,
                    env.layout.upright_dims.0,
                    env.layout.upright_dims.1,
                )
                .with_roi_source_window(roi.src_x, roi.src_y, roi.src_w, roi.src_h)
        } else {
            env.base_u
        };
        scratch.last_uniforms = tile_u;
        scratch.film_sim_uniforms.write(&[tile_u])?;
        self.prepare_pyramid_scratch_if_needed(scratch, src_dims, &env.grade_recipe)?;
        if let Some(vst_sc) = vst {
            for (s, ubo) in vst_sc
                .scale_uniforms
                .iter()
                .enumerate()
                .take(env.vst_cfg.scale_mode.num_scales())
            {
                ubo.write(&[env.vst_cfg.to_gpu_uniforms(roi.src_w, roi.src_h, s, None)])?;
            }
        }
        let chroma_order = P010ChromaOrder::from_uv_swapped(matches!(
            env.input.chroma,
            P010ChromaLayout::Interleaved {
                uv_swapped: true,
                ..
            }
        ));
        let p010_u = P010DecodeUniforms::from_params(P010DecodeParams {
            full_dims: (env.input.width, env.input.height),
            tile_origin: (roi.src_x, roi.src_y),
            tile_dims: src_dims,
            y_stride_bytes: env.layout.y_stride_u32,
            uv_stride_bytes: env.layout.uv_stride_u32,
            y_byte_len: env.layout.y_needed,
            uv_byte_len: env.layout.uv_needed,
            transfer: P010LogTransfer::from(env.input.transfer),
            full_range: env.input.full_range,
            bilinear_chroma: env.input.bilinear_chroma,
            rotation: env.input.rotation,
            camera_hlg10_ootf: env.input.camera_hlg10_ootf,
            chroma_order,
            reframe: env.input.reframe,
        });
        let decode_dst = vst.map_or(&scratch.intermediate_buf, |v| &v.in_buf);
        stream.dispatch_with(
            p010_kernel,
            p010_kernel.grid(roi.src_w, roi.src_h),
            &[env.y_buf, env.uv_buf, decode_dst],
            bytemuck::bytes_of(&p010_u),
        )?;
        stream.barrier_compute()?;
        if let Some(vst_sc) = vst {
            self.record_denoise_vst_atrous(
                stream,
                src_dims,
                &vst_sc.in_buf,
                &scratch.intermediate_buf,
                vst_sc,
                env.vst_cfg.scale_mode.num_scales(),
            )?;
            stream.barrier_compute()?;
        }
        let pc = create_push_constants(
            tile.padded_w,
            tile.padded_h,
            &env.grade_recipe,
            env.grade_recipe.time,
            env.lut_floats.is_some(),
        );
        self.record_blur_and_grade_from_scratch(
            stream,
            &ScratchGradeDispatch {
                width: tile.padded_w,
                height: tile.padded_h,
                src_dims,
                recipe: &env.grade_recipe,
                lut_floats: env.lut_floats,
                pc: &pc,
                blur: env.blur,
                scratch,
                kernel_mode: env.kernel_mode,
            },
        )
    }

    fn readback_p010_tile(
        scratch: &CachedRgbScratchBuffers,
        tile: &TileRect,
        upright_w: u32,
        output: &mut P010OutputTarget<'_>,
    ) -> Result<()> {
        scratch.packed_rgb8_buf.with_slice(|words| match output {
            P010OutputTarget::Bgra8 { dst, stride } => write_tile_rgb_words_to_bgra(
                words,
                tile,
                #[cfg(not(target_arch = "wasm32"))]
                upright_w,
                dst,
                *stride,
            ),
            P010OutputTarget::Rgb8 { dst } => {
                write_tile_rgb_words_to_rgb8(words, tile, upright_w, dst);
            }
            P010OutputTarget::ChainedNv12 { .. } => {}
        })
    }

    /// Decodes, rotates, reframes, calibrates, grades, and encodes a 10-bit `P010` Log frame
    /// directly into packed 8-bit `NV12`/`NV21` inside a single GPU submission, reading back only
    /// `1.5 B/px` (`Y` + `UV`/`VU`) into `consume` with zero CPU `RGB8` staging.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] if dimensions require tiling, are not `4×2`-aligned, or GPU fails.
    pub fn develop_p010_frame_to_nv12<F>(
        &self,
        input: &P010VideoFrameInput<'_>,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dst_dims: (u32, u32),
        swap_chroma_uv: bool,
        mut consume: F,
    ) -> Result<()>
    where
        F: FnMut(&[u8]),
    {
        let mut target = P010OutputTarget::ChainedNv12 {
            dst_dims,
            swap_chroma_uv,
            consume: &mut consume,
        };
        self.develop_p010_frame_into(
            input,
            recipe,
            lut_floats,
            &mut target,
            GradeKernelMode::VideoFast,
            self.effective_max_storage_binding_bytes(),
        )
    }

    /// Decodes a 10-bit `P010` Log video frame directly on `self.device` via `p010_decode`,
    /// chains straight into optional VST wavelet denoising, `film_grade_image`, and `rgb8_codec`,
    /// and writes strided `BGRA8` rows into `dst_bgra` without any CPU `Vec<[f32; 3]>` buffer.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] if plane strides/sizes are invalid or GPU execution fails.
    pub fn develop_p010_frame_to_bgra8(
        &self,
        input: &P010VideoFrameInput<'_>,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dst_bgra: &mut [u8],
        dst_stride: usize,
    ) -> Result<()> {
        self.develop_p010_frame_to_bgra8_with_limit(
            input,
            recipe,
            lut_floats,
            dst_bgra,
            dst_stride,
            self.effective_max_storage_binding_bytes(),
        )
    }

    /// Decodes, rotates (`0°/90°/180°/270°`), optionally applies Camera2 `HLG10` BT.2100 OOTF, and
    /// grades a 10-bit `P010` Log video frame directly on `self.device` into packed upright `RGB8`
    /// using pooled GPU upload scratch buffers and the fast live-matched video grading kernel.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] if plane strides/sizes are invalid or GPU execution fails.
    pub fn develop_p010_frame_to_rgb8(
        &self,
        input: &P010VideoFrameInput<'_>,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dst_rgb: &mut [u8],
    ) -> Result<()> {
        let mut target = P010OutputTarget::Rgb8 { dst: dst_rgb };
        self.develop_p010_frame_into(
            input,
            recipe,
            lut_floats,
            &mut target,
            GradeKernelMode::VideoFast,
            self.effective_max_storage_binding_bytes(),
        )
    }

    /// Decodes and grades a 10-bit `P010` frame into strided `BGRA8` using an explicit per-tile
    /// `max_binding_bytes` storage buffer budget (used for deterministic multi-tile testing).
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] if plane strides/sizes are invalid or GPU execution fails.
    pub fn develop_p010_frame_to_bgra8_with_limit(
        &self,
        input: &P010VideoFrameInput<'_>,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dst_bgra: &mut [u8],
        dst_stride: usize,
        max_binding_bytes: u64,
    ) -> Result<()> {
        let mut target = P010OutputTarget::Bgra8 {
            dst: dst_bgra,
            stride: dst_stride,
        };
        self.develop_p010_frame_into(
            input,
            recipe,
            lut_floats,
            &mut target,
            GradeKernelMode::CaptureSpecialized,
            max_binding_bytes,
        )
    }

    fn run_p010_tile_schedule(
        &self,
        p010_kernel: &dyn ComputeKernel,
        env: &P010DispatchEnv<'_>,
        tile_rois: &[(TileRect, BackprojectedSourceRoi)],
        (scratch, vst): (
            &mut CachedRgbScratchBuffers,
            Option<&CachedVstWaveletScratch>,
        ),
        output: &mut P010OutputTarget<'_>,
    ) -> Result<()> {
        let upright_w = env.layout.upright_dims.0;
        if !env.multi_tile
            && let Some(&pair) = tile_rois.first()
        {
            if let P010OutputTarget::ChainedNv12 {
                dst_dims,
                swap_chroma_uv,
                consume,
            } = output
            {
                let plan = plan_gpu_rgb_to_semi_planar_encode(
                    env.layout.upright_dims,
                    *dst_dims,
                    YuvSampleFormat::Sdr8,
                    *swap_chroma_uv,
                )?;
                let nv12_sc = self.acquire_or_grow_transform_scratch(1, plan.dst_words)?;
                let run_res = (|| -> Result<()> {
                    let mut stream = self.acquire_recording_stream()?;
                    let custom_lut = self.record_p010_tile_passes(
                        &mut stream,
                        p010_kernel,
                        env,
                        pair,
                        (scratch, vst),
                    )?;
                    stream.barrier_compute()?;
                    self.record_frame_transform_pass(
                        &mut stream,
                        &scratch.packed_rgb8_buf,
                        &nv12_sc.dst_words,
                        plan.pc,
                    )?;
                    self.submit_and_return_stream(stream)?;
                    drop(custom_lut);
                    nv12_sc.dst_words.with_slice(|words| {
                        let bytes: &[u8] = bytemuck::cast_slice(&words[..plan.dst_words]);
                        consume(&bytes[..plan.frame_bytes]);
                    })
                })();
                self.return_transform_scratch(nv12_sc);
                return run_res;
            }
            let mut stream = self.acquire_recording_stream()?;
            let custom_lut =
                self.record_p010_tile_passes(&mut stream, p010_kernel, env, pair, (scratch, vst))?;
            self.submit_and_return_stream(stream)?;
            drop(custom_lut);
            return Self::readback_p010_tile(scratch, &pair.0, upright_w, output);
        }
        let _air_guard =
            estimate_p010_global_airlight(env).map(TiledAirlightOverrideGuard::install);
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        for (idx, &pair) in tile_rois.iter().enumerate() {
            if idx > 0 {
                stream.begin()?;
            }
            let custom_lut =
                self.record_p010_tile_passes(&mut stream, p010_kernel, env, pair, (scratch, vst))?;
            self.submit_p010_step(&mut stream)?;
            drop(custom_lut);
            Self::readback_p010_tile(scratch, &pair.0, upright_w, output)?;
        }
        Ok(())
    }

    fn build_p010_dispatch_plan<'a>(
        input: &'a P010VideoFrameInput<'a>,
        layout: ValidatedP010Layout,
        upload_scratch: &'a CachedP010UploadScratch,
        recipe: &FilmRecipe,
        lut_floats: Option<&'a [f32]>,
        kernel_mode: GradeKernelMode,
        max_binding_bytes: u64,
    ) -> (
        P010DispatchEnv<'a>,
        Vec<(TileRect, BackprojectedSourceRoi)>,
        usize,
    ) {
        let full_dims = layout.upright_dims;
        let raw_recipe = recipe.for_raw_input();
        // On already-ISP-denoised `VideoFast` 10-bit video with mild chroma-only denoising
        // (`denoise_luma == 0`, `denoise_chroma <= 0.15`), let `film_grade_preview`'s single-pass
        // 3×3 Opponent YCbCr chroma bilateral handle it in-register instead of paying 3–5 extra
        // full-res `RGBA32F` VST wavelet passes (~200+ MB VRAM traffic/frame on mobile GPUs).
        let use_in_shader_video_bilateral = kernel_mode == GradeKernelMode::VideoFast
            && raw_recipe.denoise_luma <= 0.0
            && raw_recipe.denoise_chroma <= VIDEO_FAST_3SCALE_MAX_CHROMA_DENOISE;
        let mut vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
            &raw_recipe,
            None,
            resolve_recipe_stock_id(&raw_recipe),
            if kernel_mode == GradeKernelMode::VideoFast {
                WaveletScaleMode::Preview3Scale
            } else {
                WaveletScaleMode::Full5Scale
            },
        );
        if use_in_shader_video_bilateral {
            vst_cfg.denoise_luma = 0.0;
            vst_cfg.denoise_chroma = 0.0;
        }
        let grade_recipe = if vst_cfg.is_active() {
            suppress_post_vst_nlm(&raw_recipe)
        } else {
            raw_recipe
        };
        let blur = HalationBlurPass::from_recipe(&grade_recipe);
        let mut base_u = Self::build_uniforms_for_frame_with_noise(&grade_recipe, full_dims, None)
            .with_scene_linear_rec2020(
                grade_recipe.effective_temperature_k(),
                grade_recipe.effective_tint(),
            );
        if kernel_mode == GradeKernelMode::VideoFast {
            base_u = base_u
                .with_lut_interpolation(crate::color_science::LutInterpolationMode::Tetrahedral);
        }
        let base_u = lut_floats.map_or(base_u, |l| base_u.with_inferred_lut_dim(l));
        let tile_rois = plan_p010_tile_rois(
            full_dims,
            &grade_recipe,
            &base_u,
            vst_cfg.is_active(),
            max_binding_bytes,
        );
        let max_px = tile_rois
            .iter()
            .map(|(t, r)| {
                ((t.padded_w as usize) * (t.padded_h as usize))
                    .max((r.src_w as usize) * (r.src_h as usize))
            })
            .max()
            .unwrap_or(1)
            .max(1);
        let env = P010DispatchEnv {
            input,
            layout,
            y_buf: &upload_scratch.y_buf,
            uv_buf: &upload_scratch.uv_buf,
            grade_recipe,
            lut_floats,
            vst_cfg,
            blur,
            base_u,
            kernel_mode,
            multi_tile: tile_rois.len() > 1,
        };
        (env, tile_rois, max_px)
    }

    fn develop_p010_frame_into(
        &self,
        input: &P010VideoFrameInput<'_>,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        output: &mut P010OutputTarget<'_>,
        kernel_mode: GradeKernelMode,
        max_binding_bytes: u64,
    ) -> Result<()> {
        let layout = self.validate_p010_input(input, output)?;
        let upload = self.acquire_or_grow_p010_upload_scratch(layout.y_words, layout.uv_words)?;
        if let Err(err) = Self::upload_p010_planes(input, layout, &upload) {
            self.return_p010_upload_scratch(upload);
            return Err(err);
        }
        let (env, rois, max_px) = Self::build_p010_dispatch_plan(
            input,
            layout,
            &upload,
            recipe,
            lut_floats,
            kernel_mode,
            max_binding_bytes,
        );
        let first_src = rois
            .first()
            .map_or(layout.upright_dims, |(_, r)| (r.src_w, r.src_h));
        let run_res = self
            .acquire_or_grow_scratch(max_px, env.blur, env.base_u)
            .and_then(|mut sc| {
                let inner = env
                    .vst_cfg
                    .is_active()
                    .then(|| {
                        self.acquire_or_grow_vst_scratch(max_px, &env.vst_cfg, first_src, None)
                    })
                    .transpose()
                    .and_then(|vst| {
                        let r = self.kernels.p010_decode.kernel().and_then(|k| {
                            self.run_p010_tile_schedule(
                                k.as_ref(),
                                &env,
                                &rois,
                                (&mut sc, vst.as_deref()),
                                output,
                            )
                        });
                        if let Some(v) = vst {
                            self.return_vst_scratch(v);
                        }
                        r
                    });
                self.return_scratch_buffers(sc);
                inner
            });
        self.return_p010_upload_scratch(upload);
        self.trim_scratch_if_oversized(max_px);
        run_res
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
