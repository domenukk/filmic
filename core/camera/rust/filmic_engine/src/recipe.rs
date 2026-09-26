use std::sync::{Mutex, MutexGuard, OnceLock};

use serde::{Deserialize, Serialize};

/// Number of elements in the 4×4 [`FilmRecipe::color_matrix`] (row-major).
pub const COLOR_MATRIX_LEN: usize = 16;

/// The 4×4 identity color matrix (row-major), used when no color correction is applied.
pub const IDENTITY_COLOR_MATRIX: [f32; COLOR_MATRIX_LEN] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Complete set of user-adjustable parameters for the filmic image processing pipeline.
///
/// Each field maps 1:1 to a UI control and is serialized as flat JSON for `UniFFI` bindings.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[cfg_attr(not(target_arch = "wasm32"), derive(uniffi::Record))]
// Recipe fields map directly to UI toggles.
#[allow(clippy::struct_excessive_bools)]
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
        }
    }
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

    /// Serializes this recipe to a pretty-printed JSON string.
    ///
    /// # Errors
    ///
    /// Returns a [`serde_json::Error`] if serialization fails.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Deserializes a recipe from a JSON string.
    ///
    /// # Errors
    ///
    /// Returns a [`serde_json::Error`] if the JSON is invalid or missing required fields.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// Writes the recipe as JSON to the file at `path`.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`](std::io::Error) if serialization or file I/O fails.
    pub fn save_to_file(&self, path: &str) -> std::io::Result<()> {
        let json = self
            .to_json()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, json)
    }

    /// Reads and deserializes a recipe from a JSON file at `path`.
    ///
    /// # Errors
    ///
    /// Returns an [`io::Error`](std::io::Error) if the file cannot be read or contains invalid JSON.
    pub fn load_from_file(path: &str) -> std::io::Result<Self> {
        let content = std::fs::read_to_string(path)?;
        Self::from_json(&content)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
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
        };

        let json = original.to_json().expect("serialization must succeed");
        let restored = FilmRecipe::from_json(&json).expect("deserialization must succeed");
        assert_recipes_equal(&original, &restored);
    }

    #[test]
    fn test_recipe_file_roundtrip() {
        let original = FilmRecipe {
            name: "File Roundtrip Test".to_string(),
            temperature: 7200.0,
            grain_amount: 0.42,
            log_mode: 2,
            ..Default::default()
        };

        let dir = std::env::temp_dir();
        let path = dir.join("filmic_recipe_test.json");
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
