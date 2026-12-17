//! Deterministic `wide::f32x8` + Rayon implementation of `bayer_prepare_and_hlrecon.tmpl.wgsl`:
//! 4-phase `[f32; 4]` `BlackLevel`/`WhiteLevel` normalization, DNG `OpcodeList2` `GainMap`,
//! noise-profiled top-2 trimmed 8-neighbor hot-pixel impulse clamping with PSF star preservation,
//! dilated boundary-halo chrominance reduction, and cube-root `3×3` Opposed Highlight Reconstruction.

pub(crate) mod hot_pixel;

use std::sync::atomic::{AtomicI64, Ordering};

use dng_io::{BayerCfa, CfaColor, DngGainMapOpcode, PackedDngGainMap, pack_dng_gain_maps_for_gpu};
#[cfg(feature = "gpu")]
use gpu_compute::layout::ShaderType;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use self::hot_pixel::{filter_hot_pixels_bayer, resolve_hot_pixel_noise_ab};
use crate::{
    constants::{
        HLRECON_CHROMA_FIXED_SCALE, HLRECON_CLIP_THRESHOLD_FRAC, HLRECON_HALO_DILATION_CELLS,
        HLRECON_HALO_MIN_SIGNAL_FRAC, HLRECON_MASK_CELL_SIZE, HLRECON_PROP_CONF_KNEE,
        HLRECON_PROP_MAX_RATIO, HLRECON_PROP_MAX_RECON_MULT, HLRECON_PROP_MIN_CHANNEL_FLOOR,
        HLRECON_PROP_MIN_CHANNEL_SPAN, HLRECON_PROP_MIN_LOCAL_SUM, HLRECON_PROP_MIN_RATIO,
        HLRECON_PROP_PROBE_OFFSETS, HLRECON_PROP_SIGNAL_FULL_SPAN, HLRECON_PROP_UNCLIP_MARGIN_SPAN,
        HOT_PIXEL_DEFAULT_NOISE_A, HOT_PIXEL_DEFAULT_NOISE_B, HOT_PIXEL_WB_EPSILON, f32_to_i64_sat,
        f64_to_f32, pack_cfa_quad_colors,
    },
    quad_bayer::sample_opcode2_gain,
};

const SIMD_LANES: usize = 8;
const CHROMA_SUM_CLAMP: f32 = 64.0;
const HALO_RADIUS_SQ: i32 = HLRECON_HALO_DILATION_CELLS * HLRECON_HALO_DILATION_CELLS;

/// Uniform buffer matching `struct BayerPrepareHlreconUniforms` in `bayer_prepare_and_hlrecon.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable, ShaderType))]
pub struct BayerPrepareHlreconUniforms {
    /// `[width, height, mask_w, packed_cfa_colors]`.
    pub dims_and_cfa: [u32; 4],
    /// `[mask_h, packed_u16_row_stride, hot_pixel_enabled, hlrecon_enabled]`.
    pub mask_and_flags: [u32; 4],
    /// 4-phase sensor black levels `[slot0..slot3]`.
    pub black_levels: [f32; 4],
    /// 4-phase `1.0 / max(white - black, 1.0)`.
    pub inv_spans: [f32; 4],
    /// 4-phase `AsShotNeutral` WB multipliers.
    pub wb_gains: [f32; 4],
    /// `[kappa_r, kappa_g, kappa_b, clip_threshold_frac]`.
    pub kappa_and_clip: [f32; 4],
    /// `[wb_r, wb_g, wb_b, 0.0]`.
    pub channel_wb: [f32; 4],
    /// `[map_points_v, map_points_h, top, left]`.
    pub gain_map_grid: [u32; 4],
    /// `[origin_v, origin_h, inv_spacing_v, inv_spacing_h]`.
    pub gain_map_geom: [f32; 4],
    /// `[bottom, right, full_height, full_width]`.
    pub gain_map_bounds: [u32; 4],
    /// `[strip_y, reduce_my_start, reduce_my_end, 0]`.
    pub strip_params: [u32; 4],
    /// `[noise_a, noise_b, dpc_scale, 0.0]` Poisson-Gaussian noise and DPC threshold scale for Pass-0.
    pub noise_params: [f32; 4],
}

impl BayerPrepareHlreconUniforms {
    /// Specializes full-frame uniforms for a horizontal strip at `strip_y` of height `strip_h`.
    #[must_use]
    pub const fn for_strip(
        mut self,
        strip_y: u32,
        strip_h: u32,
        strip_mask_h: u32,
        (reduce_my_start, reduce_my_end): (u32, u32),
    ) -> Self {
        self.dims_and_cfa[1] = strip_h;
        self.mask_and_flags[0] = strip_mask_h;
        self.strip_params = [strip_y, reduce_my_start, reduce_my_end, 0];
        self
    }
}

/// Configuration for preparing a 16-bit Bayer CFA mosaic into unbounded scene-linear `f32` with
/// 3-pass cube-root Opposed Highlight Reconstruction.
#[derive(Debug, Clone)]
pub struct BayerPrepareHlreconConfig<'a> {
    /// Mosaic width in pixels.
    pub width: usize,
    /// Mosaic height in pixels.
    pub height: usize,
    /// Stored `2×2` Bayer CFA layout.
    pub cfa: BayerCfa,
    /// 4-phase `[slot0..slot3]` sensor black levels (`Gr != Gb` preserved).
    pub phase_black_levels: [f32; 4],
    /// 4-phase `[slot0..slot3]` sensor white levels.
    pub phase_white_levels: [f32; 4],
    /// Per-channel `[w_R, w_G, w_B]` `AsShotNeutral` WB multipliers (`min == 1.0`).
    pub wb_gains_rgb: [f32; 3],
    /// Per-channel opponent scaling factors (`[1.0; 3]` for white-balanced CFA).
    pub kappa_rgb: [f32; 3],
    /// Optional `OpcodeList2` (`0xC741`) linear-CFA `GainMap` shading grids.
    pub opcode_list_2: &'a [DngGainMapOpcode],
    /// Enables 4-cardinal `±2` same-color multiplicative hot-pixel impulse clamping.
    pub hot_pixel_filter: bool,
    /// Enables 3-pass cube-root Opposed Highlight Reconstruction.
    pub highlight_recon: bool,
}

const fn color_idx(c: CfaColor) -> usize {
    match c {
        CfaColor::Red => 0,
        CfaColor::Green => 1,
        CfaColor::Blue => 2,
    }
}

/// Converts `rawloader`'s `[R, G1, B, G2]` channel array into stored `2×2` spatial slot order.
#[must_use]
pub const fn rawloader_rgbg_to_phase_slots(cfa: BayerCfa, rgbg: [f32; 4]) -> [f32; 4] {
    let cell = cfa.cell();
    let mut out = [0.0_f32; 4];
    let mut slot = 0;
    while slot < 4 {
        out[slot] = match cell[slot] {
            CfaColor::Red => rgbg[0],
            CfaColor::Blue => rgbg[2],
            CfaColor::Green if (slot >> 1) == 1 => rgbg[3],
            CfaColor::Green => rgbg[1],
        };
        slot += 1;
    }
    out
}

impl BayerPrepareHlreconConfig<'_> {
    /// Packs [`BayerPrepareHlreconUniforms`] (defaulting to nominal base-ISO noise floor) and
    /// optional 4-plane GPU `GainMap` data.
    #[must_use]
    pub fn to_gpu_uniforms_and_gain_map(
        &self,
    ) -> Option<(BayerPrepareHlreconUniforms, Option<PackedDngGainMap>)> {
        self.to_gpu_uniforms_and_gain_map_with_noise((
            HOT_PIXEL_DEFAULT_NOISE_A,
            HOT_PIXEL_DEFAULT_NOISE_B,
        ))
    }

    /// Packs [`BayerPrepareHlreconUniforms`] with explicit `(noise_a, noise_b)` Poisson-Gaussian
    /// sensor noise parameters for Pass-0 hot-pixel outlier scaling.
    #[must_use]
    pub fn to_gpu_uniforms_and_gain_map_with_noise(
        &self,
        noise_ab: (f32, f32),
    ) -> Option<(BayerPrepareHlreconUniforms, Option<PackedDngGainMap>)> {
        let (Ok(w), Ok(h), Ok(mw), Ok(mh), Ok(stride)) = (
            u32::try_from(self.width),
            u32::try_from(self.height),
            u32::try_from(self.width.div_ceil(HLRECON_MASK_CELL_SIZE)),
            u32::try_from(self.height.div_ceil(HLRECON_MASK_CELL_SIZE)),
            u32::try_from(self.width.div_ceil(2)),
        ) else {
            return None;
        };
        let cell = self.cfa.cell();
        let inv_spans = std::array::from_fn(|s| {
            1.0 / (self.phase_white_levels[s] - self.phase_black_levels[s]).max(1.0)
        });
        let phase_wb = std::array::from_fn(|s| self.wb_gains_rgb[color_idx(cell[s])]);
        let (hot_a, hot_b) = resolve_hot_pixel_noise_ab(noise_ab);
        let packed = if self.opcode_list_2.is_empty() {
            None
        } else {
            Some(pack_dng_gain_maps_for_gpu(
                self.opcode_list_2,
                self.width,
                self.height,
            )?)
        };
        let (grid, geom, bounds) = packed
            .as_ref()
            .map_or(([0; 4], [0.0; 4], [0; 4]), |g| (g.grid, g.geom, g.bounds));
        Some((
            BayerPrepareHlreconUniforms {
                dims_and_cfa: [w, h, mw, pack_cfa_quad_colors(self.cfa)],
                mask_and_flags: [
                    mh,
                    stride,
                    u32::from(self.hot_pixel_filter),
                    u32::from(self.highlight_recon),
                ],
                black_levels: self.phase_black_levels,
                inv_spans,
                wb_gains: phase_wb,
                kappa_and_clip: [
                    self.kappa_rgb[0],
                    self.kappa_rgb[1],
                    self.kappa_rgb[2],
                    HLRECON_CLIP_THRESHOLD_FRAC,
                ],
                channel_wb: [
                    self.wb_gains_rgb[0],
                    self.wb_gains_rgb[1],
                    self.wb_gains_rgb[2],
                    0.0,
                ],
                gain_map_grid: grid,
                gain_map_geom: geom,
                gain_map_bounds: bounds,
                strip_params: [0, 0, mh, 0],
                noise_params: [hot_a, hot_b, 1.0, 0.0],
            },
            packed,
        ))
    }

    /// Returns a copy of `self` with a fine normalized sensor black-level pedestal offset
    /// (`0.0..=MAX_RAW_BLACK_PEDESTAL`) added proportionally to each CFA phase's `[black, white]`
    /// span. Exact bit-for-bit no-op when `black_pedestal <= 0.0` or non-finite.
    #[must_use]
    pub fn with_black_pedestal(mut self, black_pedestal: f32) -> Self {
        if !black_pedestal.is_finite() || black_pedestal <= 0.0 {
            return self;
        }
        let ped = black_pedestal.min(crate::constants::MAX_RAW_BLACK_PEDESTAL);
        for slot in 0..4 {
            let span = (self.phase_white_levels[slot] - self.phase_black_levels[slot]).max(1.0);
            self.phase_black_levels[slot] += ped * span;
        }
        self
    }

    /// Packs [`BayerPrepareHlreconUniforms`] with explicit `(noise_a, noise_b)` and Pass-0
    /// defective-pixel threshold multiplier `dpc_scale` (`1.0` at default `dpc_threshold == 0.1`).
    #[must_use]
    pub fn to_gpu_uniforms_with_noise_and_dpc(
        &self,
        noise_ab: (f32, f32),
        dpc_scale: f32,
    ) -> Option<(BayerPrepareHlreconUniforms, Option<PackedDngGainMap>)> {
        let (mut uniforms, packed) = self.to_gpu_uniforms_and_gain_map_with_noise(noise_ab)?;
        uniforms.noise_params[2] = if dpc_scale.is_finite() && dpc_scale > 0.0 {
            dpc_scale
        } else {
            1.0
        };
        Some((uniforms, packed))
    }

    /// Executes [`cpu_prepare_and_hlrecon_bayer`] with explicit `(noise_a, noise_b)` sensor noise
    /// parameters for noise-profiled Pass-0 hot-pixel filtering.
    #[must_use]
    pub fn prepare_cpu_with_noise(&self, samples: &[u16], noise_ab: (f32, f32)) -> Vec<f32> {
        self.prepare_cpu_with_noise_and_dpc(samples, noise_ab, 1.0)
    }

    /// Executes [`cpu_prepare_and_hlrecon_bayer`] with explicit `(noise_a, noise_b)` and Pass-0
    /// defective-pixel threshold multiplier `dpc_scale` (`1.0` at default `dpc_threshold == 0.1`).
    #[must_use]
    pub fn prepare_cpu_with_noise_and_dpc(
        &self,
        samples: &[u16],
        noise_ab: (f32, f32),
        dpc_scale: f32,
    ) -> Vec<f32> {
        self.prepare_cpu_with_hlrecon_config(
            samples,
            noise_ab,
            dpc_scale,
            crate::hlrecon_pyramid::HlreconConfig::DEFAULT,
        )
    }

    /// Executes [`cpu_prepare_and_hlrecon_bayer`] with explicit `(noise_a, noise_b)`, Pass-0
    /// defective-pixel threshold multiplier `dpc_scale`, and configurable [`crate::HlreconConfig`].
    #[must_use]
    pub fn prepare_cpu_with_hlrecon_config(
        &self,
        samples: &[u16],
        noise_ab: (f32, f32),
        dpc_scale: f32,
        hlrecon: crate::hlrecon_pyramid::HlreconConfig,
    ) -> Vec<f32> {
        let clean_scale = if dpc_scale.is_finite() && dpc_scale > 0.0 {
            dpc_scale
        } else {
            1.0
        };
        cpu_prepare_and_hlrecon_bayer_inner(self, samples, noise_ab, clean_scale, hlrecon)
    }

    /// Runs Pass-0 noise-profiled hot-pixel filtering (`filter_hot_pixels_bayer`) on an already
    /// linearized, `OpcodeList2` `GainMap`-applied, white-balanced `f32` Bayer mosaic (such as
    /// IEEE float or `BlackLevelDeltaH/V` DNGs).
    #[must_use]
    pub fn filter_hot_pixels_prepared_f32_cpu(
        &self,
        prepared_wb_cfa: &[f32],
        noise_ab: (f32, f32),
        dpc_scale: f32,
    ) -> Vec<f32> {
        let expected = self.width.saturating_mul(self.height);
        if expected == 0 || prepared_wb_cfa.len() < expected {
            return prepared_wb_cfa.to_vec();
        }
        let slice = &prepared_wb_cfa[..expected];
        if !self.hot_pixel_filter || self.width < 5 || self.height < 5 {
            return slice.to_vec();
        }
        let clean_scale = if dpc_scale.is_finite() && dpc_scale > 0.0 {
            dpc_scale
        } else {
            1.0
        };
        let cell = self.cfa.cell();
        let phase_wb: [f32; 4] = std::array::from_fn(|s| self.wb_gains_rgb[color_idx(cell[s])]);
        filter_hot_pixels_bayer(slice, self, phase_wb, noise_ab, clean_scale)
    }

    /// Runs GainMap-aware highlight reconstruction (opposed for `< 42×42 px`, multi-octave
    /// pyramid for `>= 42×42 px`) on an already linearized, hot-pixel-filtered, white-balanced
    /// `f32` Bayer mosaic.
    #[must_use]
    pub fn hlrecon_prepared_f32_cpu(
        &self,
        prepared_wb_cfa: &[f32],
        hlrecon: crate::hlrecon_pyramid::HlreconConfig,
    ) -> Vec<f32> {
        let expected = self.width.saturating_mul(self.height);
        if expected == 0 || prepared_wb_cfa.len() < expected {
            return prepared_wb_cfa.to_vec();
        }
        let slice = &prepared_wb_cfa[..expected];
        if !self.highlight_recon || hlrecon.mode == crate::hlrecon_pyramid::HlreconMode::Off {
            return slice.to_vec();
        }
        run_bayer_hlrecon_on_prepared_cpu(self, slice, hlrecon)
    }

    /// Runs both Pass-0 noise-profiled hot-pixel filtering and GainMap-aware highlight
    /// reconstruction (opposed + pyramid) on an already normalized & WB-scaled `f32` Bayer CFA
    /// mosaic (closing the float / delta-black-level DNG bypass).
    #[must_use]
    pub fn filter_and_hlrecon_prepared_f32_cpu(
        &self,
        prepared_wb_cfa: &[f32],
        noise_ab: (f32, f32),
        dpc_scale: f32,
        hlrecon: crate::hlrecon_pyramid::HlreconConfig,
    ) -> Vec<f32> {
        let filtered =
            self.filter_hot_pixels_prepared_f32_cpu(prepared_wb_cfa, noise_ab, dpc_scale);
        self.hlrecon_prepared_f32_cpu(&filtered, hlrecon)
    }
}

#[inline]
fn sample_slot_gain(
    opcodes: &[DngGainMapOpcode],
    rep_slot: usize,
    row: usize,
    col: usize,
    h: usize,
    w: usize,
) -> f32 {
    if opcodes.is_empty() {
        return 1.0;
    }
    let (sy, sx) = ((rep_slot >> 1) & 1, rep_slot & 1);
    let (pr, pc) = ((row & !1) | sy, (col & !1) | sx);
    let mut gain = 1.0_f32;
    for gm in opcodes {
        if gm.plane != 0 || gm.planes == 0 {
            continue;
        }
        let ok = if gm.row_pitch == 2 && gm.col_pitch == 2 {
            row >= (gm.top & !1)
                && row < gm.bottom.min(h)
                && col >= (gm.left & !1)
                && col < gm.right.min(w)
                && (gm.top & 1) == sy
                && (gm.left & 1) == sx
        } else {
            pr >= gm.top
                && pr < gm.bottom.min(h)
                && pc >= gm.left
                && pc < gm.right.min(w)
                && (pr - gm.top).is_multiple_of(gm.row_pitch)
                && (pc - gm.left).is_multiple_of(gm.col_pitch)
        };
        if ok {
            gain *= gm.sample_gain_for_plane(row, col, h, w, 0);
        }
    }
    gain
}

#[inline]
pub(crate) fn clamp_same_phase(coord: isize, limit: usize) -> usize {
    if coord < 0 {
        (coord + 2).max(0).cast_unsigned().min(limit - 1)
    } else if coord.cast_unsigned() >= limit {
        coord
            .saturating_sub(2)
            .max(0)
            .cast_unsigned()
            .min(limit - 1)
    } else {
        coord.cast_unsigned()
    }
}

fn prepare_linear_cfa(
    cfg: &BayerPrepareHlreconConfig<'_>,
    samples: &[u16],
    noise_ab: (f32, f32),
    dpc_scale: f32,
) -> Vec<f32> {
    let (w, h) = (cfg.width, cfg.height);
    let cell = cfg.cfa.cell();
    let inv_spans: [f32; 4] = std::array::from_fn(|s| {
        1.0 / (cfg.phase_white_levels[s] - cfg.phase_black_levels[s]).max(1.0)
    });
    let phase_wb: [f32; 4] = std::array::from_fn(|s| cfg.wb_gains_rgb[color_idx(cell[s])]);
    let mut base = vec![0.0_f32; w * h];
    let run = |(y, dst_row): (usize, &mut [f32])| {
        let src_row = &samples[y * w..(y + 1) * w];
        let bs = (y & 1) << 1;
        let bp = [cfg.phase_black_levels[bs], cfg.phase_black_levels[bs + 1]];
        let sp = [
            inv_spans[bs] * phase_wb[bs],
            inv_spans[bs + 1] * phase_wb[bs + 1],
        ];
        let bv = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| bp[i & 1]));
        let sv = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| sp[i & 1]));
        let (sb, sr) = src_row.as_chunks::<SIMD_LANES>();
        let (db, dr) = dst_row.as_chunks_mut::<SIMD_LANES>();
        for (bx, (d, s)) in db.iter_mut().zip(sb).enumerate() {
            let mut v = (f32x8::from(s.map(f32::from)) - bv) * sv;
            if !cfg.opcode_list_2.is_empty() {
                let x0 = bx * SIMD_LANES;
                v *= f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|k| {
                    sample_opcode2_gain(cfg.opcode_list_2, y, x0 + k, h, w)
                }));
            }
            *d = v.to_array();
        }
        let rx0 = sb.len() * SIMD_LANES;
        for (i, (d, &raw)) in dr.iter_mut().zip(sr).enumerate() {
            let x = rx0 + i;
            *d = (f32::from(raw) - bp[x & 1])
                * sp[x & 1]
                * sample_opcode2_gain(cfg.opcode_list_2, y, x, h, w);
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    base.par_chunks_exact_mut(w).enumerate().for_each(run);
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    base.chunks_exact_mut(w).enumerate().for_each(run);
    if cfg.hot_pixel_filter && w >= 5 && h >= 5 {
        filter_hot_pixels_bayer(&base, cfg, phase_wb, noise_ab, dpc_scale)
    } else {
        base
    }
}

#[derive(Clone, Copy)]
struct Opposed3x3Eval {
    ref_val: f32,
    any_opp_clipped: bool,
    unclip_mask: u8,
    unclip_sum: f32,
}

#[inline]
fn smoothstep01(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn eval_opposed_3x3(
    prep: &[f32],
    cfg: &BayerPrepareHlreconConfig<'_>,
    colors: [usize; 4],
    (px, py): (usize, usize),
    center_c: usize,
    clip_frac: f32,
) -> Opposed3x3Eval {
    let (w, h) = (cfg.width, cfg.height);
    let (mx, my) = (
        isize::try_from(w - 1).unwrap_or(0),
        isize::try_from(h - 1).unwrap_or(0),
    );
    let (mut sums, mut cnts) = ([0.0_f32; 3], [0.0_f32; 3]);
    for dy in -1_isize..=1 {
        let ny = (isize::try_from(py).unwrap_or(0) + dy)
            .clamp(0, my)
            .cast_unsigned();
        for dx in -1_isize..=1 {
            let nx = (isize::try_from(px).unwrap_or(0) + dx)
                .clamp(0, mx)
                .cast_unsigned();
            let ch = colors[((ny & 1) << 1) | (nx & 1)];
            sums[ch] += prep[ny * w + nx];
            cnts[ch] += 1.0;
        }
    }
    let (mut sum_cb, mut unc_cb, mut max_o) = (0.0_f32, 0.0_f32, 0.0_f32);
    let (mut unc_n, mut clip_n) = (0_u8, 0_u8);
    let (mut unclip_mask, mut unclip_sum) = (0_u8, 0.0_f32);
    for ch in 0..3 {
        if ch == center_c {
            continue;
        }
        let mean = (sums[ch] / cnts[ch].max(1.0)).max(0.0);
        let scaled = cfg.kappa_rgb[ch] * mean;
        let root = scaled.cbrt();
        sum_cb += root;
        max_o = max_o.max(scaled);
        let slot = colors.iter().position(|&c| c == ch).unwrap_or(0);
        let tau = clip_frac
            * cfg.wb_gains_rgb[ch]
            * sample_slot_gain(cfg.opcode_list_2, slot, py, px, h, w);
        if mean >= tau {
            clip_n += 1;
        } else {
            unc_cb += root;
            unc_n += 1;
            unclip_mask |= 1_u8 << ch;
            unclip_sum += mean;
        }
    }
    let br = 0.5 * sum_cb;
    let base_ref = br * br * br;
    let eff = if clip_n == 1 && unc_n > 0 {
        base_ref.max(unc_cb * unc_cb * unc_cb)
    } else if clip_n >= 2 {
        base_ref.max(max_o)
    } else {
        base_ref
    };
    Opposed3x3Eval {
        ref_val: eff,
        any_opp_clipped: clip_n > 0,
        unclip_mask,
        unclip_sum,
    }
}

/// Propagates local unclipped Bayer chromaticity ratios (`c / sum(unclipped_opposing)`) smoothly
/// inward across dilated scales (`±2`, `±4`, `±8`, `±12`, `±16`) for 1- or 2-channel clipped sites.
#[expect(
    clippy::cast_precision_loss,
    reason = "squared probe offsets (<= 272) fit losslessly in f32"
)]
fn eval_multiscale_guided_chroma_recon(
    prep: &[f32],
    cfg: &BayerPrepareHlreconConfig<'_>,
    colors: [usize; 4],
    (px, py): (usize, usize),
    center_c: usize,
    opp: Opposed3x3Eval,
    (tau_center, clip_frac): (f32, f32),
) -> (f32, f32) {
    let (w, h) = (cfg.width, cfg.height);
    if opp.unclip_mask == 0 || opp.unclip_sum <= HLRECON_PROP_MIN_LOCAL_SUM || w < 2 || h < 2 {
        return (0.0, 0.0);
    }
    let min_wb = cfg.wb_gains_rgb[0]
        .min(cfg.wb_gains_rgb[1])
        .min(cfg.wb_gains_rgb[2])
        .max(HOT_PIXEL_WB_EPSILON);
    let center_col = isize::try_from(px).unwrap_or(0);
    let center_row = isize::try_from(py).unwrap_or(0);
    let width_i = isize::try_from(w).unwrap_or(0);
    let height_i = isize::try_from(h).unwrap_or(0);

    let mut w_sum = 0.0_f32;
    let mut ratio_sum = 0.0_f32;
    for &(dx, dy) in &HLRECON_PROP_PROBE_OFFSETS {
        let probe_col = center_col + (dx as isize);
        let probe_row = center_row + (dy as isize);
        if probe_col < 0 || probe_col >= width_i || probe_row < 0 || probe_row >= height_i {
            continue;
        }
        let quad_col = (probe_col.cast_unsigned() & !1).min(w - 2);
        let quad_row = (probe_row.cast_unsigned() & !1).min(h - 2);
        let mut q_rgb = [0.0_f32; 3];
        let mut q_cnt = [0.0_f32; 3];
        let mut conf = 1.0_f32;
        for sy in 0..2 {
            let y = quad_row + sy;
            let row_slot = (y & 1) << 1;
            for sx in 0..2 {
                let x = quad_col + sx;
                let ch = colors[row_slot | (x & 1)];
                let sv = prep[y * w + x];
                let gain =
                    sample_opcode2_gain(cfg.opcode_list_2, y, x, h, w).max(HOT_PIXEL_WB_EPSILON);
                let stau = clip_frac * cfg.wb_gains_rgb[ch] * gain;
                let span = (HLRECON_PROP_UNCLIP_MARGIN_SPAN * stau).max(1.0e-6);
                let c_site = ((stau - sv) / span).clamp(0.0, 1.0);
                conf = conf.min(c_site);
                q_rgb[ch] += (sv / gain).max(0.0);
                q_cnt[ch] += 1.0;
            }
        }
        if conf <= 0.0 {
            continue;
        }
        for ch in 0..3 {
            q_rgb[ch] /= q_cnt[ch].max(1.0);
        }
        let q_peak = q_rgb[0].max(q_rgb[1]).max(q_rgb[2]);
        let q_min = q_rgb[0].min(q_rgb[1]).min(q_rgb[2]);
        let sig_peak = smoothstep01(
            (q_peak - HLRECON_HALO_MIN_SIGNAL_FRAC * min_wb)
                / (HLRECON_PROP_SIGNAL_FULL_SPAN * min_wb),
        );
        let sig_min = smoothstep01(
            (q_min - HLRECON_PROP_MIN_CHANNEL_FLOOR * min_wb)
                / (HLRECON_PROP_MIN_CHANNEL_SPAN * min_wb),
        );
        let sig_conf = sig_peak * sig_min;
        if sig_conf <= 0.0 {
            continue;
        }
        let mut s_q = 0.0_f32;
        for (ch, &val_q) in q_rgb.iter().enumerate() {
            if (opp.unclip_mask & (1_u8 << ch)) != 0 {
                s_q += val_q;
            }
        }
        if s_q <= HLRECON_PROP_MIN_LOCAL_SUM {
            continue;
        }
        let ratio = (q_rgb[center_c] / s_q).clamp(HLRECON_PROP_MIN_RATIO, HLRECON_PROP_MAX_RATIO);
        let dist_sq = (dx * dx + dy * dy) as f32;
        let wt = (conf * sig_conf) / dist_sq;
        w_sum += wt;
        ratio_sum += wt * ratio;
    }
    if w_sum <= 0.0 {
        return (0.0, 0.0);
    }
    let alpha = w_sum / (w_sum + HLRECON_PROP_CONF_KNEE);
    let raw_prop = opp.unclip_sum * (ratio_sum / w_sum);
    let cap = HLRECON_PROP_MAX_RECON_MULT * tau_center.max(opp.unclip_sum);
    (raw_prop.min(cap), alpha)
}

fn cell_touches_clipped(mask: &[u8], (mw, mh): (usize, usize), (cr, cc): (usize, usize)) -> bool {
    let (ri, ci) = (
        i32::try_from(cr).unwrap_or(0),
        i32::try_from(cc).unwrap_or(0),
    );
    let (rows, cols) = (
        i32::try_from(mh).unwrap_or(0),
        i32::try_from(mw).unwrap_or(0),
    );
    for dy in -HLRECON_HALO_DILATION_CELLS..=HLRECON_HALO_DILATION_CELLS {
        let ny = ri + dy;
        if ny < 0 || ny >= rows {
            continue;
        }
        for dx in -HLRECON_HALO_DILATION_CELLS..=HLRECON_HALO_DILATION_CELLS {
            let nx = ci + dx;
            if dx * dx + dy * dy <= HALO_RADIUS_SQ
                && nx >= 0
                && nx < cols
                && mask[(ny.cast_unsigned() as usize) * mw + (nx.cast_unsigned() as usize)] != 0
            {
                return true;
            }
        }
    }
    false
}

fn reduce_halo_chroma(
    prep: &[f32],
    cfg: &BayerPrepareHlreconConfig<'_>,
    colors: [usize; 4],
    mask: &[u8],
    (mw, mh): (usize, usize),
    clip_frac: f32,
) -> [f32; 3] {
    let (w, h) = (cfg.width, cfg.height);
    let sum_q: [AtomicI64; 3] = [const { AtomicI64::new(0) }; 3];
    let counts: [AtomicI64; 3] = [const { AtomicI64::new(0) }; 3];
    let run_row = |cr: usize| {
        for cc in 0..mw {
            if mask[cr * mw + cc] != 0 || !cell_touches_clipped(mask, (mw, mh), (cr, cc)) {
                continue;
            }
            let (y0, x0) = (cr * HLRECON_MASK_CELL_SIZE, cc * HLRECON_MASK_CELL_SIZE);
            let (mut diff, mut cnt) = ([0.0_f32; 3], [0_i64; 3]);
            for py in y0..(y0 + HLRECON_MASK_CELL_SIZE).min(h) {
                for px in x0..(x0 + HLRECON_MASK_CELL_SIZE).min(w) {
                    let val = prep[py * w + px];
                    let ch = colors[((py & 1) << 1) | (px & 1)];
                    let tau = clip_frac
                        * cfg.wb_gains_rgb[ch]
                        * sample_opcode2_gain(cfg.opcode_list_2, py, px, h, w);
                    if val > HLRECON_HALO_MIN_SIGNAL_FRAC * tau && val < tau {
                        let opp = eval_opposed_3x3(prep, cfg, colors, (px, py), ch, clip_frac);
                        if !opp.any_opp_clipped {
                            diff[ch] += val - opp.ref_val;
                            cnt[ch] += 1;
                        }
                    }
                }
            }
            for ch in 0..3 {
                if cnt[ch] > 0 {
                    let q = f32_to_i64_sat(
                        (diff[ch].clamp(-CHROMA_SUM_CLAMP, CHROMA_SUM_CLAMP)
                            * HLRECON_CHROMA_FIXED_SCALE)
                            .round(),
                    );
                    let _s = sum_q[ch].fetch_add(q, Ordering::Relaxed);
                    let _c = counts[ch].fetch_add(cnt[ch], Ordering::Relaxed);
                }
            }
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    (0..mh).into_par_iter().for_each(run_row);
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    (0..mh).for_each(run_row);
    std::array::from_fn(|ch| {
        let c = counts[ch].load(Ordering::Relaxed);
        if c > 0 {
            #[expect(
                clippy::cast_precision_loss,
                reason = "48-200 MP fixed-point chroma sum and pixel counts fit losslessly in f64 (53-bit mantissa)"
            )]
            let (sq, cf) = (sum_q[ch].load(Ordering::Relaxed) as f64, c as f64);
            f64_to_f32((sq / f64::from(HLRECON_CHROMA_FIXED_SCALE)) / cf)
        } else {
            0.0
        }
    })
}

/// Linearizes a 16-bit Bayer CFA mosaic into unbounded scene-linear `f32` and executes 3-pass
/// cube-root Opposed Highlight Reconstruction (`wide::f32x8` SIMD + Rayon), escalating
/// automatically to the `GainMap`-aware multi-octave chrominance pyramid on wide clipped clusters.
#[must_use]
pub fn cpu_prepare_and_hlrecon_bayer(
    cfg: &BayerPrepareHlreconConfig<'_>,
    samples: &[u16],
) -> Vec<f32> {
    cpu_prepare_and_hlrecon_bayer_inner(
        cfg,
        samples,
        (HOT_PIXEL_DEFAULT_NOISE_A, HOT_PIXEL_DEFAULT_NOISE_B),
        1.0,
        crate::hlrecon_pyramid::HlreconConfig::DEFAULT,
    )
}

fn cpu_prepare_and_hlrecon_bayer_inner(
    cfg: &BayerPrepareHlreconConfig<'_>,
    samples: &[u16],
    noise_ab: (f32, f32),
    dpc_scale: f32,
    hlrecon: crate::hlrecon_pyramid::HlreconConfig,
) -> Vec<f32> {
    let (w, h) = (cfg.width, cfg.height);
    if w == 0 || h == 0 || samples.len() < w.saturating_mul(h) {
        return Vec::new();
    }
    let prep = prepare_linear_cfa(cfg, samples, noise_ab, dpc_scale);
    if !cfg.highlight_recon || hlrecon.mode == crate::hlrecon_pyramid::HlreconMode::Off {
        return prep;
    }
    run_bayer_hlrecon_on_prepared_cpu(cfg, &prep, hlrecon)
}

fn run_bayer_hlrecon_on_prepared_cpu(
    cfg: &BayerPrepareHlreconConfig<'_>,
    prep: &[f32],
    hlrecon: crate::hlrecon_pyramid::HlreconConfig,
) -> Vec<f32> {
    use crate::hlrecon_pyramid::HlreconMode;
    let (w, h) = (cfg.width, cfg.height);
    let colors: [usize; 4] = std::array::from_fn(|s| color_idx(cfg.cfa.cell()[s]));
    let clip_frac = hlrecon.effective_clip_frac(HLRECON_CLIP_THRESHOLD_FRAC);
    let (onset_frac, span_frac) = hlrecon.smooth_onset_and_span();
    let (mw, mh) = (
        w.div_ceil(HLRECON_MASK_CELL_SIZE),
        h.div_ceil(HLRECON_MASK_CELL_SIZE),
    );
    let mut mask = vec![0_u8; mw * mh];
    let mut any_clipped = false;
    for y in 0..h {
        let my = y / HLRECON_MASK_CELL_SIZE;
        for x in 0..w {
            let ch = colors[((y & 1) << 1) | (x & 1)];
            let tau = clip_frac
                * cfg.wb_gains_rgb[ch]
                * sample_opcode2_gain(cfg.opcode_list_2, y, x, h, w);
            if prep[y * w + x] >= tau {
                mask[my * mw + (x / HLRECON_MASK_CELL_SIZE)] |= 1_u8 << ch;
                any_clipped = true;
            }
        }
    }
    if !any_clipped {
        return prep.to_vec();
    }
    let use_pyramid = match hlrecon.mode {
        HlreconMode::Off | HlreconMode::OpposedOnly => false,
        HlreconMode::ForcePyramid => true,
        HlreconMode::AutoPyramid => {
            crate::hlrecon_pyramid::mask_u8_has_wide_clipped_cluster(&mask, (mw, mh))
        }
    };
    if use_pyramid {
        let pyr_cfg =
            crate::hlrecon_pyramid::HlreconPyramidConfig::bayer(w, h, cfg.cfa, cfg.wb_gains_rgb)
                .with_hlrecon(hlrecon);
        return pyr_cfg.reconstruct_pyramid_cpu_with_opcodes(prep, cfg.opcode_list_2);
    }
    let delta = reduce_halo_chroma(prep, cfg, colors, &mask, (mw, mh), clip_frac);
    let mut out = vec![0.0_f32; w * h];
    let apply = |(y, dst_row): (usize, &mut [f32])| {
        for (x, dst) in dst_row.iter_mut().enumerate() {
            let val = prep[y * w + x];
            let ch = colors[((y & 1) << 1) | (x & 1)];
            let tau = clip_frac
                * cfg.wb_gains_rgb[ch]
                * sample_opcode2_gain(cfg.opcode_list_2, y, x, h, w);
            let onset = onset_frac * tau;
            if val <= onset {
                *dst = val;
            } else {
                let opp = eval_opposed_3x3(prep, cfg, colors, (x, y), ch, clip_frac);
                let opposed_recon = opp.ref_val + delta[ch];
                let (prop_recon, prop_alpha) = eval_multiscale_guided_chroma_recon(
                    prep,
                    cfg,
                    colors,
                    (x, y),
                    ch,
                    opp,
                    (tau, clip_frac),
                );
                let guided_target = opposed_recon + (prop_recon - opposed_recon) * prop_alpha;
                let recon = val.max(guided_target);
                let t = ((val - onset) / (span_frac * tau).max(1.0e-6)).clamp(0.0, 1.0);
                *dst = val + (recon - val) * (t * t * (3.0 - 2.0 * t));
            }
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    out.par_chunks_exact_mut(w).enumerate().for_each(apply);
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    out.chunks_exact_mut(w).enumerate().for_each(apply);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{CFA_U16_MAX_F32, f32_round_u16};

    const TEST_W: usize = 80;
    const TEST_H: usize = 64;
    const TEST_PATCH_X0: usize = 28;
    const TEST_PATCH_Y0: usize = 20;
    const TEST_PATCH_SIDE: usize = 24;
    const TEST_GRAD_MARGIN: f32 = 12.0;
    const TEST_WB: [f32; 3] = [1.80, 1.00, 1.50];
    const TEST_BLACK: f32 = 64.0;
    const TEST_WARM_SKY: [f32; 3] = [1.38, 0.85, 0.36];
    const TEST_COOL_SKY: [f32; 3] = [0.38, 0.85, 1.24];
    const TEST_CLIP_BOOST: f32 = 1.80;
    const TEST_SAMPLE_XS: [usize; 5] = [30, 34, 38, 42, 46];
    #[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
    const TEST_MAX_PARITY_DIFF: f32 = 5.0e-4;
    const TEST_MIN_WARM_RB: f32 = 1.25;
    const TEST_MAX_COOL_RB: f32 = 0.80;
    const TEST_MIN_OVERCLIP_R: f32 = 2.00;
    const TEST_MIN_OVERCLIP_B: f32 = 1.75;
    const TEST_EPS: f32 = 1.0e-6;

    fn build_grad_24x24_bayer(cfa: BayerCfa) -> Vec<u16> {
        let span = CFA_U16_MAX_F32 - TEST_BLACK;
        let grad_w = f32::from(u16::try_from(TEST_W).unwrap_or(80)) - 2.0 * TEST_GRAD_MARGIN;
        let mut raw = vec![0_u16; TEST_W * TEST_H];
        for y in 0..TEST_H {
            let yu = u32::try_from(y).unwrap_or(0);
            for x in 0..TEST_W {
                let xu = u32::try_from(x).unwrap_or(0);
                let xf = f32::from(u16::try_from(x).unwrap_or(0));
                let u = ((xf - TEST_GRAD_MARGIN) / grad_w).clamp(0.0, 1.0);
                let in_patch = (TEST_PATCH_X0..TEST_PATCH_X0 + TEST_PATCH_SIDE).contains(&x)
                    && (TEST_PATCH_Y0..TEST_PATCH_Y0 + TEST_PATCH_SIDE).contains(&y);
                let boost = if in_patch { TEST_CLIP_BOOST } else { 1.0 };
                let rgb = [
                    (TEST_WARM_SKY[0] * (1.0 - u) + TEST_COOL_SKY[0] * u) * boost,
                    (TEST_WARM_SKY[1] * (1.0 - u) + TEST_COOL_SKY[1] * u) * boost,
                    (TEST_WARM_SKY[2] * (1.0 - u) + TEST_COOL_SKY[2] * u) * boost,
                ];
                let ch = match cfa.color_at(yu, xu) {
                    CfaColor::Red => rgb[0] / TEST_WB[0],
                    CfaColor::Green => rgb[1] / TEST_WB[1],
                    CfaColor::Blue => rgb[2] / TEST_WB[2],
                };
                raw[y * TEST_W + x] =
                    f32_round_u16(TEST_BLACK + ch.clamp(0.0, 1.0) * span, CFA_U16_MAX_F32);
            }
        }
        raw
    }

    fn read_quad_rgb(cfa_f32: &[f32], cfa: BayerCfa, qx: usize, qy: usize) -> [f32; 3] {
        let bx = qx & !1;
        let by = qy & !1;
        let mut sums = [0.0_f32; 3];
        let mut cnts = [0.0_f32; 3];
        for dy in 0..2 {
            let y = by + dy;
            let yu = u32::try_from(y).unwrap_or(0);
            for dx in 0..2 {
                let x = bx + dx;
                let xu = u32::try_from(x).unwrap_or(0);
                let c = color_idx(cfa.color_at(yu, xu));
                sums[c] += cfa_f32[y * TEST_W + x];
                cnts[c] += 1.0;
            }
        }
        [
            sums[0] / cnts[0].max(1.0),
            sums[1] / cnts[1].max(1.0),
            sums[2] / cnts[2].max(1.0),
        ]
    }

    #[test]
    fn multiscale_guided_hlrecon_recovers_wide_24x24_interior_chromaticity_across_all_cfas() {
        #[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
        let gpu_pipe = match gpu_compute::vulkan::Context::builder().build() {
            Ok(vk) => Some(
                crate::gpu::RawDevelopGpuPipeline::new(std::sync::Arc::new(vk))
                    .expect("compile raw-develop WGSL pipeline"),
            ),
            Err(err) => {
                eprintln!("skipping GPU parity in prepare_hlrecon unit test: {err}");
                None
            }
        };

        let cy = TEST_PATCH_Y0 + TEST_PATCH_SIDE / 2;
        for cfa in BayerCfa::ALL {
            let raw = build_grad_24x24_bayer(cfa);
            let cfg = BayerPrepareHlreconConfig {
                width: TEST_W,
                height: TEST_H,
                cfa,
                phase_black_levels: [TEST_BLACK; 4],
                phase_white_levels: [CFA_U16_MAX_F32; 4],
                wb_gains_rgb: TEST_WB,
                kappa_rgb: [1.0; 3],
                opcode_list_2: &[],
                hot_pixel_filter: true,
                highlight_recon: true,
            };
            let cpu = cpu_prepare_and_hlrecon_bayer(&cfg, &raw);
            let warm_deep = read_quad_rgb(&cpu, cfa, TEST_SAMPLE_XS[0], cy);
            let cool_deep = read_quad_rgb(&cpu, cfa, TEST_SAMPLE_XS[4], cy);
            assert!(
                warm_deep[0] > TEST_MIN_OVERCLIP_R,
                "{cfa:?} warm 24x24 interior must reconstruct R above clip ceiling: {warm_deep:?}"
            );
            assert!(
                cool_deep[2] > TEST_MIN_OVERCLIP_B,
                "{cfa:?} cool 24x24 interior must reconstruct B above clip ceiling: {cool_deep:?}"
            );

            let ratios: Vec<f32> = TEST_SAMPLE_XS
                .iter()
                .map(|&qx| {
                    let rgb = read_quad_rgb(&cpu, cfa, qx, cy);
                    rgb[0] / rgb[2].max(TEST_EPS)
                })
                .collect();
            for pair in ratios.windows(2) {
                assert!(
                    pair[0] > pair[1],
                    "{cfa:?} R/B must decrease monotonically warm->cool: {ratios:?}"
                );
            }
            assert!(
                ratios[0] > TEST_MIN_WARM_RB && ratios[ratios.len() - 1] < TEST_MAX_COOL_RB,
                "{cfa:?} warm->cool chromaticity span collapsed: {ratios:?}"
            );

            #[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
            if let Some(ref gpu) = gpu_pipe {
                let gpu_out = gpu
                    .prepare_and_hlrecon_bayer(&cfg, &raw)
                    .expect("GPU prepare_and_hlrecon_bayer");
                let max_diff = cpu
                    .iter()
                    .zip(&gpu_out)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0_f32, f32::max);
                assert!(
                    max_diff < TEST_MAX_PARITY_DIFF,
                    "{cfa:?} GPU vs CPU multiscale hlrecon drift {max_diff:.6} >= {TEST_MAX_PARITY_DIFF}"
                );
            }
        }
    }
}
