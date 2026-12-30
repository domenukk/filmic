//! Shared up-to-7-octave (`L0..=L6`, or 3-octave `L0..L2` on tiny `< 16 px` frames) Burt-Adelson
//! `B3`-spline linear pre-tonemap pyramid (`wide::f32x8` SIMD + `rayon`), paired 1:1 with
//! `src/shaders/multiscale_pyramid.tmpl.wgsl`.
//!
//! Drives four unified linear-light stages (plus pre-pyramid `Negadoctor` inversion when active):
//! 1. **9-Exponential `OpticalMistProfile` PSF** (`optical_mist_strength > 0.0`): 7-octave RGB
//!    Burt-Adelson scatter with exact `1:1` flat-field neutrality, `scale`/`warmth`, and `log2`
//!    commercial mist stops, blooming unbounded HDR speculars before tone mapping.
//! 2. **9-Band EIGF Tone Equalizer** (`local_tonemap_strength > 0.0`): He-Sun-Tang (2013)
//!    edge-independent guided log2-luminance base modulating exposure across `[-8 EV .. 0 EV]`.
//! 3. **Halo-Free Multiplicative Clarity & Micro-Texture** (`clarity != 0.0`): Multi-octave
//!    Laplacian detail gated by the DNG Poisson-Gaussian Wiener noise floor and range guard.
//! 4. **Multi-Bounce (`1..=6`) Scene-Linear Red-Transmission Halation** (`halation_amount > 0.0`):
//!    Supports both legacy 3-bounce additive scatter (`0-ULP` stock default) and geometric-`rho`
//!    multi-bounce `(raw + hs * hal) / (1 + hs)` energy-conserving halation with `L0` pre-scatter.

mod cpu;
mod filters;
mod mist_cpu;

pub use cpu::{
    apply_flat_field_tone_eq_rgb, apply_multiscale_pyramid_cpu,
    apply_multiscale_pyramid_in_place_cpu,
};
use gpu_compute::layout::ShaderType;
pub use mist_cpu::{apply_optical_mist_pyramid_in_place_cpu, mist_octave_count_for_dims};

use crate::{
    color_science::{
        NegativeScanConfig, OpticalMistParams, compute_multibounce_halation_weights,
        is_legacy_default_halation,
    },
    constants::{
        DEFAULT_HALATION_BOUNCES, HALATION_BOUNCE_DECAY_RHO, LUMA_B, LUMA_G, LUMA_R,
        MAX_HALATION_BOUNCES, MIN_HALATION_BOUNCES, PYRAMID_6_OCTAVES, PYRAMID_FAST_FIR_HALO_PX,
        PYRAMID_FAST_OCTAVES, PYRAMID_FIR_HALO_PX, PYRAMID_HIGH_MP_SCALE_L5,
        PYRAMID_HIGH_MP_SCALE_L6, PYRAMID_MAX_OCTAVES, PYRAMID_MIN_DIM_FOR_5_OCTAVES,
        PYRAMID_MIN_DIM_FOR_6_OCTAVES, PYRAMID_MIN_DIM_FOR_7_OCTAVES, PYRAMID_STANDARD_OCTAVES,
        REC2020_LUMA_B, REC2020_LUMA_G, REC2020_LUMA_R, RGB_CHANNELS, TONE_EQ_ACTIVE_EPS,
        TONE_EQ_EDGE_SIGMA_EV,
    },
    gpu_compute_kernels::FilmSimUniforms,
    pipeline::dng_opcode::DngNoiseModel,
    presets::{FilmStockId, StockSensitometry, resolve_recipe_film_gauge_mm},
    recipe::FilmRecipe,
};

/// `MultiscalePyramidUniforms::flags[2]` selector for log2-luma + EIGF + clarity + halation.
pub const PYRAMID_SUB_MODE_LUMA_HALATION: u32 = 0;
/// `MultiscalePyramidUniforms::flags[2]` selector for full-RGB 7-octave `OpticalMistProfile`.
pub const PYRAMID_SUB_MODE_OPTICAL_MIST: u32 = 1;
/// `MultiscalePyramidUniforms::flags[3]` bit 0: energy-conserving `(raw + hs*hal)/(1 + hs)` mode.
pub const PYRAMID_MODE_BIT_HAL_ENERGY_CONSERVING: u32 = 1;
/// `MultiscalePyramidUniforms::flags[3]` bit 1: apply Beer-Lambert `Negadoctor` inversion on read.
pub const PYRAMID_MODE_BIT_NEG_SCAN: u32 = 1 << 1;

pub(super) const DEFAULT_HALATION_TINT: [f32; 3] = [1.0, 0.26, 0.04];
pub(super) const CLARITY_ACTIVE_EPS: f32 = 1.0e-5;
pub(super) const HALATION_EXPOSURE_GAIN_FLOOR: f32 = 1.0e-4;

const REFERENCE_SPATIAL_SCALE: f32 = 1.0;
const REFERENCE_LONG_EDGE_F32: f32 = 1080.0;
const MIN_PYRAMID_OCTAVE_SHIFT: f32 = -1.0;
const MIN_HALATION_OCTAVE_SHIFT: f32 = 0.0;
const MAX_PYRAMID_OCTAVE_SHIFT: f32 = 3.0;
const PYRAMID_SHIFT_DEADBAND: f32 = 1.0e-4;
const HALATION_EXPOSURE_MIN_EV: f32 = -8.0;
const HALATION_EXPOSURE_MAX_EV: f32 = 8.0;
const HIGH_MP_L5_LONG_EDGE: u32 = 2_430;
const HIGH_MP_L6_LONG_EDGE: u32 = 4_320;
const BASE_HALATION_WEIGHTS_7: [f32; PYRAMID_MAX_OCTAVES] =
    [0.00, 0.50, 0.32, 0.18, 0.00, 0.00, 0.00];
const BASE_DETAIL_WEIGHTS_6: [f32; PYRAMID_MAX_OCTAVES - 1] = [0.30, 0.45, 0.25, 0.00, 0.00, 0.00];
const BASE_EIGF_WEIGHTS_6: [f32; PYRAMID_MAX_OCTAVES - 1] = [0.00, 0.00, 0.20, 0.40, 0.00, 0.00];

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "bounded small octave indices (0..=6) and clamped [-1.0, 3.0] shifts fit losslessly"
)]
fn shift_octave_weights_slice(
    base: &[f32],
    active_len: usize,
    octave_shift: f32,
    conserve_boundary_mass: bool,
    min_octave_idx: usize,
) -> [f32; PYRAMID_MAX_OCTAVES] {
    let mut out = [0.0_f32; PYRAMID_MAX_OCTAVES];
    let n = active_len.min(base.len()).min(PYRAMID_MAX_OCTAVES);
    if n <= 1 || octave_shift.abs() <= PYRAMID_SHIFT_DEADBAND {
        if conserve_boundary_mass && base.len() > n {
            out[..n].copy_from_slice(&base[..n]);
            let tail_sum: f32 = base[n..].iter().sum();
            out[n - 1] += tail_sum;
        } else {
            out[..n].copy_from_slice(&base[..n]);
        }
        return out;
    }
    let min_idx = min_octave_idx.min(n - 1);
    let min_idx_f = min_idx as f32;
    let max_idx_f = (n - 1) as f32;
    let iter_len = if conserve_boundary_mass {
        base.len()
    } else {
        n
    };
    for (idx, &weight) in base.iter().take(iter_len).enumerate() {
        if weight == 0.0 {
            continue;
        }
        let raw_pos = (idx as f32) + octave_shift;
        if conserve_boundary_mass {
            let pos = raw_pos.clamp(min_idx_f, max_idx_f);
            let lo = (pos.floor() as usize).clamp(min_idx, n - 1);
            let hi = (lo + 1).min(n - 1);
            let frac = pos - (lo as f32);
            out[lo] += weight * (1.0 - frac);
            out[hi] += weight * frac;
        } else if raw_pos >= min_idx_f {
            let lo = raw_pos.floor() as usize;
            let frac = raw_pos - (lo as f32);
            if lo < n {
                out[lo] += weight * (1.0 - frac);
            }
            if lo + 1 < n {
                out[lo + 1] += weight * frac;
            }
        }
    }
    out
}

/// Input/output transfer-curve domain of the plane passed to `multiscale_pyramid`.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MultiscalePyramidDomain {
    /// Unbounded linear light (`is_raw == 1`).
    Linear = 0,
    /// IEC 61966-2-1 OETF-encoded (`is_raw == 0`, `log_mode != 2`).
    SrgbOetf = 1,
    /// `log2(lin + 1)` encoded (`is_raw == 0`, `log_mode == 2`).
    Log2Curve = 2,
}

/// Per-octave expansion & accumulation weights `(eigf_blend_w, hal_bounce_w, detail_band_w)`.
#[derive(Debug, Clone, Copy)]
pub struct PyramidExpandStepWeights {
    pub eigf_blend_w: f32,
    pub hal_bounce_w: f32,
    pub detail_band_w: f32,
    pub top_hal_seed_w: f32,
}

/// 192-byte (`12 × 16`B) GPU uniform block matching `struct MultiscalePyramidUniforms` in
/// `src/shaders/multiscale_pyramid.tmpl.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct MultiscalePyramidUniforms {
    pub dims: [u32; 4],
    pub flags: [u32; 4],
    pub luma_and_eigf: [f32; 4],
    pub weights_and_ltm: [f32; 4],
    pub grade_and_noise: [f32; 4],
    pub halation_tint: [f32; 4],
    pub tone_eq_controls: [f32; 4],
    /// `[mist_cur_w_r, mist_cur_w_g, mist_cur_w_b, mist_scatter_fraction]`.
    pub mist_cur_weights: [f32; 4],
    /// `[mist_top_w_r, mist_top_w_g, mist_top_w_b, 0.0]`.
    pub mist_top_weights: [f32; 4],
    /// `[neg_dmin_r, neg_dmin_g, neg_dmin_b, neg_density_offset]`.
    pub neg_dmin_and_offset: [f32; 4],
    /// `[neg_d_max, neg_paper_gamma, neg_print_exposure, neg_paper_toe]`.
    pub neg_curve_params: [f32; 4],
    /// `[neg_paper_shoulder, 0.0, 0.0, 0.0]`.
    pub neg_extra_params: [f32; 4],
}

/// Shared CPU/GPU configuration for the up-to-7-octave multi-scale pyramid stage.
#[derive(Debug, Clone, Copy)]
pub struct MultiscalePyramidConfig {
    pub domain: MultiscalePyramidDomain,
    pub luma_weights: [f32; RGB_CHANNELS],
    pub local_tonemap_strength: f32,
    /// Scene-linear Tone Equalizer shadow-zone recovery/deepening (`[-1.0, 1.0]`).
    pub tone_eq_shadows: f32,
    /// Scene-linear Tone Equalizer highlight-zone recovery (`[0.0, 1.0]`).
    pub tone_eq_highlights: f32,
    pub clarity: f32,
    pub halation_amount: f32,
    pub halation_tint: [f32; RGB_CHANNELS],
    pub halation_bounces: u32,
    pub halation_energy_conserving: bool,
    pub noise_a: f32,
    pub noise_b: f32,
    pub spatial_scale: f32,
    /// Exact unclamped full-frame long edge in pixels (`0` = infer from `spatial_scale`/`dims`).
    pub full_long_edge_px: u32,
    /// Post-exposure linear gain (`2^exposure_compensation` for linear RAW, `1.0` otherwise).
    pub halation_exposure_gain: f32,
    /// Linear pre-tonemap 9-exponential [`OpticalMistParams`] (inactive when `strength <= 0`).
    pub optical_mist: OpticalMistParams,
    /// Pre-pyramid Beer-Lambert `Negadoctor` inversion (executed before mist/ToneEq/halation).
    pub negative_scan: NegativeScanConfig,
    /// Smooth `C¹` exponential pre-halation/mist highlight expansion for clipped/SDR frames (`[0, 1]`).
    pub halation_highlight_boost: f32,
}

impl MultiscalePyramidConfig {
    /// Returns `true` when any pyramid-driven effect (`optical_mist_strength`,
    /// `local_tonemap_strength`, scene-linear `shadow_lift`/`highlight_rolloff` Tone Equalizer,
    /// `clarity`, or `halation_amount`) is active.
    #[inline]
    #[must_use]
    pub fn has_active_stages(recipe: &FilmRecipe) -> bool {
        recipe.has_active_optical_mist()
            || recipe.local_tonemap_strength > 0.0
            || (recipe.is_raw.is_raw()
                && (recipe.shadow_lift.abs() > TONE_EQ_ACTIVE_EPS
                    || recipe.highlight_rolloff > TONE_EQ_ACTIVE_EPS))
            || recipe.clarity.abs() > CLARITY_ACTIVE_EPS
            || recipe.halation_amount > 0.0
    }

    /// Resolves active pyramid octave count from frame dimensions alone.
    #[inline]
    #[must_use]
    pub const fn octave_count_for_dims(width: u32, height: u32) -> usize {
        let min_dim = if width < height { width } else { height };
        let max_dim = if width > height { width } else { height };
        if min_dim < PYRAMID_MIN_DIM_FOR_5_OCTAVES {
            PYRAMID_FAST_OCTAVES
        } else if max_dim >= HIGH_MP_L6_LONG_EDGE && min_dim >= PYRAMID_MIN_DIM_FOR_7_OCTAVES {
            PYRAMID_MAX_OCTAVES
        } else if max_dim >= HIGH_MP_L5_LONG_EDGE && min_dim >= PYRAMID_MIN_DIM_FOR_6_OCTAVES {
            PYRAMID_6_OCTAVES
        } else {
            PYRAMID_STANDARD_OCTAVES
        }
    }

    /// Resolves the maximum active pyramid octave count (`3..=7`) across both luma/halation
    /// (including explicit `5..=6`-bounce multi-bounce halation) and linear pre-tonemap 7-octave
    /// `OpticalMistProfile` so tiled alignment strides and FIR source halos cover every active
    /// octave without inflating non-mist / low-bounce recipes.
    #[inline]
    #[must_use]
    pub fn required_octaves_for_recipe(width: u32, height: u32, recipe: &FilmRecipe) -> usize {
        let mut octaves = Self::octave_count_for_dims(width, height);
        let mist_cap = mist_octave_count_for_dims(width, height);
        if recipe.has_active_optical_mist() {
            octaves = octaves.max(mist_cap);
        }
        if recipe.halation_amount > 0.0
            && !is_legacy_default_halation(
                recipe.halation_bounces,
                recipe.halation_energy_conserving.is_energy_conserving(),
            )
        {
            let bounces = if recipe.halation_bounces == 0 {
                DEFAULT_HALATION_BOUNCES
            } else {
                recipe
                    .halation_bounces
                    .clamp(MIN_HALATION_BOUNCES, MAX_HALATION_BOUNCES)
            };
            let requested = (bounces as usize) + 1;
            octaves = octaves.max(requested.min(mist_cap));
        }
        octaves
    }

    /// Resolves active luma/halation pyramid octave count using tile/frame dimensions, full-frame
    /// `spatial_scale`, and explicit multi-bounce halation depth (`1..=6` bounces).
    #[inline]
    #[must_use]
    pub fn active_octave_count(&self, width: u32, height: u32) -> usize {
        let min_dim = width.min(height);
        if min_dim < PYRAMID_MIN_DIM_FOR_5_OCTAVES {
            return PYRAMID_FAST_OCTAVES;
        }
        let scale = if self.spatial_scale.is_finite() && self.spatial_scale > 0.0 {
            self.spatial_scale
        } else {
            REFERENCE_SPATIAL_SCALE
        };
        let base_oct = if scale >= PYRAMID_HIGH_MP_SCALE_L6
            && min_dim >= PYRAMID_MIN_DIM_FOR_7_OCTAVES
        {
            PYRAMID_MAX_OCTAVES
        } else if scale >= PYRAMID_HIGH_MP_SCALE_L5 && min_dim >= PYRAMID_MIN_DIM_FOR_6_OCTAVES {
            PYRAMID_6_OCTAVES
        } else {
            PYRAMID_STANDARD_OCTAVES
        };
        if self.halation_amount > 0.0
            && !is_legacy_default_halation(self.halation_bounces, self.halation_energy_conserving)
        {
            let requested = (self
                .halation_bounces
                .clamp(MIN_HALATION_BOUNCES, MAX_HALATION_BOUNCES)
                as usize)
                + 1;
            let cap = mist_octave_count_for_dims(width, height);
            base_oct.max(requested.min(cap))
        } else {
            base_oct
        }
    }

    /// Resolves full-frame long-edge pixels for gauge-invariant optical mist projection.
    #[inline]
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped positive pixel dimension fits in u32"
    )]
    pub fn resolved_mist_long_edge_px(&self, width: u32, height: u32) -> u32 {
        if self.full_long_edge_px > 0 {
            return self.full_long_edge_px;
        }
        let tile_max = width.max(height).max(1);
        if !self.spatial_scale.is_finite() || self.spatial_scale <= 0.0 {
            return tile_max;
        }
        let from_scale = (self.spatial_scale * REFERENCE_LONG_EDGE_F32)
            .round()
            .clamp(1.0, 65_535.0) as u32;
        from_scale.max(tile_max)
    }

    /// Returns the exact FIR source halo radius (`80` or `20` px) required for 0-seam ROI tiling.
    #[inline]
    #[must_use]
    pub const fn fir_halo_px_for_dims(width: u32, height: u32) -> u32 {
        if Self::octave_count_for_dims(width, height) >= PYRAMID_STANDARD_OCTAVES {
            PYRAMID_FIR_HALO_PX
        } else {
            PYRAMID_FAST_FIR_HALO_PX
        }
    }

    /// Computes per-octave `(width, height)` pyramid dimensions from `L0 = (width, height)`.
    #[must_use]
    pub fn compute_octave_dims(
        width: u32,
        height: u32,
        num_octaves: usize,
    ) -> [(u32, u32); PYRAMID_MAX_OCTAVES] {
        let mut dims = [(1_u32, 1_u32); PYRAMID_MAX_OCTAVES];
        let capped = num_octaves.clamp(PYRAMID_FAST_OCTAVES, PYRAMID_MAX_OCTAVES);
        dims[0] = (width.max(1), height.max(1));
        for lvl in 1..capped {
            let (pw, ph) = dims[lvl - 1];
            dims[lvl] = (pw.div_ceil(2).max(1), ph.div_ceil(2).max(1));
        }
        dims
    }

    /// Builds [`Self`] from `recipe`, frame `full_dims`, optional `stock_id`, optional `dng_noise`,
    /// and `is_rec2020_working_space`.
    #[must_use]
    pub fn from_recipe(
        recipe: &FilmRecipe,
        full_dims: (u32, u32),
        stock_id: Option<FilmStockId>,
        dng_noise: Option<DngNoiseModel>,
        is_rec2020_working_space: bool,
    ) -> Self {
        let uniforms = FilmSimUniforms::from_recipe(recipe, full_dims, stock_id);
        let (noise_a, noise_b) = dng_noise.map_or((uniforms.noise_a, uniforms.noise_b), |m| {
            (m.noise_a, m.noise_b)
        });
        let sens = StockSensitometry::resolve(recipe, stock_id);
        Self::from_resolved_parts(
            recipe,
            sens.halation_tint,
            (noise_a, noise_b),
            is_rec2020_working_space,
            uniforms.spatial_scale,
        )
        .with_film_gauge_mm(uniforms.film_gauge_mm)
        .with_full_long_edge_px(full_dims.0.max(full_dims.1))
    }

    /// Builds [`Self`] directly from resolved `recipe`, `halation_tint`, `(noise_a, noise_b)`,
    /// working-space flag, and full-frame `spatial_scale` (`max(full_w, full_h) / 1080.0`).
    #[must_use]
    pub fn from_resolved_parts(
        recipe: &FilmRecipe,
        raw_tint: [f32; RGB_CHANNELS],
        (noise_a, noise_b): (f32, f32),
        is_rec2020_working_space: bool,
        spatial_scale: f32,
    ) -> Self {
        let domain = if recipe.is_raw.is_raw() {
            MultiscalePyramidDomain::Linear
        } else if recipe.log_mode == crate::recipe::SensorLogMode::AcesCct {
            MultiscalePyramidDomain::Log2Curve
        } else {
            MultiscalePyramidDomain::SrgbOetf
        };
        let luma_weights = if is_rec2020_working_space {
            [REC2020_LUMA_R, REC2020_LUMA_G, REC2020_LUMA_B]
        } else {
            [LUMA_R, LUMA_G, LUMA_B]
        };
        let halation_tint = if raw_tint[0] <= 0.0 && raw_tint[1] <= 0.0 && raw_tint[2] <= 0.0 {
            DEFAULT_HALATION_TINT
        } else {
            raw_tint
        };
        let safe_scale = if spatial_scale.is_finite() && spatial_scale > 0.0 {
            spatial_scale
        } else {
            REFERENCE_SPATIAL_SCALE
        };
        let halation_exposure_gain = if domain == MultiscalePyramidDomain::Linear
            && recipe.exposure_compensation.is_finite()
        {
            recipe
                .exposure_compensation
                .clamp(HALATION_EXPOSURE_MIN_EV, HALATION_EXPOSURE_MAX_EV)
                .exp2()
        } else {
            1.0
        };
        let (tone_eq_shadows, tone_eq_highlights) = if domain == MultiscalePyramidDomain::Linear {
            let sh = if recipe.shadow_lift.is_finite() {
                recipe.shadow_lift.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let hi = if recipe.highlight_rolloff.is_finite() {
                recipe.highlight_rolloff.clamp(0.0, 1.0)
            } else {
                0.0
            };
            (sh, hi)
        } else {
            (0.0, 0.0)
        };
        let gauge_mm = resolve_recipe_film_gauge_mm(recipe);
        let bounces = if recipe.halation_bounces == 0 {
            DEFAULT_HALATION_BOUNCES
        } else {
            recipe
                .halation_bounces
                .clamp(MIN_HALATION_BOUNCES, MAX_HALATION_BOUNCES)
        };
        Self {
            domain,
            luma_weights,
            local_tonemap_strength: recipe.local_tonemap_strength.clamp(0.0, 1.0),
            tone_eq_shadows,
            tone_eq_highlights,
            clarity: recipe.clarity.clamp(-1.0, 1.0),
            halation_amount: recipe.halation_amount.clamp(0.0, 1.0),
            halation_tint,
            halation_bounces: bounces,
            halation_energy_conserving: recipe.halation_energy_conserving.is_energy_conserving(),
            noise_a: noise_a.max(0.0),
            noise_b: noise_b.max(0.0),
            spatial_scale: safe_scale,
            full_long_edge_px: 0,
            halation_exposure_gain,
            optical_mist: recipe.optical_mist_params(gauge_mm),
            negative_scan: recipe.effective_negative_scan_config(),
            halation_highlight_boost: if recipe.halation_highlight_boost.is_finite() {
                recipe.halation_highlight_boost.clamp(0.0, 1.0)
            } else {
                0.0
            },
        }
    }

    /// Overrides the exact full-frame long-edge pixel count for `OpticalMistProfile` projection.
    #[inline]
    #[must_use]
    pub const fn with_full_long_edge_px(mut self, full_long_edge_px: u32) -> Self {
        self.full_long_edge_px = full_long_edge_px;
        self
    }

    /// Overrides the physical film-gate width in millimetres on `self.optical_mist`.
    #[inline]
    #[must_use]
    pub const fn with_film_gauge_mm(mut self, film_gauge_mm: f32) -> Self {
        if film_gauge_mm.is_finite() && film_gauge_mm > 0.0 {
            self.optical_mist.film_gauge_mm = film_gauge_mm;
        }
        self
    }

    /// Overrides the pre-pyramid [`NegativeScanConfig`] (e.g. from explicit `FilmSimUniforms`).
    #[inline]
    #[must_use]
    pub const fn with_negative_scan(mut self, negative_scan: NegativeScanConfig) -> Self {
        self.negative_scan = negative_scan;
        self
    }

    /// Returns `true` when any Tone Equalizer control is non-zero.
    #[inline]
    #[must_use]
    pub fn has_tone_eq(&self) -> bool {
        self.local_tonemap_strength > 0.0
            || self.tone_eq_shadows.abs() > TONE_EQ_ACTIVE_EPS
            || self.tone_eq_highlights > TONE_EQ_ACTIVE_EPS
    }

    /// Returns `true` when linear pre-tonemap 9-exponential `OpticalMistProfile` is active.
    #[inline]
    #[must_use]
    pub fn has_optical_mist(&self) -> bool {
        self.optical_mist.is_active()
    }

    /// Returns `true` when Tone Equalizer, Clarity, or Halation requires the luma/hal pyramid.
    #[inline]
    #[must_use]
    pub fn has_luma_or_halation(&self) -> bool {
        self.has_tone_eq() || self.clarity.abs() > CLARITY_ACTIVE_EPS || self.halation_amount > 0.0
    }

    /// Returns `true` when at least one pyramid sub-stage has non-zero strength.
    #[inline]
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.has_optical_mist() || self.has_luma_or_halation()
    }

    /// Canonical `1080p` (`spatial_scale == 1.0`) weights for `expand_step` targeting `dst_lvl`.
    #[inline]
    #[must_use]
    pub const fn expand_step_weights(
        num_octaves: usize,
        dst_lvl: usize,
    ) -> PyramidExpandStepWeights {
        if num_octaves >= PYRAMID_STANDARD_OCTAVES {
            let (eigf_blend_w, hal_bounce_w, detail_band_w) = match dst_lvl {
                3 => (0.40, 0.18, 0.00),
                2 => (0.20, 0.32, 0.25),
                1 => (0.00, 0.50, 0.45),
                0 => (0.00, 0.00, 0.30),
                _ => (0.00, 0.00, 0.00),
            };
            PyramidExpandStepWeights {
                eigf_blend_w,
                hal_bounce_w,
                detail_band_w,
                top_hal_seed_w: 0.0,
            }
        } else {
            let (eigf_blend_w, hal_bounce_w, detail_band_w) = match dst_lvl {
                1 => (0.35, 0.62, 0.55),
                _ => (0.00, 0.00, 0.45),
            };
            PyramidExpandStepWeights {
                eigf_blend_w,
                hal_bounce_w,
                detail_band_w,
                top_hal_seed_w: 0.38,
            }
        }
    }

    /// Resolution-invariant `expand_step` weights for `dst_lvl`, supporting both legacy 3-bounce
    /// stock defaults (`0-ULP` unchanged) and configurable `1..=6` geometric-`rho` multi-bounce
    /// halation with optional `L0` pre-halation micro-scatter.
    #[must_use]
    pub fn scaled_expand_step_weights(
        &self,
        num_octaves: usize,
        dst_lvl: usize,
    ) -> PyramidExpandStepWeights {
        let legacy_hal =
            is_legacy_default_halation(self.halation_bounces, self.halation_energy_conserving);
        if num_octaves < PYRAMID_STANDARD_OCTAVES {
            return Self::expand_step_weights(num_octaves, dst_lvl);
        }
        let unit_scale = !self.spatial_scale.is_finite()
            || self.spatial_scale <= 0.0
            || (self.spatial_scale - REFERENCE_SPATIAL_SCALE).abs() <= PYRAMID_SHIFT_DEADBAND;
        if legacy_hal && unit_scale {
            return Self::expand_step_weights(num_octaves, dst_lvl);
        }
        let active = num_octaves.clamp(PYRAMID_STANDARD_OCTAVES, PYRAMID_MAX_OCTAVES);
        let expand_steps = active - 1;
        let octave_shift = if unit_scale {
            0.0
        } else {
            self.spatial_scale
                .log2()
                .clamp(MIN_PYRAMID_OCTAVE_SHIFT, MAX_PYRAMID_OCTAVE_SHIFT)
        };
        let hal_shift = octave_shift.max(MIN_HALATION_OCTAVE_SHIFT);
        let (base_hal, min_hal_idx) = if legacy_hal {
            (BASE_HALATION_WEIGHTS_7, 1)
        } else {
            (
                compute_multibounce_halation_weights(
                    self.halation_bounces,
                    HALATION_BOUNCE_DECAY_RHO,
                    self.halation_energy_conserving,
                ),
                usize::from(!self.halation_energy_conserving),
            )
        };
        let hal = shift_octave_weights_slice(&base_hal, active, hal_shift, true, min_hal_idx);
        let det =
            shift_octave_weights_slice(&BASE_DETAIL_WEIGHTS_6, expand_steps, octave_shift, true, 0);
        let eigf =
            shift_octave_weights_slice(&BASE_EIGF_WEIGHTS_6, expand_steps, octave_shift, false, 0);
        let lvl = dst_lvl.min(expand_steps - 1);
        PyramidExpandStepWeights {
            eigf_blend_w: eigf[lvl],
            hal_bounce_w: hal[lvl],
            detail_band_w: det[lvl],
            top_hal_seed_w: hal[expand_steps],
        }
    }

    const fn mode_bits(&self, apply_neg_scan: bool) -> u32 {
        let hal_bit = if self.halation_energy_conserving {
            PYRAMID_MODE_BIT_HAL_ENERGY_CONSERVING
        } else {
            0
        };
        let neg_bit = if apply_neg_scan && self.negative_scan.enabled {
            PYRAMID_MODE_BIT_NEG_SCAN
        } else {
            0
        };
        hal_bit | neg_bit
    }

    /// Packs a GPU [`MultiscalePyramidUniforms`] for `(src_dims, dst_dims)`, `step`, and explicit
    /// `apply_neg_scan` control (ensuring single pre-pyramid negative inversion when chained).
    #[must_use]
    pub const fn to_gpu_uniforms_with_neg(
        &self,
        src_dims: (u32, u32),
        dst_dims: (u32, u32),
        is_top_seed: bool,
        step: PyramidExpandStepWeights,
        apply_neg_scan: bool,
    ) -> MultiscalePyramidUniforms {
        let neg = self.negative_scan;
        MultiscalePyramidUniforms {
            dims: [src_dims.0, src_dims.1, dst_dims.0, dst_dims.1],
            flags: [
                self.domain as u32,
                is_top_seed as u32,
                PYRAMID_SUB_MODE_LUMA_HALATION,
                self.mode_bits(apply_neg_scan),
            ],
            luma_and_eigf: [
                self.luma_weights[0],
                self.luma_weights[1],
                self.luma_weights[2],
                step.eigf_blend_w,
            ],
            weights_and_ltm: [
                step.hal_bounce_w,
                step.detail_band_w,
                step.top_hal_seed_w,
                self.local_tonemap_strength,
            ],
            grade_and_noise: [
                self.clarity,
                self.halation_amount,
                self.noise_a,
                self.noise_b,
            ],
            halation_tint: [
                self.halation_tint[0],
                self.halation_tint[1],
                self.halation_tint[2],
                self.halation_exposure_gain,
            ],
            tone_eq_controls: [
                self.tone_eq_shadows,
                self.tone_eq_highlights,
                1.0 / TONE_EQ_EDGE_SIGMA_EV,
                0.0,
            ],
            mist_cur_weights: [0.0; 4],
            mist_top_weights: [0.0; 4],
            neg_dmin_and_offset: [
                neg.dmin_rgb[0],
                neg.dmin_rgb[1],
                neg.dmin_rgb[2],
                neg.density_offset,
            ],
            neg_curve_params: [
                neg.d_max,
                neg.paper_gamma,
                neg.print_exposure,
                neg.paper_toe,
            ],
            neg_extra_params: [neg.paper_shoulder, self.halation_highlight_boost, 0.0, 0.0],
        }
    }

    /// Packs a GPU [`MultiscalePyramidUniforms`] struct for `(src_dims, dst_dims)` and `step`.
    #[must_use]
    pub const fn to_gpu_uniforms(
        &self,
        src_dims: (u32, u32),
        dst_dims: (u32, u32),
        is_top_seed: bool,
        step: PyramidExpandStepWeights,
    ) -> MultiscalePyramidUniforms {
        self.to_gpu_uniforms_with_neg(src_dims, dst_dims, is_top_seed, step, true)
    }

    /// Packs a GPU [`MultiscalePyramidUniforms`] for `PYRAMID_SUB_MODE_OPTICAL_MIST` passes.
    #[must_use]
    pub const fn to_mist_gpu_uniforms(
        &self,
        src_dims: (u32, u32),
        dst_dims: (u32, u32),
        is_top_seed: bool,
        cur_w: [f32; RGB_CHANNELS],
        top_w: [f32; RGB_CHANNELS],
        scatter_fraction: f32,
    ) -> MultiscalePyramidUniforms {
        let zero_step = PyramidExpandStepWeights {
            eigf_blend_w: 0.0,
            hal_bounce_w: 0.0,
            detail_band_w: 0.0,
            top_hal_seed_w: 0.0,
        };
        let mut u = self.to_gpu_uniforms_with_neg(src_dims, dst_dims, is_top_seed, zero_step, true);
        u.flags[2] = PYRAMID_SUB_MODE_OPTICAL_MIST;
        u.mist_cur_weights = [cur_w[0], cur_w[1], cur_w[2], scatter_fraction];
        u.mist_top_weights = [top_w[0], top_w[1], top_w[2], 0.0];
        u
    }
}
