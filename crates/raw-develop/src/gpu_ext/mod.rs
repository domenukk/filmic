//! Extended `gpu-compute` WGSL compute pipeline — the single source of truth across `raw-develop`
//! and `filmic_engine` for pre-demosaic mosaic wavelet denoising (`denoise_mosaic.tmpl.wgsl`),
//! compact joint neural demosaic+denoise (`demosaic_neural.tmpl.wgsl`), 4-level wide-halo chroma
//! defringing (`ca_defringe.tmpl.wgsl`), and single-submission Bayer/X-Trans GPU burst tile-flow
//! correlation + same-color Catmull-Rom warp + Wiener HDR merge (`burst_align_merge.tmpl.wgsl`).

mod burst;
mod scratch;

use std::sync::{Arc, Mutex, PoisonError};

use gpu_compute::{CommandStream, ComputeDevice, ComputeKernel, KernelId, TypedBuffer};

use crate::{
    ca_defringe::{CaDefringeConfig, CaDefringeUniforms},
    demosaic_neural::{DemosaicNeuralConfig, NeuralDemosaicWeights},
    denoise_mosaic::MosaicDenoiseConfig,
    shaders::raw_develop_shaders,
};
use scratch::{
    ExtGpuScratch, MIN_DUMMY_LEN, Vec4F, bad_arg, ensure_storage, ensure_storage_vec,
    ensure_uniform, ensure_uniform_vec, finish_stream,
};

const NEURAL_FEAT_VEC4_PER_PIXEL: usize = 2;
const OPAQUE_ALPHA: f32 = 1.0;

/// Compiled extended `gpu-compute` WGSL compute pipeline for S79.3 RAW stages with internal
/// grow-on-demand reusable [`TypedBuffer`] scratch.
#[derive(Clone)]
pub struct RawDevelopGpuExtPipeline {
    device: Arc<dyn ComputeDevice>,
    denoise_mosaic: [Arc<dyn ComputeKernel>; 3],
    demosaic_neural: [Arc<dyn ComputeKernel>; 3],
    ca_defringe: [Arc<dyn ComputeKernel>; 4],
    burst: [Arc<dyn ComputeKernel>; 5],
    scratch: Arc<Mutex<ExtGpuScratch>>,
}

impl std::fmt::Debug for RawDevelopGpuExtPipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RawDevelopGpuExtPipeline")
            .finish_non_exhaustive()
    }
}

impl RawDevelopGpuExtPipeline {
    /// Compiles `denoise_mosaic`, `demosaic_neural`, `ca_defringe`, and `burst_align_merge`
    /// specializations on `device` via standard template compilation.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] if any shader specialization fails to compile.
    pub fn new(device: Arc<dyn ComputeDevice>) -> gpu_compute::Result<Self> {
        Self::with_kernel_compiler(device, |dev, id, template| {
            dev.compile_template(id, template)
        })
    }

    /// Compiles all extended RAW kernels on `device` through a caller-supplied compiler closure
    /// (allowing `filmic_engine` to serve build-time prebaked SPIR-V with zero runtime Naga cost).
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] if any shader specialization fails to compile.
    pub fn with_kernel_compiler<F>(
        device: Arc<dyn ComputeDevice>,
        mut compile: F,
    ) -> gpu_compute::Result<Self>
    where
        F: FnMut(
            &dyn ComputeDevice,
            KernelId,
            &wgsl_tmpl::Template,
        ) -> gpu_compute::Result<Arc<dyn ComputeKernel>>,
    {
        use raw_develop_shaders::{
            burst_align_merge as bam, ca_defringe as cad, demosaic_neural as dn,
            denoise_mosaic as dm,
        };
        let dev = device.as_ref();
        let denoise_mosaic = [
            compile(
                dev,
                KernelId::new("raw_denoise_mosaic_0"),
                &dm::Params { pass_mode: 0 }.template(),
            )?,
            compile(
                dev,
                KernelId::new("raw_denoise_mosaic_1"),
                &dm::Params { pass_mode: 1 }.template(),
            )?,
            compile(
                dev,
                KernelId::new("raw_denoise_mosaic_2"),
                &dm::Params { pass_mode: 2 }.template(),
            )?,
        ];
        let demosaic_neural = [
            compile(
                dev,
                KernelId::new("raw_demosaic_neural_0"),
                &dn::Params { pass_mode: 0 }.template(),
            )?,
            compile(
                dev,
                KernelId::new("raw_demosaic_neural_1"),
                &dn::Params { pass_mode: 1 }.template(),
            )?,
            compile(
                dev,
                KernelId::new("raw_demosaic_neural_2"),
                &dn::Params { pass_mode: 2 }.template(),
            )?,
        ];
        let ca_defringe = [
            compile(
                dev,
                KernelId::new("raw_ca_defringe_0"),
                &cad::Params { pass_mode: 0 }.template(),
            )?,
            compile(
                dev,
                KernelId::new("raw_ca_defringe_1"),
                &cad::Params { pass_mode: 1 }.template(),
            )?,
            compile(
                dev,
                KernelId::new("raw_ca_defringe_2"),
                &cad::Params { pass_mode: 2 }.template(),
            )?,
            compile(
                dev,
                KernelId::new("raw_ca_defringe_3"),
                &cad::Params { pass_mode: 3 }.template(),
            )?,
        ];
        let burst = [
            compile(
                dev,
                KernelId::new("raw_burst_0"),
                &bam::Params { pass_mode: 0 }.template(),
            )?,
            compile(
                dev,
                KernelId::new("raw_burst_1"),
                &bam::Params { pass_mode: 1 }.template(),
            )?,
            compile(
                dev,
                KernelId::new("raw_burst_2"),
                &bam::Params { pass_mode: 2 }.template(),
            )?,
            compile(
                dev,
                KernelId::new("raw_burst_3"),
                &bam::Params { pass_mode: 3 }.template(),
            )?,
            compile(
                dev,
                KernelId::new("raw_burst_4"),
                &bam::Params { pass_mode: 4 }.template(),
            )?,
        ];
        Ok(Self {
            device,
            denoise_mosaic,
            demosaic_neural,
            ca_defringe,
            burst,
            scratch: Arc::new(Mutex::new(ExtGpuScratch::default())),
        })
    }

    /// Underlying [`ComputeDevice`] handle.
    #[must_use]
    pub fn device(&self) -> &Arc<dyn ComputeDevice> {
        &self.device
    }

    /// Dispatches 3-pass pre-demosaic mosaic wavelet denoising (`denoise_mosaic.tmpl.wgsl`) using
    /// reusable GPU scratch buffers.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid dimensions, allocation, or dispatch failure.
    pub fn denoise_mosaic_f32(
        &self,
        cfa_f32: &[f32],
        width: u32,
        height: u32,
        cfg: &MosaicDenoiseConfig,
    ) -> gpu_compute::Result<Vec<f32>> {
        let (w, h) = (width as usize, height as usize);
        let count = w
            .checked_mul(h)
            .filter(|&n| n > 0 && cfa_f32.len() >= n)
            .ok_or_else(|| bad_arg("invalid denoise_mosaic input"))?;
        if !cfg.is_active() {
            return Ok(cfa_f32[..count].to_vec());
        }
        let (sb_w, sb_h) = cfg.superblock_dims(w, h);
        let sb_count = sb_w * sb_h;
        let sb_cols = u32::try_from(sb_w).map_err(|_| bad_arg("sb_w exceeds u32"))?;
        let sb_rows = u32::try_from(sb_h).map_err(|_| bad_arg("sb_h exceeds u32"))?;
        let n_scales = cfg.effective_scales();

        let mut scratch = self.scratch.lock().unwrap_or_else(PoisonError::into_inner);
        let cfa_in = ensure_storage(&mut scratch.cfa_in, &self.device, count)?;
        cfa_in.write(&cfa_f32[..count])?;
        let cfa_out = ensure_storage(&mut scratch.cfa_out, &self.device, count)?;
        let sb_orig = ensure_storage(&mut scratch.sb_orig, &self.device, sb_count)?;
        let sb_even = ensure_storage(&mut scratch.sb_even, &self.device, sb_count)?;
        let sb_odd = ensure_storage(&mut scratch.sb_odd, &self.device, sb_count)?;
        let sb_accum = ensure_storage(&mut scratch.sb_accum, &self.device, sb_count)?;
        let mut unis = Vec::with_capacity(n_scales);
        for s in 0..n_scales {
            let uni = cfg.to_gpu_uniforms(width, height, s);
            unis.push(ensure_uniform_vec(
                &mut scratch.denoise_unis,
                s,
                &self.device,
                &uni,
            )?);
        }
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        stream.dispatch(
            self.denoise_mosaic[0].as_ref(),
            self.denoise_mosaic[0].grid(sb_cols, sb_rows),
            &[
                &cfa_in, &cfa_out, &sb_orig, &sb_even, &sb_odd, &sb_accum, &unis[0],
            ],
        )?;
        for (s, ubo) in unis.iter().enumerate() {
            stream.barrier_compute()?;
            let (src, dst) = if s % 2 == 0 {
                (&sb_even, &sb_odd)
            } else {
                (&sb_odd, &sb_even)
            };
            stream.dispatch(
                self.denoise_mosaic[1].as_ref(),
                self.denoise_mosaic[1].grid(sb_cols, sb_rows),
                &[&cfa_in, &cfa_out, &sb_orig, src, dst, &sb_accum, ubo],
            )?;
        }
        stream.barrier_compute()?;
        let (final_sb, aux_sb) = if n_scales.is_multiple_of(2) {
            (&sb_even, &sb_odd)
        } else {
            (&sb_odd, &sb_even)
        };
        stream.dispatch(
            self.denoise_mosaic[2].as_ref(),
            self.denoise_mosaic[2].grid(width, height),
            &[
                &cfa_in, &cfa_out, &sb_orig, final_sb, aux_sb, &sb_accum, &unis[0],
            ],
        )?;
        finish_stream(stream)?;
        let mut out = vec![0.0_f32; count];
        cfa_out.read_into(&mut out)?;
        Ok(out)
    }

    /// Dispatches 3-pass compact joint neural demosaic+denoise (`demosaic_neural.tmpl.wgsl`)
    /// using reusable GPU scratch buffers.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid dimensions, allocation, or dispatch failure.
    pub fn demosaic_neural_f32(
        &self,
        cfa_f32: &[f32],
        cfg: &DemosaicNeuralConfig,
        weights: &NeuralDemosaicWeights,
    ) -> gpu_compute::Result<Vec<[f32; 3]>> {
        let count = (cfg.width as usize)
            .checked_mul(cfg.height as usize)
            .filter(|&n| n > 0 && cfa_f32.len() >= n)
            .ok_or_else(|| bad_arg("invalid demosaic_neural input"))?;
        let feat_len = count
            .checked_mul(NEURAL_FEAT_VEC4_PER_PIXEL)
            .ok_or_else(|| bad_arg("demosaic_neural feature buffer overflow"))?;
        let w_slice = weights.as_f32_slice();

        let mut scratch = self.scratch.lock().unwrap_or_else(PoisonError::into_inner);
        let cfa_in = ensure_storage(&mut scratch.cfa_in, &self.device, count)?;
        cfa_in.write(&cfa_f32[..count])?;
        let w_buf = ensure_storage(&mut scratch.neural_weights, &self.device, w_slice.len())?;
        w_buf.write(w_slice)?;
        let feat0 = ensure_storage(&mut scratch.neural_feat0, &self.device, feat_len)?;
        let feat1 = ensure_storage(&mut scratch.neural_feat1, &self.device, feat_len)?;
        let out_buf = ensure_storage(&mut scratch.rgba_out, &self.device, count)?;
        let ubo = ensure_uniform(
            &mut scratch.neural_uni,
            &self.device,
            &cfg.to_gpu_uniforms(),
        )?;

        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        for (pass, kernel) in self.demosaic_neural.iter().enumerate() {
            if pass > 0 {
                stream.barrier_compute()?;
            }
            stream.dispatch(
                kernel.as_ref(),
                kernel.grid(cfg.width, cfg.height),
                &[&cfa_in, &w_buf, &feat0, &feat1, &out_buf, &ubo],
            )?;
        }
        finish_stream(stream)?;
        out_buf
            .sub_view(0..count)?
            .with_slice(|s| s.iter().map(|&[r, g, b, _]| [r, g, b]).collect())
    }

    /// Dispatches 4-level wide-halo edge-aware chroma defringing (`ca_defringe.tmpl.wgsl`) using
    /// reusable GPU scratch buffers.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid dimensions, allocation, or dispatch failure.
    pub fn ca_defringe_rgb_f32(
        &self,
        rgb: &[[f32; 3]],
        width: u32,
        height: u32,
        cfg: &CaDefringeConfig,
    ) -> gpu_compute::Result<Vec<[f32; 3]>> {
        let (w, h) = (width as usize, height as usize);
        let count = w
            .checked_mul(h)
            .filter(|&n| n > 0 && rgb.len() >= n)
            .ok_or_else(|| bad_arg("invalid ca_defringe input"))?;
        if !cfg.is_active() {
            return Ok(rgb[..count].to_vec());
        }
        let levels = cfg.level_dimensions(w, h);
        if levels.is_empty() {
            return Ok(rgb[..count].to_vec());
        }

        let mut scratch = self.scratch.lock().unwrap_or_else(PoisonError::into_inner);
        let in_buf = ensure_storage(&mut scratch.rgba_in, &self.device, count)?;
        in_buf.sub_view(0..count)?.with_mut_slice(|dst| {
            for (d, &[r, g, b]) in dst.iter_mut().zip(&rgb[..count]) {
                *d = [r, g, b, OPAQUE_ALPHA];
            }
        })?;
        let out_buf = ensure_storage(&mut scratch.rgba_out, &self.device, count)?;
        let dummy = ensure_storage(&mut scratch.dummy_vec4, &self.device, MIN_DUMMY_LEN)?;

        let mut down_bufs = Vec::with_capacity(levels.len());
        let mut up_bufs = Vec::with_capacity(levels.len());
        for (i, &(lw, lh)) in levels.iter().enumerate() {
            down_bufs.push(ensure_storage_vec(
                &mut scratch.defringe_down,
                i,
                &self.device,
                lw * lh,
            )?);
            up_bufs.push(ensure_storage_vec(
                &mut scratch.defringe_up,
                i,
                &self.device,
                lw * lh,
            )?);
        }
        let passes = build_defringe_uniforms(&mut scratch, &self.device, cfg, (w, h), &levels)?;
        self.record_and_submit_defringe(&in_buf, &out_buf, &dummy, &down_bufs, &up_bufs, &passes)?;
        out_buf
            .sub_view(0..count)?
            .with_slice(|s| s.iter().map(|&[r, g, b, _]| [r, g, b]).collect())
    }

    fn record_and_submit_defringe(
        &self,
        in_buf: &TypedBuffer<Vec4F>,
        out_buf: &TypedBuffer<Vec4F>,
        dummy: &TypedBuffer<Vec4F>,
        down_bufs: &[TypedBuffer<Vec4F>],
        up_bufs: &[TypedBuffer<Vec4F>],
        passes: &[(u32, u32, TypedBuffer<CaDefringeUniforms>)],
    ) -> gpu_compute::Result<()> {
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let (w0, h0, ref u0) = passes[0];
        stream.dispatch(
            self.ca_defringe[0].as_ref(),
            self.ca_defringe[0].grid(w0, h0),
            &[in_buf, out_buf, dummy, dummy, &down_bufs[0], u0],
        )?;
        let mut p_idx = 1_usize;
        for lvl in 1..down_bufs.len() {
            stream.barrier_compute()?;
            let (dw, dh, ref ur) = passes[p_idx];
            p_idx += 1;
            stream.dispatch(
                self.ca_defringe[1].as_ref(),
                self.ca_defringe[1].grid(dw, dh),
                &[
                    in_buf,
                    out_buf,
                    &down_bufs[lvl - 1],
                    dummy,
                    &down_bufs[lvl],
                    ur,
                ],
            )?;
        }
        let top_idx = down_bufs.len() - 1;
        let mut prev_buf = &down_bufs[top_idx];
        for lvl in (0..top_idx).rev() {
            stream.barrier_compute()?;
            let (dw, dh, ref ua) = passes[p_idx];
            p_idx += 1;
            stream.dispatch(
                self.ca_defringe[2].as_ref(),
                self.ca_defringe[2].grid(dw, dh),
                &[
                    in_buf,
                    out_buf,
                    prev_buf,
                    &down_bufs[lvl],
                    &up_bufs[lvl],
                    ua,
                ],
            )?;
            prev_buf = &up_bufs[lvl];
        }
        stream.barrier_compute()?;
        let (fw, fh, ref uf) = passes[p_idx];
        stream.dispatch(
            self.ca_defringe[3].as_ref(),
            self.ca_defringe[3].grid(fw, fh),
            &[in_buf, out_buf, prev_buf, dummy, dummy, uf],
        )?;
        finish_stream(stream)
    }
}

fn build_defringe_uniforms(
    scratch: &mut ExtGpuScratch,
    device: &Arc<dyn ComputeDevice>,
    cfg: &CaDefringeConfig,
    full_dims: (usize, usize),
    levels: &[(usize, usize)],
) -> gpu_compute::Result<Vec<(u32, u32, TypedBuffer<CaDefringeUniforms>)>> {
    let mut passes = Vec::with_capacity(levels.len() * 2 + 1);
    let mut push_pass = |src: (usize, usize), dst: (usize, usize)| -> gpu_compute::Result<()> {
        let dw = u32::try_from(dst.0).map_err(|_| bad_arg("defringe dst_w exceeds u32"))?;
        let dh = u32::try_from(dst.1).map_err(|_| bad_arg("defringe dst_h exceeds u32"))?;
        let uni = cfg
            .pass_uniforms(src, dst, full_dims)
            .ok_or_else(|| bad_arg("invalid ca_defringe uniforms"))?;
        let ubo = ensure_uniform_vec(&mut scratch.defringe_unis, passes.len(), device, &uni)?;
        passes.push((dw, dh, ubo));
        Ok(())
    };
    push_pass(full_dims, levels[0])?;
    for lvl in 1..levels.len() {
        push_pass(levels[lvl - 1], levels[lvl])?;
    }
    for lvl in (0..levels.len() - 1).rev() {
        push_pass(levels[lvl + 1], levels[lvl])?;
    }
    push_pass(levels[0], full_dims)?;
    Ok(passes)
}
