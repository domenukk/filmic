//! GPU execution of `preview_downsample.tmpl.wgsl` (`RGBA32F -> RGB8` and `RGB8 -> RGB8`),
//! single-submission fused Bayer RAW develop + crop/orient + preview downsample, and capture
//! compute pipeline warm-up.

use gpu_compute::{CommandStream, DeviceError, Dispatch, Result, TypedBuffer, layout::ShaderType};

use super::{
    FilmicComputePipeline,
    downsample_cpu::{
        DownsampleCrop, DownsampleCropOrientSpec, DownsampleDims, cpu_downsample_rgb8_to_rgb8,
    },
    scratch::{
        BayerDenoisePass, BayerScratchSpec, GradeKernelMode, HalationBlurPass,
        MAX_RETAINED_SCRATCH_PIXELS, ScratchGradeDispatch,
    },
};
use crate::{
    constants::{
        BYTES_PER_U16, CAPTURE_WARMUP_CACHE_SYNC_STRIDE, RGB_CHANNELS, Stopwatch, TONEMAP_MODE_AGX,
    },
    gpu_compute_kernels::{
        BayerSampleDepth, PipelineKey, Rgb8CodecPushConstants, RgbaPixel, create_push_constants,
        embedded,
    },
    recipe::{FilmRecipe, RECIPE_INPUT_RAW},
    tiling::{bayer_bytes_per_sample, requires_tiling},
};

const PIXELS_PER_GROUP: u32 = 4;
const BYTES_PER_U32: usize = 4;
const MIN_ALLOC_WORDS: usize = 1;
const MAX_WORKGROUPS_X: u32 = 1024;
const MIN_WORKGROUPS: u32 = 1;
const WG_X: u32 = embedded::preview_downsample::WORKGROUP_SIZE_X;
const WG_Y: u32 = embedded::preview_downsample::WORKGROUP_SIZE_Y;
const THREADS_PER_WG: u32 = WG_X * WG_Y;
const CFA_QUAD_SIDE: usize = 2;
const TILED_PREVIEW_PROXY_OVERSAMPLE: u32 = 2;
const CAPTURE_WARMUP_LOG_MODE: i32 = 0;

/// 48-byte push constants struct matching `PreviewDownsamplePushConstants` in
/// `src/shaders/preview_downsample.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct PreviewDownsamplePushConstants {
    pub src_width: u32,
    pub src_height: u32,
    pub crop_x: u32,
    pub crop_y: u32,
    pub crop_width: u32,
    pub crop_height: u32,
    pub dst_width: u32,
    pub dst_height: u32,
    pub orientation_tag: u32,
    pub group_count: u32,
    pub grid_stride_x: u32,
    pub reserved_pad: u32,
}

const _: () = {
    embedded::preview_downsample::assert_push_constants::<PreviewDownsamplePushConstants>();
};

impl PreviewDownsamplePushConstants {
    /// Validates `spec` and computes push constants, 2D compute dispatch grid, and `(src_pixels, dst_pixels)`.
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError::Backend`] when `spec` violates dimension, crop, or orientation bounds.
    pub fn for_spec(spec: DownsampleCropOrientSpec) -> Result<(Self, Dispatch, usize, usize)> {
        let (src_pixels, dst_pixels, _upright) = spec
            .validate()
            .map_err(|message| DeviceError::Backend { message })?;
        let dst_px_u32 = u32::try_from(dst_pixels).map_err(|err| DeviceError::Backend {
            message: format!("destination pixel count overflows u32: {err}"),
        })?;
        let group_count = dst_px_u32.div_ceil(PIXELS_PER_GROUP).max(MIN_WORKGROUPS);
        let total_wgs = group_count.div_ceil(THREADS_PER_WG).max(MIN_WORKGROUPS);
        let groups_x = total_wgs.min(MAX_WORKGROUPS_X);
        let groups_y = total_wgs.div_ceil(groups_x).max(MIN_WORKGROUPS);
        let grid_stride_x = groups_x.saturating_mul(WG_X);
        Ok((
            Self {
                src_width: spec.src.width,
                src_height: spec.src.height,
                crop_x: spec.crop.x,
                crop_y: spec.crop.y,
                crop_width: spec.crop.width,
                crop_height: spec.crop.height,
                dst_width: spec.dst.width,
                dst_height: spec.dst.height,
                orientation_tag: spec.orientation_tag,
                group_count,
                grid_stride_x,
                reserved_pad: 0,
            },
            Dispatch::new(groups_x, groups_y, MIN_WORKGROUPS),
            src_pixels,
            dst_pixels,
        ))
    }
}

/// Output and optional ungraded preview target dimensions for single-submission Bayer RAW finishing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FusedBayerFinishSpec {
    pub crop: DownsampleCrop,
    pub orientation_tag: u32,
    pub output_size: DownsampleDims,
    pub ungraded_size: Option<DownsampleDims>,
}

/// Graded output and optional ungraded UI preview read back from GPU.
#[derive(Debug)]
pub struct FusedBayerFinishOutput {
    pub output_rgb: Vec<u8>,
    pub ungraded_rgb: Option<Vec<u8>>,
}

fn ensure_packed_u32_slot(
    device: &std::sync::Arc<dyn gpu_compute::ComputeDevice>,
    slot: &mut Option<TypedBuffer<u32>>,
    pixel_count: usize,
) -> Result<bool> {
    let needed_words = Rgb8CodecPushConstants::packed_word_count(pixel_count).max(MIN_ALLOC_WORDS);
    if let Some(existing) = slot.as_ref()
        && existing.len() >= needed_words
    {
        return Ok(false);
    }
    let replaced = slot.is_some();
    *slot = Some(TypedBuffer::<u32>::storage(device, needed_words)?);
    Ok(replaced)
}

fn trim_optional_packed_slot(slot: &mut Option<TypedBuffer<u32>>) -> bool {
    let max_retained_words = Rgb8CodecPushConstants::packed_word_count(MAX_RETAINED_SCRATCH_PIXELS);
    if slot
        .as_ref()
        .is_some_and(|buf| buf.len() > max_retained_words)
    {
        *slot = None;
        return true;
    }
    false
}

fn read_bayer_sample_u64(raw_bytes: &[u8], byte_off: usize, bytes_per_sample: usize) -> u64 {
    if bytes_per_sample >= BYTES_PER_U16 {
        let Some(&[lo, hi]) = raw_bytes.get(byte_off..byte_off + BYTES_PER_U16) else {
            return 0;
        };
        u64::from(u16::from_le_bytes([lo, hi]))
    } else {
        raw_bytes.get(byte_off).copied().map_or(0, u64::from)
    }
}

fn write_bayer_sample_u64(out: &mut [u8], dst_off: usize, bytes_per_sample: usize, val: u64) {
    if bytes_per_sample >= BYTES_PER_U16 {
        let clamped = u16::try_from(val.min(u64::from(u16::MAX))).unwrap_or(u16::MAX);
        out[dst_off..dst_off + BYTES_PER_U16].copy_from_slice(&clamped.to_le_bytes());
    } else {
        out[dst_off] = u8::try_from(val.min(u64::from(u8::MAX))).unwrap_or(u8::MAX);
    }
}

fn decimate_rggb_crop_for_preview(
    raw_bytes: &[u8],
    frame_size: DownsampleDims,
    crop: DownsampleCrop,
    bytes_per_sample: usize,
    target_long_edge: u32,
) -> (Vec<u8>, DownsampleDims, DownsampleCrop) {
    let bps = bytes_per_sample.clamp(1, BYTES_PER_U16);
    let even_x = crop.x & !1;
    let even_y = crop.y & !1;
    let raw_end_x = (crop.x + crop.width).min(frame_size.width);
    let raw_end_y = (crop.y + crop.height).min(frame_size.height);
    let even_end_x = if raw_end_x < frame_size.width {
        (raw_end_x + 1) & !1
    } else {
        raw_end_x & !1
    };
    let even_end_y = if raw_end_y < frame_size.height {
        (raw_end_y + 1) & !1
    } else {
        raw_end_y & !1
    };
    let span_w = (even_end_x.saturating_sub(even_x) as usize).max(CFA_QUAD_SIDE);
    let span_h = (even_end_y.saturating_sub(even_y) as usize).max(CFA_QUAD_SIDE);
    let cells_w = (span_w / CFA_QUAD_SIDE).max(1);
    let cells_h = (span_h / CFA_QUAD_SIDE).max(1);
    let target_cells = ((target_long_edge.saturating_mul(TILED_PREVIEW_PROXY_OVERSAMPLE) as usize)
        / CFA_QUAD_SIDE)
        .max(1);
    let stride = cells_w.max(cells_h).div_ceil(target_cells).max(1);
    let out_cells_w = (cells_w / stride).max(1);
    let out_cells_h = (cells_h / stride).max(1);
    let out_w = out_cells_w * CFA_QUAD_SIDE;
    let out_h = out_cells_h * CFA_QUAD_SIDE;

    let mut out = vec![0_u8; out_w * out_h * bps];
    let src_w = frame_size.width as usize;
    let src_h = frame_size.height as usize;
    let src_row_bytes = src_w * bps;
    let max_row = src_h.saturating_sub(1);
    let max_col = src_w.saturating_sub(1);
    let block_count = u64::try_from(stride.saturating_mul(stride))
        .unwrap_or(1)
        .max(1);
    let round_half = block_count / 2;
    let cell_row_bytes = CFA_QUAD_SIDE * out_w * bps;
    let fill_cell_row = |(cy, row_pair): (usize, &mut [u8])| {
        let base_cell_y = (even_y as usize) + cy * stride * CFA_QUAD_SIDE;
        for cx in 0..out_cells_w {
            let base_cell_x = (even_x as usize) + cx * stride * CFA_QUAD_SIDE;
            let mut sums = [0_u64; CFA_QUAD_SIDE * CFA_QUAD_SIDE];
            for sy in 0..stride {
                let qy0 = (base_cell_y + sy * CFA_QUAD_SIDE).min(max_row);
                let qy1 = (base_cell_y + sy * CFA_QUAD_SIDE + 1).min(max_row);
                let r0_base = qy0 * src_row_bytes;
                let r1_base = qy1 * src_row_bytes;
                for sx in 0..stride {
                    let qx0 = (base_cell_x + sx * CFA_QUAD_SIDE).min(max_col);
                    let qx1 = (base_cell_x + sx * CFA_QUAD_SIDE + 1).min(max_col);
                    sums[0] += read_bayer_sample_u64(raw_bytes, r0_base + qx0 * bps, bps);
                    sums[1] += read_bayer_sample_u64(raw_bytes, r0_base + qx1 * bps, bps);
                    sums[2] += read_bayer_sample_u64(raw_bytes, r1_base + qx0 * bps, bps);
                    sums[3] += read_bayer_sample_u64(raw_bytes, r1_base + qx1 * bps, bps);
                }
            }
            for py in 0..CFA_QUAD_SIDE {
                for px in 0..CFA_QUAD_SIDE {
                    let ox = cx * CFA_QUAD_SIDE + px;
                    let avg = (sums[py * CFA_QUAD_SIDE + px] + round_half) / block_count;
                    let dst_off = (py * out_w + ox) * bps;
                    write_bayer_sample_u64(row_pair, dst_off, bps, avg);
                }
            }
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        const MIN_PARALLEL_SRC_CELLS: usize = 16_384;
        if cells_w.saturating_mul(cells_h) >= MIN_PARALLEL_SRC_CELLS && out_cells_h > 1 {
            out.par_chunks_exact_mut(cell_row_bytes)
                .enumerate()
                .for_each(fill_cell_row);
        } else {
            out.chunks_exact_mut(cell_row_bytes)
                .enumerate()
                .for_each(fill_cell_row);
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        out.chunks_exact_mut(cell_row_bytes)
            .enumerate()
            .for_each(fill_cell_row);
    }
    let out_dims = DownsampleDims::new(
        u32::try_from(out_w).unwrap_or(u32::MAX),
        u32::try_from(out_h).unwrap_or(u32::MAX),
    );
    (out, out_dims, DownsampleCrop::full(out_dims))
}

/// Input frame slice and grading parameters for [`FilmicComputePipeline::process_bayer_finished`].
#[derive(Clone, Copy)]
struct BayerFinishInput<'a> {
    raw_bytes: &'a [u8],
    width: u32,
    height: u32,
    recipe: &'a FilmRecipe,
    lut_floats: Option<&'a [f32]>,
    dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
}

/// Validated pixel counts for the output and optional ungraded preview slots.
#[derive(Clone, Copy)]
struct ResolvedFinishCounts {
    src_dims: DownsampleDims,
    output_spec: DownsampleCropOrientSpec,
    pixel_count: usize,
    out_pixels: usize,
    ungr_pixels: Option<usize>,
}

impl ResolvedFinishCounts {
    fn from_spec(width: u32, height: u32, spec: FusedBayerFinishSpec) -> Result<Self> {
        let src_dims = DownsampleDims::new(width, height);
        let output_spec = DownsampleCropOrientSpec {
            src: src_dims,
            crop: spec.crop,
            dst: spec.output_size,
            orientation_tag: spec.orientation_tag,
        };
        let (_, _, pixel_count, out_pixels) =
            PreviewDownsamplePushConstants::for_spec(output_spec)?;
        let ungr_pixels = match spec.ungraded_size {
            Some(us) => {
                let (_, _, _, n) =
                    PreviewDownsamplePushConstants::for_spec(DownsampleCropOrientSpec {
                        src: src_dims,
                        crop: spec.crop,
                        dst: us,
                        orientation_tag: spec.orientation_tag,
                    })?;
                Some(n)
            }
            None => None,
        };
        Ok(Self {
            src_dims,
            output_spec,
            pixel_count,
            out_pixels,
            ungr_pixels,
        })
    }
}

impl FilmicComputePipeline {
    /// Decimates an RGGB-aligned crop into an anti-aliased `2×2`-phase-preserving preview proxy by
    /// area-averaging each `stride × stride` block of `2×2` RGGB quads (`R` with `R`, `Gr` with `Gr`,
    /// `Gb` with `Gb`, `B` with `B`), reducing sensor noise variance by `~1 / stride^2`.
    #[must_use]
    pub fn decimate_rggb_crop_for_preview(
        raw_bytes: &[u8],
        frame_size: DownsampleDims,
        crop: DownsampleCrop,
        bytes_per_sample: usize,
        target_long_edge: u32,
    ) -> (Vec<u8>, DownsampleDims, DownsampleCrop) {
        decimate_rggb_crop_for_preview(
            raw_bytes,
            frame_size,
            crop,
            bytes_per_sample,
            target_long_edge,
        )
    }

    fn record_rgba_downsample_into_words(
        &self,
        stream: &mut CommandStream,
        src_rgba: &TypedBuffer<RgbaPixel>,
        dst_words: &TypedBuffer<u32>,
        spec: DownsampleCropOrientSpec,
    ) -> Result<usize> {
        let (pc, grid, _src_px, dst_pixels) = PreviewDownsamplePushConstants::for_spec(spec)?;
        let kernel = self.kernels.preview_downsample.kernel()?;
        stream.dispatch_pushed(kernel.as_ref(), grid, &[src_rgba, dst_words], &pc)?;
        Ok(dst_pixels)
    }

    /// Crops, orients, and area-downsamples an `RGBA32F` host slice into packed `RGB8` on the GPU.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if `spec` is invalid or GPU buffer allocation/dispatch fails.
    pub fn gpu_downsample_rgba_f32(
        &self,
        src_rgba: &[RgbaPixel],
        spec: DownsampleCropOrientSpec,
    ) -> Result<Vec<u8>> {
        let (pc, grid, src_pixels, dst_pixels) = PreviewDownsamplePushConstants::for_spec(spec)?;
        if src_rgba.len() < src_pixels {
            return Err(DeviceError::Backend {
                message: format!(
                    "RGBA32F slice too small: got {} pixels, need {src_pixels}",
                    src_rgba.len()
                ),
            });
        }
        let src_buf =
            TypedBuffer::<RgbaPixel>::storage_from(&self.device, &src_rgba[..src_pixels])?;
        let dst_words = Rgb8CodecPushConstants::packed_word_count(dst_pixels).max(MIN_ALLOC_WORDS);
        let dst_buf = TypedBuffer::<u32>::storage(&self.device, dst_words)?;
        let kernel = self.kernels.preview_downsample.kernel()?;
        // Use an ephemeral CommandStream for temporary local buffers so stale descriptors can
        // never enter `self.command_streams`.
        let mut stream = CommandStream::recording(std::sync::Arc::clone(&self.device))?;
        stream.dispatch_pushed(kernel.as_ref(), grid, &[&src_buf, &dst_buf], &pc)?;
        self.submit_ephemeral_stream(stream)?;
        Self::read_packed_rgb8_vec(&dst_buf, dst_pixels)
    }

    /// Crops, orients, and area-downsamples packed 24-bit `RGB8` into packed `RGB8` on the GPU.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if `spec` is invalid, exceeds binding limits, or GPU execution fails.
    pub fn gpu_downsample_rgb8(
        &self,
        src_rgb: &[u8],
        spec: DownsampleCropOrientSpec,
    ) -> Result<Vec<u8>> {
        let (pc, grid, src_pixels, dst_pixels) = PreviewDownsamplePushConstants::for_spec(spec)?;
        let needed_src_bytes = src_pixels.saturating_mul(RGB_CHANNELS);
        if src_rgb.len() < needed_src_bytes {
            return Err(DeviceError::Backend {
                message: format!(
                    "RGB8 slice too small: got {} bytes, need {needed_src_bytes}",
                    src_rgb.len()
                ),
            });
        }
        let needed_src_words = needed_src_bytes
            .div_ceil(BYTES_PER_U32)
            .max(MIN_ALLOC_WORDS);
        let needed_dst_words =
            Rgb8CodecPushConstants::packed_word_count(dst_pixels).max(MIN_ALLOC_WORDS);
        let scratch = self.acquire_or_grow_transform_scratch(needed_src_words, needed_dst_words)?;
        let out = (|| -> Result<Vec<u8>> {
            scratch.src_words.with_mut_slice(|words| {
                let dst_bytes: &mut [u8] = bytemuck::cast_slice_mut(&mut words[..needed_src_words]);
                dst_bytes[..needed_src_bytes].copy_from_slice(&src_rgb[..needed_src_bytes]);
            })?;
            let kernel = self.kernels.preview_downsample_rgb8.kernel()?;
            if scratch.is_oversized() {
                let mut stream = CommandStream::recording(std::sync::Arc::clone(&self.device))?;
                stream.dispatch_pushed(
                    kernel.as_ref(),
                    grid,
                    &[&scratch.src_words, &scratch.dst_words],
                    &pc,
                )?;
                self.submit_ephemeral_stream(stream)?;
            } else {
                let mut stream = self.acquire_recording_stream()?;
                stream.dispatch_pushed(
                    kernel.as_ref(),
                    grid,
                    &[&scratch.src_words, &scratch.dst_words],
                    &pc,
                )?;
                self.submit_and_return_stream(stream)?;
            }
            Self::read_packed_rgb8_vec(&scratch.dst_words, dst_pixels)
        })();
        self.return_transform_scratch(scratch);
        out
    }

    /// Downsamples packed `RGB8` on the GPU when within storage-buffer limits, falling back to the
    /// bit-identical `wide` SIMD + Rayon CPU kernel for oversized buffers.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if `spec` or `src_rgb` is invalid.
    pub fn downsample_rgb8_gpu_or_cpu(
        &self,
        src_rgb: &[u8],
        spec: DownsampleCropOrientSpec,
    ) -> Result<Vec<u8>> {
        let max_binding = self.device.caps().max_storage_buffer_range;
        let src_bytes = u64::from(spec.src.width)
            .saturating_mul(u64::from(spec.src.height))
            .saturating_mul(RGB_CHANNELS as u64);
        if src_bytes <= max_binding
            && let Ok(gpu_out) = self.gpu_downsample_rgb8(src_rgb, spec)
        {
            return Ok(gpu_out);
        }
        cpu_downsample_rgb8_to_rgb8(src_rgb, spec)
            .map_err(|message| DeviceError::Backend { message })
    }

    fn process_bayer_finished_tiled(
        &self,
        input: BayerFinishInput<'_>,
        binding_limit: u64,
        spec: FusedBayerFinishSpec,
    ) -> Result<FusedBayerFinishOutput> {
        let BayerFinishInput {
            raw_bytes,
            width,
            height,
            recipe,
            lut_floats,
            dng_noise,
        } = input;
        let src_dims = DownsampleDims::new(width, height);
        let graded_even = self.develop_raw_tiled_with_noise(
            raw_bytes,
            (width, height),
            recipe,
            lut_floats,
            dng_noise,
            binding_limit,
        )?;
        let output_spec = DownsampleCropOrientSpec {
            src: src_dims,
            crop: spec.crop,
            dst: spec.output_size,
            orientation_tag: spec.orientation_tag,
        };
        let output_rgb = self.downsample_rgb8_gpu_or_cpu(&graded_even, output_spec)?;
        drop(graded_even);

        let ungraded_rgb = if let Some(ungr_dims) = spec.ungraded_size {
            let bytes_per_sample = bayer_bytes_per_sample(raw_bytes, width, height).max(1);
            let long_edge = ungr_dims.width.max(ungr_dims.height);
            let (proxy_raw, proxy_dims, proxy_crop) = decimate_rggb_crop_for_preview(
                raw_bytes,
                src_dims,
                spec.crop,
                bytes_per_sample.min(BYTES_PER_U16),
                long_edge,
            );
            let proxy_noise = dng_noise.map(|nm| {
                nm.with_area_downscale(
                    (spec.crop.width.max(1), spec.crop.height.max(1)),
                    (proxy_dims.width, proxy_dims.height),
                )
            });
            let demosaiced_proxy = self.run_bayer_demosaic_cached(
                &proxy_raw,
                proxy_dims.width,
                proxy_dims.height,
                recipe,
                proxy_noise,
            )?;
            Some(self.downsample_rgb8_gpu_or_cpu(
                &demosaiced_proxy,
                DownsampleCropOrientSpec {
                    src: proxy_dims,
                    crop: proxy_crop,
                    dst: ungr_dims,
                    orientation_tag: spec.orientation_tag,
                },
            )?)
        } else {
            None
        };

        Ok(FusedBayerFinishOutput {
            output_rgb,
            ungraded_rgb,
        })
    }

    fn record_finish_preview_downsamples(
        &self,
        stream: &mut CommandStream,
        scratch: &super::scratch::CachedRgbScratchBuffers,
        spec: FusedBayerFinishSpec,
        counts: ResolvedFinishCounts,
    ) -> Result<()> {
        let _out_n = self.record_rgba_downsample_into_words(
            stream,
            &scratch.output_buf,
            &scratch.packed_rgb8_buf,
            counts.output_spec,
        )?;
        if let (Some(us), Some(ungr_buf)) = (
            spec.ungraded_size,
            scratch.ungraded_preview_rgb8_buf.as_ref(),
        ) {
            let _ungr_n = self.record_rgba_downsample_into_words(
                stream,
                &scratch.intermediate_buf,
                ungr_buf,
                DownsampleCropOrientSpec {
                    src: counts.src_dims,
                    crop: spec.crop,
                    dst: us,
                    orientation_tag: spec.orientation_tag,
                },
            )?;
        }
        Ok(())
    }

    fn dispatch_fused_bayer_and_downsamples(
        &self,
        input: BayerFinishInput<'_>,
        spec: FusedBayerFinishSpec,
        counts: ResolvedFinishCounts,
    ) -> Result<super::scratch::CheckedOutRgbScratch<'_>> {
        let BayerFinishInput {
            raw_bytes,
            width,
            height,
            recipe,
            lut_floats,
            dng_noise,
        } = input;
        let depth: BayerSampleDepth =
            Self::validate_bayer_input_size(raw_bytes, width, height, counts.pixel_count)?;
        let denoise = BayerDenoisePass::from_recipe(recipe);
        let blur = HalationBlurPass::from_recipe(recipe);
        let uniforms =
            Self::build_uniforms_for_frame_with_noise(recipe, (width, height), dng_noise);

        let upload_start = Stopwatch::start();
        let mut scratch = self.acquire_or_create_bayer_scratch(&BayerScratchSpec {
            raw_bytes,
            pixel_count: counts.pixel_count,
            alloc_pixels: counts.pixel_count,
            depth,
            denoise,
            blur,
            uniforms,
        })?;
        self.prepare_pyramid_scratch_if_needed(&mut scratch, (width, height), recipe)?;
        if let Some(n) = counts.ungr_pixels
            && ensure_packed_u32_slot(&self.device, &mut scratch.ungraded_preview_rgb8_buf, n)?
        {
            self.invalidate_command_streams();
        }
        crate::perf_trace::record("gpu_upload", upload_start.elapsed_ms_f64());

        let dispatch_start = Stopwatch::start();
        let pc = create_push_constants(width, height, recipe, recipe.time, lut_floats.is_some());
        let mut stream = self.acquire_recording_stream()?;
        self.record_bayer_stage_from_scratch(&mut stream, width, height, &pc, denoise, &scratch)?;
        let custom_lut = self.record_blur_and_grade_into_output_buf(
            &mut stream,
            &ScratchGradeDispatch {
                width,
                height,
                src_dims: (width, height),
                recipe,
                lut_floats,
                pc: &pc,
                blur,
                scratch: &scratch,
                kernel_mode: GradeKernelMode::CaptureSpecialized,
            },
        )?;
        stream.barrier_compute()?;
        self.record_finish_preview_downsamples(&mut stream, &scratch, spec, counts)?;
        self.submit_and_return_stream(stream)?;
        drop(custom_lut);
        crate::perf_trace::record("gpu_dispatch_wait", dispatch_start.elapsed_ms_f64());
        Ok(scratch)
    }

    /// Executes fused Bayer denoise + demosaic + halation blur + film grade + crop/orientation +
    /// output and optional ungraded-preview box downsampling in a **single GPU submission**,
    /// reading back ONLY `output_rgb` (`spec.output_size`) and the optional small ungraded preview.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/spec are invalid or GPU execution fails.
    pub fn process_bayer_finished(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        spec: FusedBayerFinishSpec,
    ) -> Result<FusedBayerFinishOutput> {
        self.process_bayer_finished_with_noise(
            raw_bytes,
            (width, height),
            recipe,
            lut_floats,
            spec,
            None,
        )
    }

    /// Executes fused Bayer finishing with an explicit optional [`crate::pipeline::dng_opcode::DngNoiseModel`].
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/spec are invalid or GPU execution fails.
    pub fn process_bayer_finished_with_noise(
        &self,
        raw_bytes: &[u8],
        (width, height): (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        spec: FusedBayerFinishSpec,
        dng_noise: Option<crate::pipeline::dng_opcode::DngNoiseModel>,
    ) -> Result<FusedBayerFinishOutput> {
        Self::ensure_positive_dimensions(width, height)?;
        let input = BayerFinishInput {
            raw_bytes,
            width,
            height,
            recipe,
            lut_floats,
            dng_noise,
        };
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            return self.process_bayer_finished_tiled(input, binding_limit, spec);
        }
        let counts = ResolvedFinishCounts::from_spec(width, height, spec)?;
        let mut scratch = self.dispatch_fused_bayer_and_downsamples(input, spec, counts)?;

        let readback_start = Stopwatch::start();
        let output_res = Self::read_packed_rgb8_vec(&scratch.packed_rgb8_buf, counts.out_pixels);
        let ungraded_res = match (
            counts.ungr_pixels,
            scratch.ungraded_preview_rgb8_buf.as_ref(),
        ) {
            (Some(n), Some(buf)) => Self::read_packed_rgb8_vec(buf, n).map(Some),
            _ => Ok(None),
        };
        crate::perf_trace::record("gpu_readback", readback_start.elapsed_ms_f64());

        if !self.is_scratch_retention_active()
            && trim_optional_packed_slot(&mut scratch.ungraded_preview_rgb8_buf)
        {
            self.invalidate_command_streams();
        }
        self.return_scratch_buffers(scratch);
        self.trim_scratch_buffers();

        Ok(FusedBayerFinishOutput {
            output_rgb: output_res?,
            ungraded_rgb: ungraded_res?,
        })
    }

    fn sync_pipeline_cache_checked(&self, context: &str) {
        if let Err(err) = self.device.sync_pipeline_cache() {
            log::debug!("Failed to sync pipeline cache ({context}): {err}");
        } else {
            crate::shaders::clear_pipeline_cache_dirty();
        }
    }

    fn pace_background_warmup_step(cache_warm: bool) {
        let _waited_ms = crate::workload_priority::wait_for_gpu_warmup_slot();
        #[cfg(not(target_arch = "wasm32"))]
        if !cache_warm && crate::workload_priority::is_live_viewfinder_active() {
            std::thread::sleep(std::time::Duration::from_millis(
                crate::constants::WARMUP_LIVE_PREVIEW_PACE_MS,
            ));
        } else {
            std::thread::yield_now();
        }
        #[cfg(target_arch = "wasm32")]
        if cache_warm {
            log::trace!("wasm32 warmup step (warm)");
        }
    }

    /// Essential Tier-1 still & RAW capture kernels warmed on cold boot (`9` lazy kernels +
    /// `2` specialized `film_grade_image` keys = `11` total vs `30` legacy): warms `GainMap` RAW
    /// prepare (`bayer_prepare_hlrecon_p0..p2_gm`, used by every Android Camera2 DNG), non-`GainMap`
    /// RAW prepare (`p0..p2`), `demosaic_rcd`, `blur_buffer` (used by diffusion/halation presets),
    /// and `luma_histogram` (used by GPU `exposure-match`). Secondary kernels (`preview_downsample`,
    /// `preview_downsample_rgb8`, `auto_ca`, `denoise_vst_atrous_*`, `capture_deconv_rl_*`,
    /// `multiscale_pyramid_*`, `bayer_denoise`, `demosaic`, `demosaic_rcd_dual`, `frame_transform`)
    /// compile lazily on demand and batch their `VkPipelineCache` flush at job completion.
    const fn capture_lazy_warmup_slots(&self) -> [&crate::shaders::LazyComputeKernel; 9] {
        [
            &self.kernels.bayer_prepare_hlrecon_p0_gm,
            &self.kernels.bayer_prepare_hlrecon_p1_gm,
            &self.kernels.bayer_prepare_hlrecon_p2_gm,
            &self.kernels.bayer_prepare_hlrecon_p0,
            &self.kernels.bayer_prepare_hlrecon_p1,
            &self.kernels.bayer_prepare_hlrecon_p2,
            &self.kernels.demosaic_rcd,
            &self.kernels.blur_buffer,
            &self.kernels.luma_histogram,
        ]
    }

    /// Pre-initializes the active live-preview specialized kernel first (flushing `VkPipelineCache`
    /// immediately on cold boot), then paces through the essential Tier-1 capture set: its RAW
    /// `AgX` counterpart `(0, primary_preview_key.lut_enabled, TONEMAP_MODE_AGX, RECIPE_INPUT_RAW)`
    /// plus `bayer_prepare_hlrecon_p0..p2` and `demosaic_rcd`. On cold caches, flushes
    /// `VkPipelineCache` every [`CAPTURE_WARMUP_CACHE_SYNC_STRIDE`] (`3`) newly compiled pipelines
    /// and at completion; on warm caches (`is_pipeline_cache_warm() == true`), skips inter-kernel
    /// sleeps and redundant mid-loop disk flushes, yielding via `Condvar` only while foreground
    /// capture or native Vulkan preview compilation is active.
    pub fn warmup_capture_pipelines(&self) -> usize {
        self.warmup_capture_pipelines_observed(|_| {})
    }

    /// Variant of [`Self::warmup_capture_pipelines`] invoking `on_cache_sync(warmed_so_far)`
    /// immediately after every `sync_pipeline_cache()` checkpoint.
    pub fn warmup_capture_pipelines_observed<F: FnMut(usize)>(
        &self,
        mut on_cache_sync: F,
    ) -> usize {
        let cache_warm = self.is_pipeline_cache_warm();
        let mut warmed = 0_usize;
        let mut any_newly_compiled = false;
        let mut sync_count = 0_usize;
        Self::pace_background_warmup_step(cache_warm);
        let primary_preview_key = crate::pipeline::grading::active_live_preview_pipeline_key();
        if let Ok((_, newly_compiled)) =
            self.get_or_create_specialized_kernel_with_sync(primary_preview_key, false)
        {
            warmed += 1;
            if newly_compiled {
                any_newly_compiled = true;
                if !cache_warm {
                    self.sync_pipeline_cache_checked("initial live-preview specialized kernel");
                    sync_count += 1;
                    on_cache_sync(warmed);
                }
            }
        }

        #[cfg(all(
            not(target_arch = "wasm32"),
            not(any(target_os = "android", target_os = "ios"))
        ))]
        if !cache_warm && crate::workload_priority::is_live_viewfinder_active() {
            const WARMUP_INITIAL_PREVIEW_HEADSTART_MS: u64 = 250;
            std::thread::sleep(std::time::Duration::from_millis(
                WARMUP_INITIAL_PREVIEW_HEADSTART_MS,
            ));
        }

        let mut newly_compiled_since_sync = 0_usize;
        let mut record_step = |res: Result<bool>| {
            if let Ok(newly_compiled) = res {
                warmed += 1;
                if newly_compiled {
                    any_newly_compiled = true;
                    if !cache_warm {
                        newly_compiled_since_sync += 1;
                        if newly_compiled_since_sync >= CAPTURE_WARMUP_CACHE_SYNC_STRIDE {
                            self.sync_pipeline_cache_checked("incremental capture warmup batch");
                            sync_count += 1;
                            on_cache_sync(warmed);
                            newly_compiled_since_sync = 0;
                        }
                    }
                }
            }
        };

        let primary_raw_key = PipelineKey {
            log_mode: CAPTURE_WARMUP_LOG_MODE,
            lut_enabled: primary_preview_key.lut_enabled,
            tonemap_mode: TONEMAP_MODE_AGX,
            is_raw: RECIPE_INPUT_RAW,
        };
        if primary_raw_key != primary_preview_key {
            Self::pace_background_warmup_step(cache_warm);
            record_step(
                self.get_or_create_specialized_kernel_with_sync(primary_raw_key, false)
                    .map(|(_, newly_compiled)| newly_compiled),
            );
        }

        for slot in self.capture_lazy_warmup_slots() {
            Self::pace_background_warmup_step(cache_warm);
            record_step(
                slot.kernel_with_compiled_flag(false)
                    .map(|(_, newly_compiled)| newly_compiled),
            );
        }

        if !cache_warm || any_newly_compiled {
            self.sync_pipeline_cache_checked("completion of warmup_capture_pipelines");
            if newly_compiled_since_sync > 0 || sync_count == 0 {
                on_cache_sync(warmed);
            }
        }
        warmed
    }
}
