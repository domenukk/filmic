//! Thin [`super::FilmicComputePipeline`] forwarding shell over [`raw_develop::RawDevelopGpuExtPipeline`]
//! (the single source of truth for `denoise_mosaic`, `demosaic_neural`, `ca_defringe`, and
//! `burst_align_merge` GPU compute execution), serving prebaked SPIR-V via
//! [`crate::shaders::compile_prebaked_or_template`] and caching the compiled pipeline per device in
//! [`super::FilmicComputePipeline::raw_ext_pipeline`].

use std::sync::{Arc, PoisonError};

use dng_io::{RawCfaLayout, XTransCfaPattern};
use gpu_compute::{CommandStream, Result, TypedBuffer};
use raw_develop::{
    AutoCaUniforms, CaDefringeConfig, CfaLumaPyramid, DemosaicNeuralConfig, LateralCaPolynomial,
    LinearBurstFrame, MergedLinearBurst, MosaicDenoiseConfig, NeuralDemosaicWeights,
    PlanarHomography, RawDevelopGpuExtPipeline, TileFlowField,
};

use super::FilmicComputePipeline;
use crate::shaders::compile_prebaked_or_template;

impl FilmicComputePipeline {
    fn raw_ext_pipeline(&self) -> Result<&RawDevelopGpuExtPipeline> {
        if let Some(ext) = self.raw_ext_pipeline.get() {
            return Ok(ext);
        }
        let _guard = self
            .raw_ext_compile_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(ext) = self.raw_ext_pipeline.get() {
            return Ok(ext);
        }
        let compiled = RawDevelopGpuExtPipeline::with_kernel_compiler(
            Arc::clone(&self.device),
            compile_prebaked_or_template,
        )?;
        Ok(self.raw_ext_pipeline.get_or_init(|| compiled))
    }

    /// Dispatches 3-pass pre-demosaic Poisson-Gaussian edge-avoiding à-trous mosaic wavelet
    /// denoising (`denoise_mosaic.tmpl.wgsl`) for `2×2` Bayer or `6×6` Fujifilm X-Trans mosaics.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid dimensions, compilation, or dispatch error.
    pub fn denoise_mosaic_f32(
        &self,
        cfa_f32: &[f32],
        width: u32,
        height: u32,
        cfg: &MosaicDenoiseConfig,
    ) -> Result<Vec<f32>> {
        self.raw_ext_pipeline()?
            .denoise_mosaic_f32(cfa_f32, width, height, cfg)
    }

    /// Dispatches 3-pass compact clean-room perceptual residual KPN joint demosaic+denoise
    /// (`demosaic_neural.tmpl.wgsl`) for `2×2` Bayer or `6×6` Fujifilm X-Trans mosaics,
    /// automatically partitioning high-megapixel frames into `6`-row CFA-phase-aligned strips with
    /// overlap halos whenever intermediate feature buffers exceed `max_storage_buffer_binding_size`.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid dimensions, compilation, or dispatch error.
    pub fn demosaic_neural_f32(
        &self,
        cfa_f32: &[f32],
        cfg: &DemosaicNeuralConfig,
        weights: &NeuralDemosaicWeights,
    ) -> Result<Vec<[f32; 3]>> {
        const NEURAL_FEAT_BYTES_PER_PIXEL: u64 = 32;
        const STRIP_CFA_ALIGN_ROWS: usize = 6;
        const STRIP_HALO_ROWS: usize = 12;

        let ext = self.raw_ext_pipeline()?;
        let width = cfg.width as usize;
        let height = cfg.height as usize;
        let total_px = width.saturating_mul(height);
        let feat_bytes = (total_px as u64).saturating_mul(NEURAL_FEAT_BYTES_PER_PIXEL);
        let max_binding = self.effective_max_storage_binding_bytes();
        if total_px == 0 || feat_bytes <= max_binding || width == 0 || cfa_f32.len() < total_px {
            return ext.demosaic_neural_f32(cfa_f32, cfg, weights);
        }

        let bytes_per_row = (width as u64).saturating_mul(NEURAL_FEAT_BYTES_PER_PIXEL);
        let max_padded_rows =
            usize::try_from((max_binding / bytes_per_row.max(1)).max(1)).unwrap_or(height);
        let core_budget = max_padded_rows.saturating_sub(2 * STRIP_HALO_ROWS);
        let strip_core_rows = ((core_budget / STRIP_CFA_ALIGN_ROWS) * STRIP_CFA_ALIGN_ROWS)
            .max(STRIP_CFA_ALIGN_ROWS)
            .min(height);

        let mut out = Vec::with_capacity(total_px);
        let mut y0 = 0_usize;
        while y0 < height {
            let core_h = (height - y0).min(strip_core_rows);
            let pad_y0 =
                (y0.saturating_sub(STRIP_HALO_ROWS) / STRIP_CFA_ALIGN_ROWS) * STRIP_CFA_ALIGN_ROWS;
            let pad_y1 = (y0 + core_h + STRIP_HALO_ROWS).min(height);
            let pad_h = pad_y1 - pad_y0;
            let pad_h_u32 =
                u32::try_from(pad_h).map_err(|e| gpu_compute::DeviceError::Backend {
                    message: format!("neural strip height overflow: {e}"),
                })?;
            let mut strip_cfg = *cfg;
            strip_cfg.height = pad_h_u32;
            let cfa_slice = &cfa_f32[pad_y0 * width..pad_y1 * width];
            let strip_rgb = ext.demosaic_neural_f32(cfa_slice, &strip_cfg, weights)?;
            let keep_off = (y0 - pad_y0) * width;
            out.extend_from_slice(&strip_rgb[keep_off..keep_off + core_h * width]);
            y0 += core_h;
        }
        Ok(out)
    }

    /// Dispatches 4-level wide-halo edge-aware chroma defringing (`ca_defringe.tmpl.wgsl`) on a
    /// scene-linear `[f32; 3]` RGB image.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid dimensions, compilation, or dispatch error.
    pub fn ca_defringe_rgb_f32(
        &self,
        rgb: &[[f32; 3]],
        width: u32,
        height: u32,
        cfg: &CaDefringeConfig,
    ) -> Result<Vec<[f32; 3]>> {
        self.raw_ext_pipeline()?
            .ca_defringe_rgb_f32(rgb, width, height, cfg)
    }

    /// Dispatches dense subpixel tile optical flow correlation on GPU (`burst_align_merge`
    /// `PASS_MODE = 0`).
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on compilation, upload, or dispatch error.
    pub fn refine_burst_tile_flow_gpu(
        &self,
        ref_pyr: &CfaLumaPyramid,
        tgt_pyr: &CfaLumaPyramid,
        global_h: &PlanarHomography,
        cfa: RawCfaLayout,
    ) -> Result<TileFlowField> {
        self.raw_ext_pipeline()?
            .refine_tile_flow_gpu(ref_pyr, tgt_pyr, global_h, cfa)
    }

    /// Applies pre-demosaic `6×6` Fujifilm X-Trans lateral CA correction (`auto_ca.tmpl.wgsl`
    /// X-Trans Moving Least Squares mode) on GPU, matching `apply_xtrans_auto_ca_cfa_f32_simd` 1:1.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid dimensions, compilation, or dispatch error.
    pub fn apply_xtrans_auto_ca_f32(
        &self,
        cfa_f32: &[f32],
        width: u32,
        height: u32,
        cfa: XTransCfaPattern,
        poly: LateralCaPolynomial,
    ) -> Result<Vec<f32>> {
        let count = Self::validate_cfa_input_len(cfa_f32, width, height)?;
        if poly == LateralCaPolynomial::IDENTITY {
            return Ok(cfa_f32[..count].to_vec());
        }
        let kernel = self.kernels.auto_ca.kernel()?;
        let in_buf = TypedBuffer::<f32>::storage_from(&self.device, &cfa_f32[..count])?;
        let out_buf = TypedBuffer::<f32>::storage(&self.device, count)?;
        let ubo = TypedBuffer::<AutoCaUniforms>::uniform_from(
            &self.device,
            &[poly.to_xtrans_gpu_uniforms(width, height, cfa)],
        )?;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        stream.dispatch(
            kernel.as_ref(),
            kernel.grid(width, height),
            &[&in_buf, &out_buf, &ubo],
        )?;
        self.submit_stream_sync(&mut stream)?;
        drop((stream, ubo, in_buf));
        let mut out = vec![0.0_f32; count];
        out_buf.read_into(&mut out)?;
        Ok(out)
    }

    /// Executes full single-submission GPU multi-frame Bayer (`2×2`) or Fujifilm X-Trans (`6×6`)
    /// burst alignment (coarse homography + GPU `PASS_MODE = 0` dense tile flow), same-color
    /// Catmull-Rom CFA warp, Wiener ghost-rejected + HDR accumulation, and normalization.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid dimensions, compilation, or dispatch error.
    pub fn merge_cfa_burst_gpu(
        &self,
        frames: &[LinearBurstFrame<'_>],
        width: u32,
        height: u32,
        cfa: RawCfaLayout,
    ) -> Result<MergedLinearBurst> {
        self.raw_ext_pipeline()?
            .merge_cfa_burst_gpu(frames, width, height, cfa)
    }
}
