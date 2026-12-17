//! Flutter Rust Bridge entrypoints for the 3-layer [`PhotoEditDocument`] SSOT, Layer-3
//! [`RecipeModifier`] stack operations, [`SavedFilterStackDocument`] import/export, selective
//! multi-category copy/paste merging, video keyframe propagation, and one-shot Layer-1
//! Auto-Assist solvers.
//!
//! Uses flat strongly-typed `Frb*` structs (zero `freezed` dependency, zero untyped JSON blobs,
//! 100% typed enum fields matching `LocalAdjustmentLayer`) with exhaustive lossless conversions
//! to/from Rust's tagged [`RecipeModifierPayload`] enum.
//!
//! NOTE: Never declare module-level `const` items inside `src/api/**` (`flutter_rust_bridge` 2.8
//! exports module-level `const` items in `src/api/**` as broken getters).

use crate::{
    capture::{image_ops::decode_upright_rgb_from_encoded_bytes, photo_frame::PhotoFrameStyle},
    color_science::{
        OpticalMistProfile, SpectralGlassFilter, bleach_bypass::BleachBypassMode,
        cross_processing::CrossProcessMode, infrared::InfraredMode, solarization::SolarizationMode,
        toning::DarkroomToner,
    },
    optics::{AnamorphicCoating, ApertureBladeCount},
    pipeline::dng_opcode::extract_optional_dng_noise_model,
    presets::{FilmFormatGauge, FilmStockId},
    recipe::{
        AutoSolveKind, AutoSolveResult, ChannelIsolationMode, ColorCurvesConfig, DehazeMode,
        FilmRecipe, FilmSimLook, FilmicDocumentFormat, GamutWarningSpace, GraduatedNdRecipe,
        HalationResponseMode, LocalContrastMode, LocalLaplacianConfig, ModifierBlendMode,
        ModifierId, ModifierKind, ModifierMediaSupport, ModifierStageScope, MonoContrastFilter,
        NegativeDevelopState, PhotoEditDocument, RecipeCopyCategory, RecipeModifier,
        RecipeModifierPayload, SavedFilterStackDocument, apply_clip_layer_change_to_keyframes,
        auto_solve_denoise_for_sensor, auto_solve_rgb8, auto_solve_video_rgb8,
        compile_effective_recipe, decompose_legacy_recipe, default_halation_bounces,
        default_optical_mist_scale, merge_documents_selective, parse_inline_modifier_spec,
    },
    video_pipeline::keyframes::{KeyframeEasing, VideoGradeKeyframe},
};

/// Visibility flags for photographic print-frame border imprints over FRB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrbPrintFrameVisibility {
    pub show_film_simulation: bool,
    pub show_exposure_metadata: bool,
    pub show_caption_label: bool,
}

/// Flat strongly-typed FRB projection of [`RecipeModifier`] + Rust-derived capability flags.
#[derive(Debug, Clone, PartialEq)]
pub struct FrbRecipeModifier {
    pub id: u64,
    pub enabled: bool,
    pub strength: f32,
    pub blend_mode: ModifierBlendMode,
    pub kind: ModifierKind,
    pub stage_scope: ModifierStageScope,
    pub media_support: ModifierMediaSupport,
    pub supports_strip_to_zero: bool,
    pub allowed_while_roll_locked: bool,
    pub grain_gauge: FilmFormatGauge,
    pub grain_roughness: f32,
    pub grain_color_correlation: f32,
    pub halation_bounces: u32,
    pub halation_response_mode: HalationResponseMode,
    pub mist_profile: OpticalMistProfile,
    pub mist_scale: f32,
    pub mist_warmth: f32,
    pub spectral_glass_filter: SpectralGlassFilter,
    pub mono_contrast_filter: MonoContrastFilter,
    pub infrared_mode: InfraredMode,
    pub flare_anamorphic_streak: f32,
    pub flare_streak_tint: AnamorphicCoating,
    pub flare_ghost_intensity: f32,
    pub flare_spectral_dispersion: f32,
    pub flare_aperture_blades: ApertureBladeCount,
    pub denoise_luma: f32,
    pub denoise_chroma: f32,
    pub push_pull_stops: f32,
    pub cross_process_mode: CrossProcessMode,
    pub bleach_bypass_mode: BleachBypassMode,
    pub paper_toner: DarkroomToner,
    pub paper_toner_balance: f32,
    pub solarization_mode: SolarizationMode,
    pub solarization_threshold: f32,
    pub custom_lut_title: String,
    pub custom_lut_path: Option<String>,
    pub print_frame_style: PhotoFrameStyle,
    pub print_frame_visibility: FrbPrintFrameVisibility,
    pub print_frame_caption_label: String,
}

impl FrbRecipeModifier {
    fn base_from_domain(modifier: &RecipeModifier) -> Self {
        let p = &modifier.payload;
        Self {
            id: modifier.id.value,
            enabled: modifier.enabled,
            strength: modifier.strength,
            blend_mode: modifier.blend_mode,
            kind: p.kind(),
            stage_scope: p.stage_scope(),
            media_support: p.media_support(),
            supports_strip_to_zero: p.supports_strip_to_zero(),
            allowed_while_roll_locked: p.allowed_while_roll_locked(),
            grain_gauge: FilmFormatGauge::StockDefault,
            grain_roughness: 1.0,
            grain_color_correlation: 1.0,
            halation_bounces: default_halation_bounces(),
            halation_response_mode: HalationResponseMode::Additive,
            mist_profile: OpticalMistProfile::ClassicMist,
            mist_scale: default_optical_mist_scale(),
            mist_warmth: 0.0,
            spectral_glass_filter: SpectralGlassFilter::None,
            mono_contrast_filter: MonoContrastFilter::None,
            infrared_mode: InfraredMode::None,
            flare_anamorphic_streak: 0.0,
            flare_streak_tint: AnamorphicCoating::CookeBlue,
            flare_ghost_intensity: 0.0,
            flare_spectral_dispersion: 0.0,
            flare_aperture_blades: ApertureBladeCount::Circular,
            denoise_luma: 0.0,
            denoise_chroma: 0.0,
            push_pull_stops: 0.0,
            cross_process_mode: CrossProcessMode::None,
            bleach_bypass_mode: BleachBypassMode::None,
            paper_toner: DarkroomToner::None,
            paper_toner_balance: 0.0,
            solarization_mode: SolarizationMode::None,
            solarization_threshold: 0.5,
            custom_lut_title: String::new(),
            custom_lut_path: None,
            print_frame_style: PhotoFrameStyle::None,
            print_frame_visibility: FrbPrintFrameVisibility {
                show_film_simulation: true,
                show_exposure_metadata: true,
                show_caption_label: true,
            },
            print_frame_caption_label: String::new(),
        }
    }

    fn from_domain(modifier: &RecipeModifier) -> Self {
        let mut out = Self::base_from_domain(modifier);
        out.apply_payload(&modifier.payload);
        out
    }

    fn apply_payload(&mut self, payload: &RecipeModifierPayload) {
        match payload {
            RecipeModifierPayload::FilmGrain {
                gauge,
                roughness,
                color_correlation,
            } => {
                self.grain_gauge = *gauge;
                self.grain_roughness = *roughness;
                self.grain_color_correlation = *color_correlation;
            }
            RecipeModifierPayload::Halation {
                bounces,
                response_mode,
            } => {
                self.halation_bounces = *bounces;
                self.halation_response_mode = *response_mode;
            }
            RecipeModifierPayload::OpticalMist {
                profile,
                scale,
                warmth,
            } => {
                self.mist_profile = *profile;
                self.mist_scale = *scale;
                self.mist_warmth = *warmth;
            }
            RecipeModifierPayload::SpectralGlass { filter } => {
                self.spectral_glass_filter = *filter;
            }
            RecipeModifierPayload::MonoContrastGlass { filter } => {
                self.mono_contrast_filter = *filter;
            }
            RecipeModifierPayload::Infrared { mode } => self.infrared_mode = *mode,
            RecipeModifierPayload::LensFlare {
                anamorphic_streak,
                streak_tint,
                ghost_intensity,
                spectral_dispersion,
                aperture_blades,
            } => {
                self.flare_anamorphic_streak = *anamorphic_streak;
                self.flare_streak_tint = *streak_tint;
                self.flare_ghost_intensity = *ghost_intensity;
                self.flare_spectral_dispersion = *spectral_dispersion;
                self.flare_aperture_blades = *aperture_blades;
            }
            RecipeModifierPayload::Denoise { luma, chroma } => {
                self.denoise_luma = *luma;
                self.denoise_chroma = *chroma;
            }
            RecipeModifierPayload::PushPull { stops } => self.push_pull_stops = *stops,
            RecipeModifierPayload::CrossProcess { mode } => self.cross_process_mode = *mode,
            RecipeModifierPayload::BleachBypass { mode } => self.bleach_bypass_mode = *mode,
            RecipeModifierPayload::PaperToner { toner, balance } => {
                self.paper_toner = *toner;
                self.paper_toner_balance = *balance;
            }
            RecipeModifierPayload::Solarization { mode, threshold } => {
                self.solarization_mode = *mode;
                self.solarization_threshold = *threshold;
            }
            RecipeModifierPayload::CustomCubeLut { title, lut_path } => {
                self.custom_lut_title.clone_from(title);
                self.custom_lut_path.clone_from(lut_path);
            }
            RecipeModifierPayload::PrintFrame {
                style,
                show_film_simulation,
                show_exposure_metadata,
                show_caption_label,
                caption_label,
            } => {
                self.print_frame_style = *style;
                self.print_frame_visibility = FrbPrintFrameVisibility {
                    show_film_simulation: *show_film_simulation,
                    show_exposure_metadata: *show_exposure_metadata,
                    show_caption_label: *show_caption_label,
                };
                self.print_frame_caption_label.clone_from(caption_label);
            }
            RecipeModifierPayload::GlassDiffusion
            | RecipeModifierPayload::LightLeak
            | RecipeModifierPayload::Vignette
            | RecipeModifierPayload::Clarity
            | RecipeModifierPayload::Dehaze => {}
        }
    }

    fn into_domain(self) -> RecipeModifier {
        let payload = match self.kind {
            ModifierKind::FilmGrain => RecipeModifierPayload::FilmGrain {
                gauge: self.grain_gauge,
                roughness: self.grain_roughness,
                color_correlation: self.grain_color_correlation,
            },
            ModifierKind::Halation => RecipeModifierPayload::Halation {
                bounces: self.halation_bounces,
                response_mode: self.halation_response_mode,
            },
            ModifierKind::OpticalMist => RecipeModifierPayload::OpticalMist {
                profile: self.mist_profile,
                scale: self.mist_scale,
                warmth: self.mist_warmth,
            },
            ModifierKind::GlassDiffusion => RecipeModifierPayload::GlassDiffusion,
            ModifierKind::SpectralGlass => RecipeModifierPayload::SpectralGlass {
                filter: self.spectral_glass_filter,
            },
            ModifierKind::MonoContrastGlass => RecipeModifierPayload::MonoContrastGlass {
                filter: self.mono_contrast_filter,
            },
            ModifierKind::Infrared => RecipeModifierPayload::Infrared {
                mode: self.infrared_mode,
            },
            ModifierKind::LightLeak => RecipeModifierPayload::LightLeak,
            ModifierKind::Vignette => RecipeModifierPayload::Vignette,
            ModifierKind::LensFlare => RecipeModifierPayload::LensFlare {
                anamorphic_streak: self.flare_anamorphic_streak,
                streak_tint: self.flare_streak_tint,
                ghost_intensity: self.flare_ghost_intensity,
                spectral_dispersion: self.flare_spectral_dispersion,
                aperture_blades: self.flare_aperture_blades,
            },
            ModifierKind::Clarity => RecipeModifierPayload::Clarity,
            ModifierKind::Dehaze => RecipeModifierPayload::Dehaze,
            ModifierKind::Denoise => RecipeModifierPayload::Denoise {
                luma: self.denoise_luma,
                chroma: self.denoise_chroma,
            },
            ModifierKind::PushPull => RecipeModifierPayload::PushPull {
                stops: self.push_pull_stops,
            },
            ModifierKind::CrossProcess => RecipeModifierPayload::CrossProcess {
                mode: self.cross_process_mode,
            },
            ModifierKind::BleachBypass => RecipeModifierPayload::BleachBypass {
                mode: self.bleach_bypass_mode,
            },
            ModifierKind::PaperToner => RecipeModifierPayload::PaperToner {
                toner: self.paper_toner,
                balance: self.paper_toner_balance,
            },
            ModifierKind::Solarization => RecipeModifierPayload::Solarization {
                mode: self.solarization_mode,
                threshold: self.solarization_threshold,
            },
            ModifierKind::CustomCubeLut => RecipeModifierPayload::CustomCubeLut {
                title: self.custom_lut_title,
                lut_path: self.custom_lut_path,
            },
            ModifierKind::PrintFrame => RecipeModifierPayload::PrintFrame {
                style: self.print_frame_style,
                show_film_simulation: self.print_frame_visibility.show_film_simulation,
                show_exposure_metadata: self.print_frame_visibility.show_exposure_metadata,
                show_caption_label: self.print_frame_visibility.show_caption_label,
                caption_label: self.print_frame_caption_label,
            },
        };
        RecipeModifier {
            id: ModifierId::new(self.id),
            enabled: self.enabled,
            strength: self.strength,
            blend_mode: self.blend_mode,
            payload,
        }
        .sanitized()
    }
}

/// Strongly-typed FRB projection of [`PhotoEditDocument`] (`filmic-edit-doc-v2`),
/// preserving all Layer-1/2/3 state plus all Wave S79.5b curves, optical filter, local-detail,
/// and transient monitoring overlay fields across round-trips.
#[derive(Debug, Clone, PartialEq)]
pub struct FrbPhotoEditDocument {
    pub format: FilmicDocumentFormat,
    pub file_extension: String,
    pub next_modifier_id: u64,
    pub negative: NegativeDevelopState,
    pub stock: FilmSimLook,
    pub modifiers: Vec<FrbRecipeModifier>,
    pub color_curves: Option<ColorCurvesConfig>,
    pub gamut_warning_space: GamutWarningSpace,
    pub channel_isolation_mode: ChannelIsolationMode,
    pub dehaze_mode: DehazeMode,
    pub graduated_nd: Option<GraduatedNdRecipe>,
    pub local_contrast_mode: LocalContrastMode,
    pub local_laplacian_config: Option<LocalLaplacianConfig>,
}

impl FrbPhotoEditDocument {
    fn from_domain(doc: &PhotoEditDocument) -> Self {
        Self {
            format: doc.format,
            file_extension: doc.file_extension.clone(),
            next_modifier_id: doc.next_modifier_id,
            negative: doc.negative.clone(),
            stock: doc.stock.clone(),
            modifiers: doc
                .modifiers
                .iter()
                .map(FrbRecipeModifier::from_domain)
                .collect(),
            color_curves: doc.color_curves.clone(),
            gamut_warning_space: doc.gamut_warning_space,
            channel_isolation_mode: doc.channel_isolation_mode,
            dehaze_mode: doc.dehaze_mode,
            graduated_nd: doc.graduated_nd,
            local_contrast_mode: doc.local_contrast_mode,
            local_laplacian_config: doc.local_laplacian_config,
        }
    }

    fn into_domain(self) -> PhotoEditDocument {
        let mods = self
            .modifiers
            .into_iter()
            .map(FrbRecipeModifier::into_domain)
            .collect();
        let mut doc =
            PhotoEditDocument::from_layers(self.negative, self.stock, mods, self.next_modifier_id);
        doc.color_curves = self.color_curves;
        doc.gamut_warning_space = self.gamut_warning_space;
        doc.channel_isolation_mode = self.channel_isolation_mode;
        doc.dehaze_mode = self.dehaze_mode;
        doc.graduated_nd = self.graduated_nd;
        doc.local_contrast_mode = self.local_contrast_mode;
        doc.local_laplacian_config = self.local_laplacian_config;
        doc
    }
}

/// Strongly-typed FRB projection of [`SavedFilterStackDocument`] (`filmic-filter-stack-v1`).
#[derive(Debug, Clone, PartialEq)]
pub struct FrbSavedFilterStackDocument {
    pub format: FilmicDocumentFormat,
    pub file_extension: String,
    pub name: String,
    pub description: String,
    pub modifiers: Vec<FrbRecipeModifier>,
}

impl FrbSavedFilterStackDocument {
    fn from_domain(stack: &SavedFilterStackDocument) -> Self {
        Self {
            format: stack.format,
            file_extension: stack.file_extension.clone(),
            name: stack.name.clone(),
            description: stack.description.clone(),
            modifiers: stack
                .modifiers
                .iter()
                .map(FrbRecipeModifier::from_domain)
                .collect(),
        }
    }

    fn into_domain(self) -> SavedFilterStackDocument {
        let mods = self
            .modifiers
            .into_iter()
            .map(FrbRecipeModifier::into_domain)
            .collect();
        SavedFilterStackDocument::new(self.name, self.description, mods)
    }
}

/// Result pairing an updated [`FrbPhotoEditDocument`], its compiled flat [`FilmRecipe`], and the
/// structured [`AutoSolveResult`] telemetry readout from a one-shot Layer-1 Auto-Assist solver.
#[derive(Debug, Clone, PartialEq)]
pub struct PhotoAutoSolveOutcome {
    pub document: FrbPhotoEditDocument,
    pub compiled_recipe: FilmRecipe,
    pub result: AutoSolveResult,
}

/// Compiles a 3-layer [`FrbPhotoEditDocument`] down to the flat [`FilmRecipe`] (`< 5 µs`, pure CPU).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn compile_photo_edit_document(doc: FrbPhotoEditDocument) -> FilmRecipe {
    compile_effective_recipe(&doc.into_domain())
}

/// Losslessly decomposes a flat [`FilmRecipe`] into a 3-layer [`FrbPhotoEditDocument`].
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn decompose_recipe_to_edit_document(recipe: FilmRecipe) -> FrbPhotoEditDocument {
    FrbPhotoEditDocument::from_domain(&decompose_legacy_recipe(&recipe))
}

/// Switches Layer 2 base emulsion stock while preserving all Layer-1 per-image edits and Layer-3 modifiers.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn switch_document_stock_preserving_layers(
    doc: FrbPhotoEditDocument,
    new_stock_recipe: FilmRecipe,
) -> FrbPhotoEditDocument {
    FrbPhotoEditDocument::from_domain(
        &doc.into_domain()
            .switch_stock_preserving_layers(&new_stock_recipe),
    )
}

/// Builds a default enabled [`FrbRecipeModifier`] for `kind` with monotonic id placeholder `0`.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn create_default_modifier_for_kind(kind: ModifierKind) -> FrbRecipeModifier {
    let default_payload = kind.default_payload();
    let domain = RecipeModifier::from_payload(ModifierId::new(0), &default_payload);
    FrbRecipeModifier::from_domain(&domain)
}

/// Upserts `modifier` into `doc`'s Layer-3 stack, enforcing Film Roll lock rules when `is_stock_locked` is `true`.
///
/// # Errors
///
/// Returns an error string if the modifier is locked by an active Film Roll.
#[flutter_rust_bridge::frb(sync)]
pub fn upsert_document_modifier(
    doc: FrbPhotoEditDocument,
    modifier: FrbRecipeModifier,
    is_stock_locked: bool,
) -> Result<FrbPhotoEditDocument, String> {
    let domain_modifier = modifier.into_domain();
    doc.into_domain()
        .upsert_modifier(&domain_modifier, is_stock_locked)
        .map(|d| FrbPhotoEditDocument::from_domain(&d))
        .map_err(|e| e.to_string())
}

/// Toggles `enabled` on the Layer-3 modifier identified by `id`.
///
/// # Errors
///
/// Returns an error string if `id` is missing or locked by an active Film Roll.
#[flutter_rust_bridge::frb(sync)]
pub fn toggle_document_modifier(
    doc: FrbPhotoEditDocument,
    id: u64,
    is_stock_locked: bool,
) -> Result<FrbPhotoEditDocument, String> {
    doc.into_domain()
        .toggle_modifier(ModifierId::new(id), is_stock_locked)
        .map(|d| FrbPhotoEditDocument::from_domain(&d))
        .map_err(|e| e.to_string())
}

/// Updates `strength` on the Layer-3 modifier identified by `id`.
///
/// # Errors
///
/// Returns an error string if `id` is missing or locked by an active Film Roll.
#[flutter_rust_bridge::frb(sync)]
pub fn set_document_modifier_strength(
    doc: FrbPhotoEditDocument,
    id: u64,
    strength: f32,
    is_stock_locked: bool,
) -> Result<FrbPhotoEditDocument, String> {
    doc.into_domain()
        .set_modifier_strength(ModifierId::new(id), strength, is_stock_locked)
        .map(|d| FrbPhotoEditDocument::from_domain(&d))
        .map_err(|e| e.to_string())
}

/// Cycles [`ModifierBlendMode`] (`+` -> `=` -> `⊘` -> `+`) on modifier `id`.
///
/// # Errors
///
/// Returns an error string if `id` is missing or locked by an active Film Roll.
#[flutter_rust_bridge::frb(sync)]
pub fn cycle_document_modifier_blend_mode(
    doc: FrbPhotoEditDocument,
    id: u64,
    is_stock_locked: bool,
) -> Result<FrbPhotoEditDocument, String> {
    doc.into_domain()
        .cycle_modifier_blend_mode(ModifierId::new(id), is_stock_locked)
        .map(|d| FrbPhotoEditDocument::from_domain(&d))
        .map_err(|e| e.to_string())
}

/// Removes the Layer-3 modifier identified by `id`.
///
/// # Errors
///
/// Returns an error string if `id` is missing or locked by an active Film Roll.
#[flutter_rust_bridge::frb(sync)]
pub fn remove_document_modifier(
    doc: FrbPhotoEditDocument,
    id: u64,
    is_stock_locked: bool,
) -> Result<FrbPhotoEditDocument, String> {
    doc.into_domain()
        .remove_modifier(ModifierId::new(id), is_stock_locked)
        .map(|d| FrbPhotoEditDocument::from_domain(&d))
        .map_err(|e| e.to_string())
}

/// Reorders a Layer-3 modifier from `from_index` to `to_index`.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn reorder_document_modifier(
    doc: FrbPhotoEditDocument,
    from_index: usize,
    to_index: usize,
) -> FrbPhotoEditDocument {
    FrbPhotoEditDocument::from_domain(&doc.into_domain().reorder_modifier(from_index, to_index))
}

/// Clears unlocked Layer-3 modifiers from `doc`.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn clear_document_modifiers(
    doc: FrbPhotoEditDocument,
    is_stock_locked: bool,
) -> FrbPhotoEditDocument {
    FrbPhotoEditDocument::from_domain(&doc.into_domain().clear_modifiers(is_stock_locked))
}

/// Extracts a reusable Film Recipe preset (`Layer 2 + Layer 3`), optionally including `POINT COLOR`.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn extract_film_recipe_preset_from_document(
    doc: FrbPhotoEditDocument,
    include_point_color: bool,
) -> FilmRecipe {
    doc.into_domain()
        .extract_film_recipe_preset(include_point_color)
}

/// Extracts a standalone reusable [`FrbSavedFilterStackDocument`] (`Layer 3` only).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn extract_filter_stack_from_document(
    doc: FrbPhotoEditDocument,
    name: String,
    description: String,
) -> FrbSavedFilterStackDocument {
    let stack = doc.into_domain().extract_filter_stack(name, description);
    FrbSavedFilterStackDocument::from_domain(&stack)
}

/// Applies a [`FrbSavedFilterStackDocument`] onto `doc` (`append == false` replaces unlocked stack).
///
/// # Errors
///
/// Returns an error string if any modifier in `stack` is blocked by Film Roll locking.
#[flutter_rust_bridge::frb(sync)]
pub fn apply_filter_stack_to_document(
    doc: FrbPhotoEditDocument,
    stack: FrbSavedFilterStackDocument,
    append: bool,
    is_stock_locked: bool,
) -> Result<FrbPhotoEditDocument, String> {
    doc.into_domain()
        .apply_filter_stack(&stack.into_domain(), append, is_stock_locked)
        .map(|d| FrbPhotoEditDocument::from_domain(&d))
        .map_err(|e| e.to_string())
}

/// Serializes a [`FrbSavedFilterStackDocument`] to pretty `filmic-filter-stack-v1` JSON.
///
/// # Errors
///
/// Returns an error string if serialization fails.
#[flutter_rust_bridge::frb(sync)]
pub fn saved_filter_stack_to_json(stack: FrbSavedFilterStackDocument) -> Result<String, String> {
    stack.into_domain().to_json().map_err(|e| e.to_string())
}

/// Parses an inline CLI `--filter <spec>` string into a strongly-typed [`FrbRecipeModifier`].
///
/// # Errors
///
/// Returns a descriptive error string when `spec` is invalid.
#[flutter_rust_bridge::frb(sync)]
pub fn parse_modifier_cli_spec(spec: String) -> Result<FrbRecipeModifier, String> {
    parse_inline_modifier_spec(&spec, ModifierId::new(0))
        .map(|m| FrbRecipeModifier::from_domain(&m))
        .map_err(|e| e.to_string())
}

/// Flat strongly-typed FRB projection of [`VideoGradeKeyframe`] for non-destructive clip-level
/// base-stock and Layer-3 Filter Stack propagation.
#[derive(Debug, Clone, PartialEq)]
pub struct FrbVideoGradeKeyframe {
    pub time_fraction: f32,
    pub stock_id: Option<FilmStockId>,
    pub recipe: FilmRecipe,
    pub crop_zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub easing: KeyframeEasing,
}

impl FrbVideoGradeKeyframe {
    fn from_domain(kf: VideoGradeKeyframe) -> Self {
        Self {
            time_fraction: kf.time_fraction,
            stock_id: kf.stock_id,
            recipe: kf.recipe,
            crop_zoom: kf.crop_zoom,
            pan_x: kf.pan_x,
            pan_y: kf.pan_y,
            easing: kf.easing,
        }
    }

    fn into_domain(self) -> VideoGradeKeyframe {
        VideoGradeKeyframe {
            time_fraction: self.time_fraction,
            stock_id: self.stock_id,
            recipe: self.recipe,
            crop_zoom: self.crop_zoom,
            pan_x: self.pan_x,
            pan_y: self.pan_y,
            easing: self.easing,
        }
    }
}

/// Propagates a clip-wide base film stock switch and/or Layer-3 Filter Stack modifier delta across
/// existing [`FrbVideoGradeKeyframe`] entries without wiping per-keyframe WB/EV, `POINT COLOR`,
/// local masks, color curves, reframe (`crop_zoom`, `pan_x`, `pan_y`), or interpolation `easing`.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn apply_clip_layer_change_to_video_keyframes(
    keyframes: Vec<FrbVideoGradeKeyframe>,
    new_stock_recipe: Option<FilmRecipe>,
    modifiers_to_apply: Vec<FrbRecipeModifier>,
    removed_modifier_kinds: Vec<ModifierKind>,
) -> Vec<FrbVideoGradeKeyframe> {
    if keyframes.is_empty() {
        return Vec::new();
    }
    let domain_kfs: Vec<VideoGradeKeyframe> = keyframes
        .into_iter()
        .map(FrbVideoGradeKeyframe::into_domain)
        .collect();
    let domain_mods: Vec<RecipeModifier> = modifiers_to_apply
        .into_iter()
        .map(FrbRecipeModifier::into_domain)
        .collect();
    let mut updated =
        apply_clip_layer_change_to_keyframes(&domain_kfs, new_stock_recipe.as_ref(), &domain_mods);
    if !removed_modifier_kinds.is_empty() {
        for kf in &mut updated {
            let mut doc = decompose_legacy_recipe(&kf.recipe);
            let before_len = doc.modifiers.len();
            doc.modifiers
                .retain(|m| !removed_modifier_kinds.contains(&m.payload.kind()));
            if doc.modifiers.len() != before_len {
                kf.recipe = doc.compile();
            }
        }
    }
    updated
        .into_iter()
        .map(FrbVideoGradeKeyframe::from_domain)
        .collect()
}

/// Convenience selective copy/paste merge operating directly on flat [`FilmRecipe`] inputs.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn merge_recipes_selective(
    target: FilmRecipe,
    source: FilmRecipe,
    categories: Vec<RecipeCopyCategory>,
) -> FilmRecipe {
    let merged = merge_documents_selective(
        &decompose_legacy_recipe(&target),
        &decompose_legacy_recipe(&source),
        &categories,
    );
    merged.compile()
}

/// Runs a one-shot editable Layer-1 Auto-Assist solver (`AutoSolveKind`) on an encoded photo or BMP
/// buffer (plus optional source DNG bytes for `0xC761` `NoiseProfile` calibration on `Denoise`).
///
/// # Errors
///
/// Returns an error string if image decoding or auto-solving fails.
#[flutter_rust_bridge::frb]
pub fn run_photo_auto_solve(
    kind: AutoSolveKind,
    doc: FrbPhotoEditDocument,
    photo_bytes: Vec<u8>,
    iso: u32,
    optional_dng_bytes: Option<Vec<u8>>,
) -> Result<PhotoAutoSolveOutcome, String> {
    let domain_doc = doc.into_domain();
    let dng_noise = optional_dng_bytes
        .as_deref()
        .and_then(extract_optional_dng_noise_model);
    if kind == AutoSolveKind::Denoise {
        let (updated, result) = auto_solve_denoise_for_sensor(iso, dng_noise, &domain_doc);
        let compiled_recipe = updated.compile();
        return Ok(PhotoAutoSolveOutcome {
            document: FrbPhotoEditDocument::from_domain(&updated),
            compiled_recipe,
            result,
        });
    }
    let decoded = decode_upright_rgb_from_encoded_bytes(&photo_bytes)
        .map_err(|e| format!("failed to decode photo for auto-solve: {e}"))?;
    let (updated, result) = auto_solve_rgb8(
        kind,
        &decoded.pixels,
        decoded.width,
        decoded.height,
        iso,
        dng_noise,
        &domain_doc,
    )
    .map_err(|e| e.to_string())?;
    let compiled_recipe = updated.compile();
    Ok(PhotoAutoSolveOutcome {
        document: FrbPhotoEditDocument::from_domain(&updated),
        compiled_recipe,
        result,
    })
}

/// Runs a flicker-free **clip-locked** Video Auto-Assist solver across `1..=N` sampled encoded
/// frames (e.g. `5–9` evenly spaced BMP/JPEG poster frames across the trimmed clip range).
///
/// # Errors
///
/// Returns an error string if `encoded_frames` is empty or any sampled frame fails to decode.
#[flutter_rust_bridge::frb]
pub fn run_video_clip_auto_solve(
    kind: AutoSolveKind,
    doc: FrbPhotoEditDocument,
    encoded_frames: Vec<Vec<u8>>,
    iso: u32,
) -> Result<PhotoAutoSolveOutcome, String> {
    let domain_doc = doc.into_domain();
    if kind == AutoSolveKind::Denoise {
        let count = u32::try_from(encoded_frames.len().max(1)).unwrap_or(u32::MAX);
        let (updated, mut result) = auto_solve_denoise_for_sensor(iso, None, &domain_doc);
        result.sampled_frame_count = count;
        let compiled_recipe = updated.compile();
        return Ok(PhotoAutoSolveOutcome {
            document: FrbPhotoEditDocument::from_domain(&updated),
            compiled_recipe,
            result,
        });
    }
    let mut decoded_frames = Vec::with_capacity(encoded_frames.len());
    for raw in &encoded_frames {
        let buf = decode_upright_rgb_from_encoded_bytes(raw)
            .map_err(|e| format!("failed to decode video frame for auto-solve: {e}"))?;
        decoded_frames.push(buf);
    }
    let borrowed: Vec<(&[u8], u32, u32)> = decoded_frames
        .iter()
        .map(|b| (b.pixels.as_slice(), b.width, b.height))
        .collect();
    let (updated, result) = auto_solve_video_rgb8(kind, &borrowed, iso, None, &domain_doc)
        .map_err(|e| e.to_string())?;
    let compiled_recipe = updated.compile();
    Ok(PhotoAutoSolveOutcome {
        document: FrbPhotoEditDocument::from_domain(&updated),
        compiled_recipe,
        result,
    })
}
