//! Shared constants, synthetic optical/negative/spectral scene builders, and parity assertion
//! helpers for `tests/s79_4_gpu_mist_spectral_dir_and_negscan_test.rs` (zero magic literals).

mod regressions;

use std::sync::Arc;

use filmic_engine::{
    color_science::{NegativeScanConfig, OutputColorSpace},
    constants::RGB_CHANNELS,
    gpu_compute_kernels::FilmSimUniforms,
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::grading::shared_compute_device,
    presets::FilmStockId,
    recipe::{FilmRecipe, RecipeInputDomain, TonemapMode},
};

pub const MAX_PARITY_LSB: u8 = 1;
pub const FLAT_FIELD_NEUTRAL_EPS: f32 = 1.0e-5;
pub const FLUX_CONSERVATION_REL_EPS: f32 = 1.0e-3;
pub const GPU_CPU_PYR_FLOAT_EPS: f32 = 1.0e-4;
/// Half-precision (`pack2x16float`, 10-bit significand) float tolerance for `12.0` HDR halation.
pub const GPU_CPU_HAL_FLOAT_EPS: f32 = 8.0e-3;
pub const DIRLUT_NEUTRAL_EPS: f32 = 1.0e-4;
pub const DIRLUT_CLOSED_FORM_EPS: f32 = 5.0e-5;
pub const STOP_CURVE_EPS: f32 = 1.0e-5;
pub const SIMD_SCALAR_EPS: f32 = 1.0e-5;
pub const SPECTRAL_ROUNDTRIP_EPS: f32 = 2.5e-3;
pub const D65_LUMA_COMP_EPS: f32 = 1.0e-4;
pub const DMIN_RECOVERY_EPS: f32 = 2.0e-3;

pub const MIST_W: u32 = 128;
pub const MIST_H: u32 = 96;
pub const IMPULSE_DIM: u32 = 128;
pub const ODD_W: u32 = 73;
pub const ODD_H: u32 = 59;
pub const GRADE_W: u32 = 64;
pub const GRADE_H: u32 = 64;
pub const DMIN_W: usize = 37;
pub const DMIN_H: usize = 24;
pub const DMIN_BORDER_ROWS: usize = 4;

pub const COMMERCIAL_MIST_STOPS: [(f32, f32); 5] = [
    (0.125, 0.20),
    (0.25, 0.40),
    (0.50, 0.60),
    (1.00, 0.80),
    (2.00, 1.00),
];

pub const CHROMATIC_FLAT_PATCH: [f32; RGB_CHANNELS] = [0.37, 0.41, 0.29];
pub const NEUTRAL_MID_PATCH: [f32; RGB_CHANNELS] = [0.18, 0.18, 0.18];
pub const DARK_BG_LINEAR: [f32; RGB_CHANNELS] = [0.02, 0.02, 0.02];
pub const HDR_SPECULAR_LINEAR: [f32; RGB_CHANNELS] = [12.0, 11.0, 9.5];
pub const SDR_CLIPPED_SPECULAR: [f32; RGB_CHANNELS] = [1.0, 1.0, 1.0];
pub const SPECULAR_HALF_RADIUS: isize = 2;
pub const FAR_HALO_OFFSET_PX: usize = 52;
pub const NEAR_HALO_OFFSET_PX: usize = 6;
pub const OUTER_RIM_OFFSET_PX: usize = 18;

pub const C41_TEST_DMIN: [f32; RGB_CHANNELS] = [0.84, 0.49, 0.27];
pub const NEG_HIGHLIGHT_DENSITY: f32 = 1.18;
pub const NEG_MID_DENSITY: f32 = 0.55;
pub const NEG_DECADE_BASE: f32 = 10.0;

pub fn open_gpu_pipeline() -> (FilmicComputePipeline, &'static str) {
    let (device, backend): (Arc<_>, _) =
        shared_compute_device().expect("Vulkan/Lavapipe ComputeDevice required for S79.4 tests");
    let pipe =
        FilmicComputePipeline::new(device).expect("FilmicComputePipeline initialization failed");
    (pipe, backend)
}

pub fn gpu_grade_rec2020(
    pipe: &FilmicComputePipeline,
    plane: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) -> Vec<u8> {
    let raw_rec = recipe.for_raw_input();
    let u = FilmSimUniforms::from_recipe(&raw_rec, (width, height), raw_rec.film_stock)
        .with_scene_linear_rec2020(raw_rec.effective_temperature_k(), raw_rec.effective_tint());
    pipe.process_float_plane_with_uniforms(plane, width, height, &raw_rec, None, u)
        .expect("GPU Linear Rec.2020 scene grade failed")
}

pub fn clean_linear_raw_recipe() -> FilmRecipe {
    FilmRecipe {
        smart_awb: false,
        smart_exposure: false,
        temperature: 5500.0,
        tint: 0.0,
        exposure_compensation: 0.0,
        saturation: 1.0,
        contrast: 1.0,
        shadow_lift: 0.0,
        highlight_rolloff: 0.0,
        clarity: 0.0,
        sharpening: 0.0,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        grain_amount: 0.0,
        halation_amount: 0.0,
        vignette_amount: 0.0,
        local_tonemap_strength: 0.0,
        iso: 100,
        film_stock: Some(FilmStockId::Standard),
        tonemap_mode: TonemapMode::AgX,
        is_raw: RecipeInputDomain::Raw,
        color_space: OutputColorSpace::Srgb,
        ..FilmRecipe::default()
    }
}

pub fn max_u8_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len(), "byte buffer length mismatch");
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

pub fn max_plane_f32_diff(a: &[[f32; RGB_CHANNELS]], b: &[[f32; RGB_CHANNELS]]) -> f32 {
    assert_eq!(a.len(), b.len(), "float plane length mismatch");
    let mut worst = 0.0_f32;
    for (pa, pb) in a.iter().zip(b.iter()) {
        for c in 0..RGB_CHANNELS {
            assert!(
                pa[c].is_finite() && pb[c].is_finite(),
                "non-finite pixel: {pa:?} vs {pb:?}"
            );
            worst = worst.max((pa[c] - pb[c]).abs());
        }
    }
    worst
}

pub fn sum_plane_flux(plane: &[[f32; RGB_CHANNELS]]) -> [f64; RGB_CHANNELS] {
    let mut acc = [0.0_f64; RGB_CHANNELS];
    for px in plane {
        acc[0] += f64::from(px[0]);
        acc[1] += f64::from(px[1]);
        acc[2] += f64::from(px[2]);
    }
    acc
}

pub fn build_center_specular_plane(
    width: u32,
    height: u32,
    bg: [f32; RGB_CHANNELS],
    peak: [f32; RGB_CHANNELS],
    half_radius: isize,
) -> Vec<[f32; RGB_CHANNELS]> {
    let (w, h) = (width as usize, height as usize);
    let cx = (w / 2).cast_signed();
    let cy = (h / 2).cast_signed();
    let mut plane = vec![bg; w * h];
    for y in 0..h {
        for x in 0..w {
            if (x.cast_signed() - cx).abs() <= half_radius
                && (y.cast_signed() - cy).abs() <= half_radius
            {
                plane[y * w + x] = peak;
            }
        }
    }
    plane
}

pub fn negative_transmittance_from_density(
    dmin_rgb: [f32; RGB_CHANNELS],
    density: [f32; RGB_CHANNELS],
) -> [f32; RGB_CHANNELS] {
    [
        dmin_rgb[0] * NEG_DECADE_BASE.powf(-density[0]),
        dmin_rgb[1] * NEG_DECADE_BASE.powf(-density[1]),
        dmin_rgb[2] * NEG_DECADE_BASE.powf(-density[2]),
    ]
}

/// Builds a `64×64` synthetic scanned C-41 negative comparing:
/// - Left half (`x < 32`): unexposed clear film-base patch (`rgb = dmin`, high raw signal = black
///   after inversion) at `(16, 32)` surrounded by dark-shadow density (`d = 0.12`).
/// - Right half (`x >= 32`): dense negative highlight spot (`d = 1.18`, low raw signal = bright
///   white after inversion) at `(48, 32)` surrounded by unexposed clear film-base (`rgb = dmin`).
pub fn build_negative_halation_polarity_plane(
    dmin: [f32; RGB_CHANNELS],
) -> Vec<[f32; RGB_CHANNELS]> {
    const LOW_SHADOW_DENSITY: f32 = 0.08;
    const SPOT_HALF: isize = 3;
    let (w, h) = (GRADE_W as usize, GRADE_H as usize);
    let clear_base = dmin;
    let faint_shadow = negative_transmittance_from_density(dmin, [LOW_SHADOW_DENSITY; 3]);
    let dense_highlight = negative_transmittance_from_density(dmin, [NEG_HIGHLIGHT_DENSITY; 3]);
    let left_cx = (w / 4).cast_signed();
    let right_cx = ((3 * w) / 4).cast_signed();
    let mid_y = (h / 2).cast_signed();
    let mut plane = vec![clear_base; w * h];
    for y in 0..h {
        let dy = (y.cast_signed() - mid_y).abs();
        for x in 0..w {
            let ix = x.cast_signed();
            if x < w / 2 {
                plane[y * w + x] = if (ix - left_cx).abs() <= SPOT_HALF && dy <= SPOT_HALF {
                    clear_base
                } else {
                    faint_shadow
                };
            } else if (ix - right_cx).abs() <= SPOT_HALF && dy <= SPOT_HALF {
                plane[y * w + x] = dense_highlight;
            }
        }
    }
    plane
}

pub fn build_contaminated_border_negative() -> Vec<[f32; RGB_CHANNELS]> {
    const SPROCKET_MOD: usize = 10;
    const GLARE_REM: usize = 1;
    const NAN_IDX: usize = 7;
    const INF_IDX: usize = 19;
    let mut plane = vec![
        negative_transmittance_from_density(C41_TEST_DMIN, [NEG_MID_DENSITY; 3]);
        DMIN_W * DMIN_H
    ];
    for y in 0..DMIN_BORDER_ROWS {
        for x in 0..DMIN_W {
            let idx = y * DMIN_W + x;
            plane[idx] = if idx == NAN_IDX {
                [f32::NAN, C41_TEST_DMIN[1], f32::NEG_INFINITY]
            } else if idx == INF_IDX {
                [f32::INFINITY, f32::NAN, C41_TEST_DMIN[2]]
            } else if idx.is_multiple_of(SPROCKET_MOD) {
                [0.0, 0.0, 0.0]
            } else if idx % SPROCKET_MOD == GLARE_REM {
                [1.0, 1.0, 1.0]
            } else {
                C41_TEST_DMIN
            };
        }
    }
    plane
}

pub fn rgb8_at(buf: &[u8], width: u32, x: u32, y: u32) -> [u8; RGB_CHANNELS] {
    let idx = ((y * width + x) as usize) * RGB_CHANNELS;
    [buf[idx], buf[idx + 1], buf[idx + 2]]
}

pub fn custom_neg_config() -> NegativeScanConfig {
    NegativeScanConfig {
        enabled: true,
        dmin_rgb: C41_TEST_DMIN,
        density_offset: 0.0,
        d_max: 1.12,
        paper_gamma: 1.70,
        print_exposure: 1.05,
        paper_toe: 0.02,
        paper_shoulder: 0.10,
    }
}
