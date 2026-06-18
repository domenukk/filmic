use std::sync::{Mutex, MutexGuard, OnceLock};

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct FilmRecipe {
    // NOTE: This struct intentionally has many boolean fields because each one
    // maps to an independent user-facing toggle in the camera recipe UI.
    // Combining them into a sub-struct would break the flat JSON serialization
    // contract and the UniFFI foreign-language bindings.
    pub smart_awb: bool,
    pub temperature: f32,
    pub tint: f32,

    pub smart_exposure: bool,
    pub shadow_lift: f32,
    pub highlight_rolloff: f32,
    pub saturation: f32,
    pub contrast: f32,

    pub clarity: f32,
    pub sharpening: f32,
    pub denoise_chroma: f32,
    pub denoise_luma: f32,
    pub face_priority_weight: f32,

    // Advanced Rendering Filters
    pub vignette_amount: f32,
    pub hdr_intensity: f32,
    pub curves_midpoint: f32,
    // Artistic Lens Defects
    pub light_leak_intensity: f32,
    pub halation_amount: f32,
    pub grain_amount: f32,
    pub grain_roughness: f32,
    pub grain_color_correlation: f32,
    pub chromatic_aberration_amount: f32,
    pub lens_distortion_amount: f32,

    pub iso: u32,
    pub exposure_time_ns: u64,
    pub exposure_compensation: f32,

    pub film_stock: String,
    pub color_matrix: [f32; 16],

    // Metadata
    pub name: String,
    pub author: String,
    pub description: String,

    // Monitoring Aids
    pub peaking_sensitivity: f32,
    pub peaking_color: i32,
    pub zebra_stripes_enabled: bool,
    pub false_color_enabled: bool,
    pub waveform_enabled: bool,

    // Per-channel tone curves
    pub curves_toe_r: f32,
    pub curves_toe_g: f32,
    pub curves_toe_b: f32,
    pub curves_shoulder_r: f32,
    pub curves_shoulder_g: f32,
    pub curves_shoulder_b: f32,

    // HSL selective color — saturation adjustments
    pub hsl_sat_reds: f32,
    pub hsl_sat_oranges: f32,
    pub hsl_sat_yellows: f32,
    pub hsl_sat_greens: f32,
    pub hsl_sat_cyans: f32,
    pub hsl_sat_blues: f32,
    pub hsl_sat_purples: f32,
    pub hsl_sat_magentas: f32,

    // HSL selective color — luminance adjustments
    pub hsl_lum_reds: f32,
    pub hsl_lum_oranges: f32,
    pub hsl_lum_yellows: f32,
    pub hsl_lum_greens: f32,
    pub hsl_lum_cyans: f32,
    pub hsl_lum_blues: f32,
    pub hsl_lum_purples: f32,
    pub hsl_lum_magentas: f32,

    // Split toning
    pub split_shadow_hue: f32,
    pub split_shadow_saturation: f32,
    pub split_highlight_hue: f32,
    pub split_highlight_saturation: f32,
    pub split_balance: f32,

    pub time: f32,
    pub log_mode: i32,     // 0=Off, 1=Encode (Strategy B), 2=Decode (Strategy C)
    pub tonemap_mode: i32, // 0=AgX, 1=ACES, 2=Reinhard
    pub black_level: f32,
    pub is_raw: i32, // 0=False, 1=True
    pub color_space: String,

    pub dpc_threshold: f32,
    pub gic_threshold: f32,
    pub lens_shading_r: f32,
    pub lens_shading_g: f32,
    pub lens_shading_b: f32,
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
            color_matrix: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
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

pub fn get_active_recipe() -> MutexGuard<'static, FilmRecipe> {
    ACTIVE_RECIPE
        .get_or_init(|| Mutex::new(FilmRecipe::default()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asserts every field of two recipes matches, providing clear diagnostics.
    fn assert_recipes_equal(a: &FilmRecipe, b: &FilmRecipe) {
        assert_eq!(a.smart_awb, b.smart_awb, "smart_awb mismatch");
        assert_eq!(a.temperature, b.temperature, "temperature mismatch");
        assert_eq!(a.tint, b.tint, "tint mismatch");
        assert_eq!(
            a.smart_exposure, b.smart_exposure,
            "smart_exposure mismatch"
        );
        assert_eq!(a.shadow_lift, b.shadow_lift, "shadow_lift mismatch");
        assert_eq!(
            a.highlight_rolloff, b.highlight_rolloff,
            "highlight_rolloff mismatch"
        );
        assert_eq!(a.saturation, b.saturation, "saturation mismatch");
        assert_eq!(a.contrast, b.contrast, "contrast mismatch");
        assert_eq!(a.clarity, b.clarity, "clarity mismatch");
        assert_eq!(a.sharpening, b.sharpening, "sharpening mismatch");
        assert_eq!(
            a.denoise_chroma, b.denoise_chroma,
            "denoise_chroma mismatch"
        );
        assert_eq!(a.denoise_luma, b.denoise_luma, "denoise_luma mismatch");
        assert_eq!(
            a.face_priority_weight, b.face_priority_weight,
            "face_priority_weight mismatch"
        );
        assert_eq!(
            a.vignette_amount, b.vignette_amount,
            "vignette_amount mismatch"
        );
        assert_eq!(a.hdr_intensity, b.hdr_intensity, "hdr_intensity mismatch");
        assert_eq!(
            a.curves_midpoint, b.curves_midpoint,
            "curves_midpoint mismatch"
        );
        assert_eq!(
            a.light_leak_intensity, b.light_leak_intensity,
            "light_leak_intensity mismatch"
        );
        assert_eq!(
            a.halation_amount, b.halation_amount,
            "halation_amount mismatch"
        );
        assert_eq!(a.grain_amount, b.grain_amount, "grain_amount mismatch");
        assert_eq!(
            a.grain_roughness, b.grain_roughness,
            "grain_roughness mismatch"
        );
        assert_eq!(
            a.grain_color_correlation, b.grain_color_correlation,
            "grain_color_correlation mismatch"
        );
        assert_eq!(
            a.chromatic_aberration_amount, b.chromatic_aberration_amount,
            "chromatic_aberration_amount mismatch"
        );
        assert_eq!(
            a.lens_distortion_amount, b.lens_distortion_amount,
            "lens_distortion_amount mismatch"
        );
        assert_eq!(a.iso, b.iso, "iso mismatch");
        assert_eq!(
            a.exposure_time_ns, b.exposure_time_ns,
            "exposure_time_ns mismatch"
        );
        assert_eq!(
            a.exposure_compensation, b.exposure_compensation,
            "exposure_compensation mismatch"
        );
        assert_eq!(a.film_stock, b.film_stock, "film_stock mismatch");
        assert_eq!(a.color_matrix, b.color_matrix, "color_matrix mismatch");
        assert_eq!(a.name, b.name, "name mismatch");
        assert_eq!(a.author, b.author, "author mismatch");
        assert_eq!(a.description, b.description, "description mismatch");
        assert_eq!(
            a.peaking_sensitivity, b.peaking_sensitivity,
            "peaking_sensitivity mismatch"
        );
        assert_eq!(a.peaking_color, b.peaking_color, "peaking_color mismatch");
        assert_eq!(
            a.zebra_stripes_enabled, b.zebra_stripes_enabled,
            "zebra_stripes_enabled mismatch"
        );
        assert_eq!(
            a.false_color_enabled, b.false_color_enabled,
            "false_color_enabled mismatch"
        );
        assert_eq!(
            a.waveform_enabled, b.waveform_enabled,
            "waveform_enabled mismatch"
        );
        assert_eq!(a.curves_toe_r, b.curves_toe_r, "curves_toe_r mismatch");
        assert_eq!(a.curves_toe_g, b.curves_toe_g, "curves_toe_g mismatch");
        assert_eq!(a.curves_toe_b, b.curves_toe_b, "curves_toe_b mismatch");
        assert_eq!(
            a.curves_shoulder_r, b.curves_shoulder_r,
            "curves_shoulder_r mismatch"
        );
        assert_eq!(
            a.curves_shoulder_g, b.curves_shoulder_g,
            "curves_shoulder_g mismatch"
        );
        assert_eq!(
            a.curves_shoulder_b, b.curves_shoulder_b,
            "curves_shoulder_b mismatch"
        );
        assert_eq!(a.hsl_sat_reds, b.hsl_sat_reds, "hsl_sat_reds mismatch");
        assert_eq!(
            a.hsl_sat_oranges, b.hsl_sat_oranges,
            "hsl_sat_oranges mismatch"
        );
        assert_eq!(
            a.hsl_sat_yellows, b.hsl_sat_yellows,
            "hsl_sat_yellows mismatch"
        );
        assert_eq!(
            a.hsl_sat_greens, b.hsl_sat_greens,
            "hsl_sat_greens mismatch"
        );
        assert_eq!(a.hsl_sat_cyans, b.hsl_sat_cyans, "hsl_sat_cyans mismatch");
        assert_eq!(a.hsl_sat_blues, b.hsl_sat_blues, "hsl_sat_blues mismatch");
        assert_eq!(
            a.hsl_sat_purples, b.hsl_sat_purples,
            "hsl_sat_purples mismatch"
        );
        assert_eq!(
            a.hsl_sat_magentas, b.hsl_sat_magentas,
            "hsl_sat_magentas mismatch"
        );
        assert_eq!(a.hsl_lum_reds, b.hsl_lum_reds, "hsl_lum_reds mismatch");
        assert_eq!(
            a.hsl_lum_oranges, b.hsl_lum_oranges,
            "hsl_lum_oranges mismatch"
        );
        assert_eq!(
            a.hsl_lum_yellows, b.hsl_lum_yellows,
            "hsl_lum_yellows mismatch"
        );
        assert_eq!(
            a.hsl_lum_greens, b.hsl_lum_greens,
            "hsl_lum_greens mismatch"
        );
        assert_eq!(a.hsl_lum_cyans, b.hsl_lum_cyans, "hsl_lum_cyans mismatch");
        assert_eq!(a.hsl_lum_blues, b.hsl_lum_blues, "hsl_lum_blues mismatch");
        assert_eq!(
            a.hsl_lum_purples, b.hsl_lum_purples,
            "hsl_lum_purples mismatch"
        );
        assert_eq!(
            a.hsl_lum_magentas, b.hsl_lum_magentas,
            "hsl_lum_magentas mismatch"
        );
        assert_eq!(
            a.split_shadow_hue, b.split_shadow_hue,
            "split_shadow_hue mismatch"
        );
        assert_eq!(
            a.split_shadow_saturation, b.split_shadow_saturation,
            "split_shadow_saturation mismatch"
        );
        assert_eq!(
            a.split_highlight_hue, b.split_highlight_hue,
            "split_highlight_hue mismatch"
        );
        assert_eq!(
            a.split_highlight_saturation, b.split_highlight_saturation,
            "split_highlight_saturation mismatch"
        );
        assert_eq!(a.split_balance, b.split_balance, "split_balance mismatch");
        assert_eq!(a.time, b.time, "time mismatch");
        assert_eq!(a.log_mode, b.log_mode, "log_mode mismatch");
        assert_eq!(a.tonemap_mode, b.tonemap_mode, "tonemap_mode mismatch");
        assert_eq!(a.black_level, b.black_level, "black_level mismatch");
        assert_eq!(a.is_raw, b.is_raw, "is_raw mismatch");
        assert_eq!(a.color_space, b.color_space, "color_space mismatch");
        assert_eq!(a.dpc_threshold, b.dpc_threshold, "dpc_threshold mismatch");
        assert_eq!(a.gic_threshold, b.gic_threshold, "gic_threshold mismatch");
        assert_eq!(
            a.lens_shading_r, b.lens_shading_r,
            "lens_shading_r mismatch"
        );
        assert_eq!(
            a.lens_shading_g, b.lens_shading_g,
            "lens_shading_g mismatch"
        );
        assert_eq!(
            a.lens_shading_b, b.lens_shading_b,
            "lens_shading_b mismatch"
        );
        assert_eq!(
            a.local_tonemap_strength, b.local_tonemap_strength,
            "local_tonemap_strength mismatch"
        );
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
            color_matrix: [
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
