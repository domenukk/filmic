//! Clean-room Fast Local Laplacian Pyramid (`llap`, Paris–Hasinoff–Kautz 2011 / Aubry et al. 2014)
//! plus unified `S79.5b-2` pre-tonemap scene-linear configuration, GPU uniform builders, and CPU
//! reference execution chaining `DarkChannelGuided` dehaze, oriented Beer–Lambert `grad_nd`,
//! `multiscale_pyramid`, and `FastLocalLaplacian` with zero duplicate negative-scan inversion.

mod airlight_pyramid;
mod cpu;

use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
};

pub use cpu::{
    LocalLaplacianScratch, apply_local_laplacian_cpu, apply_local_laplacian_in_place_with_scratch,
};
use gpu_compute::layout::ShaderType;
use lens_optics::{
    AIRLIGHT_MAX_CHANNEL, AIRLIGHT_MIN_CHANNEL, DEFAULT_GUIDED_FILTER_EPS,
    DEFAULT_GUIDED_FILTER_RADIUS, DEFAULT_GUIDED_MIN_TRANSMISSION, DEFAULT_GUIDED_PATCH_RADIUS,
    DEFAULT_SKY_GUARD_END, DEFAULT_SKY_GUARD_START, GraduatedNdConfig, GuidedDehazeConfig,
    GuidedDehazeScratch, apply_graduated_nd_pixel, apply_graduated_nd_plane_simd,
    apply_guided_dehaze_plane_with_scratch, estimate_guided_dehaze_airlight,
};

use crate::{
    color_science::{
        MultiscalePyramidConfig, MultiscalePyramidDomain, NegativeScanConfig,
        apply_multiscale_pyramid_cpu, apply_negative_scan_inversion_scalar_rgb,
    },
    constants::{
        LUMA_B, LUMA_G, LUMA_R, REC2020_LUMA_B, REC2020_LUMA_G, REC2020_LUMA_R, RGB_CHANNELS,
        SRGB_EOTF_CUT, SRGB_EOTF_GAMMA, SRGB_EOTF_LINEAR_SLOPE, SRGB_EOTF_OFFSET, SRGB_EOTF_SCALE,
        SRGB_GAMMA_OFFSET, SRGB_GAMMA_SCALE, SRGB_INV_GAMMA, SRGB_LINEAR_CUT, SRGB_LINEAR_SLOPE,
        U8_MAX_F32,
    },
    recipe::{FilmRecipe, GraduatedNdRecipe, LLAP_ACTIVE_EPS, LocalLaplacianConfig},
};

/// Maximum number of Burt–Adelson pyramid levels (`L0..=L5`) in the Fast Local Laplacian stage.
pub const LLAP_MAX_LEVELS: usize = 6;
/// Number of quantized intensity reference nodes `K` (`g_k = k / 7.0` for `k in 0..8`).
pub const LLAP_REF_NODES: usize = 8;
/// Float denominator (`K - 1 = 7.0`) mapping `[0.0, 1.0]` onto reference node indices `0..=7`.
pub const LLAP_REF_NODES_MAX_F32: f32 = 7.0;
/// Log-luminance floor (`2^-8 = 1/256`) anchoring `g = 0.0` 8 stops below diffuse white `1.0`.
pub const LLAP_LUMA_FLOOR: f32 = 1.0 / 256.0;
/// Dynamic range in photographic stops (`8.0 EV`) spanned by normalized `g in [0.0, 1.0]`.
pub const LLAP_LOG_RANGE: f32 = 8.0;
/// Reciprocal of [`LLAP_LOG_RANGE`] (`1.0 / 8.0`).
pub const LLAP_INV_LOG_RANGE: f32 = 1.0 / LLAP_LOG_RANGE;
/// Scale factor mapping user `edge_sigma` (`[0.05, 1.0]`) to effective log-domain Gaussian width
/// so strong step edges stay halo-free (`< 2%` overshoot) while fine texture boosts uniformly.
pub const LLAP_GAUSS_SIGMA_SCALE: f32 = 0.50;
/// Lower safety clamp (`0.025`) on effective edge-stopping Gaussian sigma.
pub const LLAP_MIN_EFFECTIVE_SIGMA: f32 = 0.025;
/// Normalized log-luminance ceiling (`0.72`) where smooth shadow lift tapers cleanly to zero.
pub const LLAP_SHADOW_END: f32 = 0.72;
/// Maximum shadow lift displacement in normalized `g` units (`0.22 * 8 = 1.76 EV`).
pub const LLAP_SHADOW_GAIN: f32 = 0.22;
/// Normalized log-luminance onset (`0.45`) where smooth highlight compression begins.
pub const LLAP_HIGHLIGHT_START: f32 = 0.45;
/// Maximum highlight pull displacement in normalized `g` units (`0.20 * 8 = 1.60 EV`).
pub const LLAP_HIGHLIGHT_GAIN: f32 = 0.20;
/// Minimum linear luminance (`1e-6`) guarded before chromaticity-preserving ratio scaling.
pub const LLAP_LUMA_RATIO_EPS: f32 = 1.0e-6;
/// Upper finite gain clamp (`64.0×` = `+6 EV`) on luminance ratio reconstruction.
pub const LLAP_MAX_GAIN_RATIO: f32 = 64.0;
/// Minimum finite reconstructed log coordinate (`-4.0`).
pub const LLAP_MIN_G_OUT: f32 = -4.0;
/// Maximum finite reconstructed log coordinate (`+4.0`).
pub const LLAP_MAX_G_OUT: f32 = 4.0;

/// Spatial halo radius (`64 px`, covering `patch_radius=7 + 2 * guided_radius=56`) required for
/// seamless tiled `DarkChannelGuided` dehaze.
pub const GUIDED_DEHAZE_TILE_HALO_PX: u32 = 68;

/// `GuidedDehazeUniforms::dims_and_flags[3]` bit mask for transfer domain (`0=Lin, 1=Srgb, 2=Log2`).
pub const DEHAZE_FLAG_DOMAIN_MASK: u32 = 0x3;
/// `GuidedDehazeUniforms::dims_and_flags[3]` bit 2: apply `Negadoctor` negative-scan on read.
pub const DEHAZE_FLAG_NEG_SCAN: u32 = 1 << 2;
/// `GuidedDehazeUniforms::dims_and_flags[3]` bit 3: guided dehaze (or fog synthesis) is active.
pub const DEHAZE_FLAG_DEHAZE_ACTIVE: u32 = 1 << 3;
/// `GuidedDehazeUniforms::dims_and_flags[3]` bit 4: oriented Beer–Lambert `grad_nd` is active.
pub const DEHAZE_FLAG_GRAD_ND_ACTIVE: u32 = 1 << 4;
/// `GuidedDehazeUniforms::dims_and_flags[3]` bit 5: use explicit uniform `airlight_override`.
pub const DEHAZE_FLAG_AIRLIGHT_OVERRIDE: u32 = 1 << 5;
/// `GuidedDehazeUniforms::dims_and_flags[3]` bit 6: hard-edge `grad_nd` (`softness <= 1e-6`).
pub const DEHAZE_FLAG_GRAD_ND_HARD_EDGE: u32 = 1 << 6;

/// `LocalLaplacianUniforms::flags[1]` bit 0: apply `Negadoctor` negative-scan on read.
pub const LLAP_FLAG_NEG_SCAN: u32 = 1;
/// `LocalLaplacianUniforms::flags[1]` bit 1: shadow lift or highlight pull tone branch is active.
pub const LLAP_FLAG_HAS_TONE: u32 = 1 << 1;

const GRAD_ND_HARD_EDGE_EPS: f32 = 1.0e-6;
const MAX_AIRLIGHT_REDUCE_WGS: u32 = 256;
const AIRLIGHT_REDUCE_WG_THREADS: u32 = 128;

thread_local! {
    static THREAD_TILED_AIRLIGHT_OVERRIDE: Cell<Option<[f32; RGB_CHANNELS]>> = const { Cell::new(None) };
    static THREAD_GUIDED_DEHAZE_SCRATCH: RefCell<GuidedDehazeScratch> = RefCell::new(GuidedDehazeScratch::new());
    static THREAD_LLAP_SCRATCH: RefCell<LocalLaplacianScratch> = RefCell::new(LocalLaplacianScratch::new());
}

/// RAII scope installing a frame-wide atmospheric airlight override on the current thread so
/// multi-tile GPU and CPU stitchers share one consistent sky airlight across all tiles.
#[derive(Debug)]
pub struct TiledAirlightOverrideGuard {
    prev: Option<[f32; RGB_CHANNELS]>,
}

impl TiledAirlightOverrideGuard {
    /// Installs `airlight` as the thread-local tiled airlight override until dropped.
    #[must_use]
    pub fn install(airlight: [f32; RGB_CHANNELS]) -> Self {
        let prev = THREAD_TILED_AIRLIGHT_OVERRIDE.with(|cell| cell.replace(Some(airlight)));
        Self { prev }
    }
}

impl Drop for TiledAirlightOverrideGuard {
    fn drop(&mut self) {
        let prev = self.prev;
        THREAD_TILED_AIRLIGHT_OVERRIDE.with(|cell| cell.set(prev));
    }
}

/// Returns the thread-local tiled airlight override if a multi-tile stitcher installed one.
#[inline]
#[must_use]
pub fn active_tiled_airlight_override() -> Option<[f32; RGB_CHANNELS]> {
    THREAD_TILED_AIRLIGHT_OVERRIDE.with(Cell::get)
}

#[inline]
fn u32_to_f32_bounded(val: u32) -> f32 {
    f32::from(u16::try_from(val).unwrap_or(u16::MAX))
}

#[inline]
fn iec_eotf_ext(enc: f32) -> f32 {
    if !enc.is_finite() || enc <= 0.0 {
        0.0
    } else if enc <= SRGB_EOTF_CUT {
        enc / SRGB_EOTF_LINEAR_SLOPE
    } else {
        ((enc + SRGB_EOTF_OFFSET) / SRGB_EOTF_SCALE).powf(SRGB_EOTF_GAMMA)
    }
}

#[inline]
fn iec_oetf_ext(lin: f32) -> f32 {
    if !lin.is_finite() || lin <= 0.0 {
        0.0
    } else if lin <= SRGB_LINEAR_CUT {
        lin * SRGB_LINEAR_SLOPE
    } else {
        SRGB_GAMMA_SCALE * lin.powf(SRGB_INV_GAMMA) - SRGB_GAMMA_OFFSET
    }
}

#[inline]
pub(crate) fn decode_domain_px(
    rgb: [f32; RGB_CHANNELS],
    domain: MultiscalePyramidDomain,
) -> [f32; RGB_CHANNELS] {
    match domain {
        MultiscalePyramidDomain::Linear => rgb.map(|c| if c.is_finite() { c } else { 0.0 }),
        MultiscalePyramidDomain::SrgbOetf => rgb.map(iec_eotf_ext),
        MultiscalePyramidDomain::Log2Curve => rgb.map(|c| {
            if c.is_finite() {
                (c.max(0.0).exp2() - 1.0).max(0.0)
            } else {
                0.0
            }
        }),
    }
}

#[inline]
pub(crate) fn encode_domain_px(
    lin: [f32; RGB_CHANNELS],
    domain: MultiscalePyramidDomain,
) -> [f32; RGB_CHANNELS] {
    match domain {
        MultiscalePyramidDomain::Linear => lin,
        MultiscalePyramidDomain::SrgbOetf => lin.map(iec_oetf_ext),
        MultiscalePyramidDomain::Log2Curve => lin.map(|c| (c.max(0.0) + 1.0).log2()),
    }
}

/// Resolves the [`MultiscalePyramidDomain`] matching `recipe.is_raw` and `recipe.log_mode`.
#[inline]
#[must_use]
pub const fn domain_for_recipe(recipe: &FilmRecipe) -> MultiscalePyramidDomain {
    if recipe.is_raw.is_raw() {
        MultiscalePyramidDomain::Linear
    } else if matches!(recipe.log_mode, crate::recipe::SensorLogMode::AcesCct) {
        MultiscalePyramidDomain::Log2Curve
    } else {
        MultiscalePyramidDomain::SrgbOetf
    }
}

/// Computes the active level count (`1..=6`) and per-level `(width, height)` pyramid dimensions
/// starting from `L0 = (width, height)`.
#[must_use]
pub fn compute_llap_level_dims(width: u32, height: u32) -> (usize, [(u32, u32); LLAP_MAX_LEVELS]) {
    let mut dims = [(1_u32, 1_u32); LLAP_MAX_LEVELS];
    dims[0] = (width.max(1), height.max(1));
    let mut count = 1_usize;
    while count < LLAP_MAX_LEVELS && (dims[count - 1].0 > 2 || dims[count - 1].1 > 2) {
        let (pw, ph) = dims[count - 1];
        dims[count] = (pw.div_ceil(2).max(1), ph.div_ceil(2).max(1));
        count += 1;
    }
    (count, dims)
}

/// 160-byte (`10 × 16`B) GPU uniform block matching `struct GuidedDehazeUniforms` in
/// `src/shaders/guided_dehaze.tmpl.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct GuidedDehazeUniforms {
    pub dims_and_flags: [u32; 4],
    pub filter_radii: [u32; 4],
    pub dehaze_params: [f32; 4],
    pub sky_and_airlight: [f32; 4],
    pub tile_and_full_dims: [f32; 4],
    pub grad_nd_geom: [f32; 4],
    pub grad_nd_absorb: [f32; 4],
    pub neg_dmin_and_offset: [f32; 4],
    pub neg_curve_params: [f32; 4],
    pub neg_extra_params: [f32; 4],
}

/// Resolved CPU/GPU stage configuration for `DarkChannelGuided` dehaze and Beer–Lambert `grad_nd`.
#[derive(Debug, Clone, Copy)]
pub struct GuidedDehazeStageConfig {
    pub domain: MultiscalePyramidDomain,
    pub dehaze: Option<GuidedDehazeConfig>,
    pub grad_nd: Option<GraduatedNdRecipe>,
    pub tile_origin: (u32, u32),
    pub full_dims: (u32, u32),
    pub negative_scan: NegativeScanConfig,
}

impl GuidedDehazeStageConfig {
    /// Builds [`Self`] from `recipe`, tile window geometry, and optional pre-stage negative scan.
    #[must_use]
    pub fn from_recipe(
        recipe: &FilmRecipe,
        tile_origin: (u32, u32),
        full_dims: (u32, u32),
        negative_scan: NegativeScanConfig,
        airlight_override: Option<[f32; RGB_CHANNELS]>,
    ) -> Self {
        let dehaze = recipe.has_active_guided_dehaze().then(|| {
            let mut cfg = recipe.guided_dehaze_config();
            cfg.airlight_override = airlight_override;
            cfg
        });
        Self {
            domain: domain_for_recipe(recipe),
            dehaze,
            grad_nd: recipe.active_graduated_nd(),
            tile_origin,
            full_dims: (full_dims.0.max(1), full_dims.1.max(1)),
            negative_scan,
        }
    }

    /// Returns `true` when either `DarkChannelGuided` dehaze or Beer–Lambert `grad_nd` is active.
    #[inline]
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.dehaze.is_some() || self.grad_nd.is_some()
    }

    /// Returns `true` when `DarkChannelGuided` dehaze (positive or negative fog) is active.
    #[inline]
    #[must_use]
    pub const fn has_dehaze(&self) -> bool {
        self.dehaze.is_some()
    }

    /// Returns `true` when positive haze removal requires the He–Sun–Tang guided filter passes.
    #[inline]
    #[must_use]
    pub fn is_positive_dehaze(&self) -> bool {
        self.dehaze.is_some_and(|c| c.strength > 0.0)
    }

    /// Resolves the subsampled Fast Guided Filter grid for `(width, height)`.
    #[must_use]
    pub fn sub_grid(&self, width: u32, height: u32) -> lens_optics::FastGuidedDehazeGrid {
        let d_cfg = self.dehaze.unwrap_or_default();
        lens_optics::fast_guided_dehaze_grid(
            width as usize,
            height as usize,
            d_cfg.patch_radius,
            d_cfg.guided_radius,
        )
    }

    /// Packs [`GuidedDehazeUniforms`] for `(width, height)` and `axis_or_submode`.
    #[must_use]
    pub fn to_gpu_uniforms(
        &self,
        width: u32,
        height: u32,
        axis_or_submode: u32,
    ) -> GuidedDehazeUniforms {
        let d_cfg = self.dehaze.unwrap_or_default();
        let grid = lens_optics::fast_guided_dehaze_grid(
            width as usize,
            height as usize,
            d_cfg.patch_radius,
            d_cfg.guided_radius,
        );
        let sub_w = u32::try_from(grid.sub_width).unwrap_or(width).max(1);
        let sub_h = u32::try_from(grid.sub_height).unwrap_or(height).max(1);
        let stride_u32 = u32::try_from(grid.stride).unwrap_or(1).max(1);
        let sub_total = sub_w.saturating_mul(sub_h);
        let num_wgs = sub_total
            .div_ceil(AIRLIGHT_REDUCE_WG_THREADS)
            .clamp(1, MAX_AIRLIGHT_REDUCE_WGS);
        let g_cfg = self.grad_nd.map(GraduatedNdRecipe::sanitized);
        let grad_hard = g_cfg.is_some_and(|g| g.softness <= GRAD_ND_HARD_EDGE_EPS);
        let mut flags = (self.domain as u32) & DEHAZE_FLAG_DOMAIN_MASK;
        if self.negative_scan.enabled {
            flags |= DEHAZE_FLAG_NEG_SCAN;
        }
        if self.dehaze.is_some() {
            flags |= DEHAZE_FLAG_DEHAZE_ACTIVE;
        }
        if g_cfg.is_some() {
            flags |= DEHAZE_FLAG_GRAD_ND_ACTIVE;
        }
        if d_cfg.airlight_override.is_some() {
            flags |= DEHAZE_FLAG_AIRLIGHT_OVERRIDE;
        }
        if grad_hard {
            flags |= DEHAZE_FLAG_GRAD_ND_HARD_EDGE;
        }
        let air = d_cfg.airlight_override.unwrap_or([0.0; RGB_CHANNELS]);
        let (grad_geom, grad_absorb) = if let Some(g) = g_cfg {
            let (nx, ny) = g.angle_deg.to_radians().sin_cos();
            let neg_abs: [f32; RGB_CHANNELS] =
                std::array::from_fn(|ch| -(1.0 - g.tint_rgb[ch]) * g.density_stops);
            (
                [g.anchor_x, g.anchor_y, nx, ny],
                [neg_abs[0], neg_abs[1], neg_abs[2], 0.5 * g.softness],
            )
        } else {
            ([0.5, 0.5, 0.0, 1.0], [0.0; 4])
        };
        let patch_r = u32::try_from(grid.sub_patch_radius)
            .unwrap_or(u32::try_from(DEFAULT_GUIDED_PATCH_RADIUS).unwrap_or(7));
        let guided_r = u32::try_from(grid.sub_guided_radius)
            .unwrap_or(u32::try_from(DEFAULT_GUIDED_FILTER_RADIUS).unwrap_or(28));
        let neg = self.negative_scan;
        GuidedDehazeUniforms {
            dims_and_flags: [width, height, axis_or_submode, flags],
            filter_radii: [patch_r, guided_r, sub_total, num_wgs],
            dehaze_params: [
                d_cfg.strength,
                d_cfg.guided_eps.max(lens_optics::MIN_GUIDED_FILTER_EPS),
                d_cfg
                    .min_transmission
                    .clamp(lens_optics::MIN_ALLOWED_TRANSMISSION, 1.0),
                d_cfg.sky_guard_start,
            ],
            sky_and_airlight: [d_cfg.sky_guard_end, air[0], air[1], air[2]],
            tile_and_full_dims: [
                u32_to_f32_bounded(self.tile_origin.0),
                u32_to_f32_bounded(self.tile_origin.1),
                u32_to_f32_bounded(self.full_dims.0),
                u32_to_f32_bounded(self.full_dims.1),
            ],
            grad_nd_geom: grad_geom,
            grad_nd_absorb: grad_absorb,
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
            neg_extra_params: [
                neg.paper_shoulder,
                u32_to_f32_bounded(sub_w),
                u32_to_f32_bounded(sub_h),
                u32_to_f32_bounded(stride_u32),
            ],
        }
    }
}

/// 112-byte (`7 × 16`B) GPU uniform block matching `struct LocalLaplacianUniforms` in
/// `src/shaders/local_laplacian.tmpl.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct LocalLaplacianUniforms {
    pub dims: [u32; 4],
    pub flags: [u32; 4],
    pub luma_and_band: [f32; 4],
    pub remap_params: [f32; 4],
    pub neg_dmin_and_offset: [f32; 4],
    pub neg_curve_params: [f32; 4],
    pub neg_extra_params: [f32; 4],
}

/// Resolved CPU/GPU stage configuration for the clean-room Fast Local Laplacian Pyramid.
#[derive(Debug, Clone, Copy)]
pub struct LocalLaplacianStageConfig {
    pub domain: MultiscalePyramidDomain,
    pub luma_weights: [f32; RGB_CHANNELS],
    pub params: LocalLaplacianConfig,
    pub negative_scan: NegativeScanConfig,
}

impl LocalLaplacianStageConfig {
    /// Builds [`Self`] from `recipe`, working-space flag, and optional pre-stage negative scan.
    #[must_use]
    pub fn from_recipe(
        recipe: &FilmRecipe,
        is_rec2020_working_space: bool,
        negative_scan: NegativeScanConfig,
    ) -> Self {
        let luma_weights = if is_rec2020_working_space {
            [REC2020_LUMA_R, REC2020_LUMA_G, REC2020_LUMA_B]
        } else {
            [LUMA_R, LUMA_G, LUMA_B]
        };
        let params = recipe.active_local_laplacian().unwrap_or_default();
        Self {
            domain: domain_for_recipe(recipe),
            luma_weights,
            params,
            negative_scan,
        }
    }

    /// Returns `true` when at least one detail band or shadow/highlight control is active.
    #[inline]
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.params.is_active()
    }

    /// Returns `true` when halo-free local shadow/highlight tone remapping is active.
    #[inline]
    #[must_use]
    pub fn has_tone_remap(&self) -> bool {
        let c = self.params.sanitized();
        c.shadow_lift.abs() > LLAP_ACTIVE_EPS || c.highlight_pull.abs() > LLAP_ACTIVE_EPS
    }

    /// Resolves the per-octave detail weight (`L0..=L1 -> fine`, `L2..=L3 -> medium`, `L4+ -> coarse`).
    #[inline]
    #[must_use]
    pub const fn band_weight(&self, level: usize) -> f32 {
        let clean = self.params.sanitized();
        if level <= 1 {
            clean.detail_fine
        } else if level <= 3 {
            clean.detail_medium
        } else {
            clean.detail_coarse
        }
    }

    /// Packs [`LocalLaplacianUniforms`] for `(src_dims, dst_dims)`, node `node_k`, and `level_idx`.
    #[must_use]
    pub fn to_gpu_uniforms(
        &self,
        src_dims: (u32, u32),
        dst_dims: (u32, u32),
        node_k: u32,
        level_idx: usize,
    ) -> LocalLaplacianUniforms {
        let c = self.params.sanitized();
        let eff_sigma = (c.edge_sigma * LLAP_GAUSS_SIGMA_SCALE).max(LLAP_MIN_EFFECTIVE_SIGMA);
        let inv_2s2 = 1.0 / (2.0 * eff_sigma * eff_sigma);
        let gk = f32::from(u8::try_from(node_k.min(7)).unwrap_or(0)) / LLAP_REF_NODES_MAX_F32;
        let mut mode_flags = 0_u32;
        if self.negative_scan.enabled {
            mode_flags |= LLAP_FLAG_NEG_SCAN;
        }
        if self.has_tone_remap() {
            mode_flags |= LLAP_FLAG_HAS_TONE;
        }
        let neg = self.negative_scan;
        LocalLaplacianUniforms {
            dims: [src_dims.0, src_dims.1, dst_dims.0, dst_dims.1],
            flags: [
                self.domain as u32,
                mode_flags,
                node_k,
                u32::try_from(level_idx).unwrap_or(0),
            ],
            luma_and_band: [
                self.luma_weights[0],
                self.luma_weights[1],
                self.luma_weights[2],
                self.band_weight(level_idx),
            ],
            remap_params: [gk, inv_2s2, c.shadow_lift, c.highlight_pull],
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
            neg_extra_params: [neg.paper_shoulder, 0.0, 0.0, 0.0],
        }
    }
}

/// Maximum long-edge dimension (`512 px`) for strided global airlight estimation on multi-MP
/// Bayer/P010 frames so worst-case peak temporary host RAM stays `<= 6.1 MiB` (`3 MiB` in-place
/// sampled RGB plane + `3.04 MiB` Van Herk min-filter scratch).
pub const GLOBAL_AIRLIGHT_SAMPLE_MAX_EDGE: u32 = 512;
const FOG_AUTO_AIRLIGHT_FLOOR: f32 = 0.86;
const BAYER_U16_MAX_F32: f32 = 65_535.0;
const BAYER_BLACK_DIVISOR_EPS: f32 = 1.0e-5;
const DEMOSAIC_HL_RECON_MAX_START: f32 = 0.94;
const DEMOSAIC_HL_RECON_MIN_START: f32 = 0.78;

fn finalize_global_airlight(
    plane: &[[f32; RGB_CHANNELS]],
    (w, h): (usize, usize),
    patch_radius: usize,
    cfg: &GuidedDehazeConfig,
) -> Option<[f32; RGB_CHANNELS]> {
    match estimate_guided_dehaze_airlight(plane, w, h, patch_radius) {
        Ok(air) => Some(if cfg.strength < 0.0 {
            air.map(|c| {
                c.max(FOG_AUTO_AIRLIGHT_FLOOR)
                    .clamp(AIRLIGHT_MIN_CHANNEL, AIRLIGHT_MAX_CHANNEL)
            })
        } else {
            air
        }),
        Err(err) => {
            log::warn!("Global airlight estimation skipped for {w}x{h}: {err}");
            None
        }
    }
}

/// Estimates global frame-wide linear atmospheric airlight `A` from an owned float plane in place
/// (avoiding a duplicate plane copy) with an optional scaled dark-channel `patch_radius_override`.
#[must_use]
pub fn estimate_global_airlight_for_owned_float_plane_with_radius(
    mut plane: Vec<[f32; RGB_CHANNELS]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    neg_scan: NegativeScanConfig,
    patch_radius_override: Option<usize>,
) -> Option<[f32; RGB_CHANNELS]> {
    if !recipe.has_active_guided_dehaze() {
        return None;
    }
    let total = (width as usize).saturating_mul(height as usize);
    if total == 0 || plane.len() < total {
        return None;
    }
    if width.max(height) > GLOBAL_AIRLIGHT_SAMPLE_MAX_EDGE {
        return estimate_global_airlight_for_float_plane_with_radius(
            &plane[..total],
            width,
            height,
            recipe,
            neg_scan,
            patch_radius_override,
        );
    }
    let slice = &mut plane[..total];
    let domain = domain_for_recipe(recipe);
    let is_srgb = domain == MultiscalePyramidDomain::SrgbOetf;
    if domain != MultiscalePyramidDomain::Linear || neg_scan.enabled {
        for px in slice.iter_mut() {
            let mut lin = decode_domain_px(*px, domain);
            if neg_scan.enabled {
                lin = apply_negative_scan_inversion_scalar_rgb(lin, &neg_scan);
                if is_srgb {
                    lin = lin.map(|c| c.clamp(0.0, 1.0));
                }
            }
            *px = lin;
        }
    }
    let cfg = recipe.guided_dehaze_config();
    let patch_radius = patch_radius_override.unwrap_or(cfg.patch_radius);
    finalize_global_airlight(slice, (width as usize, height as usize), patch_radius, &cfg)
}

/// Estimates global frame-wide linear atmospheric airlight `A` from a borrowed float plane with an
/// optional scaled dark-channel `patch_radius_override`, fusing domain decode + negative-scan
/// inversion + `<= 512 px` box-average pyramid downsampling with zero full-frame clone.
#[must_use]
pub fn estimate_global_airlight_for_float_plane_with_radius(
    plane: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    neg_scan: NegativeScanConfig,
    patch_radius_override: Option<usize>,
) -> Option<[f32; RGB_CHANNELS]> {
    if !recipe.has_active_guided_dehaze() {
        return None;
    }
    let total = (width as usize).saturating_mul(height as usize);
    if total == 0 || plane.len() < total {
        return None;
    }
    let cfg = recipe.guided_dehaze_config();
    let base_radius = patch_radius_override.unwrap_or(cfg.patch_radius);
    let domain = domain_for_recipe(recipe);
    if domain == MultiscalePyramidDomain::Linear && !neg_scan.enabled {
        return finalize_global_airlight(
            &plane[..total],
            (width as usize, height as usize),
            base_radius,
            &cfg,
        );
    }
    let (small, dw, dh, stride) = airlight_pyramid::downsample_decoded_float_plane_for_airlight(
        &plane[..total],
        (width, height),
        domain,
        neg_scan,
    );
    let scaled_radius = if stride > 1 {
        if base_radius == 0 {
            0
        } else {
            ((base_radius.saturating_add(stride / 2)) / stride).max(1)
        }
    } else {
        base_radius
    };
    finalize_global_airlight(&small, (dw, dh), scaled_radius, &cfg)
}

/// Estimates global frame-wide linear atmospheric airlight `A` from a full float plane before
/// tiled `DarkChannelGuided` dehaze dispatch so every tile shares identical airlight.
#[must_use]
pub fn estimate_global_airlight_for_float_plane(
    plane: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    neg_scan: NegativeScanConfig,
) -> Option<[f32; RGB_CHANNELS]> {
    estimate_global_airlight_for_float_plane_with_radius(
        plane, width, height, recipe, neg_scan, None,
    )
}

#[inline]
fn read_bayer_sample_black_corrected(
    raw_bytes: &[u8],
    row_len: usize,
    (x, y): (usize, usize),
    bytes_per_sample: usize,
    (black_level, inv_span): (f32, f32),
) -> f32 {
    let idx = y.saturating_mul(row_len).saturating_add(x);
    let raw = if bytes_per_sample == 2 {
        let off = idx.saturating_mul(2);
        let lo = raw_bytes.get(off).copied().unwrap_or(0);
        let hi = raw_bytes.get(off + 1).copied().unwrap_or(0);
        f32::from(u16::from_le_bytes([lo, hi])) / BAYER_U16_MAX_F32
    } else {
        f32::from(raw_bytes.get(idx).copied().unwrap_or(0)) / U8_MAX_F32
    };
    ((raw - black_level) * inv_span).clamp(0.0, 1.0)
}

#[inline]
fn reconstruct_demosaic_highlights(c: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
    let max_c = c[0].max(c[1]).max(c[2]);
    let min_c = c[0].min(c[1]).min(c[2]);
    if max_c <= DEMOSAIC_HL_RECON_MAX_START || min_c <= DEMOSAIC_HL_RECON_MIN_START {
        return c.map(|v| v.clamp(0.0, 1.0));
    }
    let t_max = ((max_c - DEMOSAIC_HL_RECON_MAX_START) / (1.0 - DEMOSAIC_HL_RECON_MAX_START))
        .clamp(0.0, 1.0);
    let t_min = ((min_c - DEMOSAIC_HL_RECON_MIN_START) / (1.0 - DEMOSAIC_HL_RECON_MIN_START))
        .clamp(0.0, 1.0);
    let blend = t_max * t_min;
    let smooth = blend * blend * (3.0 - 2.0 * blend);
    c.map(|v| (v + (max_c - v) * smooth).clamp(0.0, 1.0))
}

/// Estimates global frame-wide atmospheric airlight `A` from an 8-bit or 16-bit LE RGGB Bayer
/// mosaic using bounded `2×2` superpixel sampling (`<= 512 px` long edge, `<= 6.1 MiB` total peak
/// host RAM including Van Herk scratch) and exact `clamped_bayer_load` black-level normalization
/// before multi-tile `develop_raw_tiled*` dispatch.
#[must_use]
pub fn estimate_global_airlight_for_bayer_mosaic(
    raw_bytes: &[u8],
    (width, height): (u32, u32),
    bytes_per_sample: usize,
    recipe: &FilmRecipe,
    neg_scan: NegativeScanConfig,
) -> Option<[f32; RGB_CHANNELS]> {
    if !recipe.has_active_guided_dehaze()
        || width == 0
        || height == 0
        || (bytes_per_sample != 1 && bytes_per_sample != 2)
    {
        return None;
    }
    let total = (width as usize).saturating_mul(height as usize);
    if raw_bytes.len() < total.saturating_mul(bytes_per_sample) {
        return None;
    }
    let black_lvl =
        crate::gpu_compute_kernels::create_push_constants(1, 1, recipe, recipe.time, false)
            .black_level();
    let black_norm = (
        black_lvl,
        1.0 / (1.0 - black_lvl).max(BAYER_BLACK_DIVISOR_EPS),
    );
    let quad_w = (width / 2).max(1);
    let quad_h = (height / 2).max(1);
    let stride_q = quad_w
        .max(quad_h)
        .div_ceil(GLOBAL_AIRLIGHT_SAMPLE_MAX_EDGE)
        .max(1);
    let sample_w = quad_w.div_ceil(stride_q).max(1);
    let sample_h = quad_h.div_ceil(stride_q).max(1);
    let (full_w, full_h) = (width as usize, height as usize);
    let (max_x, max_y) = (full_w.saturating_sub(1), full_h.saturating_sub(1));
    let mut sampled = Vec::with_capacity((sample_w as usize).saturating_mul(sample_h as usize));
    for sy in 0..sample_h {
        let y0 = ((sy.saturating_mul(stride_q).saturating_mul(2)) as usize).min(max_y);
        let y1 = y0.saturating_add(1).min(max_y);
        for sx in 0..sample_w {
            let x0 = ((sx.saturating_mul(stride_q).saturating_mul(2)) as usize).min(max_x);
            let x1 = x0.saturating_add(1).min(max_x);
            let r = read_bayer_sample_black_corrected(
                raw_bytes,
                full_w,
                (x0, y0),
                bytes_per_sample,
                black_norm,
            );
            let gr = read_bayer_sample_black_corrected(
                raw_bytes,
                full_w,
                (x1, y0),
                bytes_per_sample,
                black_norm,
            );
            let gb = read_bayer_sample_black_corrected(
                raw_bytes,
                full_w,
                (x0, y1),
                bytes_per_sample,
                black_norm,
            );
            let b = read_bayer_sample_black_corrected(
                raw_bytes,
                full_w,
                (x1, y1),
                bytes_per_sample,
                black_norm,
            );
            sampled.push(reconstruct_demosaic_highlights([
                r,
                f32::midpoint(gr, gb),
                b,
            ]));
        }
    }
    let cfg = recipe.guided_dehaze_config();
    let eff_step = (stride_q as usize).saturating_mul(2).max(1);
    let scaled_radius = if cfg.patch_radius == 0 {
        0
    } else {
        (cfg.patch_radius / eff_step).max(1)
    };
    estimate_global_airlight_for_owned_float_plane_with_radius(
        sampled,
        sample_w,
        sample_h,
        recipe,
        neg_scan,
        Some(scaled_radius),
    )
}

/// Estimates global frame-wide linear atmospheric airlight `A` from a full `RGB8` buffer before
/// tiled `DarkChannelGuided` dehaze dispatch using fused `<= 512 px` box-average pyramid
/// downsampling (zero full-frame float allocation).
#[must_use]
pub fn estimate_global_airlight_for_rgb8(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    neg_scan: NegativeScanConfig,
) -> Option<[f32; RGB_CHANNELS]> {
    if !recipe.has_active_guided_dehaze() {
        return None;
    }
    let total = (width as usize).saturating_mul(height as usize);
    if total == 0 || rgb_bytes.len() < total.saturating_mul(RGB_CHANNELS) {
        return None;
    }
    let cfg = recipe.guided_dehaze_config();
    let domain = domain_for_recipe(recipe);
    let (small, dw, dh, stride) = airlight_pyramid::downsample_decoded_rgb8_for_airlight(
        &rgb_bytes[..total.saturating_mul(RGB_CHANNELS)],
        (width, height),
        domain,
        neg_scan,
    );
    let scaled_radius = if cfg.patch_radius == 0 {
        0
    } else if stride > 1 {
        ((cfg.patch_radius.saturating_add(stride / 2)) / stride).max(1)
    } else {
        cfg.patch_radius
    };
    finalize_global_airlight(&small, (dw, dh), scaled_radius, &cfg)
}

fn apply_grad_nd_in_linear_plane(
    lin_plane: &mut [[f32; RGB_CHANNELS]],
    (w, h): (u32, u32),
    tile_origin: (u32, u32),
    full_dims: (u32, u32),
    grad_cfg: &GraduatedNdConfig,
) {
    if tile_origin == (0, 0) && (w, h) == full_dims {
        if let Err(err) = apply_graduated_nd_plane_simd(lin_plane, w as usize, h as usize, grad_cfg)
        {
            log::warn!("CPU apply_graduated_nd_plane_simd failed: {err}");
        }
        return;
    }
    let (w_us, h_us) = (w as usize, h as usize);
    let fw = u32_to_f32_bounded(full_dims.0.max(1));
    let fh = u32_to_f32_bounded(full_dims.1.max(1));
    let ox = u32_to_f32_bounded(tile_origin.0);
    let oy = u32_to_f32_bounded(tile_origin.1);
    for y in 0..h_us {
        let v = (oy + u32_to_f32_bounded(u32::try_from(y).unwrap_or(0)) + 0.5) / fh;
        let row = &mut lin_plane[y * w_us..(y + 1) * w_us];
        for (x, px) in row.iter_mut().enumerate() {
            let u = (ox + u32_to_f32_bounded(u32::try_from(x).unwrap_or(0)) + 0.5) / fw;
            *px = apply_graduated_nd_pixel(*px, u, v, grad_cfg);
        }
    }
}

/// Applies `DarkChannelGuided` dehaze and/or oriented Beer–Lambert `grad_nd` in place on `plane`
/// (`width × height`) in linear working space, reusing thread-local [`GuidedDehazeScratch`].
pub fn apply_guided_dehaze_and_grad_nd_in_place_cpu(
    plane: &mut [[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    cfg: &GuidedDehazeStageConfig,
) {
    let total = (width as usize).saturating_mul(height as usize);
    if !cfg.is_active() || total == 0 || plane.len() < total {
        return;
    }
    let slice = &mut plane[..total];
    let is_srgb = cfg.domain == MultiscalePyramidDomain::SrgbOetf;

    // Decode into linear working space once (+ optional pre-stage Negadoctor inversion).
    if cfg.domain != MultiscalePyramidDomain::Linear || cfg.negative_scan.enabled {
        for px in slice.iter_mut() {
            let mut lin = decode_domain_px(*px, cfg.domain);
            if cfg.negative_scan.enabled {
                lin = apply_negative_scan_inversion_scalar_rgb(lin, &cfg.negative_scan);
                if is_srgb {
                    lin = lin.map(|c| c.clamp(0.0, 1.0));
                }
            }
            *px = lin;
        }
    }

    if let Some(ref dehaze_cfg) = cfg.dehaze {
        THREAD_GUIDED_DEHAZE_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if let Err(err) = apply_guided_dehaze_plane_with_scratch(
                slice,
                width as usize,
                height as usize,
                dehaze_cfg,
                &mut scratch,
            ) {
                log::warn!("CPU apply_guided_dehaze_plane_with_scratch failed: {err}");
            }
        });
    }

    if let Some(grad) = cfg.grad_nd {
        let lens_cfg = grad.to_lens_optics_config();
        apply_grad_nd_in_linear_plane(
            slice,
            (width, height),
            cfg.tile_origin,
            cfg.full_dims,
            &lens_cfg,
        );
    }

    if cfg.domain != MultiscalePyramidDomain::Linear {
        for px in slice.iter_mut() {
            *px = encode_domain_px(*px, cfg.domain);
        }
    }
}

/// Runs the full pre-grade scene-linear compute stack on CPU in exact GPU order:
/// `[DarkChannelGuided dehaze -> Beer-Lambert grad_nd -> multiscale_pyramid -> FastLocalLaplacian]`,
/// applying `NegativeScanConfig` at most once on the first active stage and returning the updated
/// plane plus the remaining `NegativeScanConfig` for downstream `pregrade_optics` / `film_grade`.
#[must_use]
pub fn apply_pregrade_scene_linear_stages_cpu<'a>(
    src_slice: &'a [[f32; RGB_CHANNELS]],
    (src_dims, src_origin, full_dims): ((u32, u32), (u32, u32), (u32, u32)),
    recipe: &FilmRecipe,
    pyr_cfg_base: MultiscalePyramidConfig,
    is_rec2020: bool,
) -> (Cow<'a, [[f32; RGB_CHANNELS]]>, NegativeScanConfig) {
    let mut rem_neg = pyr_cfg_base.negative_scan;
    let dehaze_cfg = GuidedDehazeStageConfig::from_recipe(
        recipe,
        src_origin,
        full_dims,
        rem_neg,
        active_tiled_airlight_override(),
    );
    let has_dehaze_or_grad = dehaze_cfg.is_active();
    if has_dehaze_or_grad {
        rem_neg = NegativeScanConfig::DISABLED;
    }

    let pyr_cfg = pyr_cfg_base.with_negative_scan(rem_neg);
    let has_pyr = pyr_cfg.is_active();
    if has_pyr {
        rem_neg = NegativeScanConfig::DISABLED;
    }

    let llap_cfg = LocalLaplacianStageConfig::from_recipe(recipe, is_rec2020, rem_neg);
    let has_llap = llap_cfg.is_active();
    if has_llap {
        rem_neg = NegativeScanConfig::DISABLED;
    }

    if !has_dehaze_or_grad && !has_pyr && !has_llap {
        return (Cow::Borrowed(src_slice), rem_neg);
    }

    let mut cur: Cow<'a, [[f32; RGB_CHANNELS]]> = Cow::Borrowed(src_slice);
    if has_dehaze_or_grad {
        let mut owned = cur.into_owned();
        apply_guided_dehaze_and_grad_nd_in_place_cpu(
            &mut owned,
            src_dims.0,
            src_dims.1,
            &dehaze_cfg,
        );
        cur = Cow::Owned(owned);
    }
    if has_pyr {
        cur = Cow::Owned(apply_multiscale_pyramid_cpu(
            &cur, src_dims.0, src_dims.1, &pyr_cfg,
        ));
    }
    if has_llap {
        let mut owned = cur.into_owned();
        THREAD_LLAP_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            apply_local_laplacian_in_place_with_scratch(
                &mut owned,
                src_dims.0,
                src_dims.1,
                &llap_cfg,
                &mut scratch,
            );
        });
        cur = Cow::Owned(owned);
    }
    (cur, rem_neg)
}

/// Default guided-filter config parameters re-exported for test and pipeline inspection.
#[must_use]
pub const fn default_guided_dehaze_tuning() -> (usize, usize, f32, f32, f32, f32) {
    (
        DEFAULT_GUIDED_PATCH_RADIUS,
        DEFAULT_GUIDED_FILTER_RADIUS,
        DEFAULT_GUIDED_FILTER_EPS,
        DEFAULT_GUIDED_MIN_TRANSMISSION,
        DEFAULT_SKY_GUARD_START,
        DEFAULT_SKY_GUARD_END,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::LocalContrastMode;

    const STEP_LOW: f32 = 0.05;
    const STEP_HIGH: f32 = 0.85;
    const MAX_HALO_OVERSHOOT_FRAC: f32 = 0.02;
    const ODD_W: u32 = 73;
    const ODD_H: u32 = 59;

    fn linear_llap_cfg(params: LocalLaplacianConfig) -> LocalLaplacianStageConfig {
        LocalLaplacianStageConfig {
            domain: MultiscalePyramidDomain::Linear,
            luma_weights: [LUMA_R, LUMA_G, LUMA_B],
            params,
            negative_scan: NegativeScanConfig::DISABLED,
        }
    }

    #[test]
    fn llap_zero_controls_and_edge_aware_mode_are_zero_ulp_identity() {
        let plane: Vec<[f32; 3]> = (0..(ODD_W * ODD_H) as usize)
            .map(|i| {
                let t = f32::from(u16::try_from(i % 251).unwrap_or(0)) / 250.0;
                [0.02 + 0.9 * t, 0.05 + 0.6 * t, 0.1 + 0.4 * (1.0 - t)]
            })
            .collect();
        let cfg = linear_llap_cfg(LocalLaplacianConfig::default());
        assert!(!cfg.is_active());
        let out = apply_local_laplacian_cpu(&plane, ODD_W, ODD_H, &cfg);
        for (a, b) in plane.iter().zip(out.iter()) {
            for ch in 0..3 {
                assert_eq!(a[ch].to_bits(), b[ch].to_bits());
            }
        }
        let recipe = FilmRecipe {
            local_contrast_mode: LocalContrastMode::EdgeAwarePyramid,
            local_laplacian_config: Some(LocalLaplacianConfig {
                detail_fine: 1.5,
                detail_medium: 1.0,
                ..LocalLaplacianConfig::default()
            }),
            ..FilmRecipe::default()
        };
        assert!(!recipe.has_active_local_laplacian());
    }

    #[test]
    fn llap_step_edge_has_under_two_percent_halo_overshoot() {
        let (w, h) = (128_u32, 32_u32);
        let mut plane = Vec::with_capacity((w * h) as usize);
        for _y in 0..h {
            for x in 0..w {
                let v = if x < w / 2 { STEP_LOW } else { STEP_HIGH };
                plane.push([v, v, v]);
            }
        }
        let cfg = linear_llap_cfg(LocalLaplacianConfig {
            detail_fine: 1.0,
            detail_medium: 1.0,
            detail_coarse: 0.0,
            edge_sigma: 0.20,
            shadow_lift: 0.0,
            highlight_pull: 0.0,
        });
        let out = apply_local_laplacian_cpu(&plane, w, h, &cfg);
        let mid_row = &out[(h as usize / 2) * (w as usize)..((h as usize / 2) + 1) * (w as usize)];
        let max_bright = mid_row[(w as usize / 2)..]
            .iter()
            .map(|p| p[1])
            .fold(0.0_f32, f32::max);
        let min_dark = mid_row[..(w as usize / 2)]
            .iter()
            .map(|p| p[1])
            .fold(f32::INFINITY, f32::min);
        let span = STEP_HIGH - STEP_LOW;
        let hi_over = (max_bright - STEP_HIGH) / span;
        let lo_over = (STEP_LOW - min_dark) / span;
        assert!(
            hi_over < MAX_HALO_OVERSHOOT_FRAC && lo_over < MAX_HALO_OVERSHOOT_FRAC,
            "step edge overshoot exceeded 2%: hi={hi_over:.4}, lo={lo_over:.4}"
        );
    }

    #[test]
    fn llap_handles_odd_dims_nonfinite_negative_and_hdr_speculars() {
        let mut plane = vec![[0.25_f32, 0.30, 0.35]; (ODD_W * ODD_H) as usize];
        plane[0] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        plane[1] = [-0.5, -1.0, 0.2];
        plane[(ODD_H as usize / 2) * (ODD_W as usize) + (ODD_W as usize / 2)] = [4.0, 3.2, 2.8];
        let cfg = linear_llap_cfg(LocalLaplacianConfig {
            detail_fine: 0.8,
            detail_medium: 0.6,
            detail_coarse: 0.4,
            edge_sigma: 0.22,
            shadow_lift: 0.3,
            highlight_pull: 0.0,
        });
        let out = apply_local_laplacian_cpu(&plane, ODD_W, ODD_H, &cfg);
        for px in &out {
            assert!(px.iter().all(|v| v.is_finite() && *v >= 0.0));
        }
        let hdr_px = out[(ODD_H as usize / 2) * (ODD_W as usize) + (ODD_W as usize / 2)];
        assert!(
            hdr_px[0] > 1.5,
            "HDR specular must survive > 1.0 unclipped: got {hdr_px:?}"
        );
    }
}
