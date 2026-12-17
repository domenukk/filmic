//! Compact clean-room perceptual residual kernel-prediction joint demosaic+denoise network
//! (`FNNET v1`) supporting both `2×2` Bayer and `6×6` Fujifilm X-Trans mosaics, validated `.fnnet`
//! binary weight packs, `DemosaicMethod` selection, and 1:1 `wide::f32x8` SIMD CPU ↔ WGSL parity.

mod simd;
mod weights;

use dng_io::{CfaColor, DngNoiseModel, RawCfaLayout};
#[cfg(feature = "gpu")]
use gpu_compute::layout::ShaderType;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
pub use weights::{NEURAL_DEMOSAIC_WEIGHT_COUNT, NeuralDemosaicWeights, NeuralWeightsError};

use crate::{
    RawDevelopError,
    constants::{NEURAL_HIDDEN_CHANNELS, pack_cfa_quad_colors},
};
use simd::{
    cfa_color_at, eval_conv3x3_simd, eval_neural_head_row, extract_feat0_row, pu_fwd_buffer_simd,
};
use weights::{OFF_CONV1_B, OFF_CONV1_W, OFF_CONV2_W};

const BLOCK_BAYER: usize = 2;
const BLOCK_XTRANS: usize = 3;
const BLOCK_BAYER_U32: u32 = 2;
const BLOCK_XTRANS_U32: u32 = 3;
const DEFAULT_DENOISE_STRENGTH: f32 = 1.0;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PAR_PIXELS: usize = 2_048;

/// Selectable RAW scene-linear demosaicing method across `raw-develop` and `filmic_engine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DemosaicMethod {
    /// Ratio Corrected Demosaicing (`RCD` + High-ISO Dual `Wiener LMMSE` on Bayer; directional on X-Trans).
    #[default]
    Rcd,
    /// `5×5` Malvar-He-Cutler / Hamilton-Adams Bayer demosaicing.
    Mhc,
    /// Compact clean-room perceptual residual kernel-prediction joint demosaic+denoise (`FNNET v1`).
    NeuralJoint,
    /// Fast `2×2` Bayer / `3×3` X-Trans superpixel half-size demosaic.
    HalfSize,
}

/// 48-byte uniform buffer matching `struct DemosaicNeuralUniforms` in `demosaic_neural.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable, ShaderType))]
pub struct DemosaicNeuralUniforms {
    /// `[width, height, block_size (2=Bayer, 3=XTrans), 0]`.
    pub dims_and_mode: [u32; 4],
    /// Packed CFA pattern words (`[packed_2x2, 0, 0, 0]` or X-Trans `[w0, w1, w2, 0]`).
    pub packed_cfa: [u32; 4],
    /// `[noise_a, noise_b, denoise_strength, 0.0]`.
    pub noise_and_strength: [f32; 4],
}

/// Configuration for compact joint neural demosaic+denoise (`demosaic_neural.tmpl.wgsl` + SIMD).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct DemosaicNeuralConfig {
    /// Mosaic width in pixels.
    pub width: u32,
    /// Mosaic height in pixels.
    pub height: u32,
    /// Active `2×2` Bayer or `6×6` Fujifilm X-Trans CFA layout.
    pub cfa: RawCfaLayout,
    /// Poisson shot-noise variance slope `a`.
    pub noise_a: f32,
    /// Gaussian read-noise variance intercept `b`.
    pub noise_b: f32,
    /// Joint denoising strength multiplier (`0.0` = edge-adaptive demosaic only; `1.0` = full calibrated joint denoise).
    pub denoise_strength: f32,
}

impl DemosaicNeuralConfig {
    /// Creates a clean-sensor [`DemosaicNeuralConfig`] with calibrated default strength.
    #[must_use]
    pub const fn new(width: u32, height: u32, cfa: RawCfaLayout) -> Self {
        Self {
            width,
            height,
            cfa,
            noise_a: 0.0,
            noise_b: 0.0,
            denoise_strength: DEFAULT_DENOISE_STRENGTH,
        }
    }

    /// Creates a [`DemosaicNeuralConfig`] from sensor dimensions, CFA, ISO, optional [`DngNoiseModel`],
    /// and joint denoising strength.
    #[must_use]
    pub fn from_sensor_and_noise(
        width: u32,
        height: u32,
        cfa: RawCfaLayout,
        iso: u32,
        dng_noise: Option<DngNoiseModel>,
        denoise_strength: f32,
    ) -> Self {
        let nm = dng_noise.unwrap_or_else(|| DngNoiseModel::from_iso(iso));
        Self {
            width,
            height,
            cfa,
            noise_a: sanitize_non_neg(nm.noise_a),
            noise_b: sanitize_non_neg(nm.noise_b),
            denoise_strength: sanitize_non_neg(denoise_strength),
        }
    }

    /// Packs [`DemosaicNeuralUniforms`] for `demosaic_neural.tmpl.wgsl`.
    #[must_use]
    pub fn to_gpu_uniforms(&self) -> DemosaicNeuralUniforms {
        let (mode, packed_cfa) = match self.cfa {
            RawCfaLayout::Bayer(b) => (BLOCK_BAYER_U32, [pack_cfa_quad_colors(b), 0, 0, 0]),
            RawCfaLayout::XTrans(xt) => {
                let [w0, w1, w2] = xt.pack_u32_words();
                (BLOCK_XTRANS_U32, [w0, w1, w2, 0])
            }
        };
        DemosaicNeuralUniforms {
            dims_and_mode: [self.width, self.height, mode, 0],
            packed_cfa,
            noise_and_strength: [
                sanitize_non_neg(self.noise_a),
                sanitize_non_neg(self.noise_b),
                sanitize_non_neg(self.denoise_strength),
                0.0,
            ],
        }
    }
}

#[inline]
pub(super) fn sanitize_non_neg(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

/// Runs compact clean-room perceptual residual KPN joint demosaic+denoise on a scene-linear
/// `2×2` Bayer or `6×6` Fujifilm X-Trans CFA buffer using `wide::f32x8` SIMD + Rayon, matching
/// `demosaic_neural.tmpl.wgsl` 1:1.
///
/// # Errors
///
/// Returns [`RawDevelopError`] if dimensions are zero, overflow, or `cfa_f32` is too short.
pub fn cpu_neural_demosaic_f32(
    cfa_f32: &[f32],
    cfg: &DemosaicNeuralConfig,
    weights: &NeuralDemosaicWeights,
) -> Result<Vec<[f32; 3]>, RawDevelopError> {
    let (w, h) = (cfg.width as usize, cfg.height as usize);
    let count = w.checked_mul(h).filter(|&n| n > 0).ok_or_else(|| {
        RawDevelopError::InvalidDimensions(format!(
            "neural demosaic dimensions {}x{} must be positive",
            cfg.width, cfg.height
        ))
    })?;
    if cfa_f32.len() < count {
        return Err(RawDevelopError::BufferTooShort {
            actual: cfa_f32.len(),
            expected: count,
        });
    }
    let cfa_u = pu_fwd_buffer_simd(&cfa_f32[..count]);

    let mut feat0 = vec![[0.0_f32; NEURAL_HIDDEN_CHANNELS]; count];
    let run_f0 = |(y, row): (usize, &mut [[f32; NEURAL_HIDDEN_CHANNELS]])| {
        extract_feat0_row(&cfa_u, (w, h), cfg, y, row);
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if count >= MIN_PAR_PIXELS {
        feat0.par_chunks_exact_mut(w).enumerate().for_each(run_f0);
    } else {
        feat0.chunks_exact_mut(w).enumerate().for_each(run_f0);
    }
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    feat0.chunks_exact_mut(w).enumerate().for_each(run_f0);

    let ws = weights.as_f32_slice();
    let mut feat1 = vec![[0.0_f32; NEURAL_HIDDEN_CHANNELS]; count];
    let run_f1 = |(y, row): (usize, &mut [[f32; NEURAL_HIDDEN_CHANNELS]])| {
        for (x, slot) in row.iter_mut().enumerate() {
            *slot = eval_conv3x3_simd(
                &feat0,
                (w, h),
                (x, y),
                &ws[OFF_CONV1_W..OFF_CONV1_B],
                &ws[OFF_CONV1_B..OFF_CONV2_W],
            )
            .to_array();
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if count >= MIN_PAR_PIXELS {
        feat1.par_chunks_exact_mut(w).enumerate().for_each(run_f1);
    } else {
        feat1.chunks_exact_mut(w).enumerate().for_each(run_f1);
    }
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    feat1.chunks_exact_mut(w).enumerate().for_each(run_f1);

    let mut out = vec![[0.0_f32; 3]; count];
    let run_head = |(y, row): (usize, &mut [[f32; 3]])| {
        eval_neural_head_row(&feat0, &feat1, (w, h), ws, y, row);
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if count >= MIN_PAR_PIXELS {
        out.par_chunks_exact_mut(w).enumerate().for_each(run_head);
    } else {
        out.chunks_exact_mut(w).enumerate().for_each(run_head);
    }
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    out.chunks_exact_mut(w).enumerate().for_each(run_head);
    Ok(out)
}

/// Fast superpixel half-size demosaic (`2×2` Bayer -> `(W/2, H/2)` or `3×3` X-Trans -> `(W/3, H/3)`).
///
/// # Errors
///
/// Returns [`RawDevelopError`] if dimensions are zero, overflow, or `cfa_f32` is too short.
pub fn cpu_half_size_demosaic_f32(
    cfa_f32: &[f32],
    width: u32,
    height: u32,
    cfa: RawCfaLayout,
) -> Result<(Vec<[f32; 3]>, u32, u32), RawDevelopError> {
    let (w, h) = (width as usize, height as usize);
    let count = w.checked_mul(h).filter(|&n| n > 0).ok_or_else(|| {
        RawDevelopError::InvalidDimensions(format!(
            "half-size demosaic dimensions {width}x{height} must be positive"
        ))
    })?;
    if cfa_f32.len() < count {
        return Err(RawDevelopError::BufferTooShort {
            actual: cfa_f32.len(),
            expected: count,
        });
    }
    let (blk, blk_u32) = match cfa {
        RawCfaLayout::Bayer(_) => (BLOCK_BAYER, BLOCK_BAYER_U32),
        RawCfaLayout::XTrans(_) => (BLOCK_XTRANS, BLOCK_XTRANS_U32),
    };
    let (out_width, out_height) = (width.div_ceil(blk_u32), height.div_ceil(blk_u32));
    let (ow, oh) = (out_width as usize, out_height as usize);
    let mut out = vec![[0.0_f32; 3]; ow * oh];
    for by in 0..oh {
        let y0 = (by * blk).min(h - 1);
        for bx in 0..ow {
            let x0 = (bx * blk).min(w - 1);
            let (mut sums, mut cnts) = ([0.0_f32; 3], [0.0_f32; 3]);
            for sy in 0..blk {
                let y = (y0 + sy).min(h - 1);
                for sx in 0..blk {
                    let x = (x0 + sx).min(w - 1);
                    let ch = match cfa_color_at(cfa, x, y) {
                        CfaColor::Red => 0,
                        CfaColor::Green => 1,
                        CfaColor::Blue => 2,
                    };
                    sums[ch] += cfa_f32[y * w + x];
                    cnts[ch] += 1.0;
                }
            }
            out[by * ow + bx] = [
                sums[0] / cnts[0].max(1.0),
                sums[1] / cnts[1].max(1.0),
                sums[2] / cnts[2].max(1.0),
            ];
        }
    }
    Ok((out, out_width, out_height))
}
