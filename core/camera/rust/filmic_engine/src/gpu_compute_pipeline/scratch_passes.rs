//! Blur, Bayer, pre-grade, specialized `film_grade_image` command recording, and packed `RGB8`
//! readback helpers for [`super::FilmicComputePipeline`].

use gpu_compute::{BufferRef, CommandStream, DeviceError, Result, TypedBuffer};

use super::{
    FilmicComputePipeline,
    scratch::{
        BayerDenoisePass, CachedRgbScratchBuffers, CheckedOutLutRef, CheckedOutRgbScratch,
        GradeKernelMode, HalationBlurPass, ScratchGradeDispatch,
    },
};
use crate::{
    color_science::{MultiscalePyramidConfig, infer_lut_dim_from_rgba_floats},
    constants::{RGB_CHANNELS, Stopwatch},
    gpu_compute_kernels::{BlurPushConstants, PackedHalfRgba, PushConstants, RgbaPixel},
};

/// `BlurPushConstants::pad0` flag telling `blur_buffer.tmpl.wgsl` that binding `0` holds packed
/// [`PackedHalfRgba`] (`8 B/px`, Pass 2 vertical) instead of full [`RgbaPixel`] (`16 B/px`, Pass 1).
const BLUR_INPUT_PACKED_HALF_FLAG: f32 = 1.0;

impl FilmicComputePipeline {
    pub(super) fn record_two_pass_blur_scaled(
        &self,
        stream: &mut CommandStream,
        (width, height): (u32, u32),
        spatial_scale: f32,
        src_pixels: &TypedBuffer<RgbaPixel>,
        temp_blur: &TypedBuffer<PackedHalfRgba>,
        blurred: &TypedBuffer<PackedHalfRgba>,
    ) -> Result<()> {
        let blur = self.kernels.blur_buffer.kernel()?;
        let grid = blur.grid(width, height);
        let blur_pc_h = BlurPushConstants::horizontal_scaled(width, height, spatial_scale);
        stream.dispatch_pushed(blur.as_ref(), grid, &[src_pixels, temp_blur], &blur_pc_h)?;
        stream.barrier_compute()?;

        let mut blur_pc_v = BlurPushConstants::vertical_scaled(width, height, spatial_scale);
        blur_pc_v.pad0 = BLUR_INPUT_PACKED_HALF_FLAG;
        stream.dispatch_pushed(blur.as_ref(), grid, &[temp_blur, blurred], &blur_pc_v)?;
        stream.barrier_compute()
    }

    fn record_two_pass_blur(
        &self,
        stream: &mut CommandStream,
        dims: (u32, u32),
        src_pixels: &TypedBuffer<RgbaPixel>,
        scratch: &CachedRgbScratchBuffers,
        temp_blur: &TypedBuffer<PackedHalfRgba>,
        blurred: &TypedBuffer<PackedHalfRgba>,
    ) -> Result<()> {
        self.record_two_pass_blur_scaled(
            stream,
            dims,
            scratch.active_spatial_scale,
            src_pixels,
            temp_blur,
            blurred,
        )
    }

    fn dispatch_blur_passes_if_needed(
        &self,
        stream: &mut CommandStream,
        (width, height): (u32, u32),
        src_pixels: &TypedBuffer<RgbaPixel>,
        blur: HalationBlurPass,
        scratch: &CachedRgbScratchBuffers,
    ) -> Result<()> {
        if blur.is_enabled()
            && let (Some(temp_blur), Some(blurred)) =
                (scratch.temp_blur_buf.as_ref(), scratch.blurred_buf.as_ref())
        {
            self.record_two_pass_blur(
                stream,
                (width, height),
                src_pixels,
                scratch,
                temp_blur,
                blurred,
            )?;
        }
        Ok(())
    }

    pub(super) fn record_bayer_stage_from_scratch(
        &self,
        stream: &mut CommandStream,
        width: u32,
        height: u32,
        pc: &PushConstants,
        denoise: BayerDenoisePass,
        scratch: &CachedRgbScratchBuffers,
    ) -> Result<()> {
        let Some(ref in_buf) = scratch.bayer_in_buf else {
            return Err(DeviceError::Backend {
                message: "bayer_in_buf missing in scratch buffers".to_owned(),
            });
        };
        let demosaic = self.kernels.demosaic.kernel()?;
        if denoise.is_enabled()
            && let Some(ref denoised) = scratch.bayer_denoised_buf
        {
            let denoise = self.kernels.bayer_denoise.kernel()?;
            stream.dispatch_pushed(
                denoise.as_ref(),
                denoise.grid(width, height),
                &[in_buf, denoised, &scratch.film_sim_uniforms],
                pc,
            )?;
            stream.barrier_compute()?;
            stream.dispatch_pushed(
                demosaic.as_ref(),
                demosaic.grid(width, height),
                &[denoised, &scratch.intermediate_buf],
                pc,
            )?;
        } else {
            stream.dispatch_pushed(
                demosaic.as_ref(),
                demosaic.grid(width, height),
                &[in_buf, &scratch.intermediate_buf],
                pc,
            )?;
        }
        stream.barrier_compute()
    }

    pub(super) fn record_blur_and_grade_into_output_buf(
        &self,
        stream: &mut CommandStream,
        dispatch: &ScratchGradeDispatch<'_>,
    ) -> Result<CheckedOutLutRef<'_>> {
        let ScratchGradeDispatch {
            width,
            height,
            src_dims,
            recipe,
            lut_floats,
            pc,
            blur,
            scratch,
            kernel_mode,
        } = *dispatch;
        let mut active_input = &scratch.intermediate_buf;
        if (recipe.has_active_guided_dehaze() || recipe.has_active_graduated_nd())
            && let Some(ref gd) = scratch.guided_dehaze
            && gd.active
        {
            self.record_guided_dehaze_and_grad_nd(stream, src_dims, active_input, gd)?;
            active_input = &gd.out_buf;
        }
        if MultiscalePyramidConfig::has_active_stages(recipe)
            && let Some(ref pyr) = scratch.pyramid
            && (pyr.mist_active || pyr.luma_hal_active)
        {
            self.record_multiscale_pyramid(stream, src_dims, active_input, pyr)?;
            active_input = &pyr.out_buf;
        }
        if recipe.has_active_local_laplacian()
            && let Some(ref llap) = scratch.local_laplacian
            && llap.active
        {
            self.record_local_laplacian(stream, src_dims, active_input, llap)?;
            active_input = &llap.out_buf;
        }
        self.dispatch_blur_passes_if_needed(stream, src_dims, active_input, blur, scratch)?;

        if let Some(data) = lut_floats
            && let Some(inferred_dim) = infer_lut_dim_from_rgba_floats(data)
            && (scratch.last_uniforms.lut_dim & 0xFF) != inferred_dim
        {
            let mut updated = scratch.last_uniforms;
            updated.lut_dim = (updated.lut_dim & !0xFF) | (inferred_dim & 0xFF);
            scratch.film_sim_uniforms.write(&[updated])?;
        }
        let custom_lut = CheckedOutLutRef::new(
            self,
            self.resolve_lut_and_curves_buffer(lut_floats, recipe)?,
        );
        let active_lut = custom_lut
            .as_deref()
            .unwrap_or(self.fallback_lut_buf.as_ref());
        let active_blurred = if blur.is_enabled() {
            scratch
                .blurred_buf
                .as_ref()
                .unwrap_or(&scratch.dummy_blurred_buf)
        } else {
            &scratch.dummy_blurred_buf
        };

        let spec_kernel = match kernel_mode {
            GradeKernelMode::CaptureSpecialized => self.get_or_create_specialized_kernel(
                recipe.log_mode.code(),
                lut_floats.is_some(),
                recipe.tonemap_mode.code(),
                recipe.is_raw.code(),
            )?,
            GradeKernelMode::VideoFast => self.get_or_create_specialized_preview_kernel(
                recipe.log_mode.code(),
                lut_floats.is_some(),
                recipe.tonemap_mode.code(),
                recipe.is_raw.code(),
            )?,
        };

        stream.dispatch_pushed(
            spec_kernel.as_ref(),
            spec_kernel.grid(width, height),
            &[
                active_input,
                &scratch.output_buf,
                active_lut,
                active_blurred,
                &scratch.film_sim_uniforms,
            ],
            pc,
        )?;
        if recipe.has_advanced_color_edits()
            && let Some(ref adv) = scratch.advanced_color
            && adv.active
        {
            self.record_advanced_color_in_place(stream, (width, height), &scratch.output_buf, adv)?;
        }
        Ok(custom_lut)
    }

    pub(super) fn record_blur_and_grade_from_scratch(
        &self,
        stream: &mut CommandStream,
        dispatch: &ScratchGradeDispatch<'_>,
    ) -> Result<CheckedOutLutRef<'_>> {
        let custom_lut = self.record_blur_and_grade_into_output_buf(stream, dispatch)?;
        let _pixel_count = Self::calculate_pixel_count(dispatch.width, dispatch.height)?;
        self.record_rgb8_pack_dithered(stream, dispatch.width, dispatch.height, dispatch.scratch)?;
        Ok(custom_lut)
    }

    pub(super) fn read_packed_rgb8_into(
        packed_buf: &TypedBuffer<u32>,
        pixel_count: usize,
        dst_rgb: &mut [u8],
    ) -> Result<()> {
        let byte_len =
            pixel_count
                .checked_mul(RGB_CHANNELS)
                .ok_or_else(|| DeviceError::Backend {
                    message: format!("RGB readback byte count overflow for {pixel_count} pixels"),
                })?;
        if dst_rgb.len() < byte_len {
            return Err(DeviceError::Backend {
                message: format!(
                    "RGB destination buffer too small: {} bytes (need {byte_len})",
                    dst_rgb.len()
                ),
            });
        }
        packed_buf
            .device_buffer()
            .read_bytes(0, &mut dst_rgb[..byte_len])
    }

    pub(super) fn read_packed_rgb8_vec(
        packed_buf: &TypedBuffer<u32>,
        pixel_count: usize,
    ) -> Result<Vec<u8>> {
        let byte_len =
            pixel_count
                .checked_mul(RGB_CHANNELS)
                .ok_or_else(|| DeviceError::Backend {
                    message: format!("RGB readback byte count overflow for {pixel_count} pixels"),
                })?;
        let mut out = vec![0_u8; byte_len];
        Self::read_packed_rgb8_into(packed_buf, pixel_count, &mut out)?;
        Ok(out)
    }

    pub(super) async fn readback_async_and_return_scratch(
        &self,
        scratch: CheckedOutRgbScratch<'_>,
        pixel_count: usize,
    ) -> Result<Vec<u8>> {
        const COPY_ALIGN_BYTES: u64 = 4;
        let byte_len =
            pixel_count
                .checked_mul(RGB_CHANNELS)
                .ok_or_else(|| DeviceError::Backend {
                    message: format!("RGB readback byte count overflow for {pixel_count} pixels"),
                })?;
        let byte_len_u64 = u64::try_from(byte_len).map_err(|e| DeviceError::Backend {
            message: format!("RGB readback byte count exceeds u64: {e}"),
        })?;
        let aligned_len = byte_len_u64
            .next_multiple_of(COPY_ALIGN_BYTES)
            .min(scratch.packed_rgb8_buf.size_bytes());
        let mut out = self
            .device
            .read_bytes_async(BufferRef {
                buffer: scratch.packed_rgb8_buf.device_buffer().as_ref(),
                offset_bytes: 0,
                len_bytes: aligned_len,
            })
            .await?;
        out.truncate(byte_len);
        self.return_scratch_buffers(scratch);
        Ok(out)
    }

    pub(super) fn readback_and_return_scratch(
        &self,
        scratch: CheckedOutRgbScratch<'_>,
        pixel_count: usize,
    ) -> Result<Vec<u8>> {
        let readback_start = Stopwatch::start();
        let out = Self::read_packed_rgb8_vec(&scratch.packed_rgb8_buf, pixel_count);
        crate::perf_trace::record("gpu_readback", readback_start.elapsed_ms_f64());
        self.return_scratch_buffers(scratch);
        out
    }

    pub(super) fn readback_into_and_return_scratch(
        &self,
        scratch: CheckedOutRgbScratch<'_>,
        pixel_count: usize,
        dst_rgb: &mut [u8],
    ) -> Result<()> {
        let readback_start = Stopwatch::start();
        let res = Self::read_packed_rgb8_into(&scratch.packed_rgb8_buf, pixel_count, dst_rgb);
        crate::perf_trace::record("gpu_readback", readback_start.elapsed_ms_f64());
        self.return_scratch_buffers(scratch);
        res
    }
}
