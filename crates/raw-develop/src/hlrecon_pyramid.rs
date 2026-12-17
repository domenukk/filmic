//! Clean-room multi-octave (`L0..L8`, up to `2048+ px` diameter) validity-weighted unclipped
//! highlight chrominance pyramid with `OpcodeList2` `GainMap`-aware clip thresholds, configurable
//! [`HlreconConfig`], CA-safe boundary desaturation, and cube-root opposed mosaic reconstruction
//! for both `2×2` Bayer and `3×3` Fujifilm X-Trans sensors (1:1 `wide::f32x8` CPU/GPU parity).

mod simd;
#[cfg(test)]
mod tests;

use dng_io::{
    BayerCfa, CfaColor, DngGainMapOpcode, PackedDngGainMap, XTransCfaPattern,
    pack_dng_gain_maps_for_gpu,
};
#[cfg(feature = "gpu")]
use gpu_compute::layout::ShaderType;
use wide::f32x8;

use self::simd::{
    HlreconGainMapSource, apply_assembled_l0_to_mosaic_simd, assemble_up_level_simd,
    gather_l0_level, mosaic_has_clipped_highlights_simd, reduce_5x5_level_simd,
};
use crate::constants::{
    HLRECON_CLIP_THRESHOLD_FRAC, HLRECON_MASK_CELL_SIZE, HLRECON_SMOOTH_ONSET_FRAC,
    pack_cfa_quad_colors,
};

/// Maximum number of pyramid octaves (`L0` + up to 8 reductions = `2048+ px` span on full frames).
pub const MAX_HLRECON_PYR_LEVELS: usize = 9;

const BLOCK_BAYER: usize = 2;
const BLOCK_XTRANS: usize = 3;
const MIN_COARSEST_DIM: usize = 2;
const SIMD_LANES: usize = 8;

pub(super) const PYR_WEIGHT_EPS: f32 = 1.0e-6;
pub(super) const WB_EPS: f32 = 1.0e-4;
pub(super) const UNCLIP_MARGIN_SPAN: f32 = 0.08;
pub(super) const SIG_PEAK_ONSET: f32 = 0.28;
pub(super) const SIG_PEAK_SPAN: f32 = 0.22;
pub(super) const SIG_MIN_ONSET: f32 = 0.02;
pub(super) const SIG_MIN_SPAN: f32 = 0.06;

pub(super) const CA_DESAT_RATIO_ONSET: f32 = 3.6;
pub(super) const CA_DESAT_RATIO_FULL: f32 = 6.8;
pub(super) const CA_DESAT_CONF_CUTOFF: f32 = 0.65;
const CA_DESAT_MAX_BLEND: f32 = 0.45;
const MAX_DESAT_BLEND_CAP: f32 = 0.90;
pub(super) const INV_THREE: f32 = 1.0 / 3.0;

pub(super) const PYR_COARSE_CONF_DECAY: f32 = 0.94;
pub(super) const PYR_APPLY_CONF_FULL: f32 = 0.03;
pub(super) const PYR_FULL_CLIP_CHROMA_KEEP: f32 = 0.35;
const SMOOTH_SPAN_FRAC: f32 = 1.0 - HLRECON_SMOOTH_ONSET_FRAC;
const MIN_WHITE_SCALE: f32 = 0.50;
const MAX_WHITE_SCALE: f32 = 1.05;
const MIN_CLIP_FRAC: f32 = 0.40;
const MAX_CLIP_FRAC: f32 = 1.0;
const MIN_DESAT_STRENGTH: f32 = 0.0;
const MAX_DESAT_STRENGTH: f32 = 2.0;
const MIN_SOFTNESS: f32 = 0.25;
const MAX_SOFTNESS: f32 = 4.0;
const MIN_SMOOTH_SPAN: f32 = 0.01;
const MAX_SMOOTH_SPAN: f32 = 0.20;
const DEFAULT_UNIT_EPS: f32 = 1.0e-6;

pub(super) const MIN_LOCAL_SUM: f32 = 1.0e-4;
pub(super) const MIN_CHROMA_RATIO: f32 = 0.125;
pub(super) const MAX_CHROMA_RATIO: f32 = 6.0;
pub(super) const MAX_RECON_MULT: f32 = 3.0;
pub(super) const BINOM5: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];

pub(super) type PyrTexel = [f32; 4];

/// Highlight reconstruction mode selector for [`HlreconConfig`].
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum HlreconMode {
    /// Disabled: exact `0-ULP` passthrough without modifying highlights.
    Off,
    /// Local cube-root opposed reconstruction only (never escalates to multi-octave pyramid).
    OpposedOnly,
    /// Automatic: local opposed for small speculars (`< 42×42 px`) and multi-octave push-pull
    /// chrominance pyramid for wide clipped clusters (`>= 42×42 px`).
    #[default]
    AutoPyramid,
    /// Always run multi-octave push-pull chrominance pyramid whenever any photosite reaches onset.
    ForcePyramid,
}

/// Configurable highlight reconstruction tuning (`mode`, `white_level_scale`, `desat_strength`,
/// `softness`) shared across Bayer & X-Trans CPU SIMD and WGSL GPU kernels.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct HlreconConfig {
    /// Active reconstruction mode ([`HlreconMode::AutoPyramid`] by default).
    pub mode: HlreconMode,
    /// Scale factor applied to sensor clip threshold (`1.0` default, clamped `[0.50, 1.05]`).
    pub white_level_scale: f32,
    /// Boundary CA fringe desaturation multiplier (`1.0` default, `0.0` disables, clamped `[0.0, 2.0]`).
    pub desat_strength: f32,
    /// Smooth clip-onset ramp width multiplier (`1.0` default = `0.04` span, clamped `[0.25, 4.0]`).
    pub softness: f32,
}

impl Default for HlreconConfig {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl HlreconConfig {
    /// Canonical default configuration (`AutoPyramid`, unit scaling — exact `0-ULP` baseline).
    pub const DEFAULT: Self = Self {
        mode: HlreconMode::AutoPyramid,
        white_level_scale: 1.0,
        desat_strength: 1.0,
        softness: 1.0,
    };

    /// Resolves the effective fractional clip threshold, preserving bit-exact `base_clip_frac`
    /// when `white_level_scale == 1.0`.
    #[inline]
    #[must_use]
    pub const fn effective_clip_frac(&self, base_clip_frac: f32) -> f32 {
        let s = if self.white_level_scale.is_finite() {
            self.white_level_scale
                .clamp(MIN_WHITE_SCALE, MAX_WHITE_SCALE)
        } else {
            1.0
        };
        if (s - 1.0).abs() <= DEFAULT_UNIT_EPS {
            base_clip_frac
        } else {
            (base_clip_frac * s).clamp(MIN_CLIP_FRAC, MAX_CLIP_FRAC)
        }
    }

    /// Resolves the maximum boundary CA fringe desaturation blend factor (`0.45` at default `1.0`).
    #[inline]
    #[must_use]
    pub const fn desat_max_blend(&self) -> f32 {
        let s = if self.desat_strength.is_finite() {
            self.desat_strength
                .clamp(MIN_DESAT_STRENGTH, MAX_DESAT_STRENGTH)
        } else {
            1.0
        };
        if (s - 1.0).abs() <= DEFAULT_UNIT_EPS {
            CA_DESAT_MAX_BLEND
        } else {
            (CA_DESAT_MAX_BLEND * s).clamp(0.0, MAX_DESAT_BLEND_CAP)
        }
    }

    /// Resolves `(smooth_onset_frac, smooth_span_frac)`, preserving exact `(0.96, 0.04)` at `1.0`.
    #[inline]
    #[must_use]
    pub const fn smooth_onset_and_span(&self) -> (f32, f32) {
        let s = if self.softness.is_finite() {
            self.softness.clamp(MIN_SOFTNESS, MAX_SOFTNESS)
        } else {
            1.0
        };
        if (s - 1.0).abs() <= DEFAULT_UNIT_EPS {
            (HLRECON_SMOOTH_ONSET_FRAC, SMOOTH_SPAN_FRAC)
        } else {
            let span = (SMOOTH_SPAN_FRAC * s).clamp(MIN_SMOOTH_SPAN, MAX_SMOOTH_SPAN);
            (1.0 - span, span)
        }
    }
}

/// Uniform buffer matching `struct HlreconPyramidUniforms` in `hlrecon_pyramid.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable, ShaderType))]
pub struct HlreconPyramidUniforms {
    /// `[src_w, src_h, dst_w, dst_h]` for the active pyramid pass.
    pub dims: [u32; 4],
    /// `[cfa_w, cfa_h, block_size (2=Bayer, 3=XTrans), strip_y_offset]`.
    pub mosaic_dims: [u32; 4],
    /// Packed CFA pattern words (`[packed_2x2, 0, 0, 0]` or `[w0, w1, w2, 0]`).
    pub packed_cfa: [u32; 4],
    /// `[wb_r, wb_g, wb_b, eff_clip_threshold_frac]`.
    pub wb_and_clip: [f32; 4],
    /// `[desat_max_blend, smooth_onset_frac, smooth_span_frac, 0.0]`.
    pub tuning: [f32; 4],
    /// `[map_points_v, map_points_h, top, left]` (`[0; 4]` when `GainMap` is inactive).
    pub gain_map_grid: [u32; 4],
    /// `[origin_v, origin_h, inv_spacing_v, inv_spacing_h]`.
    pub gain_map_geom: [f32; 4],
    /// `[bottom, right, full_height, full_width]`.
    pub gain_map_bounds: [u32; 4],
}

/// CFA mosaic geometry for [`HlreconPyramidConfig`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum HlreconMosaicCfa {
    /// Standard `2×2` Bayer mosaic.
    Bayer(BayerCfa),
    /// Fujifilm `6×6` X-Trans mosaic reduced in all-color `3×3` superblocks.
    XTrans(XTransCfaPattern),
}

#[inline]
pub(super) const fn cfa_color_to_idx(c: CfaColor) -> usize {
    match c {
        CfaColor::Red => 0,
        CfaColor::Green => 1,
        CfaColor::Blue => 2,
    }
}

impl HlreconMosaicCfa {
    #[must_use]
    pub(crate) const fn block_size(self) -> usize {
        match self {
            Self::Bayer(_) => BLOCK_BAYER,
            Self::XTrans(_) => BLOCK_XTRANS,
        }
    }

    #[must_use]
    pub(crate) const fn packed_words(self) -> [u32; 4] {
        match self {
            Self::Bayer(bayer) => [pack_cfa_quad_colors(bayer), 0, 0, 0],
            Self::XTrans(xt) => {
                let [w0, w1, w2] = xt.pack_u32_words();
                [w0, w1, w2, 0]
            }
        }
    }

    #[inline]
    pub(super) fn color_idx_at(self, x: usize, y: usize) -> usize {
        let color = match self {
            Self::Bayer(bayer) => bayer.cell()[((y & 1) << 1) | (x & 1)],
            Self::XTrans(xt) => {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "modulo-6 X-Trans coordinates are strictly in 0..6"
                )]
                let (ry, rx) = ((y % 6) as u32, (x % 6) as u32);
                xt.color_at(ry, rx)
            }
        };
        cfa_color_to_idx(color)
    }
}

/// Configuration for multi-octave clipped-highlight chrominance pyramid reconstruction.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct HlreconPyramidConfig {
    /// Mosaic width in pixels.
    pub width: usize,
    /// Mosaic height in pixels.
    pub height: usize,
    /// Active Bayer or X-Trans CFA pattern.
    pub cfa: HlreconMosaicCfa,
    /// Per-channel `[w_R, w_G, w_B]` `AsShotNeutral` WB gains (`min == 1.0`).
    pub wb_gains_rgb: [f32; 3],
    /// Fractional sensor saturation threshold (`HLRECON_CLIP_THRESHOLD_FRAC` by default).
    pub clip_threshold_frac: f32,
    /// Configurable highlight reconstruction mode, white-level scale, desat, and softness.
    pub hlrecon: HlreconConfig,
}

impl HlreconPyramidConfig {
    /// Creates a Bayer [`HlreconPyramidConfig`] using canonical clip threshold & default tuning.
    #[must_use]
    pub const fn bayer(width: usize, height: usize, cfa: BayerCfa, wb_gains_rgb: [f32; 3]) -> Self {
        Self {
            width,
            height,
            cfa: HlreconMosaicCfa::Bayer(cfa),
            wb_gains_rgb,
            clip_threshold_frac: HLRECON_CLIP_THRESHOLD_FRAC,
            hlrecon: HlreconConfig::DEFAULT,
        }
    }

    /// Creates a Fujifilm `6×6` X-Trans [`HlreconPyramidConfig`] using canonical clip threshold.
    #[must_use]
    pub const fn xtrans(
        width: usize,
        height: usize,
        cfa: XTransCfaPattern,
        wb_gains_rgb: [f32; 3],
    ) -> Self {
        Self {
            width,
            height,
            cfa: HlreconMosaicCfa::XTrans(cfa),
            wb_gains_rgb,
            clip_threshold_frac: HLRECON_CLIP_THRESHOLD_FRAC,
            hlrecon: HlreconConfig::DEFAULT,
        }
    }

    /// Returns a copy with custom [`HlreconConfig`] tuning (`mode`, `white_level_scale`,
    /// `desat_strength`, `softness`).
    #[must_use]
    pub const fn with_hlrecon(mut self, hlrecon: HlreconConfig) -> Self {
        self.hlrecon = hlrecon;
        self
    }

    /// Effective fractional clip threshold after applying `hlrecon.white_level_scale`.
    #[inline]
    #[must_use]
    pub const fn effective_clip_frac(&self) -> f32 {
        self.hlrecon.effective_clip_frac(self.clip_threshold_frac)
    }

    /// Computes `(width, height)` for each pyramid level `L0..L_k` (`1..=MAX_HLRECON_PYR_LEVELS`).
    #[must_use]
    pub fn level_dimensions(&self) -> Vec<(usize, usize)> {
        let blk = self.cfa.block_size();
        if self.width < blk || self.height < blk {
            return Vec::new();
        }
        let mut levels = Vec::with_capacity(MAX_HLRECON_PYR_LEVELS);
        let (mut lw, mut lh) = (self.width.div_ceil(blk), self.height.div_ceil(blk));
        levels.push((lw, lh));
        while levels.len() < MAX_HLRECON_PYR_LEVELS
            && (lw > MIN_COARSEST_DIM || lh > MIN_COARSEST_DIM)
        {
            lw = lw.div_ceil(2);
            lh = lh.div_ceil(2);
            levels.push((lw, lh));
        }
        levels
    }

    /// Builds [`HlreconPyramidUniforms`] for a pass with `(src_w, src_h) -> (dst_w, dst_h)` and
    /// no `OpcodeList2` `GainMap`.
    #[must_use]
    pub fn pass_uniforms(
        &self,
        src: (usize, usize),
        dst: (usize, usize),
    ) -> Option<HlreconPyramidUniforms> {
        self.pass_uniforms_with_gain_map(src, dst, None, 0)
    }

    /// Builds [`HlreconPyramidUniforms`] with optional packed `OpcodeList2` `GainMap` and
    /// strip-tiling row offset `strip_y_offset`.
    #[must_use]
    pub fn pass_uniforms_with_gain_map(
        &self,
        (src_w, src_h): (usize, usize),
        (dst_w, dst_h): (usize, usize),
        packed_gm: Option<&PackedDngGainMap>,
        strip_y_offset: u32,
    ) -> Option<HlreconPyramidUniforms> {
        let blk = u32::try_from(self.cfa.block_size()).ok()?;
        let (onset_frac, span_frac) = self.hlrecon.smooth_onset_and_span();
        let (grid, geom, bounds) = packed_gm
            .filter(|gm| !gm.planes.is_empty())
            .map_or(([0; 4], [0.0; 4], [0; 4]), |gm| {
                (gm.grid, gm.geom, gm.bounds)
            });
        Some(HlreconPyramidUniforms {
            dims: [
                u32::try_from(src_w).ok()?,
                u32::try_from(src_h).ok()?,
                u32::try_from(dst_w).ok()?,
                u32::try_from(dst_h).ok()?,
            ],
            mosaic_dims: [
                u32::try_from(self.width).ok()?,
                u32::try_from(self.height).ok()?,
                blk,
                strip_y_offset,
            ],
            packed_cfa: self.cfa.packed_words(),
            wb_and_clip: [
                self.wb_gains_rgb[0].max(WB_EPS),
                self.wb_gains_rgb[1].max(WB_EPS),
                self.wb_gains_rgb[2].max(WB_EPS),
                self.effective_clip_frac(),
            ],
            tuning: [self.hlrecon.desat_max_blend(), onset_frac, span_frac, 0.0],
            gain_map_grid: grid,
            gain_map_geom: geom,
            gain_map_bounds: bounds,
        })
    }

    /// Executes GainMap-aware local pre-demosaic cube-root opposed highlight reconstruction
    /// (`3×3` for Bayer, `5×5` for X-Trans) without boundary pyramid propagation — matching GPU
    /// `hlrecon_pyramid` `PASS_MODE = 3` with a 1-texel zero `L0` buffer 1:1.
    #[must_use]
    pub fn reconstruct_local_opposed_cpu(
        &self,
        cfa_f32: &[f32],
        packed_gm: Option<&PackedDngGainMap>,
        strip_y_offset: usize,
    ) -> Vec<f32> {
        let gm = packed_gm.map_or(HlreconGainMapSource::None, |map| {
            HlreconGainMapSource::Packed {
                map,
                strip_y_offset,
            }
        });
        cpu_reconstruct_highlights_local_opposed_inner(self, cfa_f32, gm)
    }

    /// Executes GainMap-aware multi-octave highlight pyramid reconstruction on CPU (`wide::f32x8`
    /// + Rayon), matching GPU `reconstruct_highlights_pyramid_with_gain_map` 1:1.
    #[must_use]
    pub fn reconstruct_pyramid_cpu_with_gain_map(
        &self,
        cfa_f32: &[f32],
        packed_gm: Option<&PackedDngGainMap>,
        strip_y_offset: usize,
    ) -> Vec<f32> {
        let gm = packed_gm.map_or(HlreconGainMapSource::None, |map| {
            HlreconGainMapSource::Packed {
                map,
                strip_y_offset,
            }
        });
        cpu_reconstruct_highlights_pyramid_inner(self, cfa_f32, gm)
    }

    /// Executes `OpcodeList2` `GainMap`-aware multi-octave highlight pyramid reconstruction on CPU,
    /// packing `opcodes` into GPU-matched 4-plane form whenever packable and falling back cleanly
    /// to exact opcode evaluation otherwise.
    #[must_use]
    pub fn reconstruct_pyramid_cpu_with_opcodes(
        &self,
        cfa_f32: &[f32],
        opcodes: &[DngGainMapOpcode],
    ) -> Vec<f32> {
        if opcodes.is_empty() {
            return cpu_reconstruct_highlights_pyramid_inner(
                self,
                cfa_f32,
                HlreconGainMapSource::None,
            );
        }
        if let Some(packed) = pack_dng_gain_maps_for_gpu(opcodes, self.width, self.height) {
            return cpu_reconstruct_highlights_pyramid_inner(
                self,
                cfa_f32,
                HlreconGainMapSource::Packed {
                    map: &packed,
                    strip_y_offset: 0,
                },
            );
        }
        cpu_reconstruct_highlights_pyramid_inner(
            self,
            cfa_f32,
            HlreconGainMapSource::Opcodes(opcodes),
        )
    }
}

const PYR_CFA_F32_BYTES: u64 = 4;
const PYR_TEXEL_BYTES: u64 = 16;
const PYR_STRIP_ROW_ALIGN: usize = 6;
const PYR_STRIP_FULL_HALO_ROWS: usize = 96;
const PYR_STRIP_OPPOSED_HALO_ROWS: usize = 6;

/// Planned horizontal GPU strip for [`HlreconPyramidConfig::plan_gpu_strips`] guaranteeing both
/// `cfa_f32` and `L0` storage bindings stay strictly within `max_binding_bytes`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct HlreconPyramidStripPlan {
    /// First interior output row (inclusive, aligned to `lcm(2, 6) = 6`).
    pub y0: usize,
    /// Last interior output row (exclusive).
    pub y1: usize,
    /// First padded input row (inclusive, aligned to `6`, passed as `strip_y_offset`).
    pub pad0: usize,
    /// Last padded input row (exclusive).
    pub pad1: usize,
}

impl HlreconPyramidStripPlan {
    /// Returns the `(cfa_bytes, l0_bytes)` GPU storage binding footprint for this strip.
    #[must_use]
    pub fn binding_bytes(
        self,
        width: usize,
        cfa: HlreconMosaicCfa,
        mode: HlreconMode,
    ) -> (u64, u64) {
        let strip_h = self.pad1.saturating_sub(self.pad0);
        let cfa_bytes = (width as u64)
            .saturating_mul(strip_h as u64)
            .saturating_mul(PYR_CFA_F32_BYTES);
        let l0_bytes = if mode == HlreconMode::OpposedOnly {
            PYR_TEXEL_BYTES
        } else {
            let blk = cfa.block_size();
            (width.div_ceil(blk) as u64)
                .saturating_mul(strip_h.div_ceil(blk) as u64)
                .saturating_mul(PYR_TEXEL_BYTES)
        };
        (cfa_bytes, l0_bytes)
    }
}

impl HlreconPyramidConfig {
    /// Returns the untiled `cfa_f32` GPU storage binding byte count (`width * height * 4`).
    #[must_use]
    pub fn cfa_binding_bytes(&self) -> Option<u64> {
        let px = self.width.checked_mul(self.height)?;
        u64::try_from(px).ok()?.checked_mul(PYR_CFA_F32_BYTES)
    }

    /// Returns the untiled `L0` pyramid GPU storage binding byte count
    /// (`div_ceil(width, blk) * div_ceil(height, blk) * 16`, or `16` for `OpposedOnly`).
    #[must_use]
    pub fn l0_binding_bytes(&self) -> Option<u64> {
        if self.hlrecon.mode == HlreconMode::OpposedOnly {
            return Some(PYR_TEXEL_BYTES);
        }
        let blk = self.cfa.block_size();
        let cells = self
            .width
            .div_ceil(blk)
            .checked_mul(self.height.div_ceil(blk))?;
        u64::try_from(cells).ok()?.checked_mul(PYR_TEXEL_BYTES)
    }

    /// Plans horizontal GPU strips bounded strictly so **both** `strip_cfa_bytes <= max_binding_bytes`
    /// and `strip_l0_bytes <= max_binding_bytes`, capping overlap halo cleanly when budgets are
    /// tight and returning `None` only when even a single phase-aligned strip cannot fit.
    #[must_use]
    pub fn plan_gpu_strips(&self, max_binding_bytes: u64) -> Option<Vec<HlreconPyramidStripPlan>> {
        if self.width == 0 || self.height == 0 {
            return None;
        }
        let row_cfa_bytes = u64::try_from(self.width)
            .ok()?
            .checked_mul(PYR_CFA_F32_BYTES)?;
        if row_cfa_bytes == 0 || max_binding_bytes < row_cfa_bytes {
            return None;
        }
        let max_rows_cfa = usize::try_from(max_binding_bytes / row_cfa_bytes).unwrap_or(usize::MAX);
        let blk = self.cfa.block_size();
        let max_rows_l0 = if self.hlrecon.mode == HlreconMode::OpposedOnly {
            self.height
        } else {
            let l0_row_bytes = u64::try_from(self.width.div_ceil(blk))
                .ok()?
                .checked_mul(PYR_TEXEL_BYTES)?;
            if l0_row_bytes == 0 || max_binding_bytes < l0_row_bytes {
                return None;
            }
            let max_l0_rows =
                usize::try_from(max_binding_bytes / l0_row_bytes).unwrap_or(usize::MAX);
            max_l0_rows.saturating_mul(blk)
        };
        let max_pad_rows = max_rows_cfa.min(max_rows_l0).min(self.height);
        let min_rows = self.height.min(PYR_STRIP_ROW_ALIGN);
        if max_pad_rows < min_rows {
            return None;
        }
        let nominal_halo = if self.hlrecon.mode == HlreconMode::OpposedOnly {
            PYR_STRIP_OPPOSED_HALO_ROWS
        } else {
            PYR_STRIP_FULL_HALO_ROWS
        };
        let avail_halo = (max_pad_rows.saturating_sub(min_rows) / 2).min(max_pad_rows / 4);
        let halo_rows = (nominal_halo.min(avail_halo) / PYR_STRIP_ROW_ALIGN) * PYR_STRIP_ROW_ALIGN;
        let raw_core = max_pad_rows.saturating_sub(2 * halo_rows);
        let core_step = if raw_core >= PYR_STRIP_ROW_ALIGN {
            (raw_core / PYR_STRIP_ROW_ALIGN) * PYR_STRIP_ROW_ALIGN
        } else {
            min_rows
        };
        let mut strips = Vec::new();
        let mut y0 = 0_usize;
        while y0 < self.height {
            let mut step = core_step.min(self.height - y0);
            let plan = loop {
                let y1 = y0 + step;
                let pad0 = y0.saturating_sub(halo_rows);
                let pad1 = (y1 + halo_rows).min(self.height);
                let candidate = HlreconPyramidStripPlan { y0, y1, pad0, pad1 };
                let (sb_cfa, sb_l0) =
                    candidate.binding_bytes(self.width, self.cfa, self.hlrecon.mode);
                if sb_cfa <= max_binding_bytes && sb_l0 <= max_binding_bytes {
                    break Some(candidate);
                }
                if step <= min_rows {
                    let tight = HlreconPyramidStripPlan {
                        y0,
                        y1,
                        pad0: y0,
                        pad1: y1,
                    };
                    let (tb_cfa, tb_l0) =
                        tight.binding_bytes(self.width, self.cfa, self.hlrecon.mode);
                    break (tb_cfa <= max_binding_bytes && tb_l0 <= max_binding_bytes)
                        .then_some(tight);
                }
                let next_step = ((step / 2) / PYR_STRIP_ROW_ALIGN) * PYR_STRIP_ROW_ALIGN;
                step = next_step.max(min_rows);
            }?;
            y0 = plan.y1;
            strips.push(plan);
        }
        Some(strips)
    }

    /// GainMap-aware counterpart to [`mosaic_has_clipped_highlights`].
    #[must_use]
    pub fn has_clipped_highlights_with_gain_map(
        &self,
        cfa_f32: &[f32],
        packed_gm: Option<&PackedDngGainMap>,
        strip_y_offset: usize,
    ) -> bool {
        let gm = packed_gm.map_or(HlreconGainMapSource::None, |map| {
            HlreconGainMapSource::Packed {
                map,
                strip_y_offset,
            }
        });
        mosaic_has_clipped_highlights_simd(self, cfa_f32, gm)
    }

    /// GainMap-aware counterpart to [`mosaic_has_wide_clipped_cluster`].
    #[must_use]
    pub fn has_wide_clipped_cluster_with_gain_map(
        &self,
        cfa_f32: &[f32],
        packed_gm: Option<&PackedDngGainMap>,
        strip_y_offset: usize,
    ) -> bool {
        let gm = packed_gm.map_or(HlreconGainMapSource::None, |map| {
            HlreconGainMapSource::Packed {
                map,
                strip_y_offset,
            }
        });
        mosaic_has_wide_clipped_cluster_inner(self, cfa_f32, gm)
    }

    /// `OpcodeList2`-aware counterpart to [`mosaic_has_clipped_highlights`], packing into 4-plane
    /// GPU form when possible and evaluating exact opcodes otherwise (never dropping non-packable
    /// `GainMap`s).
    #[must_use]
    pub fn has_clipped_highlights_with_opcodes(
        &self,
        cfa_f32: &[f32],
        opcodes: &[DngGainMapOpcode],
    ) -> bool {
        if opcodes.is_empty() {
            return mosaic_has_clipped_highlights_simd(self, cfa_f32, HlreconGainMapSource::None);
        }
        if let Some(packed) = pack_dng_gain_maps_for_gpu(opcodes, self.width, self.height) {
            return mosaic_has_clipped_highlights_simd(
                self,
                cfa_f32,
                HlreconGainMapSource::Packed {
                    map: &packed,
                    strip_y_offset: 0,
                },
            );
        }
        mosaic_has_clipped_highlights_simd(self, cfa_f32, HlreconGainMapSource::Opcodes(opcodes))
    }

    /// `OpcodeList2`-aware counterpart to [`mosaic_has_wide_clipped_cluster`], evaluating exact
    /// opcodes when `opcodes` cannot be packed into a single 4-plane GPU grid.
    #[must_use]
    pub fn has_wide_clipped_cluster_with_opcodes(
        &self,
        cfa_f32: &[f32],
        opcodes: &[DngGainMapOpcode],
    ) -> bool {
        if opcodes.is_empty() {
            return mosaic_has_wide_clipped_cluster_inner(
                self,
                cfa_f32,
                HlreconGainMapSource::None,
            );
        }
        if let Some(packed) = pack_dng_gain_maps_for_gpu(opcodes, self.width, self.height) {
            return mosaic_has_wide_clipped_cluster_inner(
                self,
                cfa_f32,
                HlreconGainMapSource::Packed {
                    map: &packed,
                    strip_y_offset: 0,
                },
            );
        }
        mosaic_has_wide_clipped_cluster_inner(self, cfa_f32, HlreconGainMapSource::Opcodes(opcodes))
    }
}

/// Fast `wide::f32x8` per-channel scan returning `true` iff at least one mosaic photosite reaches
/// its channel's highlight reconstruction onset (`onset_frac * clip_frac * wb[ch]`).
#[must_use]
pub fn mosaic_has_clipped_highlights(cfg: &HlreconPyramidConfig, cfa_f32: &[f32]) -> bool {
    mosaic_has_clipped_highlights_simd(cfg, cfa_f32, HlreconGainMapSource::None)
}

const WIDE_CLIP_MIN_DIAMETER_PX: usize = 42;

/// Minimum contiguous `N × N` grid of [`crate::constants::HLRECON_MASK_CELL_SIZE`] (`3×3`) clipped
/// cells (`14 × 14` cells = `42 × 42 px`) exceeding single-scale `±16 px` probes and triggering
/// multi-octave pyramid fill.
pub const WIDE_CLIP_CLUSTER_MASK_SPAN: usize = WIDE_CLIP_MIN_DIAMETER_PX / HLRECON_MASK_CELL_SIZE;

fn mask_has_wide_cluster_generic<F: Fn(usize) -> bool>(
    (mw, mh): (usize, usize),
    is_clipped: F,
) -> bool {
    if mw < WIDE_CLIP_CLUSTER_MASK_SPAN || mh < WIDE_CLIP_CLUSTER_MASK_SPAN {
        return false;
    }
    let mut col_runs = vec![0_u16; mw];
    for row in 0..mh {
        let mut horiz_wide_run = 0_usize;
        let row_base = row * mw;
        for (col, run) in col_runs.iter_mut().enumerate() {
            if is_clipped(row_base + col) {
                *run = run.saturating_add(1);
            } else {
                *run = 0;
            }
            if usize::from(*run) >= WIDE_CLIP_CLUSTER_MASK_SPAN {
                horiz_wide_run += 1;
                if horiz_wide_run >= WIDE_CLIP_CLUSTER_MASK_SPAN {
                    return true;
                }
            } else {
                horiz_wide_run = 0;
            }
        }
    }
    false
}

/// Returns `true` when `mask` (`mw × mh` `3×3` cell bitmasks) contains at least one solid `14 × 14`
/// cell (`42 × 42 px`) clipped interior requiring multi-octave pyramid propagation.
#[must_use]
pub fn mask_u8_has_wide_clipped_cluster(mask: &[u8], (mw, mh): (usize, usize)) -> bool {
    mask.len() >= mw.saturating_mul(mh) && mask_has_wide_cluster_generic((mw, mh), |i| mask[i] != 0)
}

/// `u32` GPU clip-mask counterpart to [`mask_u8_has_wide_clipped_cluster`].
#[must_use]
pub fn mask_u32_has_wide_clipped_cluster(mask: &[u32], (mw, mh): (usize, usize)) -> bool {
    mask.len() >= mw.saturating_mul(mh) && mask_has_wide_cluster_generic((mw, mh), |i| mask[i] != 0)
}

pub(crate) fn mosaic_has_wide_clipped_cluster_inner(
    cfg: &HlreconPyramidConfig,
    cfa_f32: &[f32],
    gm: HlreconGainMapSource<'_>,
) -> bool {
    let (w, h) = (cfg.width, cfg.height);
    let expected = w.saturating_mul(h);
    if w < WIDE_CLIP_MIN_DIAMETER_PX || h < WIDE_CLIP_MIN_DIAMETER_PX || cfa_f32.len() < expected {
        return false;
    }
    let clip_frac = cfg.effective_clip_frac();
    let taus = cfg.wb_gains_rgb.map(|g| clip_frac * g.max(WB_EPS));
    let min_gain = gm.min_gain_floor().max(WB_EPS);
    let min_tau = taus[0].min(taus[1]).min(taus[2]) * min_gain;
    let min_tau_v = f32x8::splat(min_tau);
    let (mw, mh) = (
        w.div_ceil(HLRECON_MASK_CELL_SIZE),
        h.div_ceil(HLRECON_MASK_CELL_SIZE),
    );
    let mut mask = vec![0_u8; mw * mh];
    let mut any = false;
    for (y, row) in cfa_f32[..expected].chunks_exact(w).enumerate() {
        let mrow = (y / HLRECON_MASK_CELL_SIZE) * mw;
        let (blocks, rem) = row.as_chunks::<SIMD_LANES>();
        for (bi, blk) in blocks.iter().enumerate() {
            if f32x8::from(*blk).simd_ge(min_tau_v).any() {
                let x0 = bi * SIMD_LANES;
                for (lane, &v) in blk.iter().enumerate() {
                    let x = x0 + lane;
                    if v >= min_tau {
                        let gain = gm.sample_site_gain(cfg.cfa, x, y, (w, h)).max(WB_EPS);
                        if v >= taus[cfg.cfa.color_idx_at(x, y)] * gain {
                            mask[mrow + x / HLRECON_MASK_CELL_SIZE] = 1;
                            any = true;
                        }
                    }
                }
            }
        }
        let rx0 = blocks.len() * SIMD_LANES;
        for (i, &v) in rem.iter().enumerate() {
            let x = rx0 + i;
            if v >= min_tau {
                let gain = gm.sample_site_gain(cfg.cfa, x, y, (w, h)).max(WB_EPS);
                if v >= taus[cfg.cfa.color_idx_at(x, y)] * gain {
                    mask[mrow + x / HLRECON_MASK_CELL_SIZE] = 1;
                    any = true;
                }
            }
        }
    }
    any && mask_u8_has_wide_clipped_cluster(&mask, (mw, mh))
}

/// Returns `true` when `cfa_f32` contains an extended clipped highlight region (`>= 42 × 42 px`)
/// where multi-octave boundary chromaticity propagation outperforms pure local opposed recovery
/// (leaving small specular catchlights on colored backgrounds strictly neutral).
#[must_use]
pub fn mosaic_has_wide_clipped_cluster(cfg: &HlreconPyramidConfig, cfa_f32: &[f32]) -> bool {
    mosaic_has_wide_clipped_cluster_inner(cfg, cfa_f32, HlreconGainMapSource::None)
}

fn cpu_reconstruct_highlights_local_opposed_inner(
    cfg: &HlreconPyramidConfig,
    cfa_f32: &[f32],
    gm: HlreconGainMapSource<'_>,
) -> Vec<f32> {
    let expected = cfg.width.saturating_mul(cfg.height);
    if expected == 0 || cfa_f32.len() < expected || cfg.hlrecon.mode == HlreconMode::Off {
        return cfa_f32.to_vec();
    }
    let slice = &cfa_f32[..expected];
    if !mosaic_has_clipped_highlights_simd(cfg, slice, gm) {
        return slice.to_vec();
    }
    let empty_l0: [PyrTexel; 1] = [[0.0; 4]];
    apply_assembled_l0_to_mosaic_simd(cfg, slice, &empty_l0, (1, 1), gm)
}

pub(crate) fn cpu_reconstruct_highlights_pyramid_inner(
    cfg: &HlreconPyramidConfig,
    cfa_f32: &[f32],
    gm: HlreconGainMapSource<'_>,
) -> Vec<f32> {
    let expected = cfg.width.saturating_mul(cfg.height);
    if expected == 0 || cfa_f32.len() < expected {
        return cfa_f32.to_vec();
    }
    let slice = &cfa_f32[..expected];
    if cfg.hlrecon.mode == HlreconMode::Off {
        return slice.to_vec();
    }
    if cfg.hlrecon.mode == HlreconMode::OpposedOnly {
        return cpu_reconstruct_highlights_local_opposed_inner(cfg, slice, gm);
    }
    let levels = cfg.level_dimensions();
    if levels.is_empty() || !mosaic_has_clipped_highlights_simd(cfg, slice, gm) {
        return slice.to_vec();
    }
    let mut pyr: Vec<Vec<PyrTexel>> = Vec::with_capacity(levels.len());
    pyr.push(gather_l0_level(cfg, slice, levels[0], gm));
    for lvl in 1..levels.len() {
        pyr.push(reduce_5x5_level_simd(
            &pyr[lvl - 1],
            levels[lvl - 1],
            levels[lvl],
        ));
    }
    let mut assembled = pyr.pop().unwrap_or_default();
    for lvl in (0..levels.len() - 1).rev() {
        assembled = assemble_up_level_simd(&assembled, levels[lvl + 1], &pyr[lvl], levels[lvl]);
    }
    apply_assembled_l0_to_mosaic_simd(cfg, slice, &assembled, levels[0], gm)
}

/// Reconstructs wide clipped highlights across up to 9 pyramid octaves (`2048+ px` diameter) on a
/// white-balanced `2×2` Bayer or `3×3` Fujifilm X-Trans `f32` CFA mosaic. Exact bit-for-bit no-op
/// when `mode == Off` or no photosite exceeds smooth onset.
#[must_use]
pub fn cpu_reconstruct_highlights_pyramid(cfg: &HlreconPyramidConfig, cfa_f32: &[f32]) -> Vec<f32> {
    cpu_reconstruct_highlights_pyramid_inner(cfg, cfa_f32, HlreconGainMapSource::None)
}
