//! Non-FFI `FilmRecipe` view projections, white-balance resolution, and Film Sim extraction.

use super::{
    AWB_SHIFT_KELVIN_MAX, AWB_SHIFT_KELVIN_MIN, AWB_SHIFT_TINT_MAX, AWB_SHIFT_TINT_MIN,
    BleachBypassMode, COLOR_MATRIX_LEN, ChannelIsolationMode, DEFAULT_EXPOSURE_EV_MAX,
    DEFAULT_EXPOSURE_EV_MIN, DEFAULT_TEMP_K, DEFAULT_TINT, FilmRecipe, FramingAspectRatio,
    FramingMaskOpacity, GamutWarningSpace, IDENTITY_COLOR_MATRIX, InfraredMode,
    LocalAdjustmentLayer, MAX_TEMP_K, MAX_TINT, MIN_TEMP_K, MIN_TINT, MonitoringOverlays,
    MonoContrastFilter, OutputColorSpace, RecipeInputDomain, SensorLogMode, SpotHealStroke,
    TargetedColorSlice,
};

/// Minimum `diffusion_amount` kept active in real-time Vulkan viewfinder previews; subtle stock
/// defaults below this threshold (e.g. `0.02`) are imperceptible on a live phone viewfinder while
/// adding 3 extra blur passes every frame.
pub const REALTIME_PREVIEW_MIN_DIFFUSION_AMOUNT: f32 = 0.05;

/// Under `SEVERE+` thermal throttling, suppress the secondary preview blur pass when halation
/// and optical mist are both below this threshold so the live viewfinder runs strictly 2 passes
/// (`ycbcr` + `film_grade`).
pub const REALTIME_PREVIEW_THERMAL_BLUR_SKIP_THRESHOLD: f32 = 0.25;

const DENOISE_AMOUNT_MIN: f32 = 0.0;
const DENOISE_AMOUNT_MAX: f32 = 1.0;

#[inline]
const fn sanitize_denoise_amount(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(DENOISE_AMOUNT_MIN, DENOISE_AMOUNT_MAX)
    } else {
        DENOISE_AMOUNT_MIN
    }
}

impl FilmRecipe {
    /// Returns the trimmed explanation/description for this recipe.
    #[must_use]
    pub fn explanation(&self) -> &str {
        self.description.trim()
    }

    /// Returns the [`color_matrix`](Self::color_matrix) as a fixed-size
    /// row-major 4×4 array for the GPU boundary.
    ///
    /// The FFI-facing field is a [`Vec<f32>`]. A vector whose length is not
    /// exactly [`COLOR_MATRIX_LEN`] is rejected in favor of the
    /// [`IDENTITY_COLOR_MATRIX`], guaranteeing a valid matrix is always handed
    /// to the shader uniforms.
    #[must_use]
    pub fn color_matrix_array(&self) -> [f32; COLOR_MATRIX_LEN] {
        <[f32; COLOR_MATRIX_LEN]>::try_from(self.color_matrix.as_slice())
            .unwrap_or(IDENTITY_COLOR_MATRIX)
    }

    /// Returns `true` when monochrome conversion is active (either `saturation <= 0.01` or
    /// a non-`None` [`MonoContrastFilter`] is selected).
    #[must_use]
    pub const fn monochrome_mode(&self) -> bool {
        const MONO_SATURATION_EPSILON: f32 = 0.01;
        self.saturation <= MONO_SATURATION_EPSILON
            || !matches!(self.mono_contrast_filter, MonoContrastFilter::None)
    }

    /// Returns the deterministic film grain seed for CPU reference grading, matching
    /// `create_push_constants` where `pc.grain_seed` defaults to `recipe.time`.
    #[must_use]
    pub const fn effective_grain_seed(&self) -> f32 {
        self.time
    }

    /// Copy of this recipe tagged for a sensor-linear Bayer negative ([`RecipeInputDomain::Raw`]).
    #[must_use]
    pub fn for_raw_input(&self) -> Self {
        Self {
            is_raw: RecipeInputDomain::Raw,
            ..self.clone()
        }
    }

    /// Copy of this recipe tagged for display-referred 8-bit RGB input ([`RecipeInputDomain::Rgb`]).
    ///
    /// Every RGB development entry point (live ISP viewfinder frames, hardware JPEG captures,
    /// imported images) must grade with this tag; the presets default to the RAW tag, which
    /// would otherwise run the camera colour matrix and the scene tonemap on already
    /// display-encoded pixels.
    #[must_use]
    pub fn for_rgb_input(&self) -> Self {
        Self {
            is_raw: RecipeInputDomain::Rgb,
            ..self.clone()
        }
    }

    /// Copy of this recipe with `framing_mask_mode` set to `LinesOnly` when `framing_mask` is
    /// `Ratio1x1`, so the `1:1` square mode crops or frames the center square without burning
    /// black matte bars into the full sensor frame.
    #[must_use]
    pub fn without_square_framing_matte(&self) -> Self {
        let mut copy = self.clone();
        if copy.framing_mask == FramingAspectRatio::Ratio1x1 {
            copy.framing_mask_mode = FramingMaskOpacity::LinesOnly;
        }
        copy
    }

    /// Copy of this recipe with `framing_mask_mode` set to `LinesOnly` whenever a framing mask
    /// is active, so live viewfinder frames (whose container clips or draws brightline guides)
    /// and still photos (which physically crop via [`crate::capture::finishing::display_crop_rect`])
    /// never burn black matte bars into graded pixels.
    #[must_use]
    pub fn without_framing_matte(&self) -> Self {
        let mut copy = self.clone();
        if copy.framing_mask != FramingAspectRatio::OpenGate {
            copy.framing_mask_mode = FramingMaskOpacity::LinesOnly;
        }
        copy
    }

    /// Copy of this recipe for grading a live viewfinder frame: targets sRGB preview surfaces
    /// (so Display-P3 capture recipes never look desaturated on sRGB canvases/BMPs) and
    /// suppresses film grain while False Color reads IRE exposure zones.
    #[must_use]
    pub fn for_live_preview(&self) -> Self {
        let mut live = self.without_framing_matte();
        live.log_mode = SensorLogMode::LinearScene;
        if live.color_space == OutputColorSpace::DisplayP3 {
            live.color_space = OutputColorSpace::Srgb;
        }
        if live.overlays.false_color_enabled {
            live.grain_amount = 0.0;
        }
        live
    }

    /// Lean real-time Vulkan viewfinder projection derived from [`Self::for_live_preview`]:
    /// strips capture-only sub-pixel spatial micro-filters (`denoise_luma`, `denoise_chroma`,
    /// `defringe_amount`, `moire_suppression`, `capture_sharpening`, `sharpening`) and tiny
    /// `< 0.05` `diffusion_amount` defaults (eliminating 3 extra blur passes per frame), and
    /// under `SEVERE+` `thermal_throttled` also clears modest secondary blur effects
    /// (`halation_amount < 0.25 && optical_mist_strength < 0.25`) so the viewfinder runs strictly
    /// a 2-pass (`ycbcr` + `film_grade`) pipeline while preserving 100% of film stock color,
    /// 3D LUT, tone curves, monochrome filters, split toning, vignette, and grain fidelity.
    #[must_use]
    pub fn for_realtime_vulkan_preview(&self, thermal_throttled: bool) -> Self {
        let mut live = self.for_live_preview();
        live.denoise_luma = 0.0;
        live.denoise_chroma = 0.0;
        live.defringe_amount = 0.0;
        live.moire_suppression = 0.0;
        live.capture_sharpening = 0.0;
        live.sharpening = 0.0;
        if live.diffusion_amount < REALTIME_PREVIEW_MIN_DIFFUSION_AMOUNT {
            live.diffusion_amount = 0.0;
        }
        if thermal_throttled {
            if live.halation_amount < REALTIME_PREVIEW_THERMAL_BLUR_SKIP_THRESHOLD {
                live.halation_amount = 0.0;
            }
            if live.optical_mist_strength < REALTIME_PREVIEW_THERMAL_BLUR_SKIP_THRESHOLD {
                live.optical_mist_strength = 0.0;
            }
            if live.diffusion_amount < REALTIME_PREVIEW_THERMAL_BLUR_SKIP_THRESHOLD {
                live.diffusion_amount = 0.0;
            }
            if live.flare_anamorphic_streak < REALTIME_PREVIEW_THERMAL_BLUR_SKIP_THRESHOLD {
                live.flare_anamorphic_streak = 0.0;
            }
            if live.local_tonemap_strength < REALTIME_PREVIEW_THERMAL_BLUR_SKIP_THRESHOLD {
                live.local_tonemap_strength = 0.0;
            }
            if live.dehaze_amount < REALTIME_PREVIEW_THERMAL_BLUR_SKIP_THRESHOLD {
                live.dehaze_amount = 0.0;
            }
            if live.clarity.abs() < REALTIME_PREVIEW_THERMAL_BLUR_SKIP_THRESHOLD {
                live.clarity = 0.0;
            }
        }
        live
    }

    /// Lightweight recipe projection for downscaled (`<= 160px`) CPU scope/metering thumbnails
    /// while zero-copy `FlutterTexture` presents the full-resolution viewfinder on GPU: preserves
    /// exposure, WB, color matrix, spectral glass, tone curves, highlight/shadow compression,
    /// tonemapper, 8-band HSL, split toning, chemistry, 3D LUT, 3-way wheels, and color slices
    /// while stripping sub-pixel spatial convolutions and grain noise.
    #[must_use]
    pub fn for_live_scope_thumbnail(&self) -> Self {
        let mut thumb = self.for_live_preview();
        thumb.grain_amount = 0.0;
        thumb.defringe_amount = 0.0;
        thumb.dir_coupler_strength = 0.0;
        thumb.capture_sharpening = 0.0;
        thumb.sharpening = 0.0;
        thumb.denoise_luma = 0.0;
        thumb.denoise_chroma = 0.0;
        thumb.halation_amount = 0.0;
        thumb.diffusion_amount = 0.0;
        thumb.clarity = 0.0;
        thumb.optical_mist_strength = 0.0;
        thumb.local_laplacian_config = None;
        thumb.local_layers.clear();
        thumb.spot_heals.clear();
        thumb
    }

    /// Returns `true` when 3-way color balance wheels (midtones/luma) or targeted `OKLCH` color
    /// slices have at least one active edit or range-isolation preview.
    #[must_use]
    pub fn has_advanced_color_edits(&self) -> bool {
        self.color_balance_three_way.is_active()
            || self.color_slices.iter().any(TargetedColorSlice::is_active)
    }

    /// Returns `true` when at least one non-destructive spot/object removal stroke is active.
    #[must_use]
    pub fn has_active_spot_heals(&self) -> bool {
        self.spot_heals.iter().any(SpotHealStroke::is_active)
    }

    /// Returns `true` when at least one [`LocalAdjustmentLayer`] actively modifies pixels.
    #[must_use]
    pub fn has_active_local_adjustments(&self) -> bool {
        self.local_layers
            .iter()
            .any(LocalAdjustmentLayer::is_adjustment_active)
    }

    /// Returns `true` when at least one [`LocalAdjustmentLayer`] requests a mask preview overlay.
    #[must_use]
    pub fn has_active_local_mask_overlays(&self) -> bool {
        self.local_layers
            .iter()
            .any(LocalAdjustmentLayer::is_overlay_active)
    }

    /// Copy of this recipe with every [`TargetedColorSlice::isolate_range_preview`] and
    /// [`LocalAdjustmentLayer::show_mask_overlay`] cleared so exported photos never bake a
    /// preview-only mask overlay.
    #[must_use]
    pub fn without_range_isolation_preview(&self) -> Self {
        let has_slice_iso = self.color_slices.iter().any(|s| s.isolate_range_preview);
        let has_layer_iso = self.local_layers.iter().any(|l| l.show_mask_overlay);
        if !has_slice_iso && !has_layer_iso {
            return self.clone();
        }
        let mut copy = self.clone();
        for slice in &mut copy.color_slices {
            slice.isolate_range_preview = false;
        }
        for layer in &mut copy.local_layers {
            layer.show_mask_overlay = false;
        }
        copy
    }

    /// Copy of this recipe with every viewfinder overlay (False Color, Zebra, waveform,
    /// focus peaking) switched off, for frames that feed scopes and white balance.
    ///
    /// Preserves [`TargetedColorSlice::isolate_range_preview`] so live preview sessions that
    /// call `without_preview_overlays()` before drawing viewfinder overlays still render the
    /// active color-range mask; call [`Self::without_range_isolation_preview`] on final exports.
    #[must_use]
    pub fn without_preview_overlays(&self) -> Self {
        Self {
            overlays: MonitoringOverlays::NONE,
            peaking_sensitivity: 0.0,
            gamut_warning_space: GamutWarningSpace::Off,
            channel_isolation_mode: ChannelIsolationMode::Off,
            ..self.clone()
        }
    }

    /// Returns the 8-band `OKLCH` hue shifts in degrees (`[Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta]`).
    #[must_use]
    pub const fn hsl_hue_shifts_deg(&self) -> [f32; 8] {
        [
            self.hsl_hue_red,
            self.hsl_hue_orange,
            self.hsl_hue_yellow,
            self.hsl_hue_green,
            self.hsl_hue_aqua,
            self.hsl_hue_blue,
            self.hsl_hue_purple,
            self.hsl_hue_magenta,
        ]
    }

    /// Returns the horizon roll + perspective keystone configuration encoded on this recipe.
    #[must_use]
    pub const fn horizon_keystone_config(&self) -> crate::optics::HorizonKeystoneConfig {
        crate::optics::HorizonKeystoneConfig {
            roll_deg: self.horizon_roll_deg,
            pitch_keystone: self.keystone_pitch,
            yaw_keystone: self.keystone_yaw,
        }
    }

    /// Resolves the effective white-balance color temperature in Kelvin (`[2000, 12000]`):
    /// when `smart_awb` is `true`, returns `DEFAULT_TEMP_K + awb_shift_kelvin` clamped to
    /// `[MIN_TEMP_K, MAX_TEMP_K]`; when `smart_awb` is `false`, returns manual `temperature`.
    #[must_use]
    pub fn effective_temperature_k(&self) -> f32 {
        if self.smart_awb {
            let shift = if self.awb_shift_kelvin.is_finite() {
                self.awb_shift_kelvin
                    .clamp(AWB_SHIFT_KELVIN_MIN, AWB_SHIFT_KELVIN_MAX)
            } else {
                0.0
            };
            (DEFAULT_TEMP_K + shift).clamp(MIN_TEMP_K, MAX_TEMP_K)
        } else if self.temperature.is_finite() {
            self.temperature.clamp(MIN_TEMP_K, MAX_TEMP_K)
        } else {
            DEFAULT_TEMP_K
        }
    }

    /// Resolves the effective green/magenta white-balance tint offset:
    /// when `smart_awb` is `true`, returns `awb_shift_tint` clamped to `[-50, +50]`;
    /// when `smart_awb` is `false`, returns manual `tint` clamped to `[-100, +100]`.
    #[must_use]
    pub fn effective_tint(&self) -> f32 {
        if self.smart_awb {
            if self.awb_shift_tint.is_finite() {
                self.awb_shift_tint
                    .clamp(AWB_SHIFT_TINT_MIN, AWB_SHIFT_TINT_MAX)
            } else {
                DEFAULT_TINT
            }
        } else if self.tint.is_finite() {
            self.tint.clamp(MIN_TINT, MAX_TINT)
        } else {
            DEFAULT_TINT
        }
    }

    /// Returns `true` when a non-zero Film Sim AWB warmth or tint shift is configured.
    #[must_use]
    pub fn has_custom_awb_shift(&self) -> bool {
        self.awb_shift_kelvin.abs() > f32::EPSILON || self.awb_shift_tint.abs() > f32::EPSILON
    }

    fn with_raw_develop_fields_from(&self, source: &Self) -> Self {
        Self {
            smart_awb: source.smart_awb,
            temperature: source.temperature,
            tint: source.tint,
            smart_exposure: source.smart_exposure,
            exposure_compensation: source.exposure_compensation,
            shadow_lift: source.shadow_lift,
            highlight_rolloff: source.highlight_rolloff,
            hdr_intensity: source.hdr_intensity,
            local_tonemap_strength: source.local_tonemap_strength,
            black_level: source.black_level,
            dpc_threshold: source.dpc_threshold,
            gic_threshold: source.gic_threshold,
            highlight_reconstruct: source.highlight_reconstruct,
            lens_shading_r: source.lens_shading_r,
            lens_shading_g: source.lens_shading_g,
            lens_shading_b: source.lens_shading_b,
            negative_scan_inversion: source.negative_scan_inversion,
            negative_scan_config: source.negative_scan_config,
            lens_correction: source.lens_correction,
            defringe_amount: source.defringe_amount,
            moire_suppression: source.moire_suppression,
            capture_sharpening: source.capture_sharpening,
            horizon_roll_deg: source.horizon_roll_deg,
            keystone_pitch: source.keystone_pitch,
            keystone_yaw: source.keystone_yaw,
            peaking_sensitivity: source.peaking_sensitivity,
            overlays: source.overlays,
            gamut_warning_space: source.gamut_warning_space,
            channel_isolation_mode: source.channel_isolation_mode,
            graduated_nd: source.graduated_nd,
            color_slices: source.color_slices.clone(),
            spot_heals: source.spot_heals.clone(),
            local_layers: source.local_layers.clone(),
            ..self.clone()
        }
    }

    /// Extracts a reusable Film Simulation recipe from a photo recipe by preserving all
    /// creative emulsion, tone curve, chemistry, HSL, split-toning, grain, noise reduction
    /// (`denoise_luma`, `denoise_chroma` clamped to `[0.0, 1.0]`), optical character,
    /// Film Sim WB recipe (`smart_awb`, `awb_shift_kelvin`, `awb_shift_tint`, `temperature`,
    /// `tint`), and intrinsic EV offset (`default_exposure_ev` clamped to `[-2.0, +2.0]`) while
    /// resetting per-shot RAW recovery, sensor calibration, perspective, and monitoring overlays.
    #[must_use]
    pub fn extract_film_sim(&self) -> Self {
        let raw_ev = if self.exposure_compensation.is_finite() {
            self.exposure_compensation
        } else if self.default_exposure_ev.is_finite() {
            self.default_exposure_ev
        } else {
            0.0
        };
        let sim_ev = raw_ev.clamp(DEFAULT_EXPOSURE_EV_MIN, DEFAULT_EXPOSURE_EV_MAX);
        let defaults = Self::default();
        let mut extracted = self.with_raw_develop_fields_from(&defaults);
        extracted.iso = defaults.iso;
        extracted.exposure_time_ns = defaults.exposure_time_ns;
        extracted.framing_mask = defaults.framing_mask;
        extracted.framing_mask_mode = defaults.framing_mask_mode;
        extracted.desqueeze_ratio = defaults.desqueeze_ratio;
        extracted.peaking_color = defaults.peaking_color;
        extracted.time = defaults.time;
        extracted.denoise_luma = sanitize_denoise_amount(self.denoise_luma);
        extracted.denoise_chroma = sanitize_denoise_amount(self.denoise_chroma);
        extracted.default_exposure_ev = sim_ev;
        extracted.exposure_compensation = sim_ev;
        extracted.smart_awb = self.smart_awb;
        extracted.awb_shift_kelvin = if self.awb_shift_kelvin.is_finite() {
            self.awb_shift_kelvin
                .clamp(AWB_SHIFT_KELVIN_MIN, AWB_SHIFT_KELVIN_MAX)
        } else {
            0.0
        };
        extracted.awb_shift_tint = if self.awb_shift_tint.is_finite() {
            self.awb_shift_tint
                .clamp(AWB_SHIFT_TINT_MIN, AWB_SHIFT_TINT_MAX)
        } else {
            0.0
        };
        extracted.temperature = self.temperature;
        extracted.tint = self.tint;
        extracted
    }

    /// Applies this Film Simulation (`self`) onto a photo's existing RAW development state
    /// (`raw_state`), adopting all creative emulsion/look parameters, noise reduction, and
    /// Film Sim offsets from `self` while preserving `raw_state`'s explicit per-shot exposure,
    /// white balance, dynamic range recovery, and sensor calibration.
    #[must_use]
    pub fn apply_film_sim_preserving_raw_develop(&self, raw_state: &Self) -> Self {
        let mut merged = self.with_raw_develop_fields_from(raw_state);
        merged.denoise_luma = sanitize_denoise_amount(self.denoise_luma);
        merged.denoise_chroma = sanitize_denoise_amount(self.denoise_chroma);
        let has_explicit_raw_ev_override =
            (raw_state.exposure_compensation - raw_state.default_exposure_ev).abs() > f32::EPSILON;
        merged.exposure_compensation = if has_explicit_raw_ev_override {
            raw_state.exposure_compensation
        } else {
            self.default_exposure_ev
        };
        merged.iso = raw_state.iso;
        merged.exposure_time_ns = raw_state.exposure_time_ns;
        merged.framing_mask = raw_state.framing_mask;
        merged.framing_mask_mode = raw_state.framing_mask_mode;
        merged.desqueeze_ratio = raw_state.desqueeze_ratio;
        merged.peaking_color = raw_state.peaking_color;
        merged
    }

    /// Returns the effective pre-demosaic Auto Raw Lateral CA amount (`[0.0, CHROMATIC_ABERRATION_MAX]`):
    /// explicit `chromatic_aberration_amount` when dialed > 0, full automatic correction when
    /// `lens_correction` is [`super::LensCorrectionMode::Auto`], or `0.0` when the Film Simulation explicitly opts out.
    #[must_use]
    pub const fn effective_raw_auto_ca_amount(&self) -> f32 {
        if self.chromatic_aberration_amount > 0.0 {
            self.chromatic_aberration_amount
        } else if self.lens_correction.is_auto() {
            crate::constants::CHROMATIC_ABERRATION_MAX
        } else {
            0.0
        }
    }

    /// Sets bleach bypass mode and intensity, returning a modified recipe copy.
    #[must_use]
    pub const fn with_bleach_bypass(mut self, mode: BleachBypassMode, intensity: f32) -> Self {
        self.bleach_bypass_mode = mode;
        self.bleach_bypass_intensity = intensity;
        self
    }

    /// Sets infrared mode and intensity, returning a modified recipe copy.
    #[must_use]
    pub const fn with_infrared(mut self, mode: InfraredMode, intensity: f32) -> Self {
        self.infrared_mode = mode;
        self.infrared_intensity = intensity;
        self
    }
}
