use crate::{
    capture::exif_xmp::DEFAULT_EXIF_IDENTITY,
    constants::{
        AWB_SHIFT_KELVIN_MAX, AWB_SHIFT_KELVIN_MIN, AWB_SHIFT_TINT_MAX, AWB_SHIFT_TINT_MIN,
        CHROMATIC_ABERRATION_MAX, COLOR_MATRIX_LEN, DEFAULT_EXPOSURE_EV_MAX,
        DEFAULT_EXPOSURE_EV_MIN, DEFAULT_TEMP_K, DEFAULT_TINT, LEGACY_RECIPE_AUTHOR, MAX_TEMP_K,
        MAX_TINT, MIN_TEMP_K, MIN_TINT,
    },
    recipe::{
        COLOR_MATRIX_ELEMENT_MAX, COLOR_MATRIX_ELEMENT_MIN, COLOR_MATRIX_ZERO_EPSILON,
        DEFAULT_STOCK_INTENSITY, DEFAULT_ZERO_FALLBACK_EXPOSURE_TIME_NS, FilmRecipe,
        IDENTITY_COLOR_MATRIX, MAX_EXPOSURE_TIME_NS, MAX_LOCAL_ADJUSTMENT_LAYERS,
        MAX_SPOT_HEAL_STROKES, MAX_STOCK_INTENSITY, MAX_TARGETED_COLOR_SLICES,
        MIN_EXPOSURE_TIME_NS, MIN_STOCK_INTENSITY,
    },
};

#[inline]
fn sanitize_f32(val: &mut f32, min: f32, max: f32, default: f32) {
    if val.is_finite() {
        *val = crate::constants::clamp_ordered_f32(*val, min, max);
    } else {
        *val = default;
    }
}

#[inline]
fn sanitize_hue(val: &mut f32, default: f32) {
    if val.is_finite() {
        *val = val.rem_euclid(360.0);
    } else {
        *val = default;
    }
}

#[inline]
fn check_f32_range(
    warnings: &mut Vec<String>,
    label: &str,
    val: f32,
    (min, max): (f32, f32),
    (val_prec, bound_prec): (usize, usize),
    unit: &str,
) {
    if !(min..=max).contains(&val) {
        warnings.push(format!(
            "{label} {val:.val_prec$}{unit} outside [{min:.bound_prec$}, {max:.bound_prec$}]{unit}"
        ));
    }
}

impl FilmRecipe {
    /// Sanitizes all numeric fields to valid physical pipeline ranges, ensures all floats
    /// are finite (falling back to nominal defaults if NaN/Inf), and guarantees
    /// the color matrix has exactly 16 elements.
    pub fn sanitize(&mut self) {
        self.sanitize_identity();
        self.sanitize_tone_and_color();
        self.sanitize_grading_extensions();
        self.sanitize_optics_and_framing();
        self.sanitize_darkroom_and_chemistry();
        self.sanitize_sensor_and_matrix();
    }

    fn sanitize_identity(&mut self) {
        let trimmed = self.author.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(LEGACY_RECIPE_AUTHOR) {
            self.author = DEFAULT_EXIF_IDENTITY.to_string();
        }
    }

    fn sanitize_tone_and_color(&mut self) {
        sanitize_f32(
            &mut self.temperature,
            MIN_TEMP_K,
            MAX_TEMP_K,
            DEFAULT_TEMP_K,
        );
        sanitize_f32(&mut self.tint, MIN_TINT, MAX_TINT, DEFAULT_TINT);
        sanitize_f32(
            &mut self.awb_shift_kelvin,
            AWB_SHIFT_KELVIN_MIN,
            AWB_SHIFT_KELVIN_MAX,
            0.0,
        );
        sanitize_f32(
            &mut self.awb_shift_tint,
            AWB_SHIFT_TINT_MIN,
            AWB_SHIFT_TINT_MAX,
            DEFAULT_TINT,
        );
        sanitize_f32(
            &mut self.default_exposure_ev,
            DEFAULT_EXPOSURE_EV_MIN,
            DEFAULT_EXPOSURE_EV_MAX,
            0.0,
        );
        sanitize_f32(&mut self.saturation, 0.0, 2.5, 1.0);
        sanitize_f32(&mut self.contrast, 0.2, 2.5, 1.0);
        sanitize_f32(&mut self.sharpening, 0.0, 2.0, 0.0);
        sanitize_f32(&mut self.face_priority_weight, 0.0, 1.0, 1.0);
        sanitize_f32(&mut self.curves_midpoint, 0.1, 0.9, 0.5);
        for unit_field in [
            &mut self.highlight_rolloff,
            &mut self.denoise_chroma,
            &mut self.denoise_luma,
            &mut self.hdr_intensity,
            &mut self.split_shadow_saturation,
            &mut self.split_highlight_saturation,
            &mut self.defringe_amount,
            &mut self.moire_suppression,
            &mut self.diffusion_amount,
        ] {
            sanitize_f32(unit_field, 0.0, 1.0, 0.0);
        }
        sanitize_f32(
            &mut self.dehaze_amount,
            crate::color_science::MIN_DEHAZE_AMOUNT,
            crate::color_science::MAX_DEHAZE_AMOUNT,
            0.0,
        );
        sanitize_f32(
            &mut self.hdr_headroom,
            crate::color_science::MIN_FILMIC_HDR_HEADROOM_STOPS,
            crate::color_science::MAX_FILMIC_HDR_HEADROOM_STOPS,
            0.0,
        );
        for signed_field in [
            &mut self.shadow_lift,
            &mut self.clarity,
            &mut self.curves_toe_r,
            &mut self.curves_toe_g,
            &mut self.curves_toe_b,
            &mut self.curves_shoulder_r,
            &mut self.curves_shoulder_g,
            &mut self.curves_shoulder_b,
            &mut self.hsl_sat_reds,
            &mut self.hsl_sat_oranges,
            &mut self.hsl_sat_yellows,
            &mut self.hsl_sat_greens,
            &mut self.hsl_sat_cyans,
            &mut self.hsl_sat_blues,
            &mut self.hsl_sat_purples,
            &mut self.hsl_sat_magentas,
            &mut self.hsl_lum_reds,
            &mut self.hsl_lum_oranges,
            &mut self.hsl_lum_yellows,
            &mut self.hsl_lum_greens,
            &mut self.hsl_lum_cyans,
            &mut self.hsl_lum_blues,
            &mut self.hsl_lum_purples,
            &mut self.hsl_lum_magentas,
            &mut self.split_balance,
        ] {
            sanitize_f32(signed_field, -1.0, 1.0, 0.0);
        }
        for hue_shift_deg in [
            &mut self.hsl_hue_red,
            &mut self.hsl_hue_orange,
            &mut self.hsl_hue_yellow,
            &mut self.hsl_hue_green,
            &mut self.hsl_hue_aqua,
            &mut self.hsl_hue_blue,
            &mut self.hsl_hue_purple,
            &mut self.hsl_hue_magenta,
        ] {
            sanitize_f32(hue_shift_deg, -30.0, 30.0, 0.0);
        }
        sanitize_hue(&mut self.split_shadow_hue, 0.0);
        sanitize_hue(&mut self.split_highlight_hue, 0.0);
    }

    fn sanitize_grading_extensions(&mut self) {
        sanitize_f32(
            &mut self.stock_intensity,
            MIN_STOCK_INTENSITY,
            MAX_STOCK_INTENSITY,
            DEFAULT_STOCK_INTENSITY,
        );
        self.color_balance_three_way.sanitize();
        self.color_slices.truncate(MAX_TARGETED_COLOR_SLICES);
        for slice in &mut self.color_slices {
            slice.sanitize();
        }
        self.spot_heals.truncate(MAX_SPOT_HEAL_STROKES);
        for stroke in &mut self.spot_heals {
            stroke.sanitize();
        }
        self.local_layers.truncate(MAX_LOCAL_ADJUSTMENT_LAYERS);
        for layer in &mut self.local_layers {
            layer.sanitize();
        }
    }

    fn sanitize_optics_and_framing(&mut self) {
        sanitize_f32(&mut self.vignette_amount, 0.0, 1.0, 0.0);
        sanitize_f32(
            &mut self.vignette_midpoint,
            0.0,
            1.0,
            crate::recipe::DEFAULT_VIGNETTE_MIDPOINT,
        );
        sanitize_f32(
            &mut self.vignette_feather,
            0.0,
            1.0,
            crate::recipe::DEFAULT_VIGNETTE_FEATHER,
        );
        sanitize_f32(&mut self.light_leak_intensity, 0.0, 1.0, 0.0);
        sanitize_f32(&mut self.halation_amount, 0.0, 1.0, 0.0);
        sanitize_f32(&mut self.grain_amount, 0.0, 1.0, 0.0);
        sanitize_f32(&mut self.grain_roughness, 0.0, 2.0, 1.0);
        sanitize_f32(&mut self.grain_color_correlation, 0.0, 1.0, 1.0);
        sanitize_f32(
            &mut self.chromatic_aberration_amount,
            0.0,
            CHROMATIC_ABERRATION_MAX,
            0.0,
        );
        sanitize_f32(&mut self.lens_distortion_amount, -0.5, 0.5, 0.0);
        sanitize_f32(&mut self.lens_distortion_k2, -0.5, 0.5, 0.0);
        sanitize_f32(&mut self.capture_sharpening, 0.0, 1.0, 0.0);
        sanitize_f32(&mut self.horizon_roll_deg, -15.0, 15.0, 0.0);
        sanitize_f32(&mut self.keystone_pitch, -0.5, 0.5, 0.0);
        sanitize_f32(&mut self.keystone_yaw, -0.5, 0.5, 0.0);
        sanitize_f32(&mut self.flare_anamorphic_streak, 0.0, 1.0, 0.0);
        sanitize_f32(&mut self.flare_ghost_intensity, 0.0, 1.0, 0.0);
        sanitize_f32(&mut self.spectral_dispersion_amount, 0.0, 1.0, 0.0);
    }

    fn sanitize_darkroom_and_chemistry(&mut self) {
        sanitize_f32(&mut self.toner_intensity, 0.0, 1.0, 0.0);
        sanitize_f32(&mut self.toner_balance, -1.0, 1.0, 0.0);
        sanitize_f32(&mut self.hd_gamma, 0.2, 3.0, 1.0);
        sanitize_f32(&mut self.hd_toe, -1.0, 1.0, 0.0);
        sanitize_f32(&mut self.hd_shoulder, -1.0, 1.0, 0.0);
        sanitize_f32(&mut self.solarization_intensity, 0.0, 1.0, 0.0);
        sanitize_f32(&mut self.solarization_threshold, 0.1, 0.9, 0.50);
        sanitize_f32(&mut self.bleach_bypass_intensity, 0.0, 1.0, 0.0);
        sanitize_f32(&mut self.infrared_intensity, 0.0, 1.0, 0.0);
        sanitize_f32(&mut self.dir_coupler_strength, 0.0, 1.0, 0.0);
    }

    fn sanitize_sensor_and_matrix(&mut self) {
        if !self.time.is_finite() || self.time < 0.0 {
            self.time = 0.0;
        }
        if self.exposure_time_ns == 0 {
            self.exposure_time_ns = DEFAULT_ZERO_FALLBACK_EXPOSURE_TIME_NS;
        } else {
            self.exposure_time_ns = self
                .exposure_time_ns
                .clamp(MIN_EXPOSURE_TIME_NS, MAX_EXPOSURE_TIME_NS);
        }
        self.iso = self.iso.clamp(25, 25600);
        sanitize_f32(&mut self.exposure_compensation, -4.0, 4.0, 0.0);
        sanitize_f32(&mut self.peaking_sensitivity, 0.0, 1.0, 0.0);
        sanitize_f32(&mut self.black_level, 0.0, 0.25, 0.0);
        sanitize_f32(&mut self.dpc_threshold, 0.0, 1.0, 0.1);
        sanitize_f32(&mut self.gic_threshold, 0.0, 1.0, 0.1);
        self.highlight_reconstruct = self.highlight_reconstruct.sanitized();
        sanitize_f32(&mut self.lens_shading_r, 0.0, 1.0, 0.0);
        sanitize_f32(&mut self.lens_shading_g, 0.0, 1.0, 0.0);
        sanitize_f32(&mut self.lens_shading_b, 0.0, 1.0, 0.0);
        sanitize_f32(&mut self.local_tonemap_strength, 0.0, 1.0, 0.0);
        if self.color_matrix.len() == COLOR_MATRIX_LEN {
            for val in &mut self.color_matrix {
                if val.is_finite() {
                    *val = val.clamp(COLOR_MATRIX_ELEMENT_MIN, COLOR_MATRIX_ELEMENT_MAX);
                } else {
                    *val = 0.0;
                }
            }
            if self
                .color_matrix
                .iter()
                .all(|v| v.abs() < COLOR_MATRIX_ZERO_EPSILON)
            {
                self.color_matrix = IDENTITY_COLOR_MATRIX.to_vec();
            }
        } else {
            self.color_matrix = IDENTITY_COLOR_MATRIX.to_vec();
        }
    }

    /// Validates whether all parameters are within nominal physical ranges,
    /// returning a list of any warnings or out-of-bound parameters.
    #[must_use]
    pub fn validate_parameters(&self) -> Vec<String> {
        let mut warnings = Vec::new();
        self.validate_wb_and_exposure(&mut warnings);
        self.validate_tone_and_color(&mut warnings);
        self.validate_optics_and_framing(&mut warnings);
        self.validate_darkroom_and_chemistry(&mut warnings);
        warnings
    }

    /// Validates whether all parameters are within nominal physical ranges.
    ///
    /// # Errors
    ///
    /// Returns an `Err` with a semicolon-delimited list of out-of-range parameter descriptions
    /// if any parameter fails validation.
    pub fn validate(&self) -> Result<(), String> {
        let warnings = self.validate_parameters();
        if warnings.is_empty() {
            Ok(())
        } else {
            Err(warnings.join("; "))
        }
    }

    fn validate_wb_and_exposure(&self, warnings: &mut Vec<String>) {
        if !self.time.is_finite() || self.time < 0.0 {
            warnings.push(format!("Time {} must be finite and >= 0.0", self.time));
        }
        if !(MIN_EXPOSURE_TIME_NS..=MAX_EXPOSURE_TIME_NS).contains(&self.exposure_time_ns) {
            warnings.push(format!(
                "Exposure time {}ns outside [{MIN_EXPOSURE_TIME_NS}, {MAX_EXPOSURE_TIME_NS}]ns",
                self.exposure_time_ns
            ));
        }
        check_f32_range(
            warnings,
            "Temperature",
            self.temperature,
            (MIN_TEMP_K, MAX_TEMP_K),
            (0, 0),
            "K",
        );
        if !(MIN_TINT..=MAX_TINT).contains(&self.tint) {
            warnings.push(format!(
                "Tint {:.1} outside [{MIN_TINT:.0}, {MAX_TINT:.0}]",
                self.tint
            ));
        }
        check_f32_range(
            warnings,
            "AWB Warmth Shift",
            self.awb_shift_kelvin,
            (AWB_SHIFT_KELVIN_MIN, AWB_SHIFT_KELVIN_MAX),
            (0, 0),
            "K",
        );
        check_f32_range(
            warnings,
            "AWB Tint Shift",
            self.awb_shift_tint,
            (AWB_SHIFT_TINT_MIN, AWB_SHIFT_TINT_MAX),
            (1, 1),
            "",
        );
        check_f32_range(
            warnings,
            "Default Exposure Offset",
            self.default_exposure_ev,
            (DEFAULT_EXPOSURE_EV_MIN, DEFAULT_EXPOSURE_EV_MAX),
            (2, 1),
            " EV",
        );
        if !(25..=25600).contains(&self.iso) {
            warnings.push(format!("ISO {} outside [25, 25600]", self.iso));
        }
        check_f32_range(
            warnings,
            "Exposure Compensation",
            self.exposure_compensation,
            (-4.0, 4.0),
            (2, 1),
            "",
        );
    }

    fn validate_tone_and_color(&self, warnings: &mut Vec<String>) {
        check_f32_range(
            warnings,
            "Saturation",
            self.saturation,
            (0.0, 2.5),
            (2, 1),
            "",
        );
        check_f32_range(warnings, "Contrast", self.contrast, (0.2, 2.5), (2, 1), "");
        for (label, val) in [
            ("HSL Hue Red", self.hsl_hue_red),
            ("HSL Hue Orange", self.hsl_hue_orange),
            ("HSL Hue Yellow", self.hsl_hue_yellow),
            ("HSL Hue Green", self.hsl_hue_green),
            ("HSL Hue Aqua", self.hsl_hue_aqua),
            ("HSL Hue Blue", self.hsl_hue_blue),
            ("HSL Hue Purple", self.hsl_hue_purple),
            ("HSL Hue Magenta", self.hsl_hue_magenta),
        ] {
            check_f32_range(warnings, label, val, (-30.0, 30.0), (1, 1), "deg");
        }
        if self.color_matrix.len() != COLOR_MATRIX_LEN {
            warnings.push(format!(
                "Color matrix length {} != {COLOR_MATRIX_LEN}",
                self.color_matrix.len()
            ));
        }
        check_f32_range(
            warnings,
            "Stock Intensity",
            self.stock_intensity,
            (MIN_STOCK_INTENSITY, MAX_STOCK_INTENSITY),
            (2, 1),
            "",
        );
        self.color_balance_three_way.validate(warnings);
        if self.color_slices.len() > MAX_TARGETED_COLOR_SLICES {
            warnings.push(format!(
                "Color slice count {} exceeds maximum {MAX_TARGETED_COLOR_SLICES}",
                self.color_slices.len()
            ));
        }
        for (idx, slice) in self.color_slices.iter().enumerate() {
            slice.validate(idx, warnings);
        }
        if self.spot_heals.len() > MAX_SPOT_HEAL_STROKES {
            warnings.push(format!(
                "Spot heal count {} exceeds maximum {MAX_SPOT_HEAL_STROKES}",
                self.spot_heals.len()
            ));
        }
        for (idx, stroke) in self.spot_heals.iter().enumerate() {
            stroke.validate(idx, warnings);
        }
        if self.local_layers.len() > MAX_LOCAL_ADJUSTMENT_LAYERS {
            warnings.push(format!(
                "Local layer count {} exceeds maximum {MAX_LOCAL_ADJUSTMENT_LAYERS}",
                self.local_layers.len()
            ));
        }
        for (idx, layer) in self.local_layers.iter().enumerate() {
            layer.validate(idx, warnings);
        }
    }

    fn validate_optics_and_framing(&self, warnings: &mut Vec<String>) {
        for (label, val, bounds) in [
            ("Defringe Amount", self.defringe_amount, (0.0, 1.0)),
            ("Moire Suppression", self.moire_suppression, (0.0, 1.0)),
            ("Optical Diffusion", self.diffusion_amount, (0.0, 1.0)),
            (
                "Dehaze Amount",
                self.dehaze_amount,
                (
                    crate::color_science::MIN_DEHAZE_AMOUNT,
                    crate::color_science::MAX_DEHAZE_AMOUNT,
                ),
            ),
            (
                "Highlight Headroom",
                self.hdr_headroom,
                (
                    crate::color_science::MIN_FILMIC_HDR_HEADROOM_STOPS,
                    crate::color_science::MAX_FILMIC_HDR_HEADROOM_STOPS,
                ),
            ),
            (
                "Flare Anamorphic Streak",
                self.flare_anamorphic_streak,
                (0.0, 1.0),
            ),
            (
                "Flare Ghost Intensity",
                self.flare_ghost_intensity,
                (0.0, 1.0),
            ),
            (
                "Spectral Dispersion",
                self.spectral_dispersion_amount,
                (0.0, 1.0),
            ),
            ("Lens Distortion K2", self.lens_distortion_k2, (-0.5, 0.5)),
            ("Capture Sharpening", self.capture_sharpening, (0.0, 1.0)),
            ("Horizon Roll", self.horizon_roll_deg, (-15.0, 15.0)),
            ("Keystone Pitch", self.keystone_pitch, (-0.5, 0.5)),
            ("Keystone Yaw", self.keystone_yaw, (-0.5, 0.5)),
            (
                "Highlight Recon White Scale",
                self.highlight_reconstruct.white_level_scale,
                (
                    crate::recipe::HLRECON_MIN_WHITE_LEVEL_SCALE,
                    crate::recipe::HLRECON_MAX_WHITE_LEVEL_SCALE,
                ),
            ),
            (
                "Highlight Recon Desat",
                self.highlight_reconstruct.desat_strength,
                (
                    crate::recipe::HLRECON_MIN_DESAT_STRENGTH,
                    crate::recipe::HLRECON_MAX_DESAT_STRENGTH,
                ),
            ),
            (
                "Highlight Recon Softness",
                self.highlight_reconstruct.softness,
                (
                    crate::recipe::HLRECON_MIN_SOFTNESS,
                    crate::recipe::HLRECON_MAX_SOFTNESS,
                ),
            ),
        ] {
            check_f32_range(warnings, label, val, bounds, (2, 1), "");
        }
    }

    fn validate_darkroom_and_chemistry(&self, warnings: &mut Vec<String>) {
        for (label, val, bounds) in [
            ("Toner Intensity", self.toner_intensity, (0.0, 1.0)),
            ("Toner Balance", self.toner_balance, (-1.0, 1.0)),
            ("H&D Gamma", self.hd_gamma, (0.2, 3.0)),
            ("H&D Toe", self.hd_toe, (-1.0, 1.0)),
            ("H&D Shoulder", self.hd_shoulder, (-1.0, 1.0)),
            (
                "Solarization Intensity",
                self.solarization_intensity,
                (0.0, 1.0),
            ),
            (
                "Solarization Threshold",
                self.solarization_threshold,
                (0.1, 0.9),
            ),
            (
                "Bleach Bypass Intensity",
                self.bleach_bypass_intensity,
                (0.0, 1.0),
            ),
            ("Infrared Intensity", self.infrared_intensity, (0.0, 1.0)),
            (
                "DIR Coupler Strength",
                self.dir_coupler_strength,
                (0.0, 1.0),
            ),
        ] {
            check_f32_range(warnings, label, val, bounds, (2, 1), "");
        }
    }
}
