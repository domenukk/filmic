//! 3-Layer Non-Destructive Edit Architecture (`NegativeDevelopState` + `FilmSimLook` +
//! `Vec<RecipeModifier>`), Rust Single Source of Truth.
//!
//! Compiles in `< 5 µs` down to the existing flat [`super::FilmRecipe`] with zero extra GPU
//! shader passes and full backward compatibility with `filmic-recipe-v1` JSON & embedded XMP.

pub mod auto_solve;
pub mod cli_spec;
pub mod compiler;
pub mod modifiers;
pub mod selective_merge;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

pub use self::{
    auto_solve::{
        AutoSolveKind, AutoSolveResult, auto_solve_denoise_for_sensor, auto_solve_dust_rgb8,
        auto_solve_level_rgb8, auto_solve_negative_dmin_rgb8, auto_solve_rgb8,
        auto_solve_tone_rgb8, auto_solve_video_rgb8, auto_solve_wb_rgb8,
    },
    cli_spec::{CliFilterSpecError, format_inline_modifier_spec, parse_inline_modifier_spec},
    compiler::{
        PushPullStopOffsets, compile_effective_recipe, decompose_legacy_recipe,
        evaluate_push_pull_stop_offsets,
    },
    modifiers::{
        EditDocumentError, FORMAT_EDIT_DOC_V2_WIRE, FORMAT_FILTER_STACK_V1_WIRE,
        FORMAT_RECIPE_V1_WIRE, FilmicDocumentFormat, ModifierBlendMode, ModifierCardinality,
        ModifierId, ModifierKind, ModifierMediaSupport, ModifierStageScope, RecipeModifier,
        RecipeModifierPayload, SavedFilterStackDocument,
    },
    selective_merge::{RecipeCopyCategory, merge_documents_selective},
};
use super::{
    ChannelIsolationMode, ColorBalanceThreeWay, ColorCurvesConfig, DehazeMode,
    FILMIC_FILE_EXTENSION, FilmRecipe, FocusPeakingColor, GamutWarningSpace, GraduatedNdRecipe,
    HalationResponseMode, HighlightReconstructConfig, LensCorrectionMode, LocalAdjustmentLayer,
    LocalContrastMode, LocalLaplacianConfig, MonitoringOverlays, MonoContrastFilter,
    RecipeInputDomain, SensorLogMode, SpotHealStroke, TargetedColorSlice, TonemapMode,
    sanitize_recipe,
};
use crate::{
    capture::photo_frame::PhotoFrameStyle,
    color_science::{
        DirCouplerMode, NegativeScanConfig, OpticalMistProfile, OutputColorSpace,
        SpectralCustomFilter, SpectralEmulsionMode, SpectralEnlargerConfig, SpectralGlassFilter,
        bleach_bypass::BleachBypassMode, cross_processing::CrossProcessMode,
        infrared::InfraredMode, solarization::SolarizationMode, toning::DarkroomToner,
    },
    optics::{
        AnamorphicCoating, AnamorphicDesqueeze, ApertureBladeCount, FramingAspectRatio,
        FramingMaskOpacity,
    },
    presets::{FilmFormatGauge, FilmStockId},
    video_pipeline::VideoGradeKeyframe,
};

/// Layer 1 — Per-image RAW/capture development, scene recovery, negative scan calibration,
/// geometry, retouching, local masks, and per-image `POINT COLOR` (`color_slices`).
///
/// Preserved automatically across base-stock switches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NegativeDevelopState {
    pub iso: u32,
    pub exposure_time_ns: u64,
    pub black_level: f32,
    pub dpc_threshold: f32,
    pub gic_threshold: f32,
    #[serde(default)]
    pub highlight_reconstruct: HighlightReconstructConfig,
    pub lens_shading_r: f32,
    pub lens_shading_g: f32,
    pub lens_shading_b: f32,
    pub face_priority_weight: f32,
    pub time: f32,
    pub log_mode: SensorLogMode,
    pub is_raw: RecipeInputDomain,
    pub color_space: OutputColorSpace,

    pub negative_scan_inversion: bool,
    pub negative_scan_config: Option<NegativeScanConfig>,

    pub smart_awb: bool,
    pub temperature: f32,
    pub tint: f32,
    pub smart_exposure: bool,
    pub exposure_compensation: f32,
    pub shadow_lift: f32,
    pub highlight_rolloff: f32,
    pub hdr_intensity: f32,
    pub local_tonemap_strength: f32,

    pub denoise_luma: f32,
    pub denoise_chroma: f32,
    pub sharpening: f32,
    pub capture_sharpening: f32,
    pub defringe_amount: f32,
    pub moire_suppression: f32,
    pub chromatic_aberration_amount: f32,
    pub lens_distortion_amount: f32,
    pub lens_distortion_k2: f32,
    pub lens_correction: LensCorrectionMode,

    pub framing_mask: FramingAspectRatio,
    pub framing_mask_mode: FramingMaskOpacity,
    pub desqueeze_ratio: AnamorphicDesqueeze,
    pub horizon_roll_deg: f32,
    pub keystone_pitch: f32,
    pub keystone_yaw: f32,

    pub peaking_sensitivity: f32,
    pub peaking_color: FocusPeakingColor,
    pub overlays: MonitoringOverlays,

    pub spot_heals: Vec<SpotHealStroke>,
    pub local_layers: Vec<LocalAdjustmentLayer>,
    pub color_slices: Vec<TargetedColorSlice>,
}

impl NegativeDevelopState {
    /// Extracts all Layer-1 per-image fields from a flat [`FilmRecipe`].
    #[must_use]
    pub fn from_recipe(r: &FilmRecipe) -> Self {
        Self {
            iso: r.iso,
            exposure_time_ns: r.exposure_time_ns,
            black_level: r.black_level,
            dpc_threshold: r.dpc_threshold,
            gic_threshold: r.gic_threshold,
            highlight_reconstruct: r.highlight_reconstruct,
            lens_shading_r: r.lens_shading_r,
            lens_shading_g: r.lens_shading_g,
            lens_shading_b: r.lens_shading_b,
            face_priority_weight: r.face_priority_weight,
            time: r.time,
            log_mode: r.log_mode,
            is_raw: r.is_raw,
            color_space: r.color_space,
            negative_scan_inversion: r.negative_scan_inversion,
            negative_scan_config: r.negative_scan_config,
            smart_awb: r.smart_awb,
            temperature: r.temperature,
            tint: r.tint,
            smart_exposure: r.smart_exposure,
            exposure_compensation: r.exposure_compensation,
            shadow_lift: r.shadow_lift,
            highlight_rolloff: r.highlight_rolloff,
            hdr_intensity: r.hdr_intensity,
            local_tonemap_strength: r.local_tonemap_strength,
            denoise_luma: r.denoise_luma,
            denoise_chroma: r.denoise_chroma,
            sharpening: r.sharpening,
            capture_sharpening: r.capture_sharpening,
            defringe_amount: r.defringe_amount,
            moire_suppression: r.moire_suppression,
            chromatic_aberration_amount: r.chromatic_aberration_amount,
            lens_distortion_amount: r.lens_distortion_amount,
            lens_distortion_k2: r.lens_distortion_k2,
            lens_correction: r.lens_correction,
            framing_mask: r.framing_mask,
            framing_mask_mode: r.framing_mask_mode,
            desqueeze_ratio: r.desqueeze_ratio,
            horizon_roll_deg: r.horizon_roll_deg,
            keystone_pitch: r.keystone_pitch,
            keystone_yaw: r.keystone_yaw,
            peaking_sensitivity: r.peaking_sensitivity,
            peaking_color: r.peaking_color,
            overlays: r.overlays,
            spot_heals: r.spot_heals.clone(),
            local_layers: r.local_layers.clone(),
            color_slices: r.color_slices.clone(),
        }
    }
}

impl Default for NegativeDevelopState {
    fn default() -> Self {
        Self::from_recipe(&FilmRecipe::default())
    }
}

/// Layer 2 — Base emulsion stock look (tonemap, spectral emulsion, DIR couplers, intrinsic EV &
/// relative AWB shifts, tone curves, 8-band HSL, split toning, 3-way color balance wheels, and the
/// stock's native grain/halation/optics baseline).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilmSimLook {
    pub name: String,
    pub author: String,
    pub description: String,

    pub film_stock: Option<FilmStockId>,
    pub stock_intensity: f32,
    pub color_matrix: Vec<f32>,
    pub tonemap_mode: TonemapMode,
    pub hdr_headroom: f32,

    pub dir_coupler_strength: f32,
    pub dir_coupler_mode: DirCouplerMode,
    pub spectral_emulsion_mode: SpectralEmulsionMode,
    pub spectral_enlarger_config: Option<SpectralEnlargerConfig>,
    pub spectral_custom_filter: Option<SpectralCustomFilter>,

    pub default_exposure_ev: f32,
    pub awb_shift_kelvin: f32,
    pub awb_shift_tint: f32,

    pub contrast: f32,
    pub curves_midpoint: f32,
    pub hd_gamma: f32,
    pub hd_toe: f32,
    pub hd_shoulder: f32,
    pub curves_toe_r: f32,
    pub curves_toe_g: f32,
    pub curves_toe_b: f32,
    pub curves_shoulder_r: f32,
    pub curves_shoulder_g: f32,
    pub curves_shoulder_b: f32,

    pub saturation: f32,
    pub hsl_sat_reds: f32,
    pub hsl_sat_oranges: f32,
    pub hsl_sat_yellows: f32,
    pub hsl_sat_greens: f32,
    pub hsl_sat_cyans: f32,
    pub hsl_sat_blues: f32,
    pub hsl_sat_purples: f32,
    pub hsl_sat_magentas: f32,
    pub hsl_lum_reds: f32,
    pub hsl_lum_oranges: f32,
    pub hsl_lum_yellows: f32,
    pub hsl_lum_greens: f32,
    pub hsl_lum_cyans: f32,
    pub hsl_lum_blues: f32,
    pub hsl_lum_purples: f32,
    pub hsl_lum_magentas: f32,
    pub hsl_hue_red: f32,
    pub hsl_hue_orange: f32,
    pub hsl_hue_yellow: f32,
    pub hsl_hue_green: f32,
    pub hsl_hue_aqua: f32,
    pub hsl_hue_blue: f32,
    pub hsl_hue_purple: f32,
    pub hsl_hue_magenta: f32,

    pub split_shadow_hue: f32,
    pub split_shadow_saturation: f32,
    pub split_highlight_hue: f32,
    pub split_highlight_saturation: f32,
    pub split_balance: f32,
    pub color_balance_three_way: ColorBalanceThreeWay,

    // Stock native baselines overridden/stripped by Layer-3 modifiers.
    pub base_film_format_gauge: FilmFormatGauge,
    pub base_grain_amount: f32,
    pub base_grain_roughness: f32,
    pub base_grain_color_correlation: f32,
    pub base_halation_amount: f32,
    pub base_halation_bounces: u32,
    pub base_halation_energy_conserving: HalationResponseMode,
    #[serde(default)]
    pub base_halation_highlight_boost: f32,
    pub base_optical_mist_profile: OpticalMistProfile,
    pub base_optical_mist_strength: f32,
    pub base_optical_mist_scale: f32,
    pub base_optical_mist_warmth: f32,
    pub base_diffusion_amount: f32,
    pub base_spectral_glass_filter: SpectralGlassFilter,
    pub base_mono_contrast_filter: MonoContrastFilter,
    pub base_infrared_mode: InfraredMode,
    pub base_infrared_intensity: f32,
    pub base_light_leak_intensity: f32,
    pub base_vignette_amount: f32,
    #[serde(default = "crate::recipe::default_vignette_midpoint")]
    pub base_vignette_midpoint: f32,
    #[serde(default = "crate::recipe::default_vignette_feather")]
    pub base_vignette_feather: f32,
    pub base_flare_anamorphic_streak: f32,
    pub base_flare_streak_tint: AnamorphicCoating,
    pub base_flare_ghost_intensity: f32,
    pub base_spectral_dispersion_amount: f32,
    pub base_aperture_blades: ApertureBladeCount,
    pub base_clarity: f32,
    pub base_dehaze_amount: f32,
    pub base_cross_process_mode: CrossProcessMode,
    pub base_bleach_bypass_mode: BleachBypassMode,
    pub base_bleach_bypass_intensity: f32,
    pub base_darkroom_toner: DarkroomToner,
    pub base_toner_intensity: f32,
    pub base_toner_balance: f32,
    pub base_solarization_mode: SolarizationMode,
    pub base_solarization_intensity: f32,
    pub base_solarization_threshold: f32,
}

impl FilmSimLook {
    /// Extracts Layer-2 base emulsion look fields from a flat [`FilmRecipe`].
    #[must_use]
    pub fn from_recipe(r: &FilmRecipe) -> Self {
        Self {
            name: r.name.clone(),
            author: r.author.clone(),
            description: r.description.clone(),
            film_stock: r.film_stock,
            stock_intensity: r.stock_intensity,
            color_matrix: r.color_matrix.clone(),
            tonemap_mode: r.tonemap_mode,
            hdr_headroom: r.hdr_headroom,
            dir_coupler_strength: r.dir_coupler_strength,
            dir_coupler_mode: r.dir_coupler_mode,
            spectral_emulsion_mode: r.spectral_emulsion_mode,
            spectral_enlarger_config: r.spectral_enlarger_config,
            spectral_custom_filter: r.spectral_custom_filter,
            default_exposure_ev: r.default_exposure_ev,
            awb_shift_kelvin: r.awb_shift_kelvin,
            awb_shift_tint: r.awb_shift_tint,
            contrast: r.contrast,
            curves_midpoint: r.curves_midpoint,
            hd_gamma: r.hd_gamma,
            hd_toe: r.hd_toe,
            hd_shoulder: r.hd_shoulder,
            curves_toe_r: r.curves_toe_r,
            curves_toe_g: r.curves_toe_g,
            curves_toe_b: r.curves_toe_b,
            curves_shoulder_r: r.curves_shoulder_r,
            curves_shoulder_g: r.curves_shoulder_g,
            curves_shoulder_b: r.curves_shoulder_b,
            saturation: r.saturation,
            hsl_sat_reds: r.hsl_sat_reds,
            hsl_sat_oranges: r.hsl_sat_oranges,
            hsl_sat_yellows: r.hsl_sat_yellows,
            hsl_sat_greens: r.hsl_sat_greens,
            hsl_sat_cyans: r.hsl_sat_cyans,
            hsl_sat_blues: r.hsl_sat_blues,
            hsl_sat_purples: r.hsl_sat_purples,
            hsl_sat_magentas: r.hsl_sat_magentas,
            hsl_lum_reds: r.hsl_lum_reds,
            hsl_lum_oranges: r.hsl_lum_oranges,
            hsl_lum_yellows: r.hsl_lum_yellows,
            hsl_lum_greens: r.hsl_lum_greens,
            hsl_lum_cyans: r.hsl_lum_cyans,
            hsl_lum_blues: r.hsl_lum_blues,
            hsl_lum_purples: r.hsl_lum_purples,
            hsl_lum_magentas: r.hsl_lum_magentas,
            hsl_hue_red: r.hsl_hue_red,
            hsl_hue_orange: r.hsl_hue_orange,
            hsl_hue_yellow: r.hsl_hue_yellow,
            hsl_hue_green: r.hsl_hue_green,
            hsl_hue_aqua: r.hsl_hue_aqua,
            hsl_hue_blue: r.hsl_hue_blue,
            hsl_hue_purple: r.hsl_hue_purple,
            hsl_hue_magenta: r.hsl_hue_magenta,
            split_shadow_hue: r.split_shadow_hue,
            split_shadow_saturation: r.split_shadow_saturation,
            split_highlight_hue: r.split_highlight_hue,
            split_highlight_saturation: r.split_highlight_saturation,
            split_balance: r.split_balance,
            color_balance_three_way: r.color_balance_three_way,
            base_film_format_gauge: r.film_format_gauge,
            base_grain_amount: r.grain_amount,
            base_grain_roughness: r.grain_roughness,
            base_grain_color_correlation: r.grain_color_correlation,
            base_halation_amount: r.halation_amount,
            base_halation_bounces: r.halation_bounces,
            base_halation_highlight_boost: r.halation_highlight_boost,
            base_halation_energy_conserving: r.halation_energy_conserving,
            base_optical_mist_profile: r.optical_mist_profile,
            base_optical_mist_strength: r.optical_mist_strength,
            base_optical_mist_scale: r.optical_mist_scale,
            base_optical_mist_warmth: r.optical_mist_warmth,
            base_diffusion_amount: r.diffusion_amount,
            base_spectral_glass_filter: r.spectral_glass_filter,
            base_mono_contrast_filter: r.mono_contrast_filter,
            base_infrared_mode: r.infrared_mode,
            base_infrared_intensity: r.infrared_intensity,
            base_light_leak_intensity: r.light_leak_intensity,
            base_vignette_amount: r.vignette_amount,
            base_vignette_midpoint: r.vignette_midpoint,
            base_vignette_feather: r.vignette_feather,
            base_flare_anamorphic_streak: r.flare_anamorphic_streak,
            base_flare_streak_tint: r.flare_streak_tint,
            base_flare_ghost_intensity: r.flare_ghost_intensity,
            base_spectral_dispersion_amount: r.spectral_dispersion_amount,
            base_aperture_blades: r.aperture_blades,
            base_clarity: r.clarity,
            base_dehaze_amount: r.dehaze_amount,
            base_cross_process_mode: r.cross_process_mode,
            base_bleach_bypass_mode: r.bleach_bypass_mode,
            base_bleach_bypass_intensity: r.bleach_bypass_intensity,
            base_darkroom_toner: r.darkroom_toner,
            base_toner_intensity: r.toner_intensity,
            base_toner_balance: r.toner_balance,
            base_solarization_mode: r.solarization_mode,
            base_solarization_intensity: r.solarization_intensity,
            base_solarization_threshold: r.solarization_threshold,
        }
    }
}

impl Default for FilmSimLook {
    fn default() -> Self {
        Self::from_recipe(&FilmRecipe::default())
    }
}

/// Complete strongly-typed 3-layer non-destructive edit document (`"filmic-edit-doc-v2"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoEditDocument {
    /// Canonical schema header ([`FilmicDocumentFormat::EditDocV2`]).
    pub format: FilmicDocumentFormat,
    /// Canonical `.filmic` extension string.
    pub file_extension: String,
    /// Next monotonic [`ModifierId`] value to allocate on insertion.
    #[serde(default = "default_next_modifier_id")]
    pub next_modifier_id: u64,
    /// Layer 1: Per-image RAW/capture development, framing, retouch & `POINT COLOR`.
    pub negative: NegativeDevelopState,
    /// Layer 2: Base emulsion stock look.
    pub stock: FilmSimLook,
    /// Layer 3: Ordered, individually toggleable stackable filters & darkroom modifiers.
    #[serde(default)]
    pub modifiers: Vec<RecipeModifier>,
    /// Freeform PCHIP tone curves, `OKLab` `C/Y` & `C/C` chroma curves, and guided chroma smoothing.
    #[serde(default)]
    pub color_curves: Option<ColorCurvesConfig>,
    /// Transient out-of-gamut checkerboard preview space (mirrors `negative.overlays`).
    #[serde(default)]
    pub gamut_warning_space: GamutWarningSpace,
    /// Transient RGB channel-isolation preview mode (mirrors `negative.overlays`).
    #[serde(default)]
    pub channel_isolation_mode: ChannelIsolationMode,
    /// Atmospheric dehaze algorithm (`LocalContrast` vs `DarkChannelGuided`).
    #[serde(default)]
    pub dehaze_mode: DehazeMode,
    /// Per-image oriented Beer–Lambert graduated neutral-density optical filter.
    #[serde(default)]
    pub graduated_nd: Option<GraduatedNdRecipe>,
    /// Multi-scale local contrast engine (`EdgeAwarePyramid` vs `FastLocalLaplacian`).
    #[serde(default)]
    pub local_contrast_mode: LocalContrastMode,
    /// Multi-band Fast Local Laplacian configuration.
    #[serde(default)]
    pub local_laplacian_config: Option<LocalLaplacianConfig>,
}

const fn default_next_modifier_id() -> u64 {
    1
}

impl Default for PhotoEditDocument {
    fn default() -> Self {
        Self::from_layers(
            NegativeDevelopState::default(),
            FilmSimLook::default(),
            Vec::new(),
            1,
        )
    }
}

impl PhotoEditDocument {
    /// Constructs a [`PhotoEditDocument`] directly from explicit Layer-1/2/3 components.
    #[must_use]
    pub fn from_layers(
        negative: NegativeDevelopState,
        stock: FilmSimLook,
        modifiers: Vec<RecipeModifier>,
        next_modifier_id: u64,
    ) -> Self {
        let max_seen = modifiers.iter().map(|m| m.id.value).max().unwrap_or(0);
        Self {
            format: FilmicDocumentFormat::EditDocV2,
            file_extension: FILMIC_FILE_EXTENSION.to_string(),
            next_modifier_id: next_modifier_id.max(max_seen.saturating_add(1)),
            negative,
            stock,
            modifiers,
            color_curves: None,
            gamut_warning_space: GamutWarningSpace::Off,
            channel_isolation_mode: ChannelIsolationMode::Off,
            dehaze_mode: DehazeMode::LocalContrast,
            graduated_nd: None,
            local_contrast_mode: LocalContrastMode::EdgeAwarePyramid,
            local_laplacian_config: None,
        }
    }

    /// Populates the Wave S79.5b grading, optical filter, and monitoring fields from a flat
    /// [`FilmRecipe`] so `FilmRecipe <-> PhotoEditDocument` round-trips preserve every parameter.
    #[must_use]
    pub fn with_s79_grading_from_recipe(mut self, recipe: &FilmRecipe) -> Self {
        self.color_curves.clone_from(&recipe.color_curves);
        self.gamut_warning_space = recipe.gamut_warning_space;
        self.channel_isolation_mode = recipe.channel_isolation_mode;
        self.dehaze_mode = recipe.dehaze_mode;
        self.graduated_nd = recipe.graduated_nd;
        self.local_contrast_mode = recipe.local_contrast_mode;
        self.local_laplacian_config = recipe.local_laplacian_config;
        self
    }

    /// Compiles this 3-layer document into a sanitized flat [`FilmRecipe`] (`< 5 µs`).
    #[must_use]
    pub fn compile(&self) -> FilmRecipe {
        compile_effective_recipe(self)
    }

    /// Serializes this document to pretty `filmic-edit-doc-v2` JSON.
    ///
    /// # Errors
    ///
    /// Returns [`EditDocumentError::Json`] if serialization fails.
    pub fn to_json(&self) -> Result<String, EditDocumentError> {
        serde_json::to_string_pretty(self).map_err(|e| EditDocumentError::Json(e.to_string()))
    }

    /// Deserializes either a `filmic-edit-doc-v2` [`PhotoEditDocument`] **or** a legacy flat
    /// `filmic-recipe-v1` [`FilmRecipe`] (automatically decomposed losslessly).
    ///
    /// # Errors
    ///
    /// Returns [`EditDocumentError`] if the JSON is neither a valid `EditDocV2` nor `RecipeV1`.
    pub fn from_json_any(raw: &str) -> Result<Self, EditDocumentError> {
        if let Ok(mut parsed) = serde_json::from_str::<Self>(raw) {
            if parsed.format != FilmicDocumentFormat::EditDocV2 {
                return Err(EditDocumentError::UnsupportedFormat {
                    expected: FORMAT_EDIT_DOC_V2_WIRE,
                    found: parsed.format.wire_str().to_string(),
                });
            }
            parsed.modifiers = parsed
                .modifiers
                .into_iter()
                .map(|m| m.sanitized())
                .collect();
            let max_id = parsed
                .modifiers
                .iter()
                .map(|m| m.id.value)
                .max()
                .unwrap_or(0);
            parsed.next_modifier_id = parsed.next_modifier_id.max(max_id.saturating_add(1));
            return Ok(parsed);
        }
        let legacy =
            FilmRecipe::from_json(raw).map_err(|e| EditDocumentError::Json(e.to_string()))?;
        Ok(decompose_legacy_recipe(&legacy))
    }

    /// Switches Layer 2 to `new_stock_recipe` while preserving **all** Layer-1 per-image fields
    /// (WB, explicit EV override, negative scan config, denoise, lens correction, geometry,
    /// `graduated_nd`, `color_slices`, `spot_heals`, `local_layers`, and transient preview
    /// overlays) AND **all** active Layer-3 `modifiers`.
    #[must_use]
    pub fn switch_stock_preserving_layers(&self, new_stock_recipe: &FilmRecipe) -> Self {
        let clean_stock = sanitize_recipe(new_stock_recipe.clone());
        let has_explicit_ev_override =
            (self.negative.exposure_compensation - self.stock.default_exposure_ev).abs()
                > f32::EPSILON;
        let mut next = self.clone();
        next.stock = FilmSimLook::from_recipe(&clean_stock);
        next.color_curves = clean_stock.color_curves;
        next.dehaze_mode = clean_stock.dehaze_mode;
        next.local_contrast_mode = clean_stock.local_contrast_mode;
        next.local_laplacian_config = clean_stock.local_laplacian_config;
        if !has_explicit_ev_override {
            next.negative.exposure_compensation = clean_stock.default_exposure_ev;
        }
        next
    }

    /// Upserts `modifier` into Layer 3, deduplicating [`ModifierCardinality::Singular`] entries
    /// in place and assigning a fresh monotonic [`ModifierId`] on new insertions.
    ///
    /// # Errors
    ///
    /// Returns [`EditDocumentError::RollStockLocked`] if `is_stock_locked` is `true` and the
    /// modifier belongs to a locked [`ModifierStageScope`].
    pub fn upsert_modifier(
        &self,
        modifier: &RecipeModifier,
        is_stock_locked: bool,
    ) -> Result<Self, EditDocumentError> {
        let mut clean = modifier.sanitized();
        if is_stock_locked && !clean.payload.allowed_while_roll_locked() {
            return Err(EditDocumentError::RollStockLocked {
                kind: clean.payload.kind(),
            });
        }
        let mut next = self.clone();
        if clean.id.value != 0
            && let Some(slot) = next.modifiers.iter_mut().find(|m| m.id == clean.id)
        {
            *slot = clean;
            return Ok(next);
        }
        if clean.payload.cardinality() == ModifierCardinality::Singular {
            let target_kind = clean.payload.kind();
            if let Some(slot) = next
                .modifiers
                .iter_mut()
                .find(|m| m.payload.kind() == target_kind)
            {
                clean.id = slot.id;
                *slot = clean;
                return Ok(next);
            }
        }
        clean.id = ModifierId::new(next.next_modifier_id.max(1));
        next.next_modifier_id = clean.id.value.saturating_add(1);
        next.modifiers.push(clean);
        Ok(next)
    }

    /// Toggles `enabled` on the modifier identified by `id`.
    ///
    /// # Errors
    ///
    /// Returns [`EditDocumentError::ModifierNotFound`] or [`EditDocumentError::RollStockLocked`].
    pub fn toggle_modifier(
        &self,
        id: ModifierId,
        is_stock_locked: bool,
    ) -> Result<Self, EditDocumentError> {
        let mut next = self.clone();
        let slot = next
            .modifiers
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(EditDocumentError::ModifierNotFound(id))?;
        if is_stock_locked && !slot.payload.allowed_while_roll_locked() {
            return Err(EditDocumentError::RollStockLocked {
                kind: slot.payload.kind(),
            });
        }
        slot.enabled = !slot.enabled;
        Ok(next)
    }

    /// Sets `strength` on the modifier identified by `id` (clamped to legal payload bounds).
    ///
    /// # Errors
    ///
    /// Returns [`EditDocumentError::ModifierNotFound`] or [`EditDocumentError::RollStockLocked`].
    pub fn set_modifier_strength(
        &self,
        id: ModifierId,
        strength: f32,
        is_stock_locked: bool,
    ) -> Result<Self, EditDocumentError> {
        let mut next = self.clone();
        let slot = next
            .modifiers
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(EditDocumentError::ModifierNotFound(id))?;
        if is_stock_locked && !slot.payload.allowed_while_roll_locked() {
            return Err(EditDocumentError::RollStockLocked {
                kind: slot.payload.kind(),
            });
        }
        slot.strength = strength;
        *slot = slot.sanitized();
        Ok(next)
    }

    /// Cycles [`ModifierBlendMode`] (`+` -> `=` -> `⊘` -> `+`) on the modifier identified by `id`.
    ///
    /// # Errors
    ///
    /// Returns [`EditDocumentError::ModifierNotFound`] or [`EditDocumentError::RollStockLocked`].
    pub fn cycle_modifier_blend_mode(
        &self,
        id: ModifierId,
        is_stock_locked: bool,
    ) -> Result<Self, EditDocumentError> {
        let mut next = self.clone();
        let slot = next
            .modifiers
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(EditDocumentError::ModifierNotFound(id))?;
        if is_stock_locked && !slot.payload.allowed_while_roll_locked() {
            return Err(EditDocumentError::RollStockLocked {
                kind: slot.payload.kind(),
            });
        }
        slot.blend_mode = slot
            .blend_mode
            .next_cycled(slot.payload.supports_strip_to_zero());
        if slot.blend_mode == ModifierBlendMode::StripToZero {
            slot.strength = 0.0;
        } else if slot.strength.abs() <= f32::EPSILON {
            slot.strength = slot.payload.default_strength();
        }
        *slot = slot.sanitized();
        Ok(next)
    }

    /// Removes the modifier identified by `id`.
    ///
    /// # Errors
    ///
    /// Returns [`EditDocumentError::ModifierNotFound`] or [`EditDocumentError::RollStockLocked`].
    pub fn remove_modifier(
        &self,
        id: ModifierId,
        is_stock_locked: bool,
    ) -> Result<Self, EditDocumentError> {
        let pos = self
            .modifiers
            .iter()
            .position(|m| m.id == id)
            .ok_or(EditDocumentError::ModifierNotFound(id))?;
        if is_stock_locked && !self.modifiers[pos].payload.allowed_while_roll_locked() {
            return Err(EditDocumentError::RollStockLocked {
                kind: self.modifiers[pos].payload.kind(),
            });
        }
        let mut next = self.clone();
        next.modifiers.remove(pos);
        Ok(next)
    }

    /// Moves the modifier at `from_index` to `to_index` (clamped to stack length).
    #[must_use]
    pub fn reorder_modifier(&self, from_index: usize, to_index: usize) -> Self {
        let mut next = self.clone();
        if from_index >= next.modifiers.len() || next.modifiers.len() < 2 {
            return next;
        }
        let target = to_index.min(next.modifiers.len() - 1);
        let item = next.modifiers.remove(from_index);
        next.modifiers.insert(target, item);
        next
    }

    /// Clears modifiers (preserving locked lab processes when `is_stock_locked == true`).
    #[must_use]
    pub fn clear_modifiers(&self, is_stock_locked: bool) -> Self {
        let mut next = self.clone();
        if is_stock_locked {
            next.modifiers
                .retain(|m| !m.payload.allowed_while_roll_locked());
        } else {
            next.modifiers.clear();
        }
        next
    }

    /// Extracts a reusable Film Recipe preset (`Layer 2 + Layer 3`), resetting per-image RAW
    /// exposure/WB/crop/masks/heals/negative-scan fields. Optionally includes `POINT COLOR`
    /// (`color_slices`) when `include_point_color == true`.
    #[must_use]
    pub fn extract_film_recipe_preset(&self, include_point_color: bool) -> FilmRecipe {
        let compiled = self.compile();
        let mut preset = compiled.extract_film_sim();
        if include_point_color {
            preset.color_slices = self
                .negative
                .color_slices
                .iter()
                .copied()
                .map(|mut s| {
                    s.isolate_range_preview = false;
                    s
                })
                .collect();
        } else {
            preset.color_slices.clear();
        }
        sanitize_recipe(preset)
    }

    /// Extracts a standalone [`SavedFilterStackDocument`] (`Layer 3` only).
    #[must_use]
    pub fn extract_filter_stack(
        &self,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> SavedFilterStackDocument {
        SavedFilterStackDocument::new(name, description, self.modifiers.clone())
    }

    /// Applies a [`SavedFilterStackDocument`] onto this document (`append == false` replaces
    /// unlocked modifiers first; `append == true` layers/upserts in order).
    ///
    /// # Errors
    ///
    /// Returns [`EditDocumentError::RollStockLocked`] if `is_stock_locked == true` and the stack
    /// contains a locked lab modifier.
    pub fn apply_filter_stack(
        &self,
        stack: &SavedFilterStackDocument,
        append: bool,
        is_stock_locked: bool,
    ) -> Result<Self, EditDocumentError> {
        let mut next = if append {
            self.clone()
        } else {
            self.clear_modifiers(is_stock_locked)
        };
        for modifier in &stack.modifiers {
            let mut copy = modifier.clone();
            copy.id = ModifierId::new(0);
            next = next.upsert_modifier(&copy, is_stock_locked)?;
        }
        Ok(next)
    }

    /// Resolves the last active [`PhotoFrameStyle`] configured by a `PrintFrame` modifier, if any.
    #[must_use]
    pub fn effective_print_frame(&self) -> Option<PhotoFrameStyle> {
        let mut resolved = None;
        for modifier in &self.modifiers {
            if !modifier.enabled {
                continue;
            }
            if let RecipeModifierPayload::PrintFrame { style, .. } = &modifier.payload {
                resolved = if modifier.blend_mode == ModifierBlendMode::StripToZero {
                    Some(PhotoFrameStyle::None)
                } else {
                    Some(*style)
                };
            }
        }
        resolved
    }
}

/// Propagates a clip-wide base-stock change and/or Layer-3 modifier list across existing
/// [`VideoGradeKeyframe`] entries **without** wiping per-keyframe WB/EV, `POINT COLOR`,
/// local masks, reframe (`crop_zoom`, `pan_x`, `pan_y`), or interpolation `easing`.
#[must_use]
pub fn apply_clip_layer_change_to_keyframes(
    keyframes: &[VideoGradeKeyframe],
    new_stock_recipe: Option<&FilmRecipe>,
    modifiers_to_apply: &[RecipeModifier],
) -> Vec<VideoGradeKeyframe> {
    keyframes
        .iter()
        .map(|kf| {
            let mut doc = decompose_legacy_recipe(&kf.recipe);
            if let Some(stock_recipe) = new_stock_recipe {
                doc = doc.switch_stock_preserving_layers(stock_recipe);
            }
            for modifier in modifiers_to_apply {
                let mut copy = modifier.clone();
                copy.id = ModifierId::new(0);
                if let Ok(updated) = doc.upsert_modifier(&copy, false) {
                    doc = updated;
                }
            }
            let compiled = doc.compile();
            let mut next_kf = kf.clone();
            if let Some(stock_recipe) = new_stock_recipe {
                next_kf.stock_id = stock_recipe.film_stock;
            }
            next_kf.recipe = compiled;
            next_kf
        })
        .collect()
}
