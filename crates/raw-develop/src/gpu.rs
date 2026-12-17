//! Cross-platform `gpu-compute` WGSL pipeline compiling and executing all five RAW development
//! stages (`bayer_prepare_and_hlrecon`, `auto_ca`, `demosaic_rcd`, `denoise_vst_atrous`, and
//! `capture_deconv_rl`) on Vulkan, Metal, DX12, and WebGPU.

use std::sync::Arc;

use dng_io::{BayerCfa, PackedDngGainMap};
use gpu_compute::{CommandStream, ComputeDevice, ComputeKernel, KernelId, TypedBuffer};

use crate::{
    auto_ca::{AutoCaUniforms, LateralCaPolynomial},
    constants::CAPTURE_DECONV_RL_ITERATIONS,
    deconv_rl::{CaptureDeconvConfig, CaptureDeconvUniforms},
    demosaic_rcd::{DemosaicRcdConfig, DemosaicRcdUniforms},
    demosaic_xtrans::{DemosaicXTransConfig, DemosaicXTransUniforms},
    denoise_vst::{WaveletDenoiseConfig, WaveletDenoiseUniforms},
    hlrecon_pyramid::{HlreconMode, HlreconPyramidConfig, HlreconPyramidUniforms},
    prepare_hlrecon::{BayerPrepareHlreconConfig, BayerPrepareHlreconUniforms},
    shaders::raw_develop_shaders,
};

type RgbaPixel = [f32; 4];
/// Packed smooth VST pixel (`Y0` 24-bit float + `U0`/`V0` 20-bit floats in `vec2<u32>`, 8 B/px).
type PackedVstPixel = [u32; 2];

/// Transient GPU buffers held alive until a recorded `hlrecon_pyramid` [`CommandStream`] finishes.
pub struct HlreconPyramidScratch {
    _dummy_cfa: TypedBuffer<f32>,
    _dummy_pyr: TypedBuffer<RgbaPixel>,
    _lvl_bufs: Vec<TypedBuffer<RgbaPixel>>,
    _assembled_keep: Vec<TypedBuffer<RgbaPixel>>,
    _ubo_keep: Vec<TypedBuffer<HlreconPyramidUniforms>>,
}

impl std::fmt::Debug for HlreconPyramidScratch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HlreconPyramidScratch")
            .finish_non_exhaustive()
    }
}

const VST_FLAGS_LANE: usize = 3;
const VST_FLAG_FIRST_SCALE: u32 = 1 << 1;
const VST_FLAG_FINAL_SCALE: u32 = 1 << 2;

fn pack_u16_rows(samples: &[u16], width: usize, height: usize) -> Vec<u32> {
    let stride = width.div_ceil(2);
    let mut out = vec![0_u32; stride * height];
    for y in 0..height {
        let src = &samples[y * width..(y + 1) * width];
        let dst = &mut out[y * stride..(y + 1) * stride];
        let (pairs, rem) = src.as_chunks::<2>();
        for (slot, &[lo, hi]) in dst.iter_mut().zip(pairs) {
            *slot = u32::from(lo) | (u32::from(hi) << 16);
        }
        if let Some(&last) = rem.first() {
            dst[pairs.len()] = u32::from(last);
        }
    }
    out
}

fn rgb_to_rgba(rgb: &[[f32; 3]]) -> Vec<RgbaPixel> {
    rgb.iter().map(|&[r, g, b]| [r, g, b, 1.0]).collect()
}

fn rgba_to_rgb(rgba: &[RgbaPixel]) -> Vec<[f32; 3]> {
    rgba.iter().map(|&[r, g, b, _]| [r, g, b]).collect()
}

/// Compiled `gpu-compute` WGSL compute pipeline for Bayer RAW development.
#[derive(Clone)]
pub struct RawDevelopGpuPipeline {
    device: Arc<dyn ComputeDevice>,
    prep: [[Arc<dyn ComputeKernel>; 2]; 3],
    auto_ca: Arc<dyn ComputeKernel>,
    rcd: Arc<dyn ComputeKernel>,
    rcd_dual: Arc<dyn ComputeKernel>,
    xtrans: Arc<dyn ComputeKernel>,
    hlrecon_pyr: [Arc<dyn ComputeKernel>; 4],
    vst: [Arc<dyn ComputeKernel>; 2],
    deconv: [Arc<dyn ComputeKernel>; 3],
}

impl std::fmt::Debug for RawDevelopGpuPipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RawDevelopGpuPipeline")
            .finish_non_exhaustive()
    }
}

impl RawDevelopGpuPipeline {
    /// Compiles all five RAW development WGSL shader stages on `device`.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] if any shader specialization fails to compile.
    pub fn new(device: Arc<dyn ComputeDevice>) -> gpu_compute::Result<Self> {
        use raw_develop_shaders::{
            auto_ca, bayer_prepare_and_hlrecon as bph, capture_deconv_rl as rl, demosaic_rcd,
            demosaic_xtrans, denoise_vst_atrous as vst, hlrecon_pyramid as hpyr,
        };
        let cp = |id: KernelId, stage: i32, gm: bool| {
            device.compile_template(
                id,
                &bph::Params {
                    pass_stage: stage,
                    gain_map_enabled: gm,
                }
                .template(),
            )
        };
        let prep = [
            [
                cp(KernelId::new("raw_prep_0"), 0, false)?,
                cp(KernelId::new("raw_prep_0_gm"), 0, true)?,
            ],
            [
                cp(KernelId::new("raw_prep_1"), 1, false)?,
                cp(KernelId::new("raw_prep_1_gm"), 1, true)?,
            ],
            [
                cp(KernelId::new("raw_prep_2"), 2, false)?,
                cp(KernelId::new("raw_prep_2_gm"), 2, true)?,
            ],
        ];
        let auto_ca_k = device
            .compile_template(KernelId::new("raw_auto_ca"), &auto_ca::Params {}.template())?;
        let rcd = device.compile_template(
            KernelId::new("raw_rcd"),
            &demosaic_rcd::Params { dual_lmmse: false }.template(),
        )?;
        let rcd_dual = device.compile_template(
            KernelId::new("raw_rcd_dual"),
            &demosaic_rcd::Params { dual_lmmse: true }.template(),
        )?;
        let xtrans = device.compile_template(
            KernelId::new("raw_demosaic_xtrans"),
            &demosaic_xtrans::Params {}.template(),
        )?;
        let chp = |id: KernelId, pass_mode: i32| {
            device.compile_template(id, &hpyr::Params { pass_mode }.template())
        };
        let hlrecon_pyr = [
            chp(KernelId::new("raw_hlpyr_0"), 0)?,
            chp(KernelId::new("raw_hlpyr_1"), 1)?,
            chp(KernelId::new("raw_hlpyr_2"), 2)?,
            chp(KernelId::new("raw_hlpyr_3"), 3)?,
        ];
        let vst_k = [
            device.compile_template(
                KernelId::new("raw_vst_0"),
                &vst::Params { pass_mode: 0 }.template(),
            )?,
            device.compile_template(
                KernelId::new("raw_vst_1"),
                &vst::Params { pass_mode: 1 }.template(),
            )?,
        ];
        let deconv = [
            device.compile_template(
                KernelId::new("raw_rl_0"),
                &rl::Params { pass_stage: 0 }.template(),
            )?,
            device.compile_template(
                KernelId::new("raw_rl_1"),
                &rl::Params { pass_stage: 1 }.template(),
            )?,
            device.compile_template(
                KernelId::new("raw_rl_2"),
                &rl::Params { pass_stage: 2 }.template(),
            )?,
        ];
        Ok(Self {
            device,
            prep,
            auto_ca: auto_ca_k,
            rcd,
            rcd_dual,
            xtrans,
            hlrecon_pyr,
            vst: vst_k,
            deconv,
        })
    }

    /// Underlying [`ComputeDevice`] handle.
    #[must_use]
    pub fn device(&self) -> &Arc<dyn ComputeDevice> {
        &self.device
    }

    /// Dispatches 3-pass `bayer_prepare_and_hlrecon` on a 16-bit Bayer CFA buffer.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] if configuration, buffer allocation, or dispatch fails.
    pub fn prepare_and_hlrecon_bayer(
        &self,
        cfg: &BayerPrepareHlreconConfig<'_>,
        samples: &[u16],
    ) -> gpu_compute::Result<Vec<f32>> {
        let count = cfg
            .width
            .checked_mul(cfg.height)
            .filter(|&n| n > 0 && samples.len() >= n)
            .ok_or_else(|| bad_arg("invalid Bayer buffer size"))?;
        let (uni, packed_gm) = cfg
            .to_gpu_uniforms_and_gain_map()
            .ok_or_else(|| bad_arg("incompatible GainMap/dims"))?;
        let packed_u16 = pack_u16_rows(&samples[..count], cfg.width, cfg.height);
        let in_buf = TypedBuffer::<u32>::storage_from(&self.device, &packed_u16)?;
        let prep_buf = TypedBuffer::<f32>::storage(&self.device, count)?;
        let mask_len = ((uni.dims_and_cfa[2] as usize) * (uni.mask_and_flags[0] as usize)).max(1);
        let mask_buf = TypedBuffer::<u32>::storage_from(&self.device, &vec![0_u32; mask_len])?;
        let stats_buf = TypedBuffer::<i32>::storage_from(&self.device, &[0_i32; 6])?;
        let out_buf = TypedBuffer::<f32>::storage(&self.device, count)?;
        let uni_buf =
            TypedBuffer::<BayerPrepareHlreconUniforms>::uniform_from(&self.device, &[uni])?;
        let gm_idx = usize::from(packed_gm.is_some());
        let gm_slice = packed_gm
            .as_ref()
            .map_or(&[1.0_f32][..], |g| g.planes.as_slice());
        let gm_buf = TypedBuffer::<f32>::storage_from(&self.device, gm_slice)?;
        let (w, h, mw, mh) = (
            uni.dims_and_cfa[0],
            uni.dims_and_cfa[1],
            uni.dims_and_cfa[2],
            uni.mask_and_flags[0],
        );
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        stream.dispatch(
            self.prep[0][gm_idx].as_ref(),
            self.prep[0][gm_idx].grid(w, h),
            &[
                &in_buf, &prep_buf, &mask_buf, &stats_buf, &out_buf, &uni_buf, &gm_buf,
            ],
        )?;
        finish_stream(stream)?;
        if !cfg.highlight_recon {
            return prep_buf.with_slice(|s| s[..count].to_vec());
        }
        let (any_clipped, wide) = mask_buf.with_slice(|m| {
            let any = m.iter().any(|&v| v != 0);
            let is_wide = any
                && crate::hlrecon_pyramid::mask_u32_has_wide_clipped_cluster(
                    m,
                    (mw as usize, mh as usize),
                );
            (any, is_wide)
        })?;
        if !any_clipped {
            return prep_buf.with_slice(|s| s[..count].to_vec());
        }
        if wide {
            let pyr_cfg =
                HlreconPyramidConfig::bayer(cfg.width, cfg.height, cfg.cfa, cfg.wb_gains_rgb);
            let mut pyr_stream = CommandStream::recording(Arc::clone(&self.device))?;
            let scratch = Self::record_hlrecon_pyramid_passes(
                &self.device,
                &self.hlrecon_pyr,
                &mut pyr_stream,
                &pyr_cfg,
                (&prep_buf, &out_buf, &gm_buf),
                packed_gm.as_ref(),
                0,
            )?;
            finish_stream(pyr_stream)?;
            drop(scratch);
            return out_buf.with_slice(|s| s[..count].to_vec());
        }
        let mut opp_stream = CommandStream::recording(Arc::clone(&self.device))?;
        opp_stream.dispatch(
            self.prep[1][gm_idx].as_ref(),
            self.prep[1][gm_idx].grid(mw, mh),
            &[
                &in_buf, &prep_buf, &mask_buf, &stats_buf, &out_buf, &uni_buf, &gm_buf,
            ],
        )?;
        opp_stream.barrier_compute()?;
        opp_stream.dispatch(
            self.prep[2][gm_idx].as_ref(),
            self.prep[2][gm_idx].grid(w, h),
            &[
                &in_buf, &prep_buf, &mask_buf, &stats_buf, &out_buf, &uni_buf, &gm_buf,
            ],
        )?;
        finish_stream(opp_stream)?;
        out_buf.with_slice(|s| s[..count].to_vec())
    }

    /// Dispatches `auto_ca` radial lateral CA correction on a linear `f32` Bayer CFA buffer.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid dimensions or dispatch failure.
    pub fn apply_auto_ca(
        &self,
        cfa_f32: &[f32],
        width: u32,
        height: u32,
        cfa: BayerCfa,
        poly: LateralCaPolynomial,
    ) -> gpu_compute::Result<Vec<f32>> {
        let count = (width as usize)
            .checked_mul(height as usize)
            .filter(|&n| n > 0 && cfa_f32.len() >= n)
            .ok_or_else(|| bad_arg("invalid auto_ca dimensions"))?;
        let in_buf = TypedBuffer::<f32>::storage_from(&self.device, &cfa_f32[..count])?;
        let out_buf = TypedBuffer::<f32>::storage(&self.device, count)?;
        let uni = TypedBuffer::<AutoCaUniforms>::uniform_from(
            &self.device,
            &[poly.to_gpu_uniforms(width, height, cfa)],
        )?;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        stream.dispatch(
            self.auto_ca.as_ref(),
            self.auto_ca.grid(width, height),
            &[&in_buf, &out_buf, &uni],
        )?;
        finish_stream(stream)?;
        out_buf.with_slice(|s| s[..count].to_vec())
    }

    /// Dispatches single-pass Ratio Corrected Demosaicing (`RCD` or `RCD + Dual LMMSE`).
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid input or dispatch failure.
    pub fn demosaic_rcd(
        &self,
        cfa_f32: &[f32],
        cfg: &DemosaicRcdConfig,
    ) -> gpu_compute::Result<Vec<[f32; 3]>> {
        let count = (cfg.width as usize)
            .checked_mul(cfg.height as usize)
            .filter(|&n| n > 0 && cfa_f32.len() >= n)
            .ok_or_else(|| bad_arg("invalid RCD input"))?;
        let in_buf = TypedBuffer::<f32>::storage_from(&self.device, &cfa_f32[..count])?;
        let out_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, count)?;
        let uni = TypedBuffer::<DemosaicRcdUniforms>::uniform_from(
            &self.device,
            &[cfg.to_gpu_uniforms()],
        )?;
        let k = if cfg.dual_lmmse {
            &self.rcd_dual
        } else {
            &self.rcd
        };
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        stream.dispatch(
            k.as_ref(),
            k.grid(cfg.width, cfg.height),
            &[&in_buf, &out_buf, &uni],
        )?;
        finish_stream(stream)?;
        out_buf.with_slice(|s| rgba_to_rgb(&s[..count]))
    }

    /// Dispatches single-pass Fujifilm X-Trans `6×6` CFA directional demosaicing
    /// (`demosaic_xtrans.tmpl.wgsl`) matching [`crate::cpu_xtrans_demosaic_f32`] 1:1.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid input or dispatch failure.
    pub fn demosaic_xtrans(
        &self,
        cfa_f32: &[f32],
        cfg: &DemosaicXTransConfig,
    ) -> gpu_compute::Result<Vec<[f32; 3]>> {
        let count = (cfg.width as usize)
            .checked_mul(cfg.height as usize)
            .filter(|&n| n > 0 && cfa_f32.len() >= n)
            .ok_or_else(|| bad_arg("invalid X-Trans input"))?;
        let in_buf = TypedBuffer::<f32>::storage_from(&self.device, &cfa_f32[..count])?;
        let out_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, count)?;
        let uni = TypedBuffer::<DemosaicXTransUniforms>::uniform_from(
            &self.device,
            &[cfg.to_gpu_uniforms()],
        )?;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        stream.dispatch(
            self.xtrans.as_ref(),
            self.xtrans.grid(cfg.width, cfg.height),
            &[&in_buf, &out_buf, &uni],
        )?;
        finish_stream(stream)?;
        out_buf.with_slice(|s| rgba_to_rgb(&s[..count]))
    }

    /// Dispatches Generalized Anscombe VST + 3/5-scale `Y0U0V0` à-trous wavelet denoising +
    /// unbiased `Mäkitalo`-Foi inverse VST on a linear RGB buffer.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid dimensions or dispatch failure.
    pub fn denoise_vst_atrous(
        &self,
        rgb: &[[f32; 3]],
        width: u32,
        height: u32,
        cfg: &WaveletDenoiseConfig,
    ) -> gpu_compute::Result<Vec<[f32; 3]>> {
        let count = (width as usize)
            .checked_mul(height as usize)
            .filter(|&n| n > 0 && rgb.len() >= n)
            .ok_or_else(|| bad_arg("invalid VST input"))?;
        if !cfg.is_active() {
            return Ok(rgb[..count].to_vec());
        }
        let in_buf =
            TypedBuffer::<RgbaPixel>::storage_from(&self.device, &rgb_to_rgba(&rgb[..count]))?;
        let buf_even = TypedBuffer::<PackedVstPixel>::storage(&self.device, count)?;
        let buf_odd = TypedBuffer::<PackedVstPixel>::storage(&self.device, count)?;
        let accum = TypedBuffer::<RgbaPixel>::storage(&self.device, count)?;
        let out_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, count)?;
        let n_scales = cfg.scale_mode.num_scales().max(1);
        let mut unis = Vec::with_capacity(n_scales);
        for s in 0..n_scales {
            let mut u = cfg.to_gpu_uniforms(width, height, s, None);
            if s == 0 {
                u.dims_step_flags[VST_FLAGS_LANE] |= VST_FLAG_FIRST_SCALE;
            }
            if s + 1 == n_scales {
                u.dims_step_flags[VST_FLAGS_LANE] |= VST_FLAG_FINAL_SCALE;
            }
            unis.push(TypedBuffer::<WaveletDenoiseUniforms>::uniform_from(
                &self.device,
                &[u],
            )?);
        }
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        stream.dispatch(
            self.vst[0].as_ref(),
            self.vst[0].grid(width, height),
            &[&in_buf, &buf_even, &buf_odd, &accum, &out_buf, &unis[0]],
        )?;
        for (s, u) in unis.iter().enumerate() {
            stream.barrier_compute()?;
            let (cur_in, cur_out) = if s % 2 == 0 {
                (&buf_even, &buf_odd)
            } else {
                (&buf_odd, &buf_even)
            };
            stream.dispatch(
                self.vst[1].as_ref(),
                self.vst[1].grid(width, height),
                &[&in_buf, cur_in, cur_out, &accum, &out_buf, u],
            )?;
        }
        finish_stream(stream)?;
        out_buf.with_slice(|s| rgba_to_rgb(&s[..count]))
    }

    /// Dispatches 4-iteration clip-safe `mCoV` noise-gated Richardson-Lucy capture deconvolution.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] on invalid input or dispatch failure.
    pub fn capture_deconv_rl(
        &self,
        rgb: &[[f32; 3]],
        width: u32,
        height: u32,
        cfg: &CaptureDeconvConfig,
    ) -> gpu_compute::Result<Vec<[f32; 3]>> {
        let count = (width as usize)
            .checked_mul(height as usize)
            .filter(|&n| n > 0 && rgb.len() >= n)
            .ok_or_else(|| bad_arg("invalid RL input"))?;
        if !cfg.is_active() {
            return Ok(rgb[..count].to_vec());
        }
        let in_buf =
            TypedBuffer::<RgbaPixel>::storage_from(&self.device, &rgb_to_rgba(&rgb[..count]))?;
        let y_obs = TypedBuffer::<f32>::storage(&self.device, count)?;
        let mask = TypedBuffer::<f32>::storage(&self.device, count)?;
        let y_a = TypedBuffer::<f32>::storage(&self.device, count)?;
        let y_b = TypedBuffer::<f32>::storage(&self.device, count)?;
        let out_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, count)?;
        let uni = TypedBuffer::<CaptureDeconvUniforms>::uniform_from(
            &self.device,
            &[cfg.to_gpu_uniforms(width, height, None)],
        )?;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        stream.dispatch(
            self.deconv[0].as_ref(),
            self.deconv[0].grid(width, height),
            &[&in_buf, &y_obs, &mask, &y_a, &y_b, &out_buf, &uni],
        )?;
        for iter in 0..CAPTURE_DECONV_RL_ITERATIONS {
            stream.barrier_compute()?;
            let (ys, yd) = if iter % 2 == 0 {
                (&y_a, &y_b)
            } else {
                (&y_b, &y_a)
            };
            stream.dispatch(
                self.deconv[1].as_ref(),
                self.deconv[1].grid(width, height),
                &[&in_buf, &y_obs, &mask, ys, yd, &out_buf, &uni],
            )?;
        }
        stream.barrier_compute()?;
        let (yf, ys) = if CAPTURE_DECONV_RL_ITERATIONS.is_multiple_of(2) {
            (&y_a, &y_b)
        } else {
            (&y_b, &y_a)
        };
        stream.dispatch(
            self.deconv[2].as_ref(),
            self.deconv[2].grid(width, height),
            &[&in_buf, &y_obs, &mask, yf, ys, &out_buf, &uni],
        )?;
        finish_stream(stream)?;
        out_buf.with_slice(|s| rgba_to_rgb(&s[..count]))
    }

    /// Single Source of Truth recorder for the 4-pass `hlrecon_pyramid` compute shader
    /// (`gather -> reduce -> assemble -> apply`, or single-pass local opposed when
    /// `cfg.hlrecon.mode == HlreconMode::OpposedOnly`) directly on GPU-resident `cfa_in`,
    /// `cfa_out`, and `gain_buf` storage buffers with zero intermediate CPU readbacks.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] if dimensions are invalid or allocation/recording fails.
    pub fn record_hlrecon_pyramid_passes(
        device: &Arc<dyn ComputeDevice>,
        kernels: &[Arc<dyn ComputeKernel>; 4],
        stream: &mut CommandStream,
        cfg: &HlreconPyramidConfig,
        (cfa_in, cfa_out, gain_buf): (&TypedBuffer<f32>, &TypedBuffer<f32>, &TypedBuffer<f32>),
        packed_gm: Option<&PackedDngGainMap>,
        strip_y_offset: u32,
    ) -> gpu_compute::Result<HlreconPyramidScratch> {
        let dummy_cfa = TypedBuffer::<f32>::storage(device, 1)?;
        let dummy_pyr = TypedBuffer::<RgbaPixel>::storage_from(device, &[[0.0_f32; 4]])?;
        let ctx = HlpyrStepCtx {
            device,
            cfg,
            packed_gm,
            strip_y_offset,
            dummy_cfa: &dummy_cfa,
            dummy_pyr: &dummy_pyr,
            gain_buf,
        };
        if cfg.hlrecon.mode == HlreconMode::OpposedOnly {
            let (fw, fh, uf) = ctx.ubo((1, 1), (cfg.width, cfg.height))?;
            stream.dispatch(
                kernels[3].as_ref(),
                kernels[3].grid(fw, fh),
                &[
                    cfa_in, cfa_out, &dummy_pyr, &dummy_pyr, &dummy_pyr, &uf, gain_buf,
                ],
            )?;
            return Ok(HlreconPyramidScratch {
                _dummy_cfa: dummy_cfa,
                _dummy_pyr: dummy_pyr,
                _lvl_bufs: Vec::new(),
                _assembled_keep: Vec::new(),
                _ubo_keep: vec![uf],
            });
        }
        let levels = cfg.level_dimensions();
        if levels.is_empty() {
            return Err(bad_arg("empty hlrecon_pyramid level list"));
        }
        let mut lvl_bufs = Vec::with_capacity(levels.len());
        for &(lw, lh) in &levels {
            lvl_bufs.push(TypedBuffer::<RgbaPixel>::storage(device, lw * lh)?);
        }
        let mut ubo_keep = Vec::with_capacity(levels.len() * 2);
        let (l0_w, l0_h, u0) = ctx.ubo((cfg.width, cfg.height), levels[0])?;
        stream.dispatch(
            kernels[0].as_ref(),
            kernels[0].grid(l0_w, l0_h),
            &[
                cfa_in,
                &dummy_cfa,
                &dummy_pyr,
                &dummy_pyr,
                &lvl_bufs[0],
                &u0,
                gain_buf,
            ],
        )?;
        ubo_keep.push(u0);
        let assembled_keep = record_hlpyr_reduce_and_assemble(
            &ctx,
            kernels,
            stream,
            &levels,
            &mut lvl_bufs,
            &mut ubo_keep,
        )?;
        stream.barrier_compute()?;
        let final_l0 = assembled_keep.last().ok_or_else(|| bad_arg("missing L0"))?;
        let (fw, fh, uf) = ctx.ubo(levels[0], (cfg.width, cfg.height))?;
        stream.dispatch(
            kernels[3].as_ref(),
            kernels[3].grid(fw, fh),
            &[
                cfa_in, cfa_out, final_l0, &dummy_pyr, &dummy_pyr, &uf, gain_buf,
            ],
        )?;
        ubo_keep.push(uf);
        Ok(HlreconPyramidScratch {
            _dummy_cfa: dummy_cfa,
            _dummy_pyr: dummy_pyr,
            _lvl_bufs: lvl_bufs,
            _assembled_keep: assembled_keep,
            _ubo_keep: ubo_keep,
        })
    }

    /// Dispatches the 4-mode multi-octave (`L0..L8`) `hlrecon_pyramid` compute shader on a
    /// white-balanced `2×2` Bayer or `3×3` Fujifilm X-Trans `f32` CFA mosaic (`0-ULP` early-out
    /// when `mode == Off` or no photosite exceeds highlight onset).
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] if configuration, buffer allocation, or dispatch fails.
    pub fn reconstruct_highlights_pyramid(
        &self,
        cfg: &HlreconPyramidConfig,
        cfa_f32: &[f32],
    ) -> gpu_compute::Result<Vec<f32>> {
        self.reconstruct_highlights_pyramid_with_gain_map(cfg, cfa_f32, None, 0)
    }

    /// GainMap-aware variant of [`Self::reconstruct_highlights_pyramid`].
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] if configuration, buffer allocation, or dispatch fails.
    pub fn reconstruct_highlights_pyramid_with_gain_map(
        &self,
        cfg: &HlreconPyramidConfig,
        cfa_f32: &[f32],
        packed_gm: Option<&PackedDngGainMap>,
        strip_y_offset: u32,
    ) -> gpu_compute::Result<Vec<f32>> {
        let count = cfg
            .width
            .checked_mul(cfg.height)
            .filter(|&n| n > 0 && cfa_f32.len() >= n)
            .ok_or_else(|| bad_arg("invalid CFA buffer size for hlrecon_pyramid"))?;
        let slice = &cfa_f32[..count];
        if cfg.hlrecon.mode == HlreconMode::Off
            || !cfg.has_clipped_highlights_with_gain_map(slice, packed_gm, strip_y_offset as usize)
        {
            return Ok(slice.to_vec());
        }
        if cfg.hlrecon.mode != HlreconMode::OpposedOnly && cfg.level_dimensions().is_empty() {
            return Ok(slice.to_vec());
        }
        let cfa_in = TypedBuffer::<f32>::storage_from(&self.device, slice)?;
        let cfa_out = TypedBuffer::<f32>::storage(&self.device, count)?;
        let gm_slice = packed_gm
            .filter(|g| !g.planes.is_empty())
            .map_or(&[1.0_f32][..], |g| g.planes.as_slice());
        let gm_buf = TypedBuffer::<f32>::storage_from(&self.device, gm_slice)?;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let scratch = Self::record_hlrecon_pyramid_passes(
            &self.device,
            &self.hlrecon_pyr,
            &mut stream,
            cfg,
            (&cfa_in, &cfa_out, &gm_buf),
            packed_gm,
            strip_y_offset,
        )?;
        finish_stream(stream)?;
        drop(scratch);
        cfa_out.with_slice(|s| s[..count].to_vec())
    }
}

struct HlpyrStepCtx<'a> {
    device: &'a Arc<dyn ComputeDevice>,
    cfg: &'a HlreconPyramidConfig,
    packed_gm: Option<&'a PackedDngGainMap>,
    strip_y_offset: u32,
    dummy_cfa: &'a TypedBuffer<f32>,
    dummy_pyr: &'a TypedBuffer<RgbaPixel>,
    gain_buf: &'a TypedBuffer<f32>,
}

impl HlpyrStepCtx<'_> {
    fn ubo(
        &self,
        src_dim: (usize, usize),
        dst_dim: (usize, usize),
    ) -> gpu_compute::Result<(u32, u32, TypedBuffer<HlreconPyramidUniforms>)> {
        hlpyr_dims_and_ubo(
            self.device,
            self.cfg,
            src_dim,
            dst_dim,
            self.packed_gm,
            self.strip_y_offset,
        )
    }
}

fn record_hlpyr_reduce_and_assemble(
    ctx: &HlpyrStepCtx<'_>,
    kernels: &[Arc<dyn ComputeKernel>; 4],
    stream: &mut CommandStream,
    levels: &[(usize, usize)],
    lvl_bufs: &mut Vec<TypedBuffer<RgbaPixel>>,
    ubo_keep: &mut Vec<TypedBuffer<HlreconPyramidUniforms>>,
) -> gpu_compute::Result<Vec<TypedBuffer<RgbaPixel>>> {
    for lvl in 1..levels.len() {
        stream.barrier_compute()?;
        let (dw, dh, ur) = ctx.ubo(levels[lvl - 1], levels[lvl])?;
        stream.dispatch(
            kernels[1].as_ref(),
            kernels[1].grid(dw, dh),
            &[
                ctx.dummy_cfa,
                ctx.dummy_cfa,
                &lvl_bufs[lvl - 1],
                ctx.dummy_pyr,
                &lvl_bufs[lvl],
                &ur,
                ctx.gain_buf,
            ],
        )?;
        ubo_keep.push(ur);
    }
    let mut assembled_keep = vec![lvl_bufs.pop().ok_or_else(|| bad_arg("empty pyramid"))?];
    for lvl in (0..levels.len() - 1).rev() {
        stream.barrier_compute()?;
        let (dw, dh, ua) = ctx.ubo(levels[lvl + 1], levels[lvl])?;
        let next_buf =
            TypedBuffer::<RgbaPixel>::storage(ctx.device, levels[lvl].0 * levels[lvl].1)?;
        let prev = assembled_keep
            .last()
            .ok_or_else(|| bad_arg("missing coarse"))?;
        stream.dispatch(
            kernels[2].as_ref(),
            kernels[2].grid(dw, dh),
            &[
                ctx.dummy_cfa,
                ctx.dummy_cfa,
                prev,
                &lvl_bufs[lvl],
                &next_buf,
                &ua,
                ctx.gain_buf,
            ],
        )?;
        ubo_keep.push(ua);
        assembled_keep.push(next_buf);
    }
    Ok(assembled_keep)
}

fn hlpyr_dims_and_ubo(
    device: &Arc<dyn ComputeDevice>,
    cfg: &HlreconPyramidConfig,
    src: (usize, usize),
    dst: (usize, usize),
    packed_gm: Option<&PackedDngGainMap>,
    strip_y_offset: u32,
) -> gpu_compute::Result<(u32, u32, TypedBuffer<HlreconPyramidUniforms>)> {
    let (Ok(w), Ok(h)) = (u32::try_from(dst.0), u32::try_from(dst.1)) else {
        return Err(bad_arg("hlrecon_pyramid level exceeds u32"));
    };
    let u = cfg
        .pass_uniforms_with_gain_map(src, dst, packed_gm, strip_y_offset)
        .ok_or_else(|| bad_arg("invalid pyramid dims"))?;
    let ubo = TypedBuffer::<HlreconPyramidUniforms>::uniform_from(device, &[u])?;
    Ok((w, h, ubo))
}

fn bad_arg(msg: &'static str) -> gpu_compute::DeviceError {
    gpu_compute::DeviceError::Unsupported(msg.to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
fn finish_stream(mut stream: CommandStream) -> gpu_compute::Result<()> {
    stream.submit_and_wait()
}

#[cfg(target_arch = "wasm32")]
fn finish_stream(_stream: CommandStream) -> gpu_compute::Result<()> {
    Err(bad_arg(
        "synchronous GPU readback is unavailable on wasm32; use an async CommandStream",
    ))
}
