use std::sync::{Mutex, MutexGuard, OnceLock};

#[derive(Clone, Copy)]
pub struct FilmRecipe {
    pub smart_awb: bool,
    pub temperature: f32,
    pub tint: f32,

    pub smart_exposure: bool,
    pub shadow_lift: f32,
    pub highlight_rolloff: f32,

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
            clarity: 0.0,
            sharpening: 0.0,
            denoise_chroma: 1.0,
            denoise_luma: 0.0,
            face_priority_weight: 1.0,
            vignette_amount: 0.0,
            hdr_intensity: 0.0,
            curves_midpoint: 0.5,
            light_leak_intensity: 0.0,
            halation_amount: 0.0,
            grain_amount: 0.0,
        }
    }
}

static ACTIVE_RECIPE: OnceLock<Mutex<FilmRecipe>> = OnceLock::new();

pub fn get_active_recipe() -> MutexGuard<'static, FilmRecipe> {
    ACTIVE_RECIPE
        .get_or_init(|| Mutex::new(FilmRecipe::default()))
        .lock()
        .unwrap()
}
