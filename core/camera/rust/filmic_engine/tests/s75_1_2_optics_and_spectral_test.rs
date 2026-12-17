//! Track S75.1 & S75.2 Integration, Clean-Room Physics & GPU/CPU Parity Suite:
//! 1. Pinpoint Specular Sharpening-Ring Suppression (`compute_specular_undershoot_damping`),
//!    5-tap center-included `CAS`, Weber-bounded `Eberhard`, and `0-ULP` midtone identity.
//! 2. Gauge- & Resolution-Invariant (`~20 µm`) Smooth-Langmuir (`C^\infty`) C-41 DIR Couplers.
//! 3. Flux-Conserving, Flat-Field-Neutral Multi-Scale Physical Optical Diffusion (`µm` PSF).
//! 4. 41-Band (`380..=780 nm`) Spectral Optical Glass Filtration & Working-Space `MonoContrastFilter`.

use filmic_engine::{
    color_science::{
        SpectralGlassFilter, apply_dir_coupler_pixel, compute_dir_coupler_radius_px,
        iec_61966_2_1_eotf, reflectance_41_to_rgb_rec709, reflectance_41_to_rgb_rec2020,
        rgb_to_reflectance_41_rec709, rgb_to_reflectance_41_rec2020,
    },
    constants::{
        CAS_DENOM_MIN, CAS_MIN_CONTRAST, CAS_NEIGHBOR_COUNT, CAS_WEIGHT_SCALE,
        EBERHARD_HALO_OVERSHOOT, EBERHARD_NOISE_CORE_MULT, EBERHARD_NOISE_LUMA_FLOOR,
        EBERHARD_NOISE_VAR_FLOOR, EBERHARD_SURROUND_WEIGHT, FILM_GAUGE_FULL_FRAME_35_MM,
        FILM_GAUGE_MEDIUM_6X7_MM, FILM_GAUGE_SUPER8_MM, LUMA_B, LUMA_G, LUMA_R, PLANCK_C2_NM_K,
        REC2020_LUMA_B, REC2020_LUMA_G, REC2020_LUMA_R, RGB_CHANNELS, SPECTRAL_BAND_COUNT,
        SPECTRAL_MIN_WAVELENGTH_NM, SPECTRAL_STEP_WAVELENGTH_NM, SRGB_GAMMA_OFFSET,
        SRGB_GAMMA_SCALE, SRGB_INV_GAMMA, SRGB_LINEAR_CUT, SRGB_LINEAR_SLOPE, U8_MAX_F32,
    },
    cpu_reference::{
        CpuTileWindow, cpu_grade_float_plane_with_uniforms_reference, cpu_grade_rgb_reference,
        cpu_grade_rgb_tiled_with_uniforms_reference,
        pregrade_optics::evaluate_pregrade_optics_and_spatial_cpu,
    },
    cpu_reference_spatial::{
        SpatialContext, apply_spatial_filters_with_context_cpu,
        compute_specular_undershoot_damping, eval_cas_and_eberhard_from_taps, luma_of,
    },
    gpu_compute_kernels::FilmSimUniforms,
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::grading::shared_compute_device,
    presets::{FilmFormatGauge, FilmStockId, preset_for_stock, resolve_active_lut_33},
    recipe::{FilmRecipe, MonoContrastFilter, RecipeInputDomain},
};

const PUPIL_DIM: u32 = 16;
const PUPIL_CENTER: usize = 8;
const SPOT_SIZE_1X1: usize = 1;
const SPOT_SIZE_2X2: usize = 2;
const TEST_SHARPENING: f32 = 0.85;
const PUPIL_SRGB_U8: u8 = 14;
const CATCHLIGHT_SRGB_U8: u8 = 255;
const PUPIL_RAW_LIN: f32 = 0.018;
const CATCHLIGHT_RAW_LIN: f32 = 3.5;
const DARK_EXTREME_LIN: f32 = 0.002;
const SUB_UNIT_CATCHLIGHT_LIN: f32 = 0.92;
const MAX_CARDINAL_CROSS_DROP: f32 = 1.0e-4;
const MIDTONE_DARK: f32 = 0.38;
const MIDTONE_BRIGHT: f32 = 0.62;
const MIDTONE_ACUTANCE: f32 = 0.65;
const MAX_PARITY_LSB: u8 = 1;

const DIR_FRAME_W: u32 = 64;
const DIR_FRAME_H: u32 = 32;
const DIR_TEST_STRENGTH: f32 = 0.85;
const DIR_OVERDRIVE_STRENGTH: f32 = 2.0;
const SCALE_1080P: f32 = 1.0;
const SCALE_50MP: f32 = 8.0;
const SCALE_RATIO_TOL: f32 = 1.0e-5;
const DIR_BASE_RGB: [f32; 3] = [0.18, 0.18, 0.18];
const DIR_SWEEP_STEPS_U16: u16 = 40;
const DIR_SWEEP_MIN_DENSITY: f32 = 0.05;
const DIR_SWEEP_MAX_DENSITY: f32 = 1.60;
const TEN_BASE: f32 = 10.0;
const SECOND_DIFF_MID_WEIGHT: f32 = 2.0;
const MAX_LANGMUIR_SECOND_DIFF: f32 = 0.012;
const DIR_EDGE_LEFT: [f32; 3] = [0.72, 0.12, 0.12];
const DIR_EDGE_RIGHT: [f32; 3] = [0.12, 0.72, 0.12];
const DIR_SDR_EDGE_LEFT_U8: [u8; 3] = [218, 96, 96];
const DIR_SDR_EDGE_RIGHT_U8: [u8; 3] = [96, 218, 96];
const TILED_TEST_BUDGET_BYTES: u64 = 16_384;

const DIFF_W: u32 = 32;
const DIFF_H: u32 = 32;
const DIFF_CENTER: usize = 16;
const DIFF_STRONG_AMOUNT: f32 = 0.80;
const UNIFORM_NEUTRAL_SRGB: [u8; 3] = [180, 180, 180];
const UNIFORM_WARM_SRGB: [u8; 3] = [205, 96, 52];
const UNIFORM_COOL_SRGB: [u8; 3] = [58, 148, 212];
const FLAT_FIELD_MAX_DRIFT: f32 = 1.0e-5;
const MAX_UNIFORM_CIELAB_CHROMA: f32 = 0.01;
const SHADOW_ADJ_DARK_LIN: f32 = 0.015;
const SHADOW_ADJ_BRIGHT_LIN: f32 = 0.90;
const FLUX_CONSERVATION_REL_TOL: f32 = 1.0e-3;
const OUTER_HALO_DIST: usize = 2;

const IDENTITY_TOL: f32 = 1.0e-6;
const WEIGHT_SUM_TOL: f32 = 1.0e-6;
const ORTHO_PURE_RED: [f32; 3] = [0.90, 0.02, 0.02];
const ORTHO_CYAN_SKY: [f32; 3] = [0.12, 0.56, 0.94];
const ORTHO_RED_ATTEN_MAX_RATIO: f32 = 0.15;
const ORTHO_SKY_MIN_LIFT: f32 = 0.08;
const HALF_F64: f64 = 0.5;
const SODIUM_CENTER_NM: f64 = 589.0;
const SODIUM_SIGMA_NM: f64 = 4.0;
const TUNGSTEN_WARM_TEMP_K: f64 = 3_200.0;
const PLANCK_WAVELENGTH_POWER: i32 = -5;
const SODIUM_BAND_INDEX: usize = 21;
const MAX_SODIUM_BAND_TRANSMITTANCE: f64 = 0.15;
const DIDYMIUM_MIN_REJECTION_RATIO: f64 = 2.0;
const MIN_REC2020_VS_709_DIFF: f32 = 0.03;
const MONO_W: u32 = 4;
const MONO_H: u32 = 1;
const SDR_MONO_STRIP: [u8; 12] = [230, 50, 40, 40, 130, 240, 128, 128, 128, 200, 200, 200];

const LINEAR_SRGB_TO_XYZ_D65: [[f32; 3]; 3] = [
    [0.412_456_4, 0.357_576_1, 0.180_437_5],
    [0.212_672_9, 0.715_152_2, 0.072_175],
    [0.019_333_9, 0.119_192, 0.950_304_1],
];
const LAB_EPS: f32 = 216.0 / 24_389.0;
const LAB_KAPPA: f32 = 24_389.0 / 27.0;
const LAB_L_SCALE: f32 = 116.0;
const LAB_L_OFFSET: f32 = 16.0;
const LAB_A_SCALE: f32 = 500.0;
const LAB_B_SCALE: f32 = 200.0;
const LAB_CBRT_EXP: f32 = 1.0 / 3.0;

fn max_u8_diff(a: &[u8], b: &[u8]) -> u8 {
    a.iter()
        .zip(b)
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

fn test_gpu_pipeline() -> Option<FilmicComputePipeline> {
    let (dev, _) = shared_compute_device()?;
    match FilmicComputePipeline::new(dev) {
        Ok(pipe) => Some(pipe),
        Err(err) => {
            eprintln!("GPU compute pipeline unavailable in test environment: {err}");
            None
        }
    }
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn srgb01_to_cielab_chroma(srgb01: [f32; 3]) -> f32 {
    let lin = srgb01.map(|e| {
        if e <= SRGB_LINEAR_CUT * SRGB_LINEAR_SLOPE {
            e / SRGB_LINEAR_SLOPE
        } else {
            ((e + SRGB_GAMMA_OFFSET) / SRGB_GAMMA_SCALE).powf(1.0 / SRGB_INV_GAMMA)
        }
    });
    let xyz: [f32; 3] = std::array::from_fn(|r| dot3(LINEAR_SRGB_TO_XYZ_D65[r], lin));
    let white_xyz: [f32; 3] = std::array::from_fn(|r| dot3(LINEAR_SRGB_TO_XYZ_D65[r], [1.0; 3]));
    let f = |t: f32| {
        if t > LAB_EPS {
            t.powf(LAB_CBRT_EXP)
        } else {
            (LAB_KAPPA * t + LAB_L_OFFSET) / LAB_L_SCALE
        }
    };
    let [fx, fy, fz] = std::array::from_fn(|i| f(xyz[i] / white_xyz[i]));
    (LAB_A_SCALE * (fx - fy)).hypot(LAB_B_SCALE * (fy - fz))
}

fn build_pupil_catchlight_plane(
    dim: usize,
    bg_val: f32,
    spot_val: f32,
    spot_size: usize,
) -> Vec<[f32; 3]> {
    let mut plane = vec![[bg_val; 3]; dim * dim];
    for dy in 0..spot_size {
        for dx in 0..spot_size {
            plane[(PUPIL_CENTER + dy) * dim + (PUPIL_CENTER + dx)] = [spot_val; 3];
        }
    }
    plane
}

fn clean_sharpening_recipe(stock: FilmStockId, is_raw: bool) -> FilmRecipe {
    let mut r = preset_for_stock(stock).recipe;
    r.is_raw = if is_raw {
        RecipeInputDomain::Raw
    } else {
        RecipeInputDomain::Rgb
    };
    r.sharpening = TEST_SHARPENING;
    r.grain_amount = 0.0;
    r.vignette_amount = 0.0;
    r.halation_amount = 0.0;
    r.diffusion_amount = 0.0;
    r.clarity = 0.0;
    r.denoise_luma = 0.0;
    r.denoise_chroma = 0.0;
    r
}

fn diffusion_test_recipe(is_raw: bool) -> FilmRecipe {
    FilmRecipe {
        is_raw: if is_raw {
            RecipeInputDomain::Raw
        } else {
            RecipeInputDomain::Rgb
        },
        diffusion_amount: DIFF_STRONG_AMOUNT,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    }
}

fn assert_float_plane_parity(
    pipe_opt: Option<&FilmicComputePipeline>,
    plane: &[[f32; 3]],
    (w, h): (u32, u32),
    rec: &FilmRecipe,
    lut: Option<&[f32]>,
    uniforms: FilmSimUniforms,
    label: &str,
) {
    let cpu_u8 = cpu_grade_float_plane_with_uniforms_reference(plane, w, h, rec, lut, &uniforms);
    if let Some(pipe) = pipe_opt {
        let gpu_u8 = pipe
            .process_float_plane_with_uniforms(plane, w, h, rec, lut, uniforms)
            .expect(label);
        assert!(
            max_u8_diff(&cpu_u8, &gpu_u8) <= MAX_PARITY_LSB,
            "{label}: GPU/CPU parity > {MAX_PARITY_LSB} LSB"
        );
    }
}

fn assert_rgb_tiled_parity(
    pipe_opt: Option<&FilmicComputePipeline>,
    rgb: &[u8],
    dims: (u32, u32),
    rec: &FilmRecipe,
    lut: Option<&[f32]>,
    uniforms: FilmSimUniforms,
    label: &str,
) {
    let cpu_u8 = cpu_grade_rgb_tiled_with_uniforms_reference(
        rgb,
        dims,
        rec,
        lut,
        &uniforms,
        TILED_TEST_BUDGET_BYTES,
    );
    if let Some(pipe) = pipe_opt {
        let gpu_u8 = pipe
            .process_rgb_tiled_with_uniforms(rgb, dims, rec, lut, uniforms, TILED_TEST_BUDGET_BYTES)
            .expect(label);
        assert!(
            max_u8_diff(&cpu_u8, &gpu_u8) <= MAX_PARITY_LSB,
            "{label}: tiled GPU/CPU parity > {MAX_PARITY_LSB} LSB"
        );
    }
}

fn build_sdr_rg_edge_u8(w: usize, h: usize) -> Vec<u8> {
    (0..h)
        .flat_map(|_| {
            (0..w).flat_map(|x| {
                if x < w / 2 {
                    DIR_SDR_EDGE_LEFT_U8
                } else {
                    DIR_SDR_EDGE_RIGHT_U8
                }
            })
        })
        .collect()
}

fn eval_legacy_undamped_midtone_reference(
    color: [f32; 3],
    taps: [[f32; 3]; 4],
    sharpening: f32,
    ctx: &SpatialContext,
) -> [f32; 3] {
    let [n_up, n_left, n_right, n_down] = taps;
    let mut out = color;
    for ch in 0..RGB_CHANNELS {
        let mn = n_up[ch].min(n_left[ch]).min(n_right[ch]).min(n_down[ch]);
        let mx = n_up[ch].max(n_left[ch]).max(n_right[ch]).max(n_down[ch]);
        let amp = (mn.min(1.0 - mx) / (mx - mn).max(CAS_MIN_CONTRAST)).clamp(0.0, 1.0);
        let w = amp.sqrt() * (CAS_WEIGHT_SCALE * sharpening);
        let sum_n = n_up[ch] + n_left[ch] + n_right[ch] + n_down[ch];
        let denom = (1.0 + CAS_NEIGHBOR_COUNT * w).max(CAS_DENOM_MIN);
        out[ch] = ((out[ch] + sum_n * w) / denom).max(0.0);
    }
    let y_c = luma_of(out);
    let [y_a, y_b, y_d, y_e] = taps.map(luma_of);
    let hf = y_c - EBERHARD_SURROUND_WEIGHT * (y_a + y_b + y_d + y_e);
    let sigma_n = (ctx.noise_a * y_c.max(EBERHARD_NOISE_LUMA_FLOOR) + ctx.noise_b)
        .max(EBERHARD_NOISE_VAR_FLOOR)
        .sqrt();
    let cored_mag = (hf.abs() - EBERHARD_NOISE_CORE_MULT * sigma_n).max(0.0);
    let cored_hf = if hf >= 0.0 { cored_mag } else { -cored_mag };
    let y_min = y_a.min(y_b).min(y_d).min(y_e).min(y_c);
    let y_max = y_a.max(y_b).max(y_d).max(y_e).max(y_c);
    let span = y_max - y_min;
    let lo = (y_min - EBERHARD_HALO_OVERSHOOT * span).max(0.0);
    let hi = (y_max + EBERHARD_HALO_OVERSHOOT * span).max(lo);
    let dy = (y_c + cored_hf * ctx.eberhard_acutance).clamp(lo, hi) - y_c;
    out.map(|v| (v + dy).max(0.0))
}

fn assert_cas_non_negative_and_midtone_0ulp_identity(dim: usize) {
    let mut cas_ctx = SpatialContext::from_recipe(
        &FilmRecipe::default().for_raw_input(),
        dim,
        dim,
        Some(FilmStockId::Standard),
        None,
    );
    cas_ctx.eberhard_acutance = 0.0;
    let neg_taps = [
        [DARK_EXTREME_LIN; 3],
        [DARK_EXTREME_LIN; 3],
        [DARK_EXTREME_LIN; 3],
        [SUB_UNIT_CATCHLIGHT_LIN; 3],
    ];
    let neg_probe = eval_cas_and_eberhard_from_taps(
        [DARK_EXTREME_LIN; 3],
        neg_taps,
        SCALE_1080P,
        TEST_SHARPENING,
        &cas_ctx,
    );
    assert!(
        neg_probe.into_iter().all(|v| v >= 0.0),
        "CAS with acutance == 0 went negative: {neg_probe:?}"
    );

    let mut mid_ctx = cas_ctx;
    mid_ctx.eberhard_acutance = MIDTONE_ACUTANCE;
    let dark_taps = [
        [MIDTONE_DARK; 3],
        [MIDTONE_DARK; 3],
        [MIDTONE_BRIGHT; 3],
        [MIDTONE_DARK; 3],
    ];
    let bright_taps = [
        [MIDTONE_BRIGHT; 3],
        [MIDTONE_DARK; 3],
        [MIDTONE_BRIGHT; 3],
        [MIDTONE_BRIGHT; 3],
    ];
    let y_sur_mid =
        EBERHARD_SURROUND_WEIGHT * (MIDTONE_DARK + MIDTONE_DARK + MIDTONE_BRIGHT + MIDTONE_DARK);
    let damp = compute_specular_undershoot_damping(MIDTONE_DARK, y_sur_mid, MIDTONE_BRIGHT);
    assert_eq!(damp.to_bits(), 1.0_f32.to_bits(), "0-ULP midtone damping");
    for (center, taps) in [
        ([MIDTONE_DARK; 3], dark_taps),
        ([MIDTONE_BRIGHT; 3], bright_taps),
    ] {
        let got =
            eval_cas_and_eberhard_from_taps(center, taps, SCALE_1080P, TEST_SHARPENING, &mid_ctx);
        let expected =
            eval_legacy_undamped_midtone_reference(center, taps, TEST_SHARPENING, &mid_ctx);
        assert_eq!(got.map(f32::to_bits), expected.map(f32::to_bits));
    }
}

#[test]
fn s75_1_eye_catchlight_ring_suppression_midtone_identity_and_gpu_cpu_parity() {
    let gpu_pipe = test_gpu_pipeline();
    let dim = PUPIL_DIM as usize;
    let srgb_bg = f32::from(PUPIL_SRGB_U8) / U8_MAX_F32;
    let srgb_hi = f32::from(CATCHLIGHT_SRGB_U8) / U8_MAX_F32;

    for stock in [
        FilmStockId::Chrome64,
        FilmStockId::StreetNeg,
        FilmStockId::CompactCcd,
        FilmStockId::Standard,
    ] {
        let lut = resolve_active_lut_33(Some(stock));
        for spot_size in [SPOT_SIZE_1X1, SPOT_SIZE_2X2] {
            for (is_raw, bg, hi) in [
                (false, srgb_bg, srgb_hi),
                (true, PUPIL_RAW_LIN, CATCHLIGHT_RAW_LIN),
            ] {
                let mut rec = clean_sharpening_recipe(stock, is_raw);
                rec.dir_coupler_strength = 0.0;
                let ctx = SpatialContext::from_recipe(&rec, dim, dim, Some(stock), None)
                    .with_dir_coupler(0.0);
                let plane = build_pupil_catchlight_plane(dim, bg, hi, spot_size);
                let sharpened =
                    apply_spatial_filters_with_context_cpu(plane.clone(), dim, dim, &rec, ctx);
                let diag_y = luma_of(sharpened[(PUPIL_CENTER - 1) * dim + (PUPIL_CENTER - 1)]);
                for (cx, cy) in [
                    (PUPIL_CENTER, PUPIL_CENTER - 1),
                    (PUPIL_CENTER - 1, PUPIL_CENTER),
                    (PUPIL_CENTER + spot_size, PUPIL_CENTER),
                    (PUPIL_CENTER, PUPIL_CENTER + spot_size),
                ] {
                    let drop = diag_y - luma_of(sharpened[cy * dim + cx]);
                    assert!(
                        drop < MAX_CARDINAL_CROSS_DROP,
                        "{stock:?} raw={is_raw} spot={spot_size} drop={drop}"
                    );
                }
                let mut u = FilmSimUniforms::from_recipe(&rec, (PUPIL_DIM, PUPIL_DIM), Some(stock))
                    .with_dir_coupler(0.0);
                if is_raw {
                    u = u.with_scene_linear_rec2020(rec.temperature, rec.tint);
                }
                assert_float_plane_parity(
                    gpu_pipe.as_ref(),
                    &plane,
                    (PUPIL_DIM, PUPIL_DIM),
                    &rec,
                    lut.as_deref().map(Vec::as_slice),
                    u,
                    "catchlight",
                );
            }
        }
    }
    assert_cas_non_negative_and_midtone_0ulp_identity(dim);
}

fn assert_stock_default_float_plane_gauge_overrides(
    pipe_opt: Option<&FilmicComputePipeline>,
    plane: &[[f32; 3]],
    dims: (u32, u32),
    rec: &FilmRecipe,
    sunday_lut_slice: Option<&[f32]>,
    label: &str,
) {
    assert_eq!(rec.film_format_gauge, FilmFormatGauge::StockDefault);
    assert_eq!(rec.film_stock, Some(FilmStockId::Standard));
    let is_raw = rec.is_raw.is_raw();
    let mut u_sunday = FilmSimUniforms::from_recipe(rec, dims, Some(FilmStockId::SundayMorning));
    let mut u_base_35mm = FilmSimUniforms::from_recipe(rec, dims, None);
    if is_raw {
        u_sunday = u_sunday.with_scene_linear_rec2020(rec.temperature, rec.tint);
        u_base_35mm = u_base_35mm.with_scene_linear_rec2020(rec.temperature, rec.tint);
    }
    assert!((u_sunday.film_gauge_mm - FILM_GAUGE_MEDIUM_6X7_MM).abs() <= IDENTITY_TOL);
    let u_sunday_35mm = u_sunday.with_film_format_gauge(FilmFormatGauge::FullFrame35mm);
    let u_super8 = u_base_35mm.with_film_format_gauge(FilmFormatGauge::Super8);
    assert!((u_super8.film_gauge_mm - FILM_GAUGE_SUPER8_MM).abs() <= IDENTITY_TOL);

    assert_float_plane_parity(
        pipe_opt,
        plane,
        dims,
        rec,
        sunday_lut_slice,
        u_sunday,
        label,
    );
    assert_float_plane_parity(pipe_opt, plane, dims, rec, None, u_super8, label);

    let cpu_sunday = cpu_grade_float_plane_with_uniforms_reference(
        plane,
        dims.0,
        dims.1,
        rec,
        sunday_lut_slice,
        &u_sunday,
    );
    let cpu_sunday_35mm = cpu_grade_float_plane_with_uniforms_reference(
        plane,
        dims.0,
        dims.1,
        rec,
        sunday_lut_slice,
        &u_sunday_35mm,
    );
    assert!(
        max_u8_diff(&cpu_sunday, &cpu_sunday_35mm) > MAX_PARITY_LSB,
        "{label}: SundayMorning (70mm) vs 35mm uniform gauge had no effect"
    );

    let cpu_super8 =
        cpu_grade_float_plane_with_uniforms_reference(plane, dims.0, dims.1, rec, None, &u_super8);
    let cpu_35mm = cpu_grade_float_plane_with_uniforms_reference(
        plane,
        dims.0,
        dims.1,
        rec,
        None,
        &u_base_35mm,
    );
    assert!(
        max_u8_diff(&cpu_super8, &cpu_35mm) > MAX_PARITY_LSB,
        "{label}: Super8 (5.79mm) vs 35mm uniform gauge had no effect"
    );
}

fn assert_stock_default_tiled_rgb_gauge_overrides(
    pipe_opt: Option<&FilmicComputePipeline>,
    rgb: &[u8],
    dims: (u32, u32),
    sdr_rec: &FilmRecipe,
    sunday_lut_slice: Option<&[f32]>,
    label: &str,
) {
    assert_eq!(sdr_rec.film_format_gauge, FilmFormatGauge::StockDefault);
    assert_eq!(sdr_rec.film_stock, Some(FilmStockId::Standard));
    let u_sunday = FilmSimUniforms::from_recipe(sdr_rec, dims, Some(FilmStockId::SundayMorning));
    let u_super8 = FilmSimUniforms::from_recipe(sdr_rec, dims, None)
        .with_film_format_gauge(FilmFormatGauge::Super8);
    assert_rgb_tiled_parity(
        pipe_opt,
        rgb,
        dims,
        sdr_rec,
        sunday_lut_slice,
        u_sunday,
        label,
    );
    assert_rgb_tiled_parity(pipe_opt, rgb, dims, sdr_rec, None, u_super8, label);
}

fn assert_stock_default_uniform_gauge_dir_parity(
    pipe_opt: Option<&FilmicComputePipeline>,
    rg_edge: &[[f32; 3]],
) {
    let dims = (DIR_FRAME_W, DIR_FRAME_H);
    let mut rec = FilmRecipe::default().for_raw_input();
    rec.dir_coupler_strength = DIR_TEST_STRENGTH;
    rec.grain_amount = 0.0;
    let sunday_lut = resolve_active_lut_33(Some(FilmStockId::SundayMorning));
    let sunday_lut_slice = sunday_lut.as_deref().map(Vec::as_slice);
    assert_stock_default_float_plane_gauge_overrides(
        pipe_opt,
        rg_edge,
        dims,
        &rec,
        sunday_lut_slice,
        "StockDefault uniform gauge DIR",
    );
    let sdr_rec = rec.for_rgb_input();
    let sdr_edge = build_sdr_rg_edge_u8(dims.0 as usize, dims.1 as usize);
    assert_stock_default_tiled_rgb_gauge_overrides(
        pipe_opt,
        &sdr_edge,
        dims,
        &sdr_rec,
        sunday_lut_slice,
        "tiled StockDefault uniform gauge DIR",
    );
}

#[test]
fn s75_1_gauge_invariant_smooth_langmuir_dir_couplers_and_gpu_cpu_parity() {
    let r_6x7 = compute_dir_coupler_radius_px(SCALE_1080P, FILM_GAUGE_MEDIUM_6X7_MM);
    let r_35mm = compute_dir_coupler_radius_px(SCALE_1080P, FILM_GAUGE_FULL_FRAME_35_MM);
    let r_super8 = compute_dir_coupler_radius_px(SCALE_1080P, FILM_GAUGE_SUPER8_MM);
    assert!(
        r_6x7 < r_35mm && r_35mm < r_super8,
        "DIR radius gauge scaling: {r_6x7} < {r_35mm} < {r_super8}"
    );
    let r_35mm_50mp = compute_dir_coupler_radius_px(SCALE_50MP, FILM_GAUGE_FULL_FRAME_35_MM);
    assert!((r_35mm_50mp / r_35mm - SCALE_50MP / SCALE_1080P).abs() <= SCALE_RATIO_TOL);

    let step_denom = f32::from(DIR_SWEEP_STEPS_U16 - 1);
    let red_curve: Vec<f32> = (0..DIR_SWEEP_STEPS_U16)
        .map(|i| {
            let t = f32::from(i) / step_denom;
            let density_jump =
                DIR_SWEEP_MIN_DENSITY + t * (DIR_SWEEP_MAX_DENSITY - DIR_SWEEP_MIN_DENSITY);
            let green_bar = DIR_BASE_RGB[1] * TEN_BASE.powf(-density_jump);
            apply_dir_coupler_pixel(
                DIR_BASE_RGB,
                [DIR_BASE_RGB[0], green_bar, DIR_BASE_RGB[2]],
                DIR_OVERDRIVE_STRENGTH,
            )[0]
        })
        .collect();
    for pair in red_curve.windows(2) {
        assert!(pair[0] > pair[1], "Langmuir monotonicity: {pair:?}");
    }
    for win in red_curve.windows(3) {
        let second_diff = (win[2] - SECOND_DIFF_MID_WEIGHT * win[1] + win[0]).abs();
        assert!(second_diff < MAX_LANGMUIR_SECOND_DIFF, "d2={second_diff}");
    }

    let (w, h) = (DIR_FRAME_W as usize, DIR_FRAME_H as usize);
    let rg_edge: Vec<[f32; 3]> = (0..h)
        .flat_map(|_| {
            (0..w).map(|x| {
                if x < w / 2 {
                    DIR_EDGE_LEFT
                } else {
                    DIR_EDGE_RIGHT
                }
            })
        })
        .collect();
    let gpu_pipe = test_gpu_pipeline();
    let mut spread_scores = Vec::new();
    for gauge in [
        FilmFormatGauge::Medium6x7,
        FilmFormatGauge::FullFrame35mm,
        FilmFormatGauge::Super8,
    ] {
        let mut rec = FilmRecipe::default().for_raw_input();
        rec.film_format_gauge = gauge;
        rec.dir_coupler_strength = DIR_TEST_STRENGTH;
        rec.grain_amount = 0.0;
        let ctx = SpatialContext::from_recipe(&rec, w, h, rec.film_stock, None);
        let sp = apply_spatial_filters_with_context_cpu(rg_edge.clone(), w, h, &rec, ctx);
        let row = &sp[(h / 2) * w..(h / 2 + 1) * w];
        spread_scores.push(
            (0..(w / 2 - 1))
                .map(|x| (row[x][0] - DIR_EDGE_LEFT[0]).abs())
                .sum::<f32>(),
        );

        let u = FilmSimUniforms::from_recipe(&rec, (DIR_FRAME_W, DIR_FRAME_H), rec.film_stock)
            .with_scene_linear_rec2020(rec.temperature, rec.tint);
        assert_float_plane_parity(
            gpu_pipe.as_ref(),
            &rg_edge,
            (DIR_FRAME_W, DIR_FRAME_H),
            &rec,
            None,
            u,
            "gauge DIR",
        );
    }
    assert!(
        spread_scores[0] <= spread_scores[1] && spread_scores[1] < spread_scores[2],
        "{spread_scores:?}"
    );
    assert_stock_default_uniform_gauge_dir_parity(gpu_pipe.as_ref(), &rg_edge);
}

fn assert_stock_default_uniform_gauge_diffusion_parity(
    pipe_opt: Option<&FilmicComputePipeline>,
    spec_plane: &[[f32; 3]],
) {
    let dims = (DIFF_W, DIFF_H);
    let w = DIFF_W as usize;
    let sunday_lut = resolve_active_lut_33(Some(FilmStockId::SundayMorning));
    let sunday_lut_slice = sunday_lut.as_deref().map(Vec::as_slice);

    for is_raw in [false, true] {
        let rec = diffusion_test_recipe(is_raw);
        let in_plane = if is_raw {
            spec_plane.to_vec()
        } else {
            build_pupil_catchlight_plane(
                w,
                f32::from(PUPIL_SRGB_U8) / U8_MAX_F32,
                1.0,
                SPOT_SIZE_2X2,
            )
        };
        assert_stock_default_float_plane_gauge_overrides(
            pipe_opt,
            &in_plane,
            dims,
            &rec,
            sunday_lut_slice,
            "StockDefault uniform gauge diffusion",
        );
    }

    let tiled_dims = (DIR_FRAME_W, DIR_FRAME_H);
    let sdr_diff_rec = diffusion_test_recipe(false);
    let mut sdr_catchlight =
        vec![PUPIL_SRGB_U8; (DIR_FRAME_W as usize) * (DIR_FRAME_H as usize) * RGB_CHANNELS];
    let center_off = ((DIR_FRAME_H as usize / 2) * (DIR_FRAME_W as usize)
        + (DIR_FRAME_W as usize / 2))
        * RGB_CHANNELS;
    sdr_catchlight[center_off..center_off + RGB_CHANNELS].fill(CATCHLIGHT_SRGB_U8);
    assert_stock_default_tiled_rgb_gauge_overrides(
        pipe_opt,
        &sdr_catchlight,
        tiled_dims,
        &sdr_diff_rec,
        sunday_lut_slice,
        "tiled StockDefault uniform gauge diffusion",
    );
}

#[test]
fn s75_2_flux_conserving_multiscale_physical_diffusion_and_gpu_cpu_parity() {
    let (w, h) = (DIFF_W as usize, DIFF_H as usize);
    let win = CpuTileWindow::full_frame(DIFF_W, DIFF_H);
    let gpu_pipe = test_gpu_pipeline();

    for srgb_u8 in [UNIFORM_NEUTRAL_SRGB, UNIFORM_WARM_SRGB, UNIFORM_COOL_SRGB] {
        let srgb_f = srgb_u8.map(|b| f32::from(b) / U8_MAX_F32);
        let lin_f = srgb_f.map(iec_61966_2_1_eotf);
        for (is_raw, patch_val) in [(false, srgb_f), (true, lin_f)] {
            let rec = diffusion_test_recipe(is_raw);
            let ctx = SpatialContext::from_recipe(&rec, w, h, rec.film_stock, None);
            let out =
                evaluate_pregrade_optics_and_spatial_cpu(&vec![patch_val; w * h], win, &rec, ctx);
            for px in &out {
                for ch in 0..RGB_CHANNELS {
                    assert!((px[ch] - patch_val[ch]).abs() < FLAT_FIELD_MAX_DRIFT);
                }
            }
            if srgb_u8 == UNIFORM_NEUTRAL_SRGB && !is_raw {
                let c_star = srgb01_to_cielab_chroma(out[DIFF_CENTER * w + DIFF_CENTER]);
                assert!(
                    c_star < MAX_UNIFORM_CIELAB_CHROMA,
                    "Uniform [180] CIE C*={c_star}"
                );
            }
        }
    }

    let step_plane: Vec<[f32; 3]> = (0..h)
        .flat_map(|_| {
            (0..w).map(|x| {
                [if x < w / 2 {
                    SHADOW_ADJ_DARK_LIN
                } else {
                    SHADOW_ADJ_BRIGHT_LIN
                }; 3]
            })
        })
        .collect();
    let diff_raw_rec = diffusion_test_recipe(true);
    let raw_ctx = SpatialContext::from_recipe(&diff_raw_rec, w, h, diff_raw_rec.film_stock, None);
    let step_out =
        evaluate_pregrade_optics_and_spatial_cpu(&step_plane, win, &diff_raw_rec, raw_ctx);
    assert!(step_out[DIFF_CENTER * w + (w / 2 - 1)][1] > SHADOW_ADJ_DARK_LIN);
    assert!(step_out[DIFF_CENTER * w + (w / 2)][1] < SHADOW_ADJ_BRIGHT_LIN);
    let flux_in: f32 = step_plane.iter().map(|p| p[1]).sum();
    let flux_out: f32 = step_out.iter().map(|p| p[1]).sum();
    assert!((flux_out - flux_in).abs() / flux_in < FLUX_CONSERVATION_REL_TOL);

    let mut spec_plane = vec![[PUPIL_RAW_LIN; 3]; w * h];
    spec_plane[DIFF_CENTER * w + DIFF_CENTER] = [CATCHLIGHT_RAW_LIN; 3];
    let spec_out =
        evaluate_pregrade_optics_and_spatial_cpu(&spec_plane, win, &diff_raw_rec, raw_ctx);
    let inner_halo = spec_out[DIFF_CENTER * w + (DIFF_CENTER + 1)];
    let outer_halo = spec_out[DIFF_CENTER * w + (DIFF_CENTER + OUTER_HALO_DIST)];
    assert!(
        inner_halo[2] > inner_halo[0],
        "Inner halo (d=1px) must be cool (B > R): {inner_halo:?}"
    );
    assert!(
        outer_halo[0] > outer_halo[2],
        "Outer halo (d=2px) must be warm (R > B): {outer_halo:?}"
    );

    for is_raw in [false, true] {
        let rec = diffusion_test_recipe(is_raw);
        let in_plane = if is_raw {
            spec_plane.clone()
        } else {
            build_pupil_catchlight_plane(
                w,
                f32::from(PUPIL_SRGB_U8) / U8_MAX_F32,
                1.0,
                SPOT_SIZE_2X2,
            )
        };
        let mut u = FilmSimUniforms::from_recipe(&rec, (DIFF_W, DIFF_H), None);
        if is_raw {
            u = u.with_scene_linear_rec2020(rec.temperature, rec.tint);
        }
        assert_float_plane_parity(
            gpu_pipe.as_ref(),
            &in_plane,
            (DIFF_W, DIFF_H),
            &rec,
            None,
            u,
            "diffusion",
        );
    }
    assert_stock_default_uniform_gauge_diffusion_parity(gpu_pipe.as_ref(), &spec_plane);
}

fn assert_mono_contrast_filter_working_space_and_parity() {
    for &mf in MonoContrastFilter::all() {
        let (got, spec) = (
            mf.channel_weights_rec2020(),
            mf.spectral_glass_filter().monochrome_weights_rec2020(),
        );
        for ch in 0..RGB_CHANNELS {
            assert!((got[ch] - spec[ch]).abs() < IDENTITY_TOL);
        }
    }
    assert!(
        (MonoContrastFilter::Red.channel_weights_rec2020()[0]
            - MonoContrastFilter::Red.channel_weights()[0])
            .abs()
            > MIN_REC2020_VS_709_DIFF
    );

    let gpu_pipe = test_gpu_pipeline();
    let bw_stock = Some(FilmStockId::ClassicBw);
    let bw_lut = resolve_active_lut_33(bw_stock);
    let bw_lut_slice = bw_lut.as_deref().map(Vec::as_slice);
    let raw_strip = [
        ORTHO_PURE_RED,
        ORTHO_CYAN_SKY,
        [MIDTONE_DARK; 3],
        [MIDTONE_BRIGHT; 3],
    ];
    for &mf in MonoContrastFilter::all() {
        let mut sdr_rec = preset_for_stock(FilmStockId::ClassicBw)
            .recipe
            .for_rgb_input();
        sdr_rec.grain_amount = 0.0;
        sdr_rec.vignette_amount = 0.0;
        sdr_rec.mono_contrast_filter = mf;
        let cpu_sdr = cpu_grade_rgb_reference(&SDR_MONO_STRIP, MONO_W, MONO_H, &sdr_rec, bw_stock);
        if let Some(pipe) = &gpu_pipe {
            let gpu_sdr = pipe
                .process_rgb(&SDR_MONO_STRIP, MONO_W, MONO_H, &sdr_rec, bw_lut_slice)
                .expect("SDR mono");
            assert!(max_u8_diff(&cpu_sdr, &gpu_sdr) <= MAX_PARITY_LSB);
        }
        let mut raw_rec = sdr_rec.for_raw_input();
        raw_rec.mono_contrast_filter = mf;
        let raw_u = FilmSimUniforms::from_recipe(&raw_rec, (MONO_W, MONO_H), bw_stock)
            .with_scene_linear_rec2020(raw_rec.temperature, raw_rec.tint);
        assert_float_plane_parity(
            gpu_pipe.as_ref(),
            &raw_strip,
            (MONO_W, MONO_H),
            &raw_rec,
            bw_lut_slice,
            raw_u,
            "RAW mono",
        );
    }
}

#[test]
fn s75_2_spectral_glass_filter_41_band_physics_and_mono_working_space_parity() {
    for mat in [
        SpectralGlassFilter::None.spectral_filter_matrix_rec2020(),
        SpectralGlassFilter::None.spectral_filter_matrix_rec709(),
    ] {
        for (r, row) in mat.iter().enumerate() {
            for (c, &val) in row.iter().enumerate() {
                assert!((val - if r == c { 1.0 } else { 0.0 }).abs() < IDENTITY_TOL);
            }
        }
    }
    for probe in [
        [1.0_f32, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.42, 0.61, 0.27],
    ] {
        let rt_2020 = reflectance_41_to_rgb_rec2020(&rgb_to_reflectance_41_rec2020(probe));
        let rt_709 = reflectance_41_to_rgb_rec709(&rgb_to_reflectance_41_rec709(probe));
        for ch in 0..RGB_CHANNELS {
            assert!((rt_2020[ch] - probe[ch]).abs() < IDENTITY_TOL);
            assert!((rt_709[ch] - probe[ch]).abs() < IDENTITY_TOL);
        }
    }

    let luma_2020 = [REC2020_LUMA_R, REC2020_LUMA_G, REC2020_LUMA_B];
    let luma_709 = [LUMA_R, LUMA_G, LUMA_B];
    let d65_grey = [MIDTONE_BRIGHT; 3];
    for &flt in SpectralGlassFilter::all() {
        assert!(
            (dot3(luma_2020, flt.apply_color_filter_rec2020(d65_grey)) - MIDTONE_BRIGHT).abs()
                < IDENTITY_TOL
        );
        assert!(
            (dot3(luma_709, flt.apply_color_filter_rec709(d65_grey)) - MIDTONE_BRIGHT).abs()
                < IDENTITY_TOL
        );
        for w in [
            flt.monochrome_weights_rec2020(),
            flt.monochrome_weights_rec709(),
        ] {
            assert!(w[0] >= 0.0 && w[1] >= 0.0 && w[2] >= 0.0);
            assert!((w[0] + w[1] + w[2] - 1.0).abs() < WEIGHT_SUM_TOL);
        }
    }

    let w_ortho = SpectralGlassFilter::Orthochromatic580.monochrome_weights_rec2020();
    assert!(
        dot3(w_ortho, ORTHO_PURE_RED) < dot3(luma_2020, ORTHO_PURE_RED) * ORTHO_RED_ATTEN_MAX_RATIO
    );
    assert!(dot3(w_ortho, ORTHO_CYAN_SKY) > dot3(luma_2020, ORTHO_CYAN_SKY) + ORTHO_SKY_MIN_LIFT);

    let spd_589: [f64; SPECTRAL_BAND_COUNT] = std::array::from_fn(|k| {
        let lam = SPECTRAL_MIN_WAVELENGTH_NM
            + f64::from(u16::try_from(k).unwrap_or(0)) * SPECTRAL_STEP_WAVELENGTH_NM;
        let d = (lam - SODIUM_CENTER_NM) / SODIUM_SIGMA_NM;
        (-HALF_F64 * d * d).exp()
    });
    let spd_warm: [f64; SPECTRAL_BAND_COUNT] = std::array::from_fn(|k| {
        let lam = SPECTRAL_MIN_WAVELENGTH_NM
            + f64::from(u16::try_from(k).unwrap_or(0)) * SPECTRAL_STEP_WAVELENGTH_NM;
        lam.powi(PLANCK_WAVELENGTH_POWER)
            / ((PLANCK_C2_NM_K / (lam * TUNGSTEN_WARM_TEMP_K)).exp() - 1.0)
    });
    let t_589 = SpectralGlassFilter::DidymiumSodiumNotch.filter_spd_41_luminance_ratio(&spd_589);
    let t_warm = SpectralGlassFilter::DidymiumSodiumNotch.filter_spd_41_luminance_ratio(&spd_warm);
    assert!(t_589 * DIDYMIUM_MIN_REJECTION_RATIO < t_warm);
    assert!(
        SpectralGlassFilter::DidymiumSodiumNotch.transmittance_41()[SODIUM_BAND_INDEX]
            < MAX_SODIUM_BAND_TRANSMITTANCE
    );

    assert_mono_contrast_filter_working_space_and_parity();
}
