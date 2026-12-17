//! Wave S79 CLI flag parsing, strict range validation, and application onto [`FilmRecipe`] and
//! RAW development overrides (`--dir-coupler*`, `--spectral-emulsion`, `--enlarger-*`,
//! `--halation-*`, `--negative-scan`/`--neg-*`, `--film-gauge`, `--grain-*`, `--defringe`,
//! `--moire`, `--default-ev`, `--awb-*`, `--grad-nd-*`, `--demosaic`, `--hilite-*`,
//! `--dehaze-mode`, `--llap*`, `--gamut-warning`, `--channel-iso`, `--curves-*`,
//! `--guided-chroma-smooth`, `--hsl-band`, and `--split-*`).

use raw_develop::{DemosaicMethod, HlreconConfig};

use crate::{
    cli::args::{
        AWB_SHIFT_KELVIN_MAX, AWB_SHIFT_KELVIN_MIN, AWB_SHIFT_TINT_MAX, AWB_SHIFT_TINT_MIN,
        CurvesAndColorCliArgs, DEFAULT_EXPOSURE_EV_MAX, DEFAULT_EXPOSURE_EV_MIN,
        EmulsionOverrideArgs, MAX_CLI_ENLARGER_CMY, MAX_CLI_ENLARGER_EXPOSURE_EV,
        MAX_CLI_ENLARGER_PREFLASH_EV, MAX_CLI_GRAIN_ROUGHNESS, MAX_CLI_HILITE_DESAT,
        MAX_CLI_HILITE_SOFTNESS, MAX_CLI_HILITE_WHITE_SCALE, MAX_CLI_HSL_HUE_DEG,
        MAX_CLI_NEG_DMIN_CHANNEL, MAX_CLI_SPLIT_BALANCE, MAX_CLI_SPLIT_HUE_DEG,
        MAX_HALATION_BOUNCES, MAX_INTENSITY, MIN_CLI_ENLARGER_CMY, MIN_CLI_ENLARGER_EXPOSURE_EV,
        MIN_CLI_ENLARGER_PREFLASH_EV, MIN_CLI_GRAIN_ROUGHNESS, MIN_CLI_HILITE_DESAT,
        MIN_CLI_HILITE_SOFTNESS, MIN_CLI_HILITE_WHITE_SCALE, MIN_CLI_HSL_HUE_DEG,
        MIN_CLI_NEG_DMIN_CHANNEL, MIN_CLI_SPLIT_BALANCE, MIN_CLI_SPLIT_HUE_DEG,
        MIN_HALATION_BOUNCES, MIN_INTENSITY, NEG_SCAN_MAX_D_MAX, NEG_SCAN_MAX_DENSITY_OFFSET,
        NEG_SCAN_MAX_PAPER_GAMMA, NEG_SCAN_MAX_PAPER_SHOULDER, NEG_SCAN_MAX_PRINT_EXPOSURE,
        NEG_SCAN_MIN_D_MAX, NEG_SCAN_MIN_PAPER_GAMMA, NEG_SCAN_MIN_PRINT_EXPOSURE,
        NegativeScanCliArgs, OpticsAndDetailCliArgs, RawDevelopCliArgs, SpectralChemistryCliArgs,
    },
    color_science::NegativeScanConfig,
    recipe::{
        CHROMA_CURVE_KNOT_COUNT, CHROMA_CURVE_MAX_MULTIPLIER, CHROMA_CURVE_MIN_MULTIPLIER,
        ColorCurvesConfig, FilmRecipe, FreeformSplineCurve, LLAP_MAX_DETAIL, LLAP_MAX_EDGE_SIGMA,
        LLAP_MAX_TONE_SHIFT, LLAP_MIN_DETAIL, LLAP_MIN_EDGE_SIGMA, LLAP_MIN_TONE_SHIFT,
        LocalContrastMode, LocalLaplacianConfig, MAX_GRAD_ND_ANGLE_DEG, MAX_GUIDED_OKLAB_SMOOTH,
        MAX_SPLINE_CONTROL_POINTS, MIN_GRAD_ND_ANGLE_DEG, MIN_GUIDED_OKLAB_SMOOTH,
        SPLINE_KNOT_DEDUP_EPSILON, SplineControlPoint,
    },
};

const MIN_SPLINE_KNOTS: usize = 2;
const PAIR_LEN: usize = 2;
const TRIPLE_LEN: usize = 3;
const MIN_SIGNED_UNIT: f32 = -1.0;
const MAX_SIGNED_UNIT: f32 = 1.0;

/// Validated CLI overrides for RAW scene-linear demosaicing and highlight reconstruction.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CliRawDevelopOverrides {
    /// Explicit demosaicing algorithm (`--demosaic`).
    pub demosaic: Option<DemosaicMethod>,
    /// Explicit highlight reconstruction configuration (`--hilite-*`).
    pub hlrecon: Option<HlreconConfig>,
}

impl CliRawDevelopOverrides {
    /// Returns `true` when at least one non-default RAW override was requested.
    #[must_use]
    pub const fn is_active(self) -> bool {
        self.demosaic.is_some() || self.hlrecon.is_some()
    }

    /// Returns an explicit error when any `--demosaic` or `--hilite-*` override is active on a
    /// non-RAW input or unsupported subcommand.
    ///
    /// # Errors
    ///
    /// Returns a descriptive error string when [`Self::is_active`] is `true`.
    pub fn reject_if_active(self, context: &str) -> Result<(), String> {
        if self.is_active() {
            return Err(format!(
                "--demosaic / --hilite-* only apply to Bayer RAW/DNG inputs and cannot be used with {context}"
            ));
        }
        Ok(())
    }
}

/// Validates `raw` and returns an explicit error if any `--demosaic` or `--hilite-*` override was
/// supplied to a command or input where Bayer CFA development cannot apply.
///
/// # Errors
///
/// Returns an error string when any `--hilite-*` parameter is invalid or when any `--demosaic` /
/// `--hilite-*` flag is active.
pub fn reject_raw_develop_overrides_if_active(
    raw: &RawDevelopCliArgs,
    context: &str,
) -> Result<(), String> {
    resolve_cli_raw_develop_overrides(raw)?.reject_if_active(context)
}

fn check_f32_range(val: f32, min: f32, max: f32, label: &str) -> Result<f32, String> {
    if !val.is_finite() || !(min..=max).contains(&val) {
        return Err(format!("{label} {val} out of range ({min}..={max})"));
    }
    Ok(val)
}

fn apply_opt_f32(
    target: &mut f32,
    value: Option<f32>,
    min: f32,
    max: f32,
    label: &str,
) -> Result<(), String> {
    if let Some(val) = value {
        *target = check_f32_range(val, min, max, label)?;
    }
    Ok(())
}

fn parse_f32_token(raw: &str, min: f32, max: f32, label: &str) -> Result<f32, String> {
    let trimmed = raw.trim();
    let parsed = trimmed
        .parse::<f32>()
        .map_err(|_| format!("Invalid {label} number '{trimmed}'"))?;
    check_f32_range(parsed, min, max, label)
}

fn parse_f32_pair(raw: &str, min: f32, max: f32, label: &str) -> Result<[f32; PAIR_LEN], String> {
    let parts: Vec<&str> = raw.split(',').collect();
    if parts.len() != PAIR_LEN {
        return Err(format!(
            "Invalid {label} '{raw}': expected {PAIR_LEN} comma-separated values (e.g. 0.5,0.5)"
        ));
    }
    Ok([
        parse_f32_token(parts[0], min, max, label)?,
        parse_f32_token(parts[1], min, max, label)?,
    ])
}

fn parse_f32_triple(
    raw: &str,
    min: f32,
    max: f32,
    label: &str,
) -> Result<[f32; TRIPLE_LEN], String> {
    let parts: Vec<&str> = raw.split(',').collect();
    if parts.len() != TRIPLE_LEN {
        return Err(format!(
            "Invalid {label} '{raw}': expected {TRIPLE_LEN} comma-separated values (e.g. 0.85,0.48,0.28)"
        ));
    }
    Ok([
        parse_f32_token(parts[0], min, max, label)?,
        parse_f32_token(parts[1], min, max, label)?,
        parse_f32_token(parts[2], min, max, label)?,
    ])
}

fn parse_colon_pair(
    raw: &str,
    (min_a, max_a): (f32, f32),
    (min_b, max_b): (f32, f32),
    label: &str,
) -> Result<(f32, f32), String> {
    let Some((lhs, rhs)) = raw.split_once(':') else {
        return Err(format!(
            "Invalid {label} '{raw}': expected colon-separated pair (e.g. 220:0.35)"
        ));
    };
    if rhs.contains(':') {
        return Err(format!(
            "Invalid {label} '{raw}': expected exactly one ':' separator"
        ));
    }
    let a = parse_f32_token(lhs, min_a, max_a, label)?;
    let b = parse_f32_token(rhs, min_b, max_b, label)?;
    Ok((a, b))
}

fn parse_freeform_spline(raw: &str, label: &str) -> Result<FreeformSplineCurve, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!(
            "{label} requires at least {MIN_SPLINE_KNOTS} x:y knots"
        ));
    }
    let tokens: Vec<&str> = trimmed.split(',').collect();
    if tokens.len() < MIN_SPLINE_KNOTS || tokens.len() > MAX_SPLINE_CONTROL_POINTS {
        return Err(format!(
            "{label} requires {MIN_SPLINE_KNOTS}..={MAX_SPLINE_CONTROL_POINTS} x:y knots, got {}",
            tokens.len()
        ));
    }
    let mut points = Vec::with_capacity(tokens.len());
    for token in tokens {
        let (x, y) = parse_colon_pair(
            token,
            (MIN_INTENSITY, MAX_INTENSITY),
            (MIN_INTENSITY, MAX_INTENSITY),
            label,
        )?;
        points.push(SplineControlPoint::new(x, y));
    }
    points.sort_by(|a, b| a.x.total_cmp(&b.x));
    for pair in points.windows(PAIR_LEN) {
        if (pair[1].x - pair[0].x).abs() <= SPLINE_KNOT_DEDUP_EPSILON {
            return Err(format!(
                "{label} contains duplicate x knot coordinate {:.5}",
                pair[0].x
            ));
        }
    }
    Ok(FreeformSplineCurve { points })
}

fn parse_chroma_8_knots(raw: &str, label: &str) -> Result<[f32; CHROMA_CURVE_KNOT_COUNT], String> {
    let parts: Vec<&str> = raw.split(',').collect();
    if parts.len() != CHROMA_CURVE_KNOT_COUNT {
        return Err(format!(
            "{label} requires exactly {CHROMA_CURVE_KNOT_COUNT} comma-separated multipliers in {CHROMA_CURVE_MIN_MULTIPLIER}..={CHROMA_CURVE_MAX_MULTIPLIER}, got {}",
            parts.len()
        ));
    }
    let mut out = [0.0_f32; CHROMA_CURVE_KNOT_COUNT];
    for (slot, part) in out.iter_mut().zip(parts) {
        *slot = parse_f32_token(
            part,
            CHROMA_CURVE_MIN_MULTIPLIER,
            CHROMA_CURVE_MAX_MULTIPLIER,
            label,
        )?;
    }
    Ok(out)
}

fn apply_hsl_band_spec(recipe: &mut FilmRecipe, raw: &str) -> Result<(), String> {
    let Some((band_raw, values_raw)) = raw.split_once(':') else {
        return Err(format!(
            "Invalid --hsl-band '{raw}': expected <band>:<hue>,<sat>,<luma> (e.g. red:5,0.2,-0.1)"
        ));
    };
    let parts: Vec<&str> = values_raw.split(',').collect();
    if parts.len() != TRIPLE_LEN {
        return Err(format!(
            "Invalid --hsl-band '{raw}': expected 3 comma-separated values hue,sat,luma"
        ));
    }
    let hue = parse_f32_token(
        parts[0],
        MIN_CLI_HSL_HUE_DEG,
        MAX_CLI_HSL_HUE_DEG,
        "HSL hue shift",
    )?;
    let sat = parse_f32_token(parts[1], MIN_SIGNED_UNIT, MAX_SIGNED_UNIT, "HSL saturation")?;
    let lum = parse_f32_token(parts[2], MIN_SIGNED_UNIT, MAX_SIGNED_UNIT, "HSL luminance")?;

    let band = band_raw.trim().to_ascii_lowercase();
    match band.as_str() {
        "red" | "reds" => {
            recipe.hsl_hue_red = hue;
            recipe.hsl_sat_reds = sat;
            recipe.hsl_lum_reds = lum;
        }
        "orange" | "oranges" => {
            recipe.hsl_hue_orange = hue;
            recipe.hsl_sat_oranges = sat;
            recipe.hsl_lum_oranges = lum;
        }
        "yellow" | "yellows" => {
            recipe.hsl_hue_yellow = hue;
            recipe.hsl_sat_yellows = sat;
            recipe.hsl_lum_yellows = lum;
        }
        "green" | "greens" => {
            recipe.hsl_hue_green = hue;
            recipe.hsl_sat_greens = sat;
            recipe.hsl_lum_greens = lum;
        }
        "aqua" | "cyan" | "cyans" => {
            recipe.hsl_hue_aqua = hue;
            recipe.hsl_sat_cyans = sat;
            recipe.hsl_lum_cyans = lum;
        }
        "blue" | "blues" => {
            recipe.hsl_hue_blue = hue;
            recipe.hsl_sat_blues = sat;
            recipe.hsl_lum_blues = lum;
        }
        "purple" | "purples" => {
            recipe.hsl_hue_purple = hue;
            recipe.hsl_sat_purples = sat;
            recipe.hsl_lum_purples = lum;
        }
        "magenta" | "magentas" => {
            recipe.hsl_hue_magenta = hue;
            recipe.hsl_sat_magentas = sat;
            recipe.hsl_lum_magentas = lum;
        }
        other => {
            return Err(format!(
                "Unknown --hsl-band '{other}'. Valid bands: red, orange, yellow, green, aqua/cyan, blue, purple, magenta"
            ));
        }
    }
    Ok(())
}

fn apply_spectral_chemistry_overrides(
    recipe: &mut FilmRecipe,
    chem: &SpectralChemistryCliArgs,
) -> Result<(), String> {
    apply_opt_f32(
        &mut recipe.dir_coupler_strength,
        chem.dir_coupler,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "DIR coupler strength",
    )?;
    if let Some(mode) = chem.dir_coupler_mode {
        recipe.dir_coupler_mode = mode.to_dir_coupler_mode();
    }
    if let Some(emulsion) = chem.spectral_emulsion {
        recipe.spectral_emulsion_mode = emulsion.to_spectral_emulsion_mode();
    }
    let has_enlarger = chem.enlarger_cmy.is_some()
        || chem.enlarger_preflash_ev.is_some()
        || chem.enlarger_exposure_ev.is_some()
        || chem.enlarger_exhaustion.is_some()
        || chem.negative_profile.is_some()
        || chem.print_paper.is_some()
        || chem.paper_contrast.is_some()
        || chem.print_glare.is_some();
    if has_enlarger {
        let mut enl = recipe.effective_spectral_enlarger_config();
        if let Some(ref cmy_raw) = chem.enlarger_cmy {
            let [c, m, y] = parse_f32_triple(
                cmy_raw,
                MIN_CLI_ENLARGER_CMY,
                MAX_CLI_ENLARGER_CMY,
                "Enlarger CMY filtration",
            )?;
            enl.filter_c = c;
            enl.filter_m = m;
            enl.filter_y = y;
        }
        apply_opt_f32(
            &mut enl.preflash_ev,
            chem.enlarger_preflash_ev,
            MIN_CLI_ENLARGER_PREFLASH_EV,
            MAX_CLI_ENLARGER_PREFLASH_EV,
            "Enlarger preflash EV",
        )?;
        apply_opt_f32(
            &mut enl.print_exposure_ev,
            chem.enlarger_exposure_ev,
            MIN_CLI_ENLARGER_EXPOSURE_EV,
            MAX_CLI_ENLARGER_EXPOSURE_EV,
            "Enlarger exposure EV",
        )?;
        apply_opt_f32(
            &mut enl.developer_exhaustion,
            chem.enlarger_exhaustion,
            MIN_INTENSITY,
            MAX_INTENSITY,
            "Enlarger developer exhaustion",
        )?;
        if let Some(neg_prof) = chem.negative_profile {
            enl.negative_profile = neg_prof.to_negative_profile();
        }
        if let Some(paper) = chem.print_paper {
            enl.print_paper = paper.to_print_paper_profile();
        }
        apply_opt_f32(
            &mut enl.paper_contrast,
            chem.paper_contrast,
            crate::color_science::MIN_PAPER_CONTRAST,
            crate::color_science::MAX_PAPER_CONTRAST,
            "Print paper contrast",
        )?;
        apply_opt_f32(
            &mut enl.print_glare,
            chem.print_glare,
            crate::color_science::MIN_PRINT_GLARE,
            crate::color_science::MAX_PRINT_GLARE,
            "Print paper surface glare",
        )?;
        recipe.spectral_enlarger_config = Some(enl);
    }
    if let Some(mode) = chem.halation_mode {
        recipe.halation_energy_conserving = mode.to_halation_response_mode();
    }
    if let Some(bounces) = chem.halation_bounces {
        if !(MIN_HALATION_BOUNCES..=MAX_HALATION_BOUNCES).contains(&bounces) {
            return Err(format!(
                "Halation bounces {bounces} out of range ({MIN_HALATION_BOUNCES}..={MAX_HALATION_BOUNCES})"
            ));
        }
        recipe.halation_bounces = bounces;
    }
    apply_opt_f32(
        &mut recipe.halation_highlight_boost,
        chem.halation_highlight_boost,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Halation highlight boost",
    )?;
    Ok(())
}

fn apply_negative_scan_overrides(
    recipe: &mut FilmRecipe,
    neg: &NegativeScanCliArgs,
) -> Result<(), String> {
    let any_param = neg.neg_dmin.is_some()
        || neg.neg_density_offset.is_some()
        || neg.neg_dmax.is_some()
        || neg.neg_gamma.is_some()
        || neg.neg_print_exposure.is_some()
        || neg.neg_paper_toe.is_some()
        || neg.neg_paper_shoulder.is_some();
    if !neg.negative_scan && !any_param {
        return Ok(());
    }
    let mut cfg = recipe.negative_scan_config.unwrap_or_else(|| {
        if recipe.negative_scan_inversion {
            recipe.effective_negative_scan_config()
        } else {
            NegativeScanConfig::DEFAULT_C41_ORANGE_MASK
        }
    });
    cfg.enabled = true;
    recipe.negative_scan_inversion = true;

    if let Some(ref dmin_raw) = neg.neg_dmin {
        cfg.dmin_rgb = parse_f32_triple(
            dmin_raw,
            MIN_CLI_NEG_DMIN_CHANNEL,
            MAX_CLI_NEG_DMIN_CHANNEL,
            "Negative scan Dmin RGB",
        )?;
    }
    apply_opt_f32(
        &mut cfg.density_offset,
        neg.neg_density_offset,
        MIN_INTENSITY,
        NEG_SCAN_MAX_DENSITY_OFFSET,
        "Negative scan density offset",
    )?;
    apply_opt_f32(
        &mut cfg.d_max,
        neg.neg_dmax,
        NEG_SCAN_MIN_D_MAX,
        NEG_SCAN_MAX_D_MAX,
        "Negative scan Dmax",
    )?;
    apply_opt_f32(
        &mut cfg.paper_gamma,
        neg.neg_gamma,
        NEG_SCAN_MIN_PAPER_GAMMA,
        NEG_SCAN_MAX_PAPER_GAMMA,
        "Negative scan paper gamma",
    )?;
    apply_opt_f32(
        &mut cfg.print_exposure,
        neg.neg_print_exposure,
        NEG_SCAN_MIN_PRINT_EXPOSURE,
        NEG_SCAN_MAX_PRINT_EXPOSURE,
        "Negative scan print exposure",
    )?;
    apply_opt_f32(
        &mut cfg.paper_toe,
        neg.neg_paper_toe,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Negative scan paper toe",
    )?;
    apply_opt_f32(
        &mut cfg.paper_shoulder,
        neg.neg_paper_shoulder,
        MIN_INTENSITY,
        NEG_SCAN_MAX_PAPER_SHOULDER,
        "Negative scan paper shoulder",
    )?;
    recipe.negative_scan_config = Some(cfg);
    Ok(())
}

fn apply_grad_nd_overrides(
    recipe: &mut FilmRecipe,
    opt: &OpticsAndDetailCliArgs,
) -> Result<(), String> {
    let any_grad = opt.grad_nd_stops.is_some()
        || opt.grad_nd_angle.is_some()
        || opt.grad_nd_softness.is_some()
        || opt.grad_nd_anchor.is_some()
        || opt.grad_nd_tint.is_some();
    if !any_grad {
        return Ok(());
    }
    let mut grad = crate::recipe::GraduatedNdRecipe::default();
    if let Some(existing) = recipe.graduated_nd {
        grad = existing;
    }
    apply_opt_f32(
        &mut grad.density_stops,
        opt.grad_nd_stops,
        MIN_INTENSITY,
        lens_optics::MAX_GRAD_ND_STOPS,
        "Graduated ND stops",
    )?;
    apply_opt_f32(
        &mut grad.angle_deg,
        opt.grad_nd_angle,
        MIN_GRAD_ND_ANGLE_DEG,
        MAX_GRAD_ND_ANGLE_DEG,
        "Graduated ND angle",
    )?;
    apply_opt_f32(
        &mut grad.softness,
        opt.grad_nd_softness,
        MIN_INTENSITY,
        lens_optics::MAX_GRAD_ND_SOFTNESS,
        "Graduated ND softness",
    )?;
    if let Some(ref anchor_raw) = opt.grad_nd_anchor {
        let [ax, ay] = parse_f32_pair(
            anchor_raw,
            MIN_INTENSITY,
            MAX_INTENSITY,
            "Graduated ND anchor",
        )?;
        grad.anchor_x = ax;
        grad.anchor_y = ay;
    }
    if let Some(ref tint_raw) = opt.grad_nd_tint {
        grad.tint_rgb =
            parse_f32_triple(tint_raw, MIN_INTENSITY, MAX_INTENSITY, "Graduated ND tint")?;
    }
    recipe.graduated_nd = Some(grad);
    Ok(())
}

fn apply_llap_overrides(
    recipe: &mut FilmRecipe,
    opt: &OpticsAndDetailCliArgs,
) -> Result<(), String> {
    let any_llap = opt.llap
        || opt.llap_fine.is_some()
        || opt.llap_medium.is_some()
        || opt.llap_coarse.is_some()
        || opt.llap_sigma.is_some()
        || opt.llap_shadow.is_some()
        || opt.llap_highlight.is_some();
    if !any_llap {
        return Ok(());
    }
    recipe.local_contrast_mode = LocalContrastMode::FastLocalLaplacian;
    let mut cfg = LocalLaplacianConfig::default();
    if let Some(existing) = recipe.local_laplacian_config {
        cfg = existing;
    }
    apply_opt_f32(
        &mut cfg.detail_fine,
        opt.llap_fine,
        LLAP_MIN_DETAIL,
        LLAP_MAX_DETAIL,
        "Fast Local Laplacian fine detail",
    )?;
    apply_opt_f32(
        &mut cfg.detail_medium,
        opt.llap_medium,
        LLAP_MIN_DETAIL,
        LLAP_MAX_DETAIL,
        "Fast Local Laplacian medium detail",
    )?;
    apply_opt_f32(
        &mut cfg.detail_coarse,
        opt.llap_coarse,
        LLAP_MIN_DETAIL,
        LLAP_MAX_DETAIL,
        "Fast Local Laplacian coarse detail",
    )?;
    apply_opt_f32(
        &mut cfg.edge_sigma,
        opt.llap_sigma,
        LLAP_MIN_EDGE_SIGMA,
        LLAP_MAX_EDGE_SIGMA,
        "Fast Local Laplacian edge sigma",
    )?;
    apply_opt_f32(
        &mut cfg.shadow_lift,
        opt.llap_shadow,
        LLAP_MIN_TONE_SHIFT,
        LLAP_MAX_TONE_SHIFT,
        "Fast Local Laplacian shadow lift",
    )?;
    apply_opt_f32(
        &mut cfg.highlight_pull,
        opt.llap_highlight,
        LLAP_MIN_TONE_SHIFT,
        LLAP_MAX_TONE_SHIFT,
        "Fast Local Laplacian highlight pull",
    )?;
    recipe.local_laplacian_config = Some(cfg);
    Ok(())
}

fn apply_optics_and_detail_overrides(
    recipe: &mut FilmRecipe,
    opt: &OpticsAndDetailCliArgs,
) -> Result<(), String> {
    if let Some(gauge) = opt.film_gauge {
        recipe.film_format_gauge = gauge.to_film_format_gauge();
    }
    apply_opt_f32(
        &mut recipe.grain_roughness,
        opt.grain_roughness,
        MIN_CLI_GRAIN_ROUGHNESS,
        MAX_CLI_GRAIN_ROUGHNESS,
        "Grain roughness",
    )?;
    apply_opt_f32(
        &mut recipe.grain_color_correlation,
        opt.grain_color_corr,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Grain color correlation",
    )?;
    apply_opt_f32(
        &mut recipe.defringe_amount,
        opt.defringe,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Defringe amount",
    )?;
    apply_opt_f32(
        &mut recipe.moire_suppression,
        opt.moire,
        MIN_INTENSITY,
        MAX_INTENSITY,
        "Moire suppression",
    )?;
    apply_opt_f32(
        &mut recipe.default_exposure_ev,
        opt.default_ev,
        DEFAULT_EXPOSURE_EV_MIN,
        DEFAULT_EXPOSURE_EV_MAX,
        "Default exposure EV",
    )?;
    apply_opt_f32(
        &mut recipe.awb_shift_kelvin,
        opt.awb_kelvin,
        AWB_SHIFT_KELVIN_MIN,
        AWB_SHIFT_KELVIN_MAX,
        "AWB Kelvin shift",
    )?;
    apply_opt_f32(
        &mut recipe.awb_shift_tint,
        opt.awb_tint,
        AWB_SHIFT_TINT_MIN,
        AWB_SHIFT_TINT_MAX,
        "AWB tint shift",
    )?;
    if let Some(dehaze_mode) = opt.dehaze_mode {
        recipe.dehaze_mode = dehaze_mode.to_dehaze_mode();
    }
    if let Some(gamut_warn) = opt.gamut_warning {
        recipe.gamut_warning_space = gamut_warn.to_gamut_warning_space();
    }
    if let Some(channel_iso) = opt.channel_iso {
        recipe.channel_isolation_mode = channel_iso.to_channel_isolation_mode();
    }
    apply_grad_nd_overrides(recipe, opt)?;
    apply_llap_overrides(recipe, opt)
}

fn apply_curves_and_color_overrides(
    recipe: &mut FilmRecipe,
    cc: &CurvesAndColorCliArgs,
) -> Result<(), String> {
    let any_curve = cc.curves_master.is_some()
        || cc.curves_red.is_some()
        || cc.curves_green.is_some()
        || cc.curves_blue.is_some()
        || cc.curves_c_by_y.is_some()
        || cc.curves_c_by_c.is_some()
        || cc.guided_chroma_smooth.is_some();
    if any_curve {
        let mut curves = ColorCurvesConfig::default();
        if let Some(ref existing) = recipe.color_curves {
            curves = existing.clone();
        }
        if let Some(ref spec) = cc.curves_master {
            curves.master_luma = Some(parse_freeform_spline(spec, "--curves-master")?);
        }
        if let Some(ref spec) = cc.curves_red {
            curves.red = Some(parse_freeform_spline(spec, "--curves-red")?);
        }
        if let Some(ref spec) = cc.curves_green {
            curves.green = Some(parse_freeform_spline(spec, "--curves-green")?);
        }
        if let Some(ref spec) = cc.curves_blue {
            curves.blue = Some(parse_freeform_spline(spec, "--curves-blue")?);
        }
        if let Some(ref spec) = cc.curves_c_by_y {
            curves.chroma_by_luma = Some(parse_chroma_8_knots(spec, "--curves-c-by-y")?);
        }
        if let Some(ref spec) = cc.curves_c_by_c {
            curves.chroma_by_chroma = Some(parse_chroma_8_knots(spec, "--curves-c-by-c")?);
        }
        apply_opt_f32(
            &mut curves.guided_oklab_chroma_smooth,
            cc.guided_chroma_smooth,
            MIN_GUIDED_OKLAB_SMOOTH,
            MAX_GUIDED_OKLAB_SMOOTH,
            "Guided OKLab chroma smooth",
        )?;
        recipe.color_curves = Some(curves);
    }
    for band_spec in &cc.hsl_bands {
        apply_hsl_band_spec(recipe, band_spec)?;
    }
    if let Some(ref spec) = cc.split_shadow {
        let (hue, sat) = parse_colon_pair(
            spec,
            (MIN_CLI_SPLIT_HUE_DEG, MAX_CLI_SPLIT_HUE_DEG),
            (MIN_INTENSITY, MAX_INTENSITY),
            "--split-shadow",
        )?;
        recipe.split_shadow_hue = hue;
        recipe.split_shadow_saturation = sat;
    }
    if let Some(ref spec) = cc.split_highlight {
        let (hue, sat) = parse_colon_pair(
            spec,
            (MIN_CLI_SPLIT_HUE_DEG, MAX_CLI_SPLIT_HUE_DEG),
            (MIN_INTENSITY, MAX_INTENSITY),
            "--split-highlight",
        )?;
        recipe.split_highlight_hue = hue;
        recipe.split_highlight_saturation = sat;
    }
    apply_opt_f32(
        &mut recipe.split_balance,
        cc.split_balance,
        MIN_CLI_SPLIT_BALANCE,
        MAX_CLI_SPLIT_BALANCE,
        "Split-toning balance",
    )
}

/// Validates and resolves CLI RAW demosaicing & highlight reconstruction overrides.
///
/// # Errors
///
/// Returns an error string when any `--hilite-*` numeric parameter is non-finite or out of range.
pub fn resolve_cli_raw_develop_overrides(
    raw: &RawDevelopCliArgs,
) -> Result<CliRawDevelopOverrides, String> {
    resolve_cli_raw_develop_overrides_with_base(raw, HlreconConfig::DEFAULT)
}

/// Validates and resolves CLI RAW demosaicing & highlight reconstruction overrides, overlaying
/// any explicitly supplied `--hilite-*` flag onto `base_hlrecon` (e.g. from a loaded recipe).
///
/// # Errors
///
/// Returns an error string when any `--hilite-*` numeric parameter is non-finite or out of range.
pub fn resolve_cli_raw_develop_overrides_with_base(
    raw: &RawDevelopCliArgs,
    base_hlrecon: HlreconConfig,
) -> Result<CliRawDevelopOverrides, String> {
    let demosaic = raw
        .demosaic
        .map(crate::cli::args::DemosaicMethodArg::to_demosaic_method);
    let any_hl = raw.hilite_mode.is_some()
        || raw.hilite_white_scale.is_some()
        || raw.hilite_desat.is_some()
        || raw.hilite_softness.is_some();
    let hlrecon = if any_hl {
        let mut cfg = base_hlrecon;
        if let Some(mode) = raw.hilite_mode {
            cfg.mode = mode.to_hlrecon_mode();
        }
        apply_opt_f32(
            &mut cfg.white_level_scale,
            raw.hilite_white_scale,
            MIN_CLI_HILITE_WHITE_SCALE,
            MAX_CLI_HILITE_WHITE_SCALE,
            "Highlight reconstruction white-level scale",
        )?;
        apply_opt_f32(
            &mut cfg.desat_strength,
            raw.hilite_desat,
            MIN_CLI_HILITE_DESAT,
            MAX_CLI_HILITE_DESAT,
            "Highlight reconstruction desat strength",
        )?;
        apply_opt_f32(
            &mut cfg.softness,
            raw.hilite_softness,
            MIN_CLI_HILITE_SOFTNESS,
            MAX_CLI_HILITE_SOFTNESS,
            "Highlight reconstruction softness",
        )?;
        Some(cfg)
    } else {
        None
    };
    Ok(CliRawDevelopOverrides { demosaic, hlrecon })
}

/// Validates and applies all Wave S79 CLI overrides onto `recipe`.
///
/// # Errors
///
/// Returns a descriptive error string when any parameter or compound string syntax is invalid.
pub fn apply_s79_cli_overrides(
    recipe: &mut FilmRecipe,
    args: &EmulsionOverrideArgs,
) -> Result<CliRawDevelopOverrides, String> {
    apply_spectral_chemistry_overrides(recipe, &args.spectral_chemistry)?;
    apply_negative_scan_overrides(recipe, &args.negative_scan)?;
    apply_optics_and_detail_overrides(recipe, &args.optics_detail)?;
    apply_curves_and_color_overrides(recipe, &args.curves_color)?;
    resolve_cli_raw_develop_overrides_with_base(&args.raw_develop, recipe.resolved_hlrecon_config())
}
