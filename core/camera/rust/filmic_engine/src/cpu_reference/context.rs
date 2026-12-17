//! Per-frame [`PixelGradeContext`] state resolution from [`FilmRecipe`] and [`FilmSimUniforms`].

use std::sync::OnceLock;

use super::{
    PreviewOverlayPass, apply_tone_and_curves_stage, evaluate_master_rgb_cpu,
    oklch_science::{self, split_hue_unit_oklab_dir},
    rec2020_science::WorkingSpaceMode,
};
use crate::{
    color_science::{
        LutColorSpace, LutInterpolationMode, NarrowbandSpectralParams, NegativeScanConfig,
        OutputColorSpace, PackedColorCurvesLut, SpectralEmulsionMode, SpectralEnlargerConfig,
        apply_recipe_spectral_glass_to_color_matrix_4x4,
        bleach_bypass::{BleachBypassMode, bleach_bypass_grain_modifiers},
        cross_processing::CrossProcessMode,
        infer_lut_dim_from_rgba_floats,
        infrared::InfraredMode,
        solarization::SolarizationMode,
        toning::DarkroomToner,
    },
    constants::{
        COLOR_MATRIX_LEN, OKLCH_HK_EXP, SRGB_EOTF_CUT, SRGB_EOTF_GAMMA, SRGB_GAMMA_OFFSET,
        SRGB_GAMMA_SCALE, SRGB_INV_GAMMA, SRGB_LINEAR_CUT, SRGB_LINEAR_SLOPE,
    },
    gpu_compute_kernels::FilmSimUniforms,
    pipeline::dng_opcode::{DngNoiseModel, fuse_user_wb_cat16_into_color_matrix_4x4},
    presets::{FilmStockId, SHADER_BUFFER_LUT_DIM, SensorEmulsionModel, StockSensitometry},
    recipe::{FilmRecipe, dequantize_guided_oklab_smooth, quantize_guided_oklab_smooth_u32},
};

const NEUTRAL_KELVIN: f32 = 5500.0;
const TINT_DIVISOR: f32 = 100.0;
const AWB_TEMP_GAIN_EXPONENT: f32 = 0.22;
const AWB_TINT_GREEN_SCALE: f32 = 0.32;
const AWB_TINT_RB_COMP_SCALE: f32 = 0.10;
const WB_MIN_GAIN: f32 = 0.5;
const WB_MAX_GAIN: f32 = 2.0;
const TINT_MAX_OFFSET: f32 = 1.0;
const HSL_EPSILON: f32 = 1e-4;
const HSL_HUE_EPSILON_DEG: f32 = 1e-3;
const TRANSFER_LUT_BINS: usize = 1024;
const TRANSFER_LUT_LEN: usize = TRANSFER_LUT_BINS + 1;
const TRANSFER_LUT_SCALE: f32 = 1024.0;
const HK_LUT_MAX_CHROMA: f32 = 0.5;
const HK_LUT_INV_MAX_CHROMA: f32 = 1.0 / HK_LUT_MAX_CHROMA;

struct HoistedTransferTables {
    srgb_eotf: [f32; TRANSFER_LUT_LEN],
    srgb_oetf_sqrt: [f32; TRANSFER_LUT_LEN],
    hk_chroma_sqrt: [f32; TRANSFER_LUT_LEN],
}

/// Hoisted `&'static` L1 transfer LUT slice references resolved once per frame on
/// [`PixelGradeContext`] so inner per-pixel grading loops avoid repeated `OnceLock` acquire loads.
#[derive(Clone, Copy)]
pub(crate) struct TransferLutRefs {
    pub(crate) srgb_eotf: &'static [f32; TRANSFER_LUT_LEN],
    pub(crate) srgb_oetf_sqrt: &'static [f32; TRANSFER_LUT_LEN],
    pub(crate) hk_chroma_sqrt: &'static [f32; TRANSFER_LUT_LEN],
}

impl TransferLutRefs {
    #[inline]
    pub(crate) fn resolve() -> Self {
        static TABLES: OnceLock<HoistedTransferTables> = OnceLock::new();
        let t = TABLES.get_or_init(|| HoistedTransferTables {
            srgb_eotf: std::array::from_fn(|i| {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "LUT index 0..=1024 fits losslessly in f32"
                )]
                let c = (i as f32) / TRANSFER_LUT_SCALE;
                ((c + SRGB_GAMMA_OFFSET) / SRGB_GAMMA_SCALE).powf(SRGB_EOTF_GAMMA)
            }),
            srgb_oetf_sqrt: std::array::from_fn(|i| {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "LUT index 0..=1024 fits losslessly in f32"
                )]
                let u = (i as f32) / TRANSFER_LUT_SCALE;
                let x = u * u;
                SRGB_GAMMA_SCALE * x.powf(SRGB_INV_GAMMA) - SRGB_GAMMA_OFFSET
            }),
            hk_chroma_sqrt: std::array::from_fn(|i| {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "LUT index 0..=1024 fits losslessly in f32"
                )]
                let u = (i as f32) / TRANSFER_LUT_SCALE;
                let c = (u * u) * HK_LUT_MAX_CHROMA;
                c.powf(OKLCH_HK_EXP)
            }),
        });
        Self {
            srgb_eotf: &t.srgb_eotf,
            srgb_oetf_sqrt: &t.srgb_oetf_sqrt,
            hk_chroma_sqrt: &t.hk_chroma_sqrt,
        }
    }

    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "u is clamped to [0.0, 1.0] so index is strictly in 0..=1023"
    )]
    fn sample_unit(lut: &[f32; TRANSFER_LUT_LEN], u: f32) -> f32 {
        let pos = u * TRANSFER_LUT_SCALE;
        let idx = (pos as usize).min(TRANSFER_LUT_BINS - 1);
        let frac = pos - (idx as f32);
        lut[idx] + (lut[idx + 1] - lut[idx]) * frac
    }

    #[inline]
    pub(crate) fn srgb_eotf_f32(self, c: f32) -> f32 {
        if c <= SRGB_EOTF_CUT {
            c / SRGB_LINEAR_SLOPE
        } else if c <= 1.0 {
            Self::sample_unit(self.srgb_eotf, c)
        } else {
            ((c + SRGB_GAMMA_OFFSET) / SRGB_GAMMA_SCALE).powf(SRGB_EOTF_GAMMA)
        }
    }

    #[inline]
    pub(crate) fn srgb_oetf_unit_f32(self, c: f32) -> f32 {
        let clamped = c.clamp(0.0, 1.0);
        if clamped <= SRGB_LINEAR_CUT {
            clamped * SRGB_LINEAR_SLOPE
        } else {
            Self::sample_unit(self.srgb_oetf_sqrt, clamped.sqrt())
        }
    }

    #[inline]
    pub(crate) fn hk_chroma_pow_f32(self, chroma: f32) -> f32 {
        if chroma <= 0.0 {
            return 0.0;
        }
        if chroma <= HK_LUT_MAX_CHROMA {
            Self::sample_unit(self.hk_chroma_sqrt, (chroma * HK_LUT_INV_MAX_CHROMA).sqrt())
        } else {
            chroma.powf(OKLCH_HK_EXP)
        }
    }
}

const DEFAULT_CPU_LUT_INTERP: LutInterpolationMode =
    crate::pipeline::grading::DEFAULT_STILL_LUT_INTERP;

pub(super) struct PixelGradeContext<'a> {
    pub(super) ev_stops: f32,
    pub(super) ev_gain: f32,
    pub(super) awb: [f32; 3],
    pub(super) cm: [f32; COLOR_MATRIX_LEN],
    pub(super) recipe: &'a FilmRecipe,
    pub(super) sensitometry: StockSensitometry,
    pub(super) is_raw: bool,
    pub(super) working_space: WorkingSpaceMode,
    pub(super) output_space: OutputColorSpace,
    pub(super) lut_slice: Option<&'a [f32]>,
    pub(super) lut_dim: usize,
    pub(super) lut_space: LutColorSpace,
    pub(super) lut_interp: LutInterpolationMode,
    pub(super) has_hsl_adjustments: bool,
    pub(super) sat_bands: [f32; 8],
    pub(super) lum_bands: [f32; 8],
    pub(super) hue_shift_bands_deg: [f32; 8],
    pub(super) shadow_oklab_dir: [f32; 2],
    pub(super) highlight_oklab_dir: [f32; 2],
    pub(super) base_grain_amount: f32,
    pub(super) eff_grain_amount: f32,
    pub(super) eff_grain_roughness: f32,
    pub(super) eff_grain_corr: f32,
    pub(super) grain_max_dim: f32,
    pub(super) grain_gauge_mm: f32,
    pub(super) grain_seed_override: Option<u32>,
    pub(super) neg_scan: NegativeScanConfig,
    pub(super) sodium_notch_strength: Option<f32>,
    pub(super) custom_narrowband: Option<NarrowbandSpectralParams>,
    pub(super) spectral_emulsion_mode: SpectralEmulsionMode,
    pub(super) enlarger_config: SpectralEnlargerConfig,
    pub(super) tile_offset: (usize, usize),
    pub(super) full_aspect_ratio: f32,
    pub(super) framing_mask: crate::optics::FramingAspectRatio,
    pub(super) framing_mask_opacity: crate::optics::FramingMaskOpacity,
    pub(super) infrared_mode: InfraredMode,
    pub(super) has_hd_zone_curve: bool,
    pub(super) cross_process_mode: CrossProcessMode,
    pub(super) solarization_mode: SolarizationMode,
    pub(super) bleach_bypass_mode: BleachBypassMode,
    pub(super) darkroom_toner: DarkroomToner,
    pub(super) color_curves_lut: Option<PackedColorCurvesLut>,
    pub(super) guided_oklab_chroma_smooth: f32,
    pub(super) preview_overlay_pass: PreviewOverlayPass,
    pub(super) transfer_luts: TransferLutRefs,
}

fn resolve_recipe_wb_gains(recipe: &FilmRecipe, awb_override: Option<[f32; 3]>) -> [f32; 3] {
    let eff_temp = recipe.effective_temperature_k();
    let eff_tint = recipe.effective_tint();
    let temp_ratio = (eff_temp / NEUTRAL_KELVIN).clamp(WB_MIN_GAIN, WB_MAX_GAIN);
    let warm_gain = temp_ratio.powf(AWB_TEMP_GAIN_EXPONENT);
    let tint_norm = (eff_tint / TINT_DIVISOR).clamp(-TINT_MAX_OFFSET, TINT_MAX_OFFSET);
    let rb_tint = 1.0 + AWB_TINT_RB_COMP_SCALE * tint_norm;
    let recipe_gains = [
        (warm_gain * rb_tint).clamp(WB_MIN_GAIN, WB_MAX_GAIN),
        (1.0 - AWB_TINT_GREEN_SCALE * tint_norm).clamp(WB_MIN_GAIN, WB_MAX_GAIN),
        ((1.0 / warm_gain) * rb_tint).clamp(WB_MIN_GAIN, WB_MAX_GAIN),
    ];
    match awb_override {
        Some(scene_awb) => [
            (scene_awb[0] * recipe_gains[0]).clamp(WB_MIN_GAIN, WB_MAX_GAIN),
            (scene_awb[1] * recipe_gains[1]).clamp(WB_MIN_GAIN, WB_MAX_GAIN),
            (scene_awb[2] * recipe_gains[2]).clamp(WB_MIN_GAIN, WB_MAX_GAIN),
        ],
        None => recipe_gains,
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "clamped ISO fits losslessly in f32"
)]
pub(super) fn resolve_recipe_noise_a_and_iso(
    recipe: &FilmRecipe,
    dng_noise: Option<DngNoiseModel>,
) -> (f32, f32) {
    if let Some(m) = dng_noise {
        return (m.noise_a, m.iso_norm);
    }
    let eff_iso = if recipe.iso > 0 { recipe.iso } else { 100 };
    let iso_norm = (eff_iso.max(25) as f32) / 100.0;
    let noise_a = FilmSimUniforms::FALLBACK_NOISE_A_ISO100 * iso_norm;
    (noise_a, iso_norm)
}

pub(super) fn resolve_effective_raw_chroma_recipe(
    recipe: &FilmRecipe,
    noise_a: f32,
    iso_norm: f32,
) -> std::borrow::Cow<'_, FilmRecipe> {
    if !recipe.is_raw.is_raw() {
        return std::borrow::Cow::Borrowed(recipe);
    }
    let floor = FilmSimUniforms::compute_raw_adaptive_chroma_nr_floor(noise_a, iso_norm);
    if floor > recipe.denoise_chroma {
        let mut adjusted = recipe.clone();
        adjusted.denoise_chroma = floor;
        std::borrow::Cow::Owned(adjusted)
    } else {
        std::borrow::Cow::Borrowed(recipe)
    }
}

struct ResolvedRecipeGrain {
    base_amount: f32,
    eff_amount: f32,
    eff_roughness: f32,
    eff_corr: f32,
}

fn resolve_recipe_grain_state(recipe: &FilmRecipe, is_raw: bool) -> ResolvedRecipeGrain {
    let base_corr = if recipe.monochrome_mode()
        || recipe.mono_contrast_filter != crate::recipe::MonoContrastFilter::None
    {
        1.0
    } else {
        recipe.grain_color_correlation
    };
    let (base_amount, eff_roughness, eff_corr) = bleach_bypass_grain_modifiers(
        recipe.grain_amount,
        recipe.grain_roughness,
        base_corr,
        recipe.bleach_bypass_mode,
        recipe.bleach_bypass_intensity,
    );
    let (default_noise_a, default_iso_norm) = resolve_recipe_noise_a_and_iso(recipe, None);
    let eff_amount = if is_raw {
        base_amount
            * FilmSimUniforms::compute_raw_adaptive_grain_scale(default_noise_a, default_iso_norm)
    } else {
        base_amount
    };
    ResolvedRecipeGrain {
        base_amount,
        eff_amount,
        eff_roughness,
        eff_corr,
    }
}

fn extract_recipe_hsl_bands(recipe: &FilmRecipe) -> ([f32; 8], [f32; 8], [f32; 8], bool) {
    let sat = [
        recipe.hsl_sat_reds,
        recipe.hsl_sat_oranges,
        recipe.hsl_sat_yellows,
        recipe.hsl_sat_greens,
        recipe.hsl_sat_cyans,
        recipe.hsl_sat_blues,
        recipe.hsl_sat_purples,
        recipe.hsl_sat_magentas,
    ];
    let lum = [
        recipe.hsl_lum_reds,
        recipe.hsl_lum_oranges,
        recipe.hsl_lum_yellows,
        recipe.hsl_lum_greens,
        recipe.hsl_lum_cyans,
        recipe.hsl_lum_blues,
        recipe.hsl_lum_purples,
        recipe.hsl_lum_magentas,
    ];
    let hue = recipe.hsl_hue_shifts_deg();
    let active = sat.iter().any(|v| v.abs() >= HSL_EPSILON)
        || lum.iter().any(|v| v.abs() >= HSL_EPSILON)
        || hue.iter().any(|v| v.abs() >= HSL_HUE_EPSILON_DEG);
    (sat, lum, hue, active)
}

fn resolve_borrowed_lut_color_space(
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    lut_slice: Option<&[f32]>,
) -> LutColorSpace {
    let Some(slice) = lut_slice else {
        return LutColorSpace::PostDisplay;
    };
    let Some(raw_active) = crate::presets::resolve_active_lut(stock_id.or(recipe.film_stock))
    else {
        return LutColorSpace::PostDisplay;
    };
    if raw_active.color_space == LutColorSpace::PostDisplay {
        return LutColorSpace::PostDisplay;
    }
    if std::ptr::eq(slice.as_ptr(), raw_active.floats.as_ptr()) {
        return raw_active.color_space;
    }
    let Some(blended) =
        crate::presets::apply_intensity_to_active_lut(raw_active, recipe.stock_intensity)
    else {
        return LutColorSpace::PostDisplay;
    };
    if std::ptr::eq(slice.as_ptr(), blended.floats.as_ptr()) || slice == blended.floats.as_slice() {
        blended.color_space
    } else {
        LutColorSpace::PostDisplay
    }
}

fn resolve_spectral_context_params(
    recipe: &FilmRecipe,
) -> (
    SpectralEnlargerConfig,
    Option<NarrowbandSpectralParams>,
    Option<f32>,
) {
    let enlarger_config = if recipe.spectral_emulsion_mode.is_analytical_cascade() {
        FilmSimUniforms::default()
            .with_spectral_enlarger(recipe.effective_spectral_enlarger_config())
            .spectral_enlarger_config()
    } else {
        SpectralEnlargerConfig::default()
    };
    let (custom_narrowband, sodium_notch_strength) = if let Some(nb) = recipe
        .active_spectral_custom_filter()
        .and_then(|c| c.narrowband_params_rec2020())
    {
        let packed = FilmSimUniforms::default().with_custom_narrowband(&nb);
        (packed.custom_narrowband_params(), None)
    } else if recipe.has_active_sodium_notch() {
        (None, Some(1.0))
    } else {
        (None, None)
    };
    (enlarger_config, custom_narrowband, sodium_notch_strength)
}

impl<'a> PixelGradeContext<'a> {
    pub(super) fn from_recipe_with_working_space(
        recipe: &'a FilmRecipe,
        base_cm: &[f32; COLOR_MATRIX_LEN],
        lut_slice: Option<&'a [f32]>,
        stock_id: Option<FilmStockId>,
        ev_nudge: f32,
        awb_override: Option<[f32; 3]>,
        working_space: WorkingSpaceMode,
    ) -> Self {
        let is_raw = recipe.is_raw.is_raw();
        let output_space = recipe.color_space;
        let glass_cm = apply_recipe_spectral_glass_to_color_matrix_4x4(
            *base_cm,
            recipe,
            is_raw || working_space.is_rec2020(),
        );
        let cm = if working_space.is_cat16_wb_fused() {
            fuse_user_wb_cat16_into_color_matrix_4x4(
                glass_cm,
                recipe.effective_temperature_k(),
                recipe.effective_tint(),
            )
        } else {
            glass_cm
        };
        let sensitometry = StockSensitometry::resolve(recipe, stock_id);
        let spectral_emulsion_mode = recipe.spectral_emulsion_mode;
        let (enlarger_config, custom_narrowband, sodium_notch_strength) =
            resolve_spectral_context_params(recipe);
        let ev_stops = recipe.exposure_compensation + ev_nudge;
        let ev_gain = 2.0_f32.powf(ev_stops);
        let awb = resolve_recipe_wb_gains(recipe, awb_override);
        let (sat_bands, lum_bands, hue_shift_bands_deg, has_hsl_adjustments) =
            extract_recipe_hsl_bands(recipe);
        let shadow_oklab_dir =
            split_hue_unit_oklab_dir(recipe.split_shadow_hue, recipe.split_shadow_saturation);
        let highlight_oklab_dir = split_hue_unit_oklab_dir(
            recipe.split_highlight_hue,
            recipe.split_highlight_saturation,
        );
        let bleach_bypass_mode = recipe.bleach_bypass_mode;
        let grain = resolve_recipe_grain_state(recipe, is_raw);
        let lut_dim = lut_slice
            .and_then(infer_lut_dim_from_rgba_floats)
            .map_or(SHADER_BUFFER_LUT_DIM, |d| d as usize);
        let lut_space = resolve_borrowed_lut_color_space(recipe, stock_id, lut_slice);
        let has_hd_zone_curve =
            (recipe.hd_gamma - crate::color_science::zone_system::HD_NEUTRAL_GAMMA).abs()
                > crate::color_science::zone_system::GAMMA_EQUALITY_EPSILON
                || recipe.hd_toe != 0.0
                || recipe.hd_shoulder != 0.0;
        let guided_oklab_chroma_smooth = recipe.color_curves.as_ref().map_or(0.0, |cfg| {
            dequantize_guided_oklab_smooth(quantize_guided_oklab_smooth_u32(
                cfg.guided_oklab_chroma_smooth,
            ))
        });
        let color_curves_lut = recipe
            .color_curves
            .as_ref()
            .filter(|c| c.has_active_tone_curves() || c.has_active_chroma_curves())
            .map(PackedColorCurvesLut::bake_cached);
        Self {
            ev_stops,
            ev_gain,
            awb,
            cm,
            recipe,
            sensitometry,
            is_raw,
            working_space,
            output_space,
            lut_slice,
            lut_dim,
            lut_space,
            lut_interp: DEFAULT_CPU_LUT_INTERP,
            has_hsl_adjustments,
            sat_bands,
            lum_bands,
            hue_shift_bands_deg,
            shadow_oklab_dir,
            highlight_oklab_dir,
            base_grain_amount: grain.base_amount,
            eff_grain_amount: grain.eff_amount,
            eff_grain_roughness: grain.eff_roughness,
            eff_grain_corr: grain.eff_corr,
            grain_max_dim: 1080.0,
            grain_gauge_mm: sensitometry.format_gauge.gauge_mm(),
            grain_seed_override: None,
            // Windowed / plane dispatchers always run negative-scan inversion BEFORE pre-grade
            // optics (via `has_spatial_filters`); point-wise float grading enables single-pixel
            // fallback inversion directly on the returned context.
            neg_scan: NegativeScanConfig::DISABLED,
            sodium_notch_strength,
            custom_narrowband,
            spectral_emulsion_mode,
            enlarger_config,
            tile_offset: (0, 0),
            full_aspect_ratio: 1.0,
            framing_mask: recipe.framing_mask,
            framing_mask_opacity: recipe.framing_mask_mode,
            infrared_mode: recipe.infrared_mode,
            has_hd_zone_curve,
            cross_process_mode: recipe.cross_process_mode,
            solarization_mode: recipe.solarization_mode,
            bleach_bypass_mode,
            darkroom_toner: recipe.darkroom_toner,
            color_curves_lut,
            guided_oklab_chroma_smooth,
            preview_overlay_pass: PreviewOverlayPass::Disabled,
            transfer_luts: TransferLutRefs::resolve(),
        }
    }

    #[inline]
    pub(super) fn needs_guided_oklab_chroma_smooth(&self) -> bool {
        const GUIDED_ACTIVE_EPS: f32 = 1.0e-4;
        self.guided_oklab_chroma_smooth > GUIDED_ACTIVE_EPS
            && (self.has_hsl_adjustments
                || self
                    .color_curves_lut
                    .as_ref()
                    .is_some_and(|lut| lut.has_chroma_curves))
    }

    #[inline]
    pub(super) fn guided_tile_sample_to_oklab(
        &self,
        raw_rgb: [f32; 3],
        uv: (f32, f32),
    ) -> [f32; 3] {
        let (master_rgb, _) = evaluate_master_rgb_cpu(raw_rgb, uv, self);
        let curved_rgb = apply_tone_and_curves_stage(master_rgb, self);
        oklch_science::working_color_to_oklab_with_luts(
            curved_rgb.map(|v| v.clamp(0.0, 1.0)),
            self.working_space.is_rec2020(),
            self.transfer_luts,
        )
    }

    pub(super) fn apply_noise_profile(&mut self, noise_a: f32, iso_norm: f32) {
        let grain_scale = if self.is_raw {
            FilmSimUniforms::compute_raw_adaptive_grain_scale(noise_a, iso_norm)
        } else {
            1.0
        };
        self.eff_grain_amount = self.base_grain_amount * grain_scale;
    }

    pub(super) fn apply_uniforms_overrides(&mut self, uniforms: &FilmSimUniforms) {
        self.cm = uniforms.color_matrix;
        self.output_space = OutputColorSpace::from_uniform_code(uniforms.output_color_space);
        self.working_space = if uniforms.working_space_mode >= 1.5 {
            WorkingSpaceMode::DisplayRec2020
        } else if uniforms.working_space_mode >= 0.5 {
            WorkingSpaceMode::SceneLinearRec2020
        } else {
            WorkingSpaceMode::LegacySrgb
        };
        if uniforms.cat16_wb_fused >= 0.5 {
            self.awb = [1.0, 1.0, 1.0];
        }
        self.sensitometry.agx_inset_strength = uniforms.agx_inset_strength;
        self.sensitometry.color_chrome_strength = uniforms.color_chrome_strength;
        self.sensitometry.color_chrome_blue = uniforms.color_chrome_blue;
        self.sensitometry.sensor_model = if uniforms.is_compact_ccd_sensor() {
            SensorEmulsionModel::CompactCcd2005
        } else {
            SensorEmulsionModel::FilmEmulsion
        };
        self.hue_shift_bands_deg = uniforms.hsl_hue_shifts();
        self.has_hsl_adjustments = self.has_hsl_adjustments
            || self
                .hue_shift_bands_deg
                .iter()
                .any(|v| v.abs() >= HSL_HUE_EPSILON_DEG);
        let lut_dim_low = uniforms.lut_dim & 0xFF;
        if (2..=128).contains(&lut_dim_low) {
            self.lut_dim = lut_dim_low as usize;
        }
        if let Some(inferred) = self.lut_slice.and_then(infer_lut_dim_from_rgba_floats) {
            self.lut_dim = inferred as usize;
        }
        self.lut_space = uniforms.lut_color_space_enum();
        self.lut_interp = uniforms.lut_interp_mode_enum();
        if uniforms.film_gauge_mm > 0.0 {
            self.grain_gauge_mm = uniforms.film_gauge_mm;
        }
        if uniforms.has_grain_seed_override() {
            self.grain_seed_override = Some(uniforms.grain_seed_u32);
        }
        self.neg_scan = uniforms.negative_scan_config();
        self.sodium_notch_strength = uniforms.sodium_notch_strength();
        self.custom_narrowband = uniforms.custom_narrowband_params();
        self.spectral_emulsion_mode = uniforms.spectral_emulsion_mode();
        self.enlarger_config = uniforms.spectral_enlarger_config();
        self.guided_oklab_chroma_smooth = uniforms.guided_oklab_chroma_smooth();
        if !uniforms.has_tone_curves_lut() && !uniforms.has_chroma_curves_lut() {
            self.color_curves_lut = None;
        }
        self.apply_noise_profile(uniforms.noise_a, uniforms.iso_norm);
    }
}
