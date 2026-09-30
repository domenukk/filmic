use std::sync::{Mutex, MutexGuard, OnceLock};

use serde::{Deserialize, Serialize};

use crate::constants::{
    MONO_FILTER_GREEN_WEIGHTS, MONO_FILTER_NONE_WEIGHTS, MONO_FILTER_ORANGE_WEIGHTS,
    MONO_FILTER_RED_WEIGHTS, MONO_FILTER_YELLOW_WEIGHTS,
};

/// Number of elements in the 4×4 [`FilmRecipe::color_matrix`] (row-major).
pub const COLOR_MATRIX_LEN: usize = 16;

/// The 4×4 identity color matrix (row-major), used when no color correction is applied.
pub const IDENTITY_COLOR_MATRIX: [f32; COLOR_MATRIX_LEN] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Colored optical contrast filter applied in linear light before monochrome conversion (`S9`).
///
/// Models classical Kodak Wratten glass filters (`#8 Yellow`, `#21 Orange`, `#25 Red`, `#11 Green`)
/// whose spectral RGB channel weights are normalized to sum to `1.0` so neutral gray tones
/// maintain identical luminance across all filters.
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Enum))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MonoContrastFilter {
    /// Unfiltered panchromatic Rec.709 spectral response (`[0.2126, 0.7152, 0.0722]`).
    #[default]
    None = 0,
    /// Wratten `#8` Yellow filter (`[0.34, 0.58, 0.08]`): gentle sky darkening and natural cloud separation.
    Yellow = 1,
    /// Wratten `#21` Orange filter (`[0.48, 0.47, 0.05]`): smooths skin blemishes and deepens blue skies.
    Orange = 2,
    /// Wratten `#25` Red filter (`[0.72, 0.26, 0.02]`): turns blue skies nearly black and makes clouds pop.
    Red = 3,
    /// Wratten `#11` Green filter (`[0.16, 0.76, 0.08]`): lightens foliage and separates greens.
    Green = 4,
}

impl MonoContrastFilter {
    /// Returns all canonical [`MonoContrastFilter`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::None,
            Self::Yellow,
            Self::Orange,
            Self::Red,
            Self::Green,
        ]
    }

    /// Integer code (`0..=4`) passed in GPU shader push constants.
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            Self::None => 0,
            Self::Yellow => 1,
            Self::Orange => 2,
            Self::Red => 3,
            Self::Green => 4,
        }
    }

    /// Reconstructs a [`MonoContrastFilter`] from its shader push-constant integer code (`0..=4`).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Yellow,
            2 => Self::Orange,
            3 => Self::Red,
            4 => Self::Green,
            _ => Self::None,
        }
    }

    /// Human-readable Wratten filter label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Yellow => "Yellow (#8)",
            Self::Orange => "Orange (#21)",
            Self::Red => "Red (#25)",
            Self::Green => "Green (#11)",
        }
    }

    /// Normalized linear-light RGB channel weights (`w_r + w_g + w_b == 1.0`).
    #[must_use]
    pub const fn luma_weights(self) -> [f32; 3] {
        match self {
            Self::None => MONO_FILTER_NONE_WEIGHTS,
            Self::Yellow => MONO_FILTER_YELLOW_WEIGHTS,
            Self::Orange => MONO_FILTER_ORANGE_WEIGHTS,
            Self::Red => MONO_FILTER_RED_WEIGHTS,
            Self::Green => MONO_FILTER_GREEN_WEIGHTS,
        }
    }

    /// Alias for [`Self::luma_weights`] returning normalized linear-light RGB channel weights.
    #[must_use]
    pub const fn channel_weights(self) -> [f32; 3] {
        self.luma_weights()
    }
}

/// Complete set of user-adjustable parameters for the filmic image processing pipeline.
///
/// Each field maps 1:1 to a UI control and is serialized as flat JSON for `UniFFI` bindings.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Record))]
// NOLINT: Recipe fields map directly to flat UniFFI/FRB/JSON UI toggles.
#[expect(
    clippy::struct_excessive_bools,
    reason = "Flat UniFFI/FRB/JSON serialization contract maps 1:1 to camera UI toggles"
)]
pub struct FilmRecipe {
    // NOTE: This struct intentionally has many boolean fields because each one
    // maps to an independent user-facing toggle in the camera recipe UI.
    // Combining them into a sub-struct would break the flat JSON serialization
    // contract and the UniFFI foreign-language bindings.
    //
    // IMPORTANT: The `#[cfg_attr(not(target_arch = "wasm32"), uniffi(default = ...))]` values below are the single
    // source of truth for the foreign-language (Kotlin) constructor defaults and
    // MUST stay in sync with the `Default` impl further down. The Kotlin
    // `RecipeDefaultsTest` asserts a no-arg `FilmRecipe()` matches these values.
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = true))]
    pub smart_awb: bool,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 5500.0))]
    pub temperature: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub tint: f32,

    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = true))]
    pub smart_exposure: bool,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub shadow_lift: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub highlight_rolloff: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 1.0))]
    pub saturation: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 1.0))]
    pub contrast: f32,

    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub clarity: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub sharpening: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub denoise_chroma: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub denoise_luma: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 1.0))]
    pub face_priority_weight: f32,

    // Advanced Rendering Filters
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub vignette_amount: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hdr_intensity: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.5))]
    pub curves_midpoint: f32,
    // Artistic Lens Defects
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub light_leak_intensity: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub halation_amount: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub grain_amount: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 1.0))]
    pub grain_roughness: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 1.0))]
    pub grain_color_correlation: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub chromatic_aberration_amount: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub lens_distortion_amount: f32,

    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 400))]
    pub iso: u32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 16_666_666))]
    pub exposure_time_ns: u64,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub exposure_compensation: f32,

    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = "Standard"))]
    pub film_stock: String,
    /// Row-major 4×4 color-correction matrix. An empty vector is treated as the
    /// [`IDENTITY_COLOR_MATRIX`]; see [`FilmRecipe::color_matrix_array`].
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = []))]
    pub color_matrix: Vec<f32>,

    // Metadata
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = "Default Pro"))]
    pub name: String,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = "Camera Zero"))]
    pub author: String,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = ""))]
    pub description: String,

    // Monitoring Aids
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub peaking_sensitivity: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0))]
    pub peaking_color: i32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = false))]
    pub zebra_stripes_enabled: bool,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = false))]
    pub false_color_enabled: bool,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = false))]
    pub waveform_enabled: bool,

    // Per-channel tone curves
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub curves_toe_r: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub curves_toe_g: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub curves_toe_b: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub curves_shoulder_r: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub curves_shoulder_g: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub curves_shoulder_b: f32,

    // HSL selective color — saturation adjustments
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_sat_reds: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_sat_oranges: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_sat_yellows: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_sat_greens: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_sat_cyans: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_sat_blues: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_sat_purples: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_sat_magentas: f32,

    // HSL selective color — luminance adjustments
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_lum_reds: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_lum_oranges: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_lum_yellows: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_lum_greens: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_lum_cyans: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_lum_blues: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_lum_purples: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub hsl_lum_magentas: f32,

    // Split toning
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub split_shadow_hue: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub split_shadow_saturation: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub split_highlight_hue: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub split_highlight_saturation: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub split_balance: f32,

    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub time: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0))]
    pub log_mode: i32, // 0=Off, 1=Encode (Strategy B), 2=Decode (Strategy C)
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0))]
    pub tonemap_mode: i32, // 0=AgX, 1=ACES, 2=Reinhard
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub black_level: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 1))]
    pub is_raw: i32, // 0=False, 1=True
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = "sRGB"))]
    pub color_space: String,

    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.1))]
    pub dpc_threshold: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.1))]
    pub gic_threshold: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub lens_shading_r: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub lens_shading_g: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub lens_shading_b: f32,
    #[cfg_attr(not(target_arch = "wasm32"), uniffi(default = 0.0))]
    pub local_tonemap_strength: f32,
    #[serde(default)]
    pub mono_contrast_filter: MonoContrastFilter,
}

impl Default for FilmRecipe {
    fn default() -> Self {
        Self {
            smart_awb: true,
            temperature: 5500.0,
            tint: 0.0,
            smart_exposure: true,
            shadow_lift: 0.0,
            highlight_rolloff: 0.0,
            saturation: 1.0,
            contrast: 1.0,
            clarity: 0.0,
            sharpening: 0.0,
            denoise_chroma: 0.0,
            denoise_luma: 0.0,
            face_priority_weight: 1.0,
            vignette_amount: 0.0,
            hdr_intensity: 0.0,
            curves_midpoint: 0.5,
            light_leak_intensity: 0.0,
            halation_amount: 0.0,
            grain_amount: 0.0,
            grain_roughness: 1.0,
            grain_color_correlation: 1.0,
            chromatic_aberration_amount: 0.0,
            lens_distortion_amount: 0.0,
            iso: 400,
            exposure_time_ns: 16_666_666,
            exposure_compensation: 0.0,
            film_stock: "Standard".to_string(),
            color_matrix: IDENTITY_COLOR_MATRIX.to_vec(),
            name: "Default Pro".to_string(),
            author: "Camera Zero".to_string(),
            description: String::new(),
            peaking_sensitivity: 0.0,
            peaking_color: 0,
            zebra_stripes_enabled: false,
            false_color_enabled: false,
            waveform_enabled: false,
            curves_toe_r: 0.0,
            curves_toe_g: 0.0,
            curves_toe_b: 0.0,
            curves_shoulder_r: 0.0,
            curves_shoulder_g: 0.0,
            curves_shoulder_b: 0.0,
            hsl_sat_reds: 0.0,
            hsl_sat_oranges: 0.0,
            hsl_sat_yellows: 0.0,
            hsl_sat_greens: 0.0,
            hsl_sat_cyans: 0.0,
            hsl_sat_blues: 0.0,
            hsl_sat_purples: 0.0,
            hsl_sat_magentas: 0.0,
            hsl_lum_reds: 0.0,
            hsl_lum_oranges: 0.0,
            hsl_lum_yellows: 0.0,
            hsl_lum_greens: 0.0,
            hsl_lum_cyans: 0.0,
            hsl_lum_blues: 0.0,
            hsl_lum_purples: 0.0,
            hsl_lum_magentas: 0.0,
            split_shadow_hue: 0.0,
            split_shadow_saturation: 0.0,
            split_highlight_hue: 0.0,
            split_highlight_saturation: 0.0,
            split_balance: 0.0,
            time: 0.0,
            log_mode: 0,
            tonemap_mode: 0, // AgX
            black_level: 0.0,
            is_raw: 1,
            color_space: "sRGB".to_string(),
            dpc_threshold: 0.1,
            gic_threshold: 0.1,
            lens_shading_r: 0.0,
            lens_shading_g: 0.0,
            lens_shading_b: 0.0,
            local_tonemap_strength: 0.0,
            mono_contrast_filter: MonoContrastFilter::None,
        }
    }
}

/// Canonical file extension for saved/exported Filmic recipes (`.filmic`).
pub const FILMIC_FILE_EXTENSION: &str = ".filmic";

/// Canonical format identifier embedded in `.filmic` recipe documents.
pub const FILMIC_FORMAT_VERSION: &str = "filmic-recipe-v1";

/// Canonical `.filmic` document header + flattened [`FilmRecipe`] payload.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct FilmicRecipeDocument {
    /// Schema identifier (`"filmic-recipe-v1"`).
    pub format: String,
    /// Canonical file extension (`".filmic"`).
    pub file_extension: String,
    /// Complete [`FilmRecipe`] parameters.
    #[serde(flatten)]
    pub recipe: FilmRecipe,
}

#[derive(Deserialize)]
struct FilmicRecipeEnvelope {
    recipe: FilmRecipe,
}

impl FilmRecipe {
    /// Returns the [`color_matrix`](Self::color_matrix) as a fixed-size
    /// row-major 4×4 array for the GPU boundary.
    ///
    /// The FFI-facing field is a [`Vec<f32>`] (`UniFFI` has no fixed-array type).
    /// A vector whose length is not exactly [`COLOR_MATRIX_LEN`] is rejected in
    /// favor of the [`IDENTITY_COLOR_MATRIX`], guaranteeing a valid matrix is
    /// always handed to the shader uniforms.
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

    /// Converts a recipe name into a canonical `<slug>.filmic` filename.
    #[must_use]
    pub fn slugify_filename(name: &str) -> String {
        let mut slug = String::with_capacity(name.len());
        let mut prev_dash = false;
        for ch in name.chars() {
            if ch.is_ascii_alphanumeric() {
                slug.push(ch.to_ascii_lowercase());
                prev_dash = false;
            } else if !prev_dash && !slug.is_empty() {
                slug.push('-');
                prev_dash = true;
            }
        }
        while slug.ends_with('-') {
            slug.pop();
        }
        if slug.is_empty() {
            slug.push_str("custom-recipe");
        }
        format!("{slug}{FILMIC_FILE_EXTENSION}")
    }

    /// Returns a clean `<slug>.filmic` filename derived from [`Self::name`].
    #[must_use]
    pub fn filmic_filename(&self) -> String {
        Self::slugify_filename(&self.name)
    }

    /// Ensures a file path or filename ends with the canonical `.filmic` extension.
    #[must_use]
    pub fn ensure_filmic_extension(path: &str) -> String {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return format!("recipe{FILMIC_FILE_EXTENSION}");
        }
        if trimmed
            .rsplit('.')
            .next()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("filmic"))
        {
            return trimmed.to_string();
        }
        let base = trimmed.strip_suffix(".json").unwrap_or(trimmed);
        format!("{base}{FILMIC_FILE_EXTENSION}")
    }

    /// Sanitizes all numeric fields to valid physical pipeline ranges and guarantees
    /// the color matrix has exactly 16 elements.
    pub fn sanitize(&mut self) {
        self.temperature = self.temperature.clamp(2000.0, 12000.0);
        self.tint = self.tint.clamp(-100.0, 100.0);
        self.shadow_lift = self.shadow_lift.clamp(-1.0, 1.0);
        self.highlight_rolloff = self.highlight_rolloff.clamp(0.0, 1.0);
        self.saturation = self.saturation.clamp(0.0, 2.5);
        self.contrast = self.contrast.clamp(0.2, 2.5);
        self.clarity = self.clarity.clamp(-1.0, 1.0);
        self.sharpening = self.sharpening.clamp(0.0, 2.0);
        self.denoise_chroma = self.denoise_chroma.clamp(0.0, 1.0);
        self.denoise_luma = self.denoise_luma.clamp(0.0, 1.0);
        self.face_priority_weight = self.face_priority_weight.clamp(0.0, 1.0);
        self.vignette_amount = self.vignette_amount.clamp(0.0, 1.0);
        self.hdr_intensity = self.hdr_intensity.clamp(0.0, 1.0);
        self.curves_midpoint = self.curves_midpoint.clamp(0.1, 0.9);
        self.light_leak_intensity = self.light_leak_intensity.clamp(0.0, 1.0);
        self.halation_amount = self.halation_amount.clamp(0.0, 1.0);
        self.grain_amount = self.grain_amount.clamp(0.0, 1.0);
        self.grain_roughness = self.grain_roughness.clamp(0.0, 2.0);
        self.grain_color_correlation = self.grain_color_correlation.clamp(0.0, 1.0);
        self.chromatic_aberration_amount = self.chromatic_aberration_amount.clamp(0.0, 0.2);
        self.lens_distortion_amount = self.lens_distortion_amount.clamp(-0.5, 0.5);
        self.iso = self.iso.clamp(25, 25600);
        self.exposure_compensation = self.exposure_compensation.clamp(-4.0, 4.0);
        self.peaking_sensitivity = self.peaking_sensitivity.clamp(0.0, 1.0);
        self.peaking_color = self.peaking_color.clamp(0, 3);
        self.curves_toe_r = self.curves_toe_r.clamp(-1.0, 1.0);
        self.curves_toe_g = self.curves_toe_g.clamp(-1.0, 1.0);
        self.curves_toe_b = self.curves_toe_b.clamp(-1.0, 1.0);
        self.curves_shoulder_r = self.curves_shoulder_r.clamp(-1.0, 1.0);
        self.curves_shoulder_g = self.curves_shoulder_g.clamp(-1.0, 1.0);
        self.curves_shoulder_b = self.curves_shoulder_b.clamp(-1.0, 1.0);
        self.split_shadow_hue = self.split_shadow_hue.rem_euclid(360.0);
        self.split_shadow_saturation = self.split_shadow_saturation.clamp(0.0, 1.0);
        self.split_highlight_hue = self.split_highlight_hue.rem_euclid(360.0);
        self.split_highlight_saturation = self.split_highlight_saturation.clamp(0.0, 1.0);
        self.split_balance = self.split_balance.clamp(-1.0, 1.0);
        self.log_mode = self.log_mode.clamp(0, 2);
        self.tonemap_mode = self.tonemap_mode.clamp(0, 2);
        self.black_level = self.black_level.clamp(0.0, 0.25);
        self.dpc_threshold = self.dpc_threshold.clamp(0.0, 1.0);
        self.gic_threshold = self.gic_threshold.clamp(0.0, 1.0);
        self.lens_shading_r = self.lens_shading_r.clamp(0.0, 1.0);
        self.lens_shading_g = self.lens_shading_g.clamp(0.0, 1.0);
        self.lens_shading_b = self.lens_shading_b.clamp(0.0, 1.0);
        self.local_tonemap_strength = self.local_tonemap_strength.clamp(0.0, 1.0);
        if self.color_matrix.len() != COLOR_MATRIX_LEN {
            self.color_matrix = IDENTITY_COLOR_MATRIX.to_vec();
        }
    }

    /// Validates whether all parameters are within nominal physical ranges,
    /// returning a list of any warnings or out-of-bound parameters.
    #[must_use]
    pub fn validate_parameters(&self) -> Vec<String> {
        let mut warnings = Vec::new();
        if !(2000.0..=12000.0).contains(&self.temperature) {
            warnings.push(format!(
                "Temperature {:.0}K outside [2000, 12000]K",
                self.temperature
            ));
        }
        if !(-100.0..=100.0).contains(&self.tint) {
            warnings.push(format!("Tint {:.1} outside [-100, 100]", self.tint));
        }
        if !(0.0..=2.5).contains(&self.saturation) {
            warnings.push(format!(
                "Saturation {:.2} outside [0.0, 2.5]",
                self.saturation
            ));
        }
        if !(0.2..=2.5).contains(&self.contrast) {
            warnings.push(format!("Contrast {:.2} outside [0.2, 2.5]", self.contrast));
        }
        if !(25..=25600).contains(&self.iso) {
            warnings.push(format!("ISO {} outside [25, 25600]", self.iso));
        }
        if self.color_matrix.len() != COLOR_MATRIX_LEN {
            warnings.push(format!(
                "Color matrix length {} != {COLOR_MATRIX_LEN}",
                self.color_matrix.len()
            ));
        }
        warnings
    }

    /// Returns a structured multi-line human-readable summary of the recipe parameters.
    #[must_use]
    pub fn parameter_summary(&self) -> String {
        let author_str = if self.author.is_empty() {
            "Unknown"
        } else {
            &self.author
        };
        let desc_str = if self.description.is_empty() {
            "None"
        } else {
            &self.description
        };
        format!(
            "Recipe: {}\n\
             Author: {author_str}\n\
             Stock: {}\n\
             Description: {desc_str}\n\
             ─ White Balance & Exposure ─\n\
               Temperature: {:.0}K | Tint: {:.1} | Smart AWB: {}\n\
               ISO: {} | Exposure Time: {}ns | Exp Comp: {:.2} EV | Smart AE: {}\n\
             ─ Tone & Contrast ─\n\
               Contrast: {:.2}× | Midpoint Pivot: {:.2} | Shadows: {:.2} | Highlights: {:.2}\n\
               Curves RGB Toe: [{:.2}, {:.2}, {:.2}] | Shoulder: [{:.2}, {:.2}, {:.2}]\n\
               Tonemap Mode: {} | Local Tonemap: {:.0}%\n\
             ─ Color & Split Toning ─\n\
               Saturation: {:.2}× | Mono Filter: {} | Color Space: {} | Log Mode: {}\n\
               Split Shadows: {:.0}° (Sat: {:.0}%) | Split Highlights: {:.0}° (Sat: {:.0}%) | Balance: {:.2}\n\
             ─ Grain, Halation & Optics ─\n\
               Grain: {:.0}% (Roughness: {:.2}, Correlation: {:.0}%)\n\
               Halation: {:.0}% | Light Leak: {:.0}% | Vignette: {:.0}%\n\
               Aberration: {:.3} | Distortion: {:.2} | Clarity: {:.2} | Sharpening: {:.2}\n\
             ─ Sensor Calibration ─\n\
               Black Level: {:.3} | Hot Pixel DPC: {:.2} | Green Balance: {:.2}\n\
               Lens Shading: [{:.2}, {:.2}, {:.2}]",
            self.name,
            self.film_stock,
            self.temperature,
            self.tint,
            self.smart_awb,
            self.iso,
            self.exposure_time_ns,
            self.exposure_compensation,
            self.smart_exposure,
            self.contrast,
            self.curves_midpoint,
            self.shadow_lift,
            self.highlight_rolloff,
            self.curves_toe_r,
            self.curves_toe_g,
            self.curves_toe_b,
            self.curves_shoulder_r,
            self.curves_shoulder_g,
            self.curves_shoulder_b,
            self.tonemap_mode,
            self.local_tonemap_strength * 100.0,
            self.saturation,
            self.mono_contrast_filter.label(),
            self.color_space,
            self.log_mode,
            self.split_shadow_hue,
            self.split_shadow_saturation * 100.0,
            self.split_highlight_hue,
            self.split_highlight_saturation * 100.0,
            self.split_balance,
            self.grain_amount * 100.0,
            self.grain_roughness,
            self.grain_color_correlation * 100.0,
            self.halation_amount * 100.0,
            self.light_leak_intensity * 100.0,
            self.vignette_amount * 100.0,
            self.chromatic_aberration_amount,
            self.lens_distortion_amount,
            self.clarity,
            self.sharpening,
            self.black_level,
            self.dpc_threshold,
            self.gic_threshold,
            self.lens_shading_r,
            self.lens_shading_g,
            self.lens_shading_b
        )
    }

    /// Serializes this recipe to a pretty-printed `.filmic` JSON document.
    ///
    /// # Errors
    ///
    /// Returns a [`serde_json::Error`] if serialization fails.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        let doc = FilmicRecipeDocument {
            format: FILMIC_FORMAT_VERSION.to_string(),
            file_extension: FILMIC_FILE_EXTENSION.to_string(),
            recipe: self.clone(),
        };
        serde_json::to_string_pretty(&doc)
    }

    /// Deserializes a recipe from a `.filmic` or JSON string (supporting both flattened
    /// `.filmic` documents and nested `{"recipe": ...}` envelopes).
    ///
    /// # Errors
    ///
    /// Returns a [`serde_json::Error`] if the input is invalid or missing required fields.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        match serde_json::from_str::<Self>(json) {
            Ok(recipe) => Ok(recipe),
            Err(primary_err) => serde_json::from_str::<FilmicRecipeEnvelope>(json)
                .map(|env| env.recipe)
                .map_err(|_| primary_err),
        }
    }

    /// Writes the recipe as a `.filmic` file at `path` (automatically enforcing `.filmic` extension).
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`](std::io::Error) if serialization or file I/O fails.
    pub fn save_to_file(&self, path: &str) -> std::io::Result<()> {
        let target_path = Self::ensure_filmic_extension(path);
        if let Some(parent) = std::path::Path::new(&target_path).parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let json = self
            .to_json()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(&target_path, json)
    }

    /// Reads and deserializes a recipe from a `.filmic` (or legacy `.json`) file at `path`.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`](std::io::Error) if the file cannot be read or contains invalid JSON.
    pub fn load_from_file(path: &str) -> std::io::Result<Self> {
        let content = if let Ok(text) = std::fs::read_to_string(path) {
            text
        } else {
            let with_ext = Self::ensure_filmic_extension(path);
            std::fs::read_to_string(with_ext)?
        };
        Self::from_json(&content)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
}

/// Clamps all numeric fields of a [`FilmRecipe`] to valid physical pipeline ranges
/// and ensures the color matrix has exactly 16 elements.
#[must_use]
pub fn sanitize_recipe(mut recipe: FilmRecipe) -> FilmRecipe {
    recipe.sanitize();
    recipe
}

static ACTIVE_RECIPE: OnceLock<Mutex<FilmRecipe>> = OnceLock::new();

/// Returns a lock guard to the global active recipe, initializing it with defaults on first access.
///
/// If the mutex is poisoned (a thread panicked while holding it), the lock is recovered and a
/// warning is logged.
#[must_use = "dropping the guard immediately releases the lock"]
pub fn get_active_recipe() -> MutexGuard<'static, FilmRecipe> {
    ACTIVE_RECIPE
        .get_or_init(|| Mutex::new(FilmRecipe::default()))
        .lock()
        .unwrap_or_else(|poisoned| {
            log::warn!("Active recipe mutex was poisoned, recovering");
            poisoned.into_inner()
        })
}

/// Replaces the global active recipe with `recipe`.
///
/// This is the type-safe production entry point used by the camera pipeline to
/// push a user-edited recipe to the rendering engine: the live preview reads the
/// active recipe every frame, so the new values take effect immediately.
#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
pub fn set_film_recipe(recipe: FilmRecipe) {
    *get_active_recipe() = recipe;
}

/// Sets the `film_stock` name on the global active recipe.
#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
pub fn set_film_stock(name: String) {
    get_active_recipe().film_stock = name;
}

/// Returns the `film_stock` name of the global active recipe.
#[must_use]
#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
pub fn get_active_film_stock() -> String {
    get_active_recipe().film_stock.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asserts two recipes are identical (including exact f32 bit patterns).
    ///
    /// Exact equality is correct here because tests compare values that roundtrip
    /// through JSON serialization without any floating-point arithmetic.
    fn assert_recipes_equal(a: &FilmRecipe, b: &FilmRecipe) {
        assert_eq!(a, b, "recipes are not equal");
    }

    #[test]
    fn test_recipe_default_json_roundtrip() {
        let original = FilmRecipe::default();
        let json = original.to_json().expect("serialization must succeed");
        let restored = FilmRecipe::from_json(&json).expect("deserialization must succeed");
        assert_recipes_equal(&original, &restored);
    }

    #[test]
    fn test_recipe_custom_json_roundtrip() {
        let original = FilmRecipe {
            smart_awb: false,
            temperature: 6500.0,
            tint: -15.0,
            smart_exposure: false,
            shadow_lift: 0.25,
            highlight_rolloff: 0.3,
            saturation: 0.8,
            contrast: 1.2,
            clarity: 0.5,
            sharpening: 0.7,
            denoise_chroma: 0.3,
            denoise_luma: 0.4,
            face_priority_weight: 0.5,
            vignette_amount: 0.6,
            hdr_intensity: 0.2,
            curves_midpoint: 0.45,
            light_leak_intensity: 0.15,
            halation_amount: 0.1,
            grain_amount: 0.35,
            grain_roughness: 0.8,
            grain_color_correlation: 0.6,
            chromatic_aberration_amount: 0.02,
            lens_distortion_amount: 0.05,
            iso: 800,
            exposure_time_ns: 33_333_333,
            exposure_compensation: 1.5,
            film_stock: "Sunday Morning".to_string(),
            color_matrix: vec![
                1.2, -0.1, 0.0, 0.0, -0.05, 1.1, -0.05, 0.0, 0.0, -0.1, 1.15, 0.0, 0.0, 0.0, 0.0,
                1.0,
            ],
            name: "Warm Sunset".to_string(),
            author: "Test Author".to_string(),
            description: "A warm sunset look".to_string(),
            peaking_sensitivity: 0.5,
            peaking_color: 2,
            zebra_stripes_enabled: true,
            false_color_enabled: true,
            waveform_enabled: true,
            curves_toe_r: 0.1,
            curves_toe_g: 0.15,
            curves_toe_b: 0.2,
            curves_shoulder_r: -0.1,
            curves_shoulder_g: -0.05,
            curves_shoulder_b: 0.0,
            hsl_sat_reds: 0.2,
            hsl_sat_oranges: 0.1,
            hsl_sat_yellows: -0.1,
            hsl_sat_greens: -0.2,
            hsl_sat_cyans: 0.0,
            hsl_sat_blues: 0.15,
            hsl_sat_purples: -0.05,
            hsl_sat_magentas: 0.1,
            hsl_lum_reds: 0.05,
            hsl_lum_oranges: 0.1,
            hsl_lum_yellows: 0.0,
            hsl_lum_greens: -0.1,
            hsl_lum_cyans: 0.05,
            hsl_lum_blues: -0.05,
            hsl_lum_purples: 0.0,
            hsl_lum_magentas: 0.05,
            split_shadow_hue: 220.0,
            split_shadow_saturation: 0.3,
            split_highlight_hue: 40.0,
            split_highlight_saturation: 0.2,
            split_balance: 0.6,
            time: 1.5,
            log_mode: 1,
            tonemap_mode: 2,
            black_level: 0.05,
            is_raw: 0,
            color_space: "Display P3".to_string(),
            dpc_threshold: 0.2,
            gic_threshold: 0.15,
            lens_shading_r: 0.1,
            lens_shading_g: 0.05,
            lens_shading_b: 0.12,
            local_tonemap_strength: 0.3,
            mono_contrast_filter: MonoContrastFilter::Red,
        };

        let json = original.to_json().expect("serialization must succeed");
        let restored = FilmRecipe::from_json(&json).expect("deserialization must succeed");
        assert_recipes_equal(&original, &restored);
        assert!(
            restored
                .parameter_summary()
                .contains("Mono Filter: Red (#25)")
        );
    }

    #[test]
    fn test_mono_contrast_filter_variants_and_legacy_json_compatibility() {
        for (idx, &filter) in MonoContrastFilter::all().iter().enumerate() {
            let code = i32::try_from(idx).expect("index fits in i32");
            assert_eq!(filter.code(), code);
            assert_eq!(MonoContrastFilter::from_code(code), filter);
            assert!(!filter.label().is_empty());
            let weights = filter.luma_weights();
            assert!((weights[0] + weights[1] + weights[2] - 1.0).abs() <= 1e-4);
        }
        assert_eq!(MonoContrastFilter::from_code(-1), MonoContrastFilter::None);
        assert_eq!(MonoContrastFilter::from_code(99), MonoContrastFilter::None);

        // Verify legacy `.filmic` JSON without `mono_contrast_filter` deserializes to `None`.
        let mut val: serde_json::Value =
            serde_json::to_value(FilmRecipe::default()).expect("to_value must succeed");
        val.as_object_mut()
            .expect("recipe JSON is an object")
            .remove("mono_contrast_filter");
        let legacy_json = serde_json::to_string(&val).expect("to_string must succeed");
        let restored =
            FilmRecipe::from_json(&legacy_json).expect("legacy JSON without field must parse");
        assert_eq!(restored.mono_contrast_filter, MonoContrastFilter::None);
    }

    #[test]
    fn test_recipe_file_roundtrip() {
        let original = FilmRecipe {
            name: "File Roundtrip Test".to_string(),
            temperature: 7200.0,
            grain_amount: 0.42,
            log_mode: 2,
            mono_contrast_filter: MonoContrastFilter::Orange,
            ..Default::default()
        };

        assert_eq!(original.filmic_filename(), "file-roundtrip-test.filmic");
        assert_eq!(
            FilmRecipe::ensure_filmic_extension("my_look"),
            "my_look.filmic"
        );
        assert_eq!(
            FilmRecipe::ensure_filmic_extension("my_look.json"),
            "my_look.filmic"
        );
        assert_eq!(
            FilmRecipe::ensure_filmic_extension("my_look.filmic"),
            "my_look.filmic"
        );

        let dir = std::env::temp_dir();
        let path = dir.join("filmic_recipe_test.filmic");
        let path_str = path.to_str().expect("temp path must be valid UTF-8");

        original
            .save_to_file(path_str)
            .expect("save_to_file must succeed");
        let restored = FilmRecipe::load_from_file(path_str).expect("load_from_file must succeed");
        assert_recipes_equal(&original, &restored);

        // Clean up
        std::fs::remove_file(&path).expect("cleanup must succeed");
    }

    #[test]
    fn test_recipe_from_invalid_json() {
        let garbage = "this is not valid json {{{";
        let result = FilmRecipe::from_json(garbage);
        assert!(result.is_err(), "from_json must fail on invalid input");
    }
}
