//! Strongly-typed 0-ULP sparse-delta serialization and URL share-link helpers for [`FilmRecipe`].
//!
//! Encodes only parameters that differ from the stock's canonical baseline recipe (preserving
//! `"film_stock"`), shrinking shareable `filmic://recipe?json=...` and `https://<host>/?recipe=...`
//! links from ~4,100 chars to ~60–220 chars while maintaining 100% compatibility with full `.filmic`
//! JSON payloads and compiler-verified field exhaustiveness.

use serde::{Deserialize, Serialize};

use super::{
    ChannelIsolationMode, ColorBalanceThreeWay, ColorCurvesConfig, DehazeMode, FilmRecipe,
    FocusPeakingColor, GamutWarningSpace, GraduatedNdRecipe, HalationResponseMode,
    HighlightReconstructConfig, LensCorrectionMode, LocalAdjustmentLayer, LocalContrastMode,
    LocalLaplacianConfig, MonoContrastFilter, RecipeInputDomain, SensorLogMode, SpotHealStroke,
    TargetedColorSlice, TonemapMode,
};
use crate::{
    color_science::{
        DirCouplerMode, NegativeScanConfig, OpticalMistProfile, SpectralCustomFilter,
        SpectralEmulsionMode, SpectralEnlargerConfig, SpectralGlassFilter,
        bleach_bypass::BleachBypassMode, cross_processing::CrossProcessMode,
        infrared::InfraredMode, solarization::SolarizationMode, toning::DarkroomToner,
        working_space::OutputColorSpace,
    },
    optics::{
        AnamorphicCoating, AnamorphicDesqueeze, ApertureBladeCount, FramingAspectRatio,
        FramingMaskOpacity,
    },
    presets::{FilmFormatGauge, FilmStockId, preset_for_stock},
};

const HEX_DIGITS: &[u8; 16] = b"0123456789ABCDEF";
pub(crate) const QUERY_KEY_RECIPE: &str = "recipe";
const HTTP_SCHEME_PREFIX: &str = "http://";
const HTTPS_SCHEME_PREFIX: &str = "https://";

fn f32_diff(val: f32, base: f32) -> Option<f32> {
    (val.to_bits() != base.to_bits()).then_some(val)
}

fn vec_f32_diff(val: &[f32], base: &[f32]) -> Option<Vec<f32>> {
    let same = val.len() == base.len()
        && val
            .iter()
            .zip(base.iter())
            .all(|(a, b)| a.to_bits() == b.to_bits());
    (!same).then(|| val.to_vec())
}

fn eq_diff<T: PartialEq + Clone>(val: &T, base: &T) -> Option<T> {
    (val != base).then(|| val.clone())
}

macro_rules! define_sparse_recipe_delta {
    (
        f32_fields: [ $( $ff:ident ),* $(,)? ],
        eq_fields: [ $( $ef:ident : $et:ty ),* $(,)? ],
        mode_fields: [ $( $mf:ident : $mt:ty ),* $(,)? ],
        overlay_fields: [ $( $of:ident ),* $(,)? ]
    ) => {
        /// Strongly-typed sparse delta over a stock's baseline [`FilmRecipe`].
        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        pub struct SparseRecipeDelta {
            /// Target canonical stock identifier (`None` for custom/unset stock baselines).
            #[serde(default, deserialize_with = "super::modes::deserialize_opt_film_stock")]
            pub film_stock: Option<FilmStockId>,
            /// Optional custom 4×4 color matrix when modified from the stock baseline.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub color_matrix: Option<Vec<f32>>,
            /// Optional description / recipe note (`description` or legacy `explanation`).
            #[serde(default, alias = "explanation", skip_serializing_if = "Option::is_none")]
            pub description: Option<String>,
            $(
                #[serde(default, skip_serializing_if = "Option::is_none")]
                pub $ff: Option<f32>,
            )*
            $(
                #[serde(default, skip_serializing_if = "Option::is_none")]
                pub $ef: Option<$et>,
            )*
            $(
                #[serde(
                    default,
                    skip_serializing_if = "Option::is_none",
                    deserialize_with = "super::modes::deserialize_opt_recipe_mode"
                )]
                pub $mf: Option<$mt>,
            )*
            $(
                #[serde(default, skip_serializing_if = "Option::is_none")]
                pub $of: Option<bool>,
            )*
        }

        impl SparseRecipeDelta {
            /// Builds the minimal 0-ULP delta needed to reconstruct `recipe` from its stock base.
            #[must_use]
            pub fn from_recipe(recipe: &FilmRecipe) -> Self {
                // Exhaustive destructure guarantees any new FilmRecipe field triggers a compile error here.
                let FilmRecipe {
                    film_stock,
                    ref color_matrix,
                    ref description,
                    ref overlays,
                    $( $ff, )*
                    $( ref $ef, )*
                    $( $mf, )*
                } = *recipe;
                let base = film_stock
                    .map_or_else(FilmRecipe::default, |id| preset_for_stock(id).recipe);
                Self {
                    film_stock,
                    color_matrix: vec_f32_diff(color_matrix, &base.color_matrix),
                    description: eq_diff(description, &base.description),
                    $( $ff: f32_diff($ff, base.$ff), )*
                    $( $ef: eq_diff($ef, &base.$ef), )*
                    $( $mf: eq_diff(&$mf, &base.$mf), )*
                    $( $of: eq_diff(&overlays.$of, &base.overlays.$of), )*
                }
            }

            /// Reconstructs the full [`FilmRecipe`] by overlaying all present fields onto the
            /// JSON's `film_stock` (or `fallback_stock` when omitted).
            #[must_use]
            pub fn into_recipe_with_fallback_stock(
                mut self,
                fallback_stock: Option<FilmStockId>,
            ) -> FilmRecipe {
                if self.film_stock.is_none() {
                    self.film_stock = fallback_stock;
                }
                self.into_recipe()
            }

            /// Reconstructs the full [`FilmRecipe`] by overlaying all present fields onto the stock base.
            #[must_use]
            pub fn into_recipe(self) -> FilmRecipe {
                let mut out = self
                    .film_stock
                    .map_or_else(FilmRecipe::default, |id| preset_for_stock(id).recipe);
                out.film_stock = self.film_stock;
                if let Some(m) = self.color_matrix {
                    out.color_matrix = m;
                }
                if let Some(d) = self.description {
                    out.description = d;
                }
                $(
                    if let Some(v) = self.$ff {
                        out.$ff = v;
                    }
                )*
                $(
                    if let Some(v) = self.$ef {
                        out.$ef = v;
                    }
                )*
                $(
                    if let Some(v) = self.$mf {
                        out.$mf = v;
                    }
                )*
                $(
                    if let Some(v) = self.$of {
                        out.overlays.$of = v;
                    }
                )*
                out
            }
        }
    };
}

define_sparse_recipe_delta! {
    f32_fields: [
        temperature, tint, shadow_lift, highlight_rolloff, saturation, contrast,
        clarity, sharpening, denoise_chroma, denoise_luma, face_priority_weight,
        vignette_amount, vignette_midpoint, vignette_feather, hdr_intensity, curves_midpoint,
        light_leak_intensity,
        halation_amount, grain_amount, grain_roughness, grain_color_correlation,
        chromatic_aberration_amount, lens_distortion_amount, exposure_compensation,
        peaking_sensitivity, curves_toe_r, curves_toe_g, curves_toe_b,
        curves_shoulder_r, curves_shoulder_g, curves_shoulder_b,
        hsl_sat_reds, hsl_sat_oranges, hsl_sat_yellows, hsl_sat_greens,
        hsl_sat_cyans, hsl_sat_blues, hsl_sat_purples, hsl_sat_magentas,
        hsl_lum_reds, hsl_lum_oranges, hsl_lum_yellows, hsl_lum_greens,
        hsl_lum_cyans, hsl_lum_blues, hsl_lum_purples, hsl_lum_magentas,
        split_shadow_hue, split_shadow_saturation, split_highlight_hue,
        split_highlight_saturation, split_balance, time, black_level,
        dpc_threshold, gic_threshold, lens_shading_r, lens_shading_g,
        lens_shading_b, local_tonemap_strength, flare_anamorphic_streak,
        flare_ghost_intensity, spectral_dispersion_amount, lens_distortion_k2,
        toner_intensity, toner_balance, hd_gamma, hd_toe, hd_shoulder,
        solarization_intensity, solarization_threshold, bleach_bypass_intensity,
        infrared_intensity, hsl_hue_red, hsl_hue_orange, hsl_hue_yellow,
        hsl_hue_green, hsl_hue_aqua, hsl_hue_blue, hsl_hue_purple,
        hsl_hue_magenta, capture_sharpening, dir_coupler_strength,
        horizon_roll_deg, keystone_pitch, keystone_yaw,
        default_exposure_ev, awb_shift_kelvin, awb_shift_tint,
        defringe_amount, moire_suppression, diffusion_amount, dehaze_amount,
        hdr_headroom, stock_intensity, optical_mist_strength, optical_mist_scale,
        optical_mist_warmth,
    ],
    eq_fields: [
        smart_awb: bool,
        smart_exposure: bool,
        iso: u32,
        exposure_time_ns: u64,
        name: String,
        author: String,
        mono_contrast_filter: MonoContrastFilter,
        negative_scan_inversion: bool,
        lens_correction: LensCorrectionMode,
        color_balance_three_way: ColorBalanceThreeWay,
        color_slices: Vec<TargetedColorSlice>,
        spot_heals: Vec<SpotHealStroke>,
        local_layers: Vec<LocalAdjustmentLayer>,
        optical_mist_profile: OpticalMistProfile,
        spectral_glass_filter: SpectralGlassFilter,
        spectral_custom_filter: Option<SpectralCustomFilter>,
        negative_scan_config: Option<NegativeScanConfig>,
        dir_coupler_mode: DirCouplerMode,
        spectral_emulsion_mode: SpectralEmulsionMode,
        spectral_enlarger_config: Option<SpectralEnlargerConfig>,
        halation_bounces: u32,
        halation_energy_conserving: HalationResponseMode,
        halation_highlight_boost: f32,
        color_curves: Option<ColorCurvesConfig>,
        gamut_warning_space: GamutWarningSpace,
        channel_isolation_mode: ChannelIsolationMode,
        dehaze_mode: DehazeMode,
        graduated_nd: Option<GraduatedNdRecipe>,
        local_contrast_mode: LocalContrastMode,
        local_laplacian_config: Option<LocalLaplacianConfig>,
        highlight_reconstruct: HighlightReconstructConfig,
    ],
    mode_fields: [
        is_raw: RecipeInputDomain,
        peaking_color: FocusPeakingColor,
        log_mode: SensorLogMode,
        tonemap_mode: TonemapMode,
        color_space: OutputColorSpace,
        flare_streak_tint: AnamorphicCoating,
        aperture_blades: ApertureBladeCount,
        desqueeze_ratio: AnamorphicDesqueeze,
        framing_mask: FramingAspectRatio,
        framing_mask_mode: FramingMaskOpacity,
        darkroom_toner: DarkroomToner,
        cross_process_mode: CrossProcessMode,
        solarization_mode: SolarizationMode,
        bleach_bypass_mode: BleachBypassMode,
        infrared_mode: InfraredMode,
        film_format_gauge: FilmFormatGauge,
    ],
    overlay_fields: [
        zebra_stripes_enabled,
        false_color_enabled,
        waveform_enabled,
    ]
}

/// Percent-encodes an arbitrary UTF-8 string per RFC 3986 unreserved characters.
#[must_use]
pub fn percent_encode_rfc3986(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push('%');
            out.push(char::from(HEX_DIGITS[usize::from(b >> 4)]));
            out.push(char::from(HEX_DIGITS[usize::from(b & 0x0F)]));
        }
    }
    out
}

/// Serializes `recipe` to compact 0-ULP sparse-delta JSON suitable for short URLs and QR codes.
///
/// # Errors
///
/// Returns a [`serde_json::Error`] if serialization fails.
pub fn to_sparse_link_json(recipe: &FilmRecipe) -> Result<String, serde_json::Error> {
    serde_json::to_string(&SparseRecipeDelta::from_recipe(recipe))
}

/// Builds a clickable `http(s)://<origin><path>?recipe=<encoded>` share URL from `base_url`.
///
/// # Errors
///
/// Returns an error string if `base_url` is not an `http://` or `https://` URL or JSON encoding fails.
pub fn build_web_share_url(base_url: &str, recipe: &FilmRecipe) -> Result<String, String> {
    let trimmed = base_url.trim();
    if !trimmed.starts_with(HTTP_SCHEME_PREFIX) && !trimmed.starts_with(HTTPS_SCHEME_PREFIX) {
        return Err("Web share base_url must start with http:// or https://".to_string());
    }
    let without_fragment = trimmed.split('#').next().unwrap_or(trimmed);
    let clean_base = without_fragment
        .split('?')
        .next()
        .unwrap_or(without_fragment);
    let sparse_json = to_sparse_link_json(recipe).map_err(|e| e.to_string())?;
    let encoded = percent_encode_rfc3986(&sparse_json);
    Ok(format!("{clean_base}?{QUERY_KEY_RECIPE}={encoded}"))
}

/// Extracts the query string (`key=val&...`) from either a `filmic://recipe?...` deep link or an
/// `http(s)://...?recipe=...` / `http(s)://...?json=...` web share URL, including inside multi-line
/// messages or single-line text fields where newlines were stripped before the URL.
#[must_use]
pub fn extract_recipe_link_query<'a>(text: &'a str, scheme_prefix: &str) -> Option<&'a str> {
    let trimmed = text.trim();
    if let Some(pos) = trimmed.find(scheme_prefix) {
        let after = &trimmed[pos + scheme_prefix.len()..];
        let end = after
            .find([' ', '\t', '\r', '\n', '#'])
            .unwrap_or(after.len());
        return Some(&after[..end]);
    }
    for prefix in [HTTPS_SCHEME_PREFIX, HTTP_SCHEME_PREFIX] {
        for (pos, _) in trimmed.match_indices(prefix) {
            let url_tail = &trimmed[pos..];
            let end = url_tail
                .find([' ', '\t', '\r', '\n', '#'])
                .unwrap_or(url_tail.len());
            let candidate = url_tail[..end].trim_end_matches([')', ']', '>', '"', '\'']);
            if let Some((_, query)) = candidate.split_once('?')
                && (query.contains("recipe=") || query.contains("json="))
            {
                return Some(query);
            }
        }
    }
    None
}
