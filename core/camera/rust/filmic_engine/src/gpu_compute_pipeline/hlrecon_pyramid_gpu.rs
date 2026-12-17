//! Multi-octave (`L0..L8`) clipped-highlight chrominance pyramid GPU dispatcher on
//! [`super::FilmicComputePipeline`] for both `2×2` Bayer and `3×3` Fujifilm X-Trans mosaics,
//! supporting `OpcodeList2` `GainMap`-aware clip thresholds, `HlreconMode::OpposedOnly` local
//! reconstruction, and halo-padded strip tiling when a frame exceeds `max_storage_buffer_binding_size`.

use std::sync::{Arc, Mutex, PoisonError, Weak};

use dng_io::PackedDngGainMap;
use gpu_compute::{
    CommandStream, ComputeDevice, ComputeKernel, DeviceError, KernelId, Result, TypedBuffer,
};
use raw_develop::{HlreconMode, HlreconMosaicCfa, HlreconPyramidConfig, RawDevelopGpuPipeline};

use super::FilmicComputePipeline;
use crate::shaders::compile_prebaked_or_template;

const PYR_PASS_COUNT: usize = 4;
const PYR_KERNEL_IDS: [&str; PYR_PASS_COUNT] = [
    "filmic_hlpyr_gather",
    "filmic_hlpyr_reduce",
    "filmic_hlpyr_assemble",
    "filmic_hlpyr_apply",
];
/// `lcm(2, 6) = 6`-row strip alignment preserving exact Bayer and X-Trans CFA row phase.
const PYR_STRIP_ROW_ALIGN: usize = 6;

pub(super) type PyrKernelSet = [Arc<dyn ComputeKernel>; PYR_PASS_COUNT];
type CachedPyrSlot = Option<(Weak<dyn ComputeDevice>, PyrKernelSet)>;
static HLPYR_KERNEL_CACHE: Mutex<CachedPyrSlot> = Mutex::new(None);

pub(super) fn get_or_compile_hlpyr_kernels(
    device: &Arc<dyn ComputeDevice>,
) -> Result<PyrKernelSet> {
    use raw_develop::shaders::raw_develop_shaders::hlrecon_pyramid as shader;
    let weak = Arc::downgrade(device);
    {
        let guard = HLPYR_KERNEL_CACHE
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((cached, set)) = guard.as_ref()
            && Weak::ptr_eq(cached, &weak)
        {
            return Ok(set.clone());
        }
    }
    let dev = device.as_ref();
    let set: PyrKernelSet = [
        compile_prebaked_or_template(
            dev,
            KernelId::new(PYR_KERNEL_IDS[0]),
            &shader::Params { pass_mode: 0 }.template(),
        )?,
        compile_prebaked_or_template(
            dev,
            KernelId::new(PYR_KERNEL_IDS[1]),
            &shader::Params { pass_mode: 1 }.template(),
        )?,
        compile_prebaked_or_template(
            dev,
            KernelId::new(PYR_KERNEL_IDS[2]),
            &shader::Params { pass_mode: 2 }.template(),
        )?,
        compile_prebaked_or_template(
            dev,
            KernelId::new(PYR_KERNEL_IDS[3]),
            &shader::Params { pass_mode: 3 }.template(),
        )?,
    ];
    let mut guard = HLPYR_KERNEL_CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    *guard = Some((weak, set.clone()));
    Ok(set)
}

const fn swap_bayer_row(b: dng_io::BayerCfa) -> dng_io::BayerCfa {
    match b {
        dng_io::BayerCfa::Rggb => dng_io::BayerCfa::Gbrg,
        dng_io::BayerCfa::Gbrg => dng_io::BayerCfa::Rggb,
        dng_io::BayerCfa::Bggr => dng_io::BayerCfa::Grbg,
        dng_io::BayerCfa::Grbg => dng_io::BayerCfa::Bggr,
    }
}

fn shifted_cfa_for_row(cfa: HlreconMosaicCfa, row_y0: usize) -> HlreconMosaicCfa {
    match cfa {
        HlreconMosaicCfa::Bayer(b) => {
            if (row_y0 & 1) == 0 {
                HlreconMosaicCfa::Bayer(b)
            } else {
                HlreconMosaicCfa::Bayer(swap_bayer_row(b))
            }
        }
        HlreconMosaicCfa::XTrans(xt) => {
            HlreconMosaicCfa::XTrans(xt.shifted(0, row_y0 % PYR_STRIP_ROW_ALIGN))
        }
    }
}

impl FilmicComputePipeline {
    fn run_hlrecon_pyramid_untiled(
        &self,
        kernels: &PyrKernelSet,
        cfg: &HlreconPyramidConfig,
        slice: &[f32],
        packed_gm: Option<&PackedDngGainMap>,
        strip_y_offset: u32,
    ) -> Result<Vec<f32>> {
        let count = slice.len();
        let cfa_in = TypedBuffer::<f32>::storage_from(&self.device, slice)?;
        let cfa_out = TypedBuffer::<f32>::storage(&self.device, count)?;
        let gm_slice: &[f32] = match packed_gm {
            Some(gm) if !gm.planes.is_empty() => &gm.planes,
            _ => &[1.0_f32],
        };
        let gain_buf = TypedBuffer::<f32>::storage_from(&self.device, gm_slice)?;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let scratch = RawDevelopGpuPipeline::record_hlrecon_pyramid_passes(
            &self.device,
            kernels,
            &mut stream,
            cfg,
            (&cfa_in, &cfa_out, &gain_buf),
            packed_gm,
            strip_y_offset,
        )?;
        self.submit_stream_sync(&mut stream)?;
        drop((stream, scratch, gain_buf, cfa_in));
        cfa_out.read()
    }

    /// Executes 4-stage multi-octave (`L0..L8`) `GainMap`-aware clipped-highlight pyramid (or
    /// `HlreconMode::OpposedOnly` single-pass local opposed) reconstruction on `self.device` with
    /// an explicit storage-binding byte budget (`0-ULP` fast path when `Off` or unclipped).
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] on invalid dimensions, allocation failure, or GPU dispatch error.
    pub fn reconstruct_highlights_pyramid_with_gain_map_and_limit(
        &self,
        cfg: &HlreconPyramidConfig,
        cfa_f32: &[f32],
        packed_gm: Option<&PackedDngGainMap>,
        max_binding_bytes: u64,
    ) -> Result<Vec<f32>> {
        let count = cfg
            .width
            .checked_mul(cfg.height)
            .filter(|&n| n > 0 && cfa_f32.len() >= n)
            .ok_or_else(|| DeviceError::Backend {
                message: format!(
                    "Invalid hlrecon_pyramid slice for {}x{}",
                    cfg.width, cfg.height
                ),
            })?;
        let slice = &cfa_f32[..count];
        if cfg.hlrecon.mode == HlreconMode::Off
            || !cfg.has_clipped_highlights_with_gain_map(slice, packed_gm, 0)
        {
            return Ok(slice.to_vec());
        }
        let is_opposed_only = cfg.hlrecon.mode == HlreconMode::OpposedOnly;
        let levels = if is_opposed_only {
            Vec::new()
        } else {
            cfg.level_dimensions()
        };
        if !is_opposed_only && levels.is_empty() {
            return Ok(slice.to_vec());
        }
        let kernels = get_or_compile_hlpyr_kernels(&self.device)?;
        let cfa_bytes = cfg.cfa_binding_bytes().ok_or_else(|| {
            DeviceError::Unsupported("hlrecon_pyramid CFA byte length overflows".to_owned())
        })?;
        let l0_bytes = cfg.l0_binding_bytes().ok_or_else(|| {
            DeviceError::Unsupported("hlrecon_pyramid L0 byte length overflows".to_owned())
        })?;
        if cfa_bytes <= max_binding_bytes && l0_bytes <= max_binding_bytes {
            return self.run_hlrecon_pyramid_untiled(&kernels, cfg, slice, packed_gm, 0);
        }
        let strips = cfg.plan_gpu_strips(max_binding_bytes).ok_or_else(|| {
            DeviceError::Unsupported(format!(
                "hlrecon_pyramid {}x{} strip exceeds max_storage_buffer_binding_size ({max_binding_bytes} B)",
                cfg.width, cfg.height
            ))
        })?;
        let mut out = slice.to_vec();
        for strip in strips {
            let strip_cfg = HlreconPyramidConfig {
                width: cfg.width,
                height: strip.pad1 - strip.pad0,
                cfa: shifted_cfa_for_row(cfg.cfa, strip.pad0),
                wb_gains_rgb: cfg.wb_gains_rgb,
                clip_threshold_frac: cfg.clip_threshold_frac,
                hlrecon: cfg.hlrecon,
            };
            let strip_slice = &slice[strip.pad0 * cfg.width..strip.pad1 * cfg.width];
            let has_work = (is_opposed_only || !strip_cfg.level_dimensions().is_empty())
                && strip_cfg.has_clipped_highlights_with_gain_map(
                    strip_slice,
                    packed_gm,
                    strip.pad0,
                );
            if has_work {
                let pad0_u32 = u32::try_from(strip.pad0).map_err(|_| {
                    DeviceError::Unsupported("hlrecon_pyramid strip offset exceeds u32".to_owned())
                })?;
                let rec = self.run_hlrecon_pyramid_untiled(
                    &kernels,
                    &strip_cfg,
                    strip_slice,
                    packed_gm,
                    pad0_u32,
                )?;
                let off = (strip.y0 - strip.pad0) * cfg.width;
                let len = (strip.y1 - strip.y0) * cfg.width;
                out[strip.y0 * cfg.width..strip.y1 * cfg.width]
                    .copy_from_slice(&rec[off..off + len]);
            }
        }
        Ok(out)
    }

    /// Executes 4-stage multi-octave (`L0..L8`) clipped-highlight pyramid reconstruction on `self.device`
    /// with an explicit storage-binding byte budget (`0-ULP` fast path when unclipped).
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] on invalid dimensions, allocation failure, or GPU dispatch error.
    pub fn reconstruct_highlights_pyramid_with_limit(
        &self,
        cfg: &HlreconPyramidConfig,
        cfa_f32: &[f32],
        max_binding_bytes: u64,
    ) -> Result<Vec<f32>> {
        self.reconstruct_highlights_pyramid_with_gain_map_and_limit(
            cfg,
            cfa_f32,
            None,
            max_binding_bytes,
        )
    }

    /// Executes 4-stage multi-octave (`L0..L8`) clipped-highlight pyramid reconstruction on `self.device`.
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] on invalid dimensions, allocation failure, or GPU dispatch error.
    pub fn reconstruct_highlights_pyramid_f32(
        &self,
        cfg: &HlreconPyramidConfig,
        cfa_f32: &[f32],
    ) -> Result<Vec<f32>> {
        self.reconstruct_highlights_pyramid_with_limit(
            cfg,
            cfa_f32,
            self.effective_max_storage_binding_bytes(),
        )
    }
}
