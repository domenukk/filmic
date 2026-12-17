//! Track `S79.4` end-to-end GPU + `wide::f32x8` CPU SIMD verification suite:
//! 1. Linear pre-tonemap 7-octave `OpticalMistProfile` PSF (`scale`, `warmth`, `log2` stop curve,
//!    unbounded HDR specular bloom, `< 1e-5` flat-field neutrality, `< 1e-3` flux conservation,
//!    `0-ULP` identity at `<= 0.0`, `<= 1 LSB` GPU↔CPU parity, and `crates/lens-optics` `SSoT`).
//! 2. Non-linear 41-band (`380..=780 nm`) algebraic-sigmoid spectral upsampling, parametric
//!    `SpectralCustomFilter` (`Bandpass`/`Shortpass`/`Longpass`/`Notch`), and wired GPU+CPU
//!    `589 nm` `DidymiumSodiumNotch` emission suppression.
//! 3. `DirCouplerMode::FullDensityNeutralPreserving` + 1D fold-safe `256`-entry `DirNeutralWarpLut`
//!    (`dirlut`) preserving neutral H&D contrast `< 1e-4` while boosting flat chromatic purity.
//! 4. Clean-room Apache-2.0 analytical spectral negative -> `3400 K` enlarger CMY dichroic +
//!    preflash -> RA-4 print paper cascade, pre-halation micro-scatter, and multi-bounce (`1..=6`)
//!    `(raw + hs * hal) / (1 + hs)` energy-conserving halation (`<= 1 LSB` GPU↔CPU parity).
//! 5. Pre-optics negative-scan stage-order fix (halation/mist/DIR react to positive highlights, not
//!    clear film base), all 7 `NegativeScanConfig` `FilmRecipe` calibration parameters, and robust
//!    trimmed-median `wide::f32x8` `sample_negative_film_border_dmin_simd`.

mod s79_4_test_support;

use filmic_engine::{
    color_science::{
        DirCouplerMode, DirNeutralWarpLut, MAX_MIST_PYRAMID_OCTAVES, MultiscalePyramidConfig,
        NegativeScanConfig, OpticalMistParams, OpticalMistProfile, PREFLASH_DISABLED_EV,
        SpectralCustomFilter, SpectralEmulsionMode, SpectralEnlargerConfig, SpectralFilterShape,
        SpectralGlassFilter, analytical_cmy_dye_absorption_41,
        analytical_negative_sensitivities_41, apply_dir_coupler_plane_scaled_with_mode_cpu,
        apply_multiscale_pyramid_cpu, apply_optical_mist_psf_plane_with_params,
        apply_pre_halation_micro_scatter_pixel, apply_spectral_emulsion_cascade_pixel,
        apply_spectral_emulsion_cascade_plane_simd,
        apply_spectral_transmittance_41_nonlinear_rec2020, dir_forward_neutral_density,
        enlarger_lamp_3400k_spd_41, evaluate_spectral_emulsion_cascade_41band_rec2020,
        invert_dir_neutral_density_closed_form_scalar, mist_commercial_stop_curve,
        monochromatic_rec2020_chromaticity_nm, reflectance_41_to_rgb_rec709,
        reflectance_41_to_rgb_rec2020, rgb_to_spectral_sigmoid_41_rec709,
        rgb_to_spectral_sigmoid_41_rec2020, sample_negative_film_border_dmin_default_border_simd,
        sample_negative_film_border_dmin_simd,
    },
    constants::{
        DIR_FULL_DENSITY_COUPLING, DIR_MATRIX_ROW_SUM, DIR_WARP_LUT_MAX_DENSITY, DIR_WARP_LUT_SIZE,
        FILM_GAUGE_FULL_FRAME_35_MM, REC2020_LUMA_B, REC2020_LUMA_G, REC2020_LUMA_R, RGB_CHANNELS,
        SPECTRAL_BAND_COUNT,
    },
    cpu_reference::{
        cpu_grade_float_plane_with_uniforms_reference, cpu_grade_rgb_with_uniforms_reference,
        cpu_grade_scene_rec2020_plane_with_noise_reference,
    },
    gpu_compute_kernels::FilmSimUniforms,
    recipe::{
        FilmRecipe, HalationResponseMode, sanitize_recipe,
        sparse_link::{SparseRecipeDelta, to_sparse_link_json},
    },
};
use s79_4_test_support::{
    C41_TEST_DMIN, CHROMATIC_FLAT_PATCH, COMMERCIAL_MIST_STOPS, D65_LUMA_COMP_EPS, DARK_BG_LINEAR,
    DIRLUT_CLOSED_FORM_EPS, DIRLUT_NEUTRAL_EPS, DMIN_BORDER_ROWS, DMIN_H, DMIN_RECOVERY_EPS,
    DMIN_W, FAR_HALO_OFFSET_PX, FLAT_FIELD_NEUTRAL_EPS, FLUX_CONSERVATION_REL_EPS,
    GPU_CPU_HAL_FLOAT_EPS, GPU_CPU_PYR_FLOAT_EPS, GRADE_H, GRADE_W, HDR_SPECULAR_LINEAR,
    IMPULSE_DIM, MAX_PARITY_LSB, MIST_H, MIST_W, NEAR_HALO_OFFSET_PX, NEG_MID_DENSITY,
    NEUTRAL_MID_PATCH, ODD_H, ODD_W, OUTER_RIM_OFFSET_PX, SDR_CLIPPED_SPECULAR, SIMD_SCALAR_EPS,
    SPECTRAL_ROUNDTRIP_EPS, SPECULAR_HALF_RADIUS, STOP_CURVE_EPS, build_center_specular_plane,
    build_contaminated_border_negative, build_negative_halation_polarity_plane,
    clean_linear_raw_recipe, custom_neg_config, max_plane_f32_diff, max_u8_diff,
    negative_transmittance_from_density, open_gpu_pipeline, rgb8_at, sum_plane_flux,
};

const EXPECTED_MAX_MIST_OCTAVES: usize = 7;
const TEST_MIST_STRENGTH: f32 = 1.0;
const WIDE_MIST_SCALE: f32 = 2.5;
const TIGHT_MIST_SCALE: f32 = 0.5;
const WARM_OFFSET_POS: f32 = 0.85;
const WARM_OFFSET_NEG: f32 = -0.85;
const SODIUM_NM: f64 = 589.0;
const GREEN_LASER_NM: f64 = 532.0;
const SKIN_BROADBAND_REC2020: [f32; RGB_CHANNELS] = [0.44, 0.33, 0.25];
const MIN_HDR_MIST_ADVANTAGE_U8: u8 = 12;
const MIN_NEG_HALATION_GLOW_U8: u8 = 8;
const MAX_BORDER_FALSE_HALO_U8: u8 = 2;
const FULL_FRAME_REF_LONG_EDGE_PX: u32 = 1080;

#[test]
fn s79_4_optical_mist_7octave_stop_curve_neutrality_flux_and_identity() {
    assert_eq!(MAX_MIST_PYRAMID_OCTAVES, EXPECTED_MAX_MIST_OCTAVES);
    assert_eq!(mist_commercial_stop_curve(0.0).to_bits(), 0.0_f32.to_bits());
    assert_eq!(
        mist_commercial_stop_curve(-0.5).to_bits(),
        0.0_f32.to_bits()
    );
    assert_eq!(
        mist_commercial_stop_curve(f32::NAN).to_bits(),
        0.0_f32.to_bits()
    );
    for (grade, expected) in COMMERCIAL_MIST_STOPS {
        let got = mist_commercial_stop_curve(grade);
        assert!(
            (got - expected).abs() <= STOP_CURVE_EPS,
            "commercial stop {grade} expected {expected}, got {got}"
        );
    }

    let (pipe, backend) = open_gpu_pipeline();
    let base_scene = build_center_specular_plane(
        ODD_W,
        ODD_H,
        DARK_BG_LINEAR,
        HDR_SPECULAR_LINEAR,
        SPECULAR_HALF_RADIUS,
    );
    for off_strength in [0.0_f32, -1.0, f32::NAN] {
        let mut cpu_copy = base_scene.clone();
        apply_optical_mist_psf_plane_with_params(
            &mut cpu_copy,
            (ODD_W as usize, ODD_H as usize),
            OpticalMistParams {
                profile: OpticalMistProfile::AtmosphericBloom,
                strength: off_strength,
                ..OpticalMistParams::default()
            },
        );
        for (a, b) in cpu_copy.iter().zip(&base_scene) {
            assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits), "0-ULP off mist");
        }
        let off_rec = FilmRecipe {
            optical_mist_strength: off_strength,
            ..clean_linear_raw_recipe()
        };
        let off_cfg =
            MultiscalePyramidConfig::from_recipe(&off_rec, (ODD_W, ODD_H), None, None, true);
        assert!(!off_cfg.is_active());
        let gpu_off = pipe
            .apply_multiscale_pyramid_f32(&base_scene, ODD_W, ODD_H, &off_cfg)
            .expect("GPU mist off");
        for (a, b) in gpu_off.iter().zip(&base_scene) {
            assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits), "{backend} 0-ULP");
        }
    }

    // Flat-field neutrality (< 1e-5) across all 4 profiles, scales, and warmth offsets on GPU+CPU.
    let flat = vec![CHROMATIC_FLAT_PATCH; (MIST_W * MIST_H) as usize];
    for profile in OpticalMistProfile::ALL {
        for warmth in [WARM_OFFSET_NEG, 0.0, WARM_OFFSET_POS] {
            let rec = FilmRecipe {
                optical_mist_profile: profile,
                optical_mist_strength: TEST_MIST_STRENGTH,
                optical_mist_scale: WIDE_MIST_SCALE,
                optical_mist_warmth: warmth,
                ..clean_linear_raw_recipe()
            };
            let cfg =
                MultiscalePyramidConfig::from_recipe(&rec, (MIST_W, MIST_H), None, None, true);
            let gpu_flat = pipe
                .apply_multiscale_pyramid_f32(&flat, MIST_W, MIST_H, &cfg)
                .expect("GPU flat mist");
            let cpu_flat = apply_multiscale_pyramid_cpu(&flat, MIST_W, MIST_H, &cfg);
            assert!(
                max_plane_f32_diff(&gpu_flat, &flat) < FLAT_FIELD_NEUTRAL_EPS,
                "{backend} {profile:?} warmth={warmth} flat drift >= 1e-5"
            );
            assert!(
                max_plane_f32_diff(&cpu_flat, &flat) < FLAT_FIELD_NEUTRAL_EPS,
                "CPU {profile:?} warmth={warmth} flat drift >= 1e-5"
            );
        }
    }
}

#[test]
fn s79_4_optical_mist_7octave_flux_conservation_and_far_reach() {
    let (pipe, backend) = open_gpu_pipeline();
    // Total flux conservation (< 1e-3) + wide 7-octave reach past legacy MAX_RADIUS=48 px!
    let impulse = build_center_specular_plane(
        IMPULSE_DIM,
        IMPULSE_DIM,
        DARK_BG_LINEAR,
        HDR_SPECULAR_LINEAR,
        SPECULAR_HALF_RADIUS,
    );
    let bloom_rec = FilmRecipe {
        optical_mist_profile: OpticalMistProfile::AtmosphericBloom,
        optical_mist_strength: 2.0,
        optical_mist_scale: WIDE_MIST_SCALE,
        ..clean_linear_raw_recipe()
    };
    let bloom_cfg = MultiscalePyramidConfig::from_recipe(
        &bloom_rec,
        (IMPULSE_DIM, IMPULSE_DIM),
        None,
        None,
        true,
    );
    let gpu_imp = pipe
        .apply_multiscale_pyramid_f32(&impulse, IMPULSE_DIM, IMPULSE_DIM, &bloom_cfg)
        .expect("GPU 7-octave impulse mist");
    let cpu_imp = apply_multiscale_pyramid_cpu(&impulse, IMPULSE_DIM, IMPULSE_DIM, &bloom_cfg);
    assert!(
        max_plane_f32_diff(&gpu_imp, &cpu_imp) < GPU_CPU_PYR_FLOAT_EPS,
        "{backend} 7-octave HDR mist GPU/CPU float mismatch"
    );
    let in_flux = sum_plane_flux(&impulse);
    let gpu_flux = sum_plane_flux(&gpu_imp);
    for ch in 0..RGB_CHANNELS {
        let rel = ((gpu_flux[ch] - in_flux[ch]) / in_flux[ch]).abs();
        assert!(
            rel < f64::from(FLUX_CONSERVATION_REL_EPS),
            "{backend} channel {ch} flux drift {rel:.6} >= {FLUX_CONSERVATION_REL_EPS}"
        );
    }
    let mid = (IMPULSE_DIM as usize) / 2;
    let far_px = gpu_imp[mid * (IMPULSE_DIM as usize) + mid + FAR_HALO_OFFSET_PX];
    assert!(
        far_px[0] > DARK_BG_LINEAR[0] + 1.0e-4,
        "7-octave bloom must extend smoothly past 48 px truncation (r=52 got {far_px:?})"
    );
}

#[test]
fn s79_4_pre_tonemap_hdr_mist_warmth_scale_and_lens_optics_ssot_parity() {
    let (pipe, backend) = open_gpu_pipeline();
    let hdr_scene = build_center_specular_plane(
        GRADE_W,
        GRADE_H,
        DARK_BG_LINEAR,
        HDR_SPECULAR_LINEAR,
        SPECULAR_HALF_RADIUS,
    );
    let sdr_clamped_scene = build_center_specular_plane(
        GRADE_W,
        GRADE_H,
        DARK_BG_LINEAR,
        SDR_CLIPPED_SPECULAR,
        SPECULAR_HALF_RADIUS,
    );
    let mist_rec = FilmRecipe {
        optical_mist_profile: OpticalMistProfile::AtmosphericBloom,
        optical_mist_strength: TEST_MIST_STRENGTH,
        optical_mist_scale: WIDE_MIST_SCALE,
        optical_mist_warmth: WARM_OFFSET_POS,
        ..clean_linear_raw_recipe()
    };
    let gpu_hdr =
        s79_4_test_support::gpu_grade_rec2020(&pipe, &hdr_scene, GRADE_W, GRADE_H, &mist_rec);
    let cpu_hdr = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &hdr_scene, GRADE_W, GRADE_H, &mist_rec, None, None,
    );
    assert!(
        max_u8_diff(&gpu_hdr, &cpu_hdr) <= MAX_PARITY_LSB,
        "{backend} pre-tonemap HDR mist GPU/CPU > 1 LSB"
    );
    let gpu_sdr_cap = s79_4_test_support::gpu_grade_rec2020(
        &pipe,
        &sdr_clamped_scene,
        GRADE_W,
        GRADE_H,
        &mist_rec,
    );
    let probe_x = GRADE_W / 2 + u32::try_from(NEAR_HALO_OFFSET_PX).expect("fits u32");
    let probe_y = GRADE_H / 2;
    let hdr_halo = rgb8_at(&gpu_hdr, GRADE_W, probe_x, probe_y);
    let sdr_halo = rgb8_at(&gpu_sdr_cap, GRADE_W, probe_x, probe_y);
    assert!(
        hdr_halo[0] >= sdr_halo[0].saturating_add(MIN_HDR_MIST_ADVANTAGE_U8),
        "unbounded HDR specular ({hdr_halo:?}) must bloom far beyond clamped 1.0 ({sdr_halo:?})"
    );

    // Verify `scale` widens outer halo and `warmth` shifts outer rim R/B ratio cleanly at 1080p
    // pitch (`33.3 µm/px`, so `SoftMicro`'s `130 µm` halo resolves across octaves 1..3).
    let eval_rim = |scale: f32, warmth: f32| -> [f32; RGB_CHANNELS] {
        let r = FilmRecipe {
            optical_mist_profile: OpticalMistProfile::SoftMicro,
            optical_mist_strength: TEST_MIST_STRENGTH,
            optical_mist_scale: scale,
            optical_mist_warmth: warmth,
            ..clean_linear_raw_recipe()
        };
        let c = MultiscalePyramidConfig::from_recipe(&r, (GRADE_W, GRADE_H), None, None, true)
            .with_full_long_edge_px(FULL_FRAME_REF_LONG_EDGE_PX);
        let out = pipe
            .apply_multiscale_pyramid_f32(&hdr_scene, GRADE_W, GRADE_H, &c)
            .expect("GPU scale/warmth probe");
        let w = GRADE_W as usize;
        out[(w / 2) * w + w / 2 + OUTER_RIM_OFFSET_PX]
    };
    let tight = eval_rim(TIGHT_MIST_SCALE, 0.0);
    let wide = eval_rim(WIDE_MIST_SCALE, 0.0);
    assert!(
        wide[1] > tight[1],
        "larger scale must increase outer rim: {wide:?} vs {tight:?}"
    );
    let warm_rim = eval_rim(WIDE_MIST_SCALE, WARM_OFFSET_POS);
    let cool_rim = eval_rim(WIDE_MIST_SCALE, WARM_OFFSET_NEG);
    assert!(
        warm_rim[0] / warm_rim[2].max(1.0e-6) > cool_rim[0] / cool_rim[2].max(1.0e-6),
        "positive warmth must warm outer specular rim ({warm_rim:?} vs {cool_rim:?})"
    );

    // Chained mist + halation + Tone Eq + 2-scale lens-optics SSoT diffusion/dehaze parity.
    let chained_rec = FilmRecipe {
        optical_mist_profile: OpticalMistProfile::ClassicMist,
        optical_mist_strength: 0.5,
        halation_amount: 0.45,
        local_tonemap_strength: 0.35,
        diffusion_amount: 0.45,
        dehaze_amount: 0.25,
        ..clean_linear_raw_recipe()
    };
    let u = FilmSimUniforms::from_recipe(&chained_rec, (GRADE_W, GRADE_H), None);
    let gpu_ch = pipe
        .process_float_plane_with_uniforms(&hdr_scene, GRADE_W, GRADE_H, &chained_rec, None, u)
        .expect("GPU chained mist+hal+diffusion+dehaze");
    let cpu_ch = cpu_grade_float_plane_with_uniforms_reference(
        &hdr_scene,
        GRADE_W,
        GRADE_H,
        &chained_rec,
        None,
        &u,
    );
    assert!(
        max_u8_diff(&gpu_ch, &cpu_ch) <= MAX_PARITY_LSB,
        "{backend} chained mist+halation+lens_optics SSoT parity > 1 LSB"
    );
}

#[test]
fn s79_4_nonlinear_41band_spectral_upsampling_custom_filter_and_sodium_notch_parity() {
    // 1. Clean-room non-linear 41-band sigmoid-basis spectral upsampling invariants.
    let gray_spd = rgb_to_spectral_sigmoid_41_rec2020(NEUTRAL_MID_PATCH);
    for &s in &gray_spd {
        assert!((s - NEUTRAL_MID_PATCH[0]).abs() < FLAT_FIELD_NEUTRAL_EPS);
    }
    let hdr_scale = 4.0_f32;
    let base_spd = rgb_to_spectral_sigmoid_41_rec2020(SKIN_BROADBAND_REC2020);
    let hdr_spd = rgb_to_spectral_sigmoid_41_rec2020(SKIN_BROADBAND_REC2020.map(|c| c * hdr_scale));
    for k in 0..SPECTRAL_BAND_COUNT {
        assert!((hdr_spd[k] - base_spd[k] * hdr_scale).abs() < SIMD_SCALAR_EPS);
    }
    for sample in [
        SKIN_BROADBAND_REC2020,
        [0.62, 0.14, 0.08],
        [0.12, 0.55, 0.18],
        [0.10, 0.22, 0.68],
        [0.52, 0.12, 0.56],
    ] {
        let spd2020 = rgb_to_spectral_sigmoid_41_rec2020(sample);
        assert!(spd2020.iter().all(|&v| v >= 0.0 && v.is_finite()));
        let rt = reflectance_41_to_rgb_rec2020(&spd2020);
        for c in 0..RGB_CHANNELS {
            assert!(
                (rt[c] - sample[c]).abs() < SPECTRAL_ROUNDTRIP_EPS,
                "Rec.2020 sigmoid round-trip {sample:?} -> {rt:?}"
            );
        }
        let spd709 = rgb_to_spectral_sigmoid_41_rec709(sample);
        let rt709 = reflectance_41_to_rgb_rec709(&spd709);
        for c in 0..RGB_CHANNELS {
            assert!((rt709[c] - sample[c]).abs() < SPECTRAL_ROUNDTRIP_EPS);
        }
    }
    let na589 = monochromatic_rec2020_chromaticity_nm(SODIUM_NM);
    let notch_t = SpectralGlassFilter::DidymiumSodiumNotch.transmittance_41();
    let na_nl = apply_spectral_transmittance_41_nonlinear_rec2020(na589, &notch_t, true);
    let skin_nl =
        apply_spectral_transmittance_41_nonlinear_rec2020(SKIN_BROADBAND_REC2020, &notch_t, true);
    let luma2020 =
        |p: [f32; 3]| REC2020_LUMA_R * p[0] + REC2020_LUMA_G * p[1] + REC2020_LUMA_B * p[2];
    assert!(
        luma2020(na_nl) < 0.55 * luma2020(na589),
        "non-linear 41-band sodium notch must deeply attenuate pure 589 nm: {na589:?} -> {na_nl:?}"
    );
    assert!(
        (luma2020(skin_nl) / luma2020(SKIN_BROADBAND_REC2020) - 1.0).abs() < 0.08,
        "non-linear 41-band sodium notch must preserve broadband skin: {skin_nl:?}"
    );

    // 2. Parametric SpectralCustomFilter across all 4 shapes + exposure compensation.
    for shape in [
        SpectralFilterShape::Bandpass,
        SpectralFilterShape::Shortpass,
        SpectralFilterShape::Longpass,
        SpectralFilterShape::Notch,
    ] {
        let cf_comp = SpectralCustomFilter {
            shape,
            lo_nm: 510.0,
            hi_nm: 560.0,
            lo_roll_nm: 10.0,
            hi_roll_nm: 12.0,
            floor: 0.05,
            strength: 1.0,
            compensate_exposure: true,
        };
        let cf_raw = SpectralCustomFilter {
            compensate_exposure: false,
            ..cf_comp
        };
        let m_comp = cf_comp.spectral_filter_matrix_rec2020();
        let m_raw = cf_raw.spectral_filter_matrix_rec2020();
        let white_comp: [f32; 3] = std::array::from_fn(|r| m_comp[r].iter().sum());
        let white_raw: [f32; 3] = std::array::from_fn(|r| m_raw[r].iter().sum());
        assert!((luma2020(white_comp) - 1.0).abs() < D65_LUMA_COMP_EPS);
        assert!(
            luma2020(white_raw) < 0.96,
            "{shape:?} uncompensated must reduce D65 flux"
        );
    }
}

#[test]
fn s79_4_gpu_cpu_didymium_sodium_notch_and_custom_narrowband_parity() {
    // 3. Production GPU + CPU DidymiumSodiumNotch and custom Notch/Bandpass parity (<= 1 LSB).
    let (pipe, backend) = open_gpu_pipeline();
    let na589 = monochromatic_rec2020_chromaticity_nm(SODIUM_NM);
    let green532 = monochromatic_rec2020_chromaticity_nm(GREEN_LASER_NM);
    let plane: Vec<[f32; 3]> = (0..(GRADE_W * GRADE_H))
        .map(|idx| match (idx % GRADE_W) * 4 / GRADE_W {
            0 => na589,
            1 => NEUTRAL_MID_PATCH,
            2 => SKIN_BROADBAND_REC2020,
            _ => green532,
        })
        .collect();
    let base_rec = clean_linear_raw_recipe();
    let mut matrix_only_rec = base_rec.clone();
    SpectralGlassFilter::DidymiumSodiumNotch.apply_to_recipe_matrix(&mut matrix_only_rec);
    let sodium_rec = FilmRecipe {
        spectral_glass_filter: SpectralGlassFilter::DidymiumSodiumNotch,
        ..base_rec.clone()
    };
    let base_gpu =
        s79_4_test_support::gpu_grade_rec2020(&pipe, &plane, GRADE_W, GRADE_H, &base_rec);
    let matrix_gpu =
        s79_4_test_support::gpu_grade_rec2020(&pipe, &plane, GRADE_W, GRADE_H, &matrix_only_rec);
    let notch_gpu =
        s79_4_test_support::gpu_grade_rec2020(&pipe, &plane, GRADE_W, GRADE_H, &sodium_rec);
    let cpu_ref = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &plane,
        GRADE_W,
        GRADE_H,
        &sodium_rec,
        None,
        None,
    );
    assert!(
        max_u8_diff(&notch_gpu, &cpu_ref) <= MAX_PARITY_LSB,
        "{backend} DidymiumSodiumNotch GPU/CPU > 1 LSB"
    );
    let na_before = rgb8_at(&base_gpu, GRADE_W, 4, GRADE_H / 2);
    let na_mat_only = rgb8_at(&matrix_gpu, GRADE_W, 4, GRADE_H / 2);
    let na_after = rgb8_at(&notch_gpu, GRADE_W, 4, GRADE_H / 2);
    let gray_before = rgb8_at(&base_gpu, GRADE_W, 20, GRADE_H / 2);
    let gray_mat_only = rgb8_at(&matrix_gpu, GRADE_W, 20, GRADE_H / 2);
    let gray_after = rgb8_at(&notch_gpu, GRADE_W, 20, GRADE_H / 2);
    let skin_mat_only = rgb8_at(&matrix_gpu, GRADE_W, 36, GRADE_H / 2);
    let skin_after = rgb8_at(&notch_gpu, GRADE_W, 36, GRADE_H / 2);
    assert!(
        na_after[0].saturating_add(25) < na_before[0]
            && na_after[0].saturating_add(20) < na_mat_only[0],
        "GPU DidymiumSodiumNotch must attenuate 589 nm beyond 3x3 matrix ({na_before:?} / mat={na_mat_only:?} -> {na_after:?})"
    );
    assert_eq!(
        gray_after, gray_mat_only,
        "purity-gated GPU sodium notch must be exact identity on D65 neutral ({gray_mat_only:?} -> {gray_after:?})"
    );
    assert_eq!(
        skin_after, skin_mat_only,
        "purity-gated GPU sodium notch must be exact identity on broadband skin ({skin_mat_only:?} -> {skin_after:?})"
    );
    let luma_u8 = |rgb: [u8; 3]| -> f32 {
        0.2126 * f32::from(rgb[0]) + 0.7152 * f32::from(rgb[1]) + 0.0722 * f32::from(rgb[2])
    };
    assert!(
        (luma_u8(gray_after) - luma_u8(gray_before)).abs() <= 4.0,
        "D65 exposure-compensated neutral luma drift too high ({gray_before:?} -> {gray_after:?})"
    );

    for shape in [SpectralFilterShape::Notch, SpectralFilterShape::Bandpass] {
        let custom_rec = FilmRecipe {
            spectral_custom_filter: Some(SpectralCustomFilter {
                shape,
                lo_nm: 520.0,
                hi_nm: 545.0,
                lo_roll_nm: 8.0,
                hi_roll_nm: 8.0,
                floor: 0.05,
                strength: 0.9,
                compensate_exposure: true,
            }),
            ..base_rec.clone()
        };
        let cg =
            s79_4_test_support::gpu_grade_rec2020(&pipe, &plane, GRADE_W, GRADE_H, &custom_rec);
        let cc = cpu_grade_scene_rec2020_plane_with_noise_reference(
            &plane,
            GRADE_W,
            GRADE_H,
            &custom_rec,
            None,
            None,
        );
        assert!(
            max_u8_diff(&cg, &cc) <= MAX_PARITY_LSB,
            "{backend} custom {shape:?} GPU/CPU > 1 LSB"
        );
    }
}

#[test]
fn s79_4_full_density_dir_couplers_and_fold_safe_256_dirlut_parity() {
    const DIR_STRENGTH: f32 = 1.25;
    const FLAT_RED: [f32; 3] = [0.68, 0.18, 0.16];

    // 1. 256-entry `dirlut` neutral round-trip (< 1e-4) + closed-form parity + fold merging.
    let lut = DirNeutralWarpLut::for_dir_coupler(DIR_STRENGTH);
    assert_eq!(lut.inverse_table.len(), DIR_WARP_LUT_SIZE);
    let alpha = DIR_STRENGTH * DIR_FULL_DENSITY_COUPLING * DIR_MATRIX_ROW_SUM;
    for step in 0..=200_u16 {
        let d = (f32::from(step) / 200.0) * 3.5;
        let y = dir_forward_neutral_density(d, alpha);
        let d_lut = lut.eval_scalar(y);
        let d_cf = invert_dir_neutral_density_closed_form_scalar(y, alpha);
        assert!(
            (d_lut - d).abs() < DIRLUT_NEUTRAL_EPS,
            "dirlut drift at d={d}: {d_lut}"
        );
        assert!((d_lut - d_cf).abs() < DIRLUT_CLOSED_FORM_EPS);
    }
    let folded_samples: [f32; DIR_WARP_LUT_SIZE] = std::array::from_fn(|i| {
        let x = (f32::from(u16::try_from(i).expect("u16")) / 255.0) * DIR_WARP_LUT_MAX_DENSITY;
        x - 0.35 * (2.2 * x).sin()
    });
    let folded_lut =
        DirNeutralWarpLut::from_forward_samples(&folded_samples, DIR_WARP_LUT_MAX_DENSITY, 0.0);
    for pair in folded_lut.inverse_table.windows(2) {
        assert!(pair[0].is_finite() && pair[1].is_finite() && pair[1] >= pair[0]);
    }

    // 2. Neutral gray invariance (< 1e-4) + flat chromatic purity boost + GPU/CPU <= 1 LSB.
    let gray_levels = [0.02_f32, 0.08, 0.18, 0.42, 0.78, 1.0];
    for &g in &gray_levels {
        let patch = vec![[g, g, g]; 16 * 8];
        let edge_out = apply_dir_coupler_plane_scaled_with_mode_cpu(
            &patch,
            (16, 8),
            DIR_STRENGTH,
            1.0,
            DirCouplerMode::EdgeOnly,
        );
        assert_eq!(edge_out[0].map(f32::to_bits), [g, g, g].map(f32::to_bits));
        let full_out = apply_dir_coupler_plane_scaled_with_mode_cpu(
            &patch,
            (16, 8),
            DIR_STRENGTH,
            1.0,
            DirCouplerMode::FullDensityNeutralPreserving,
        );
        for c in 0..RGB_CHANNELS {
            assert!(
                (full_out[0][c] - g).abs() < DIRLUT_NEUTRAL_EPS,
                "full-density DIR shifted neutral gray {g} -> {:?}",
                full_out[0]
            );
        }
    }
    let red_patch = vec![FLAT_RED; 16 * 8];
    let red_full = apply_dir_coupler_plane_scaled_with_mode_cpu(
        &red_patch,
        (16, 8),
        DIR_STRENGTH,
        1.0,
        DirCouplerMode::FullDensityNeutralPreserving,
    )[0];
    assert!(
        (red_full[0] - red_full[1]) > (FLAT_RED[0] - FLAT_RED[1]) + 0.12,
        "full-density DIR must boost flat red purity: {FLAT_RED:?} -> {red_full:?}"
    );
}

#[test]
fn s79_4_full_density_dir_couplers_gpu_cpu_parity() {
    const DIR_STRENGTH: f32 = 1.25;
    const FLAT_RED: [f32; 3] = [0.68, 0.18, 0.16];
    const FLAT_GREEN: [f32; 3] = [0.16, 0.62, 0.18];
    let (pipe, backend) = open_gpu_pipeline();
    let quilt: Vec<[f32; 3]> = (0..(GRADE_W * GRADE_H))
        .map(
            |i| match ((i % GRADE_W) < GRADE_W / 2, (i / GRADE_W) < GRADE_H / 2) {
                (true, true) => NEUTRAL_MID_PATCH,
                (false, true) => FLAT_RED,
                (true, false) => FLAT_GREEN,
                (false, false) => [0.55, 0.55, 0.55],
            },
        )
        .collect();
    let edge_rec = FilmRecipe {
        dir_coupler_strength: DIR_STRENGTH,
        dir_coupler_mode: DirCouplerMode::EdgeOnly,
        ..clean_linear_raw_recipe()
    };
    let full_rec = FilmRecipe {
        dir_coupler_mode: DirCouplerMode::FullDensityNeutralPreserving,
        ..edge_rec.clone()
    };
    let u_edge = FilmSimUniforms::from_recipe(&edge_rec, (GRADE_W, GRADE_H), None);
    let u_full = FilmSimUniforms::from_recipe(&full_rec, (GRADE_W, GRADE_H), None);
    let gpu_edge = pipe
        .process_float_plane_with_uniforms(&quilt, GRADE_W, GRADE_H, &edge_rec, None, u_edge)
        .expect("GPU EdgeOnly DIR");
    let gpu_full = pipe
        .process_float_plane_with_uniforms(&quilt, GRADE_W, GRADE_H, &full_rec, None, u_full)
        .expect("GPU FullDensity DIR");
    let cpu_full = cpu_grade_float_plane_with_uniforms_reference(
        &quilt, GRADE_W, GRADE_H, &full_rec, None, &u_full,
    );
    assert!(
        max_u8_diff(&gpu_full, &cpu_full) <= MAX_PARITY_LSB,
        "{backend} FullDensity DIR + dirlut GPU/CPU > 1 LSB"
    );
    assert_eq!(
        rgb8_at(&gpu_full, GRADE_W, 8, 8),
        rgb8_at(&gpu_edge, GRADE_W, 8, 8),
        "GPU dirlut must preserve flat neutral mid-gray identically"
    );
    let r_edge = rgb8_at(&gpu_edge, GRADE_W, 48, 8);
    let r_full = rgb8_at(&gpu_full, GRADE_W, 48, 8);
    assert!(
        i16::from(r_full[0]) - i16::from(r_full[1])
            > i16::from(r_edge[0]) - i16::from(r_edge[1]) + 10,
        "GPU FullDensity DIR must boost flat red saturation ({r_edge:?} -> {r_full:?})"
    );
}

#[test]
fn s79_4_spectral_emulsion_enlarger_cascade_and_energy_conserving_multibounce_halation() {
    // 1. Clean-room 41-band negative sensitivities, CMY dyes, 3400 K enlarger + CMY filtration.
    let lamp = enlarger_lamp_3400k_spd_41();
    assert!(
        lamp[30] > lamp[17] && lamp[17] > lamp[7],
        "3400 K Planckian SPD must rise into red"
    );
    let dyes = analytical_cmy_dye_absorption_41();
    let sens = analytical_negative_sensitivities_41();
    assert!(dyes[0][27] > dyes[0][16] && dyes[1][17] > dyes[1][27] && dyes[2][6] > dyes[2][17]);
    for ch_s in &sens {
        assert!((ch_s.iter().sum::<f64>() - 1.0).abs() < 1.0e-6);
    }

    let neutral_enl = SpectralEnlargerConfig::default();
    let p_dark = evaluate_spectral_emulsion_cascade_41band_rec2020([0.03; 3], &neutral_enl);
    let p_mid = evaluate_spectral_emulsion_cascade_41band_rec2020(NEUTRAL_MID_PATCH, &neutral_enl);
    let p_bright = evaluate_spectral_emulsion_cascade_41band_rec2020([0.90; 3], &neutral_enl);
    assert!(
        p_dark[1] < p_mid[1] && p_mid[1] < p_bright[1],
        "positive cascade monotonicity"
    );

    let yellow_enl = SpectralEnlargerConfig {
        filter_y: 0.45,
        ..neutral_enl
    };
    let p_y = evaluate_spectral_emulsion_cascade_41band_rec2020(NEUTRAL_MID_PATCH, &yellow_enl);
    assert!(
        p_y[2] > p_mid[2] + 0.05,
        "+Y RA-4 dichroic filter must increase blue print refl"
    );

    let flash_enl = SpectralEnlargerConfig {
        preflash_ev: -2.5,
        ..neutral_enl
    };
    let p_bright_flash = evaluate_spectral_emulsion_cascade_41band_rec2020([1.50; 3], &flash_enl);
    let p_bright_no_flash =
        evaluate_spectral_emulsion_cascade_41band_rec2020([1.50; 3], &neutral_enl);
    assert!(
        p_bright_flash[1] < p_bright_no_flash[1] - 0.02,
        "enlarger preflash must soften paper-white highlights"
    );

    // 2. GPU + CPU SIMD parity on AnalyticalPrintCascade + CMY dichroic + preflash (<= 1 LSB).
    let enl_cfg = SpectralEnlargerConfig {
        filter_c: 0.18,
        filter_m: 0.06,
        filter_y: 0.28,
        preflash_ev: -3.5,
        ..SpectralEnlargerConfig::default()
    };
    let mut simd_samples: Vec<[f32; 3]> = (0..19_u16)
        .map(|i| {
            let t = f32::from(i) / 18.0;
            [0.05 + 1.4 * t, 0.18 + 0.6 * t, 0.85 - 0.5 * t]
        })
        .collect();
    let scalar_ref: Vec<[f32; 3]> = simd_samples
        .iter()
        .map(|&p| apply_spectral_emulsion_cascade_pixel(p, &enl_cfg))
        .collect();
    apply_spectral_emulsion_cascade_plane_simd(&mut simd_samples, &enl_cfg);
    assert!(max_plane_f32_diff(&simd_samples, &scalar_ref) < SIMD_SCALAR_EPS);

    assert_eq!(
        apply_pre_halation_micro_scatter_pixel(NEUTRAL_MID_PATCH, [0.8; 3], 0.0),
        NEUTRAL_MID_PATCH
    );
    let ms = apply_pre_halation_micro_scatter_pixel([0.1; 3], [0.9; 3], 0.8);
    assert!(ms[0] > ms[2], "pre-halation micro-scatter biases warm/red");

    let (pipe, backend) = open_gpu_pipeline();
    let scene: Vec<[f32; 3]> = (0..(GRADE_W * GRADE_H))
        .map(|i| {
            let u = f32::from(u16::try_from(i % GRADE_W).expect("u16")) / 63.0;
            let v = f32::from(u16::try_from(i / GRADE_W).expect("u16")) / 63.0;
            [0.04 + 1.6 * u, 0.06 + 1.1 * v, 0.08 + 0.9 * (1.0 - 0.5 * u)]
        })
        .collect();
    let cascade_rec = FilmRecipe {
        spectral_emulsion_mode: SpectralEmulsionMode::AnalyticalPrintCascade,
        spectral_enlarger_config: Some(enl_cfg),
        ..clean_linear_raw_recipe()
    };
    let gpu_cas =
        s79_4_test_support::gpu_grade_rec2020(&pipe, &scene, GRADE_W, GRADE_H, &cascade_rec);
    let cpu_cas = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &scene,
        GRADE_W,
        GRADE_H,
        &cascade_rec,
        None,
        None,
    );
    assert!(
        max_u8_diff(&gpu_cas, &cpu_cas) <= MAX_PARITY_LSB,
        "{backend} SpectralEmulsionMode::AnalyticalPrintCascade GPU/CPU > 1 LSB"
    );
}

#[test]
fn s79_4_energy_conserving_multibounce_halation_gpu_cpu_parity() {
    let (pipe, _backend) = open_gpu_pipeline();
    // 3. Multi-bounce (1..=6) + EnergyConserving `(raw + hs * hal) / (1 + hs)` halation.
    let spec_plane = build_center_specular_plane(
        IMPULSE_DIM,
        IMPULSE_DIM,
        DARK_BG_LINEAR,
        HDR_SPECULAR_LINEAR,
        SPECULAR_HALF_RADIUS,
    );
    let hal1_rec = FilmRecipe {
        halation_amount: 0.9,
        halation_bounces: 1,
        halation_energy_conserving: HalationResponseMode::EnergyConserving,
        ..clean_linear_raw_recipe()
    };
    let hal6_rec = FilmRecipe {
        halation_bounces: 6,
        ..hal1_rec.clone()
    };
    let c1 = MultiscalePyramidConfig::from_recipe(
        &hal1_rec,
        (IMPULSE_DIM, IMPULSE_DIM),
        None,
        None,
        true,
    );
    let c6 = MultiscalePyramidConfig::from_recipe(
        &hal6_rec,
        (IMPULSE_DIM, IMPULSE_DIM),
        None,
        None,
        true,
    );
    let g1 = pipe
        .apply_multiscale_pyramid_f32(&spec_plane, IMPULSE_DIM, IMPULSE_DIM, &c1)
        .expect("hal1");
    let g6 = pipe
        .apply_multiscale_pyramid_f32(&spec_plane, IMPULSE_DIM, IMPULSE_DIM, &c6)
        .expect("hal6");
    let cpu6 = apply_multiscale_pyramid_cpu(&spec_plane, IMPULSE_DIM, IMPULSE_DIM, &c6);
    assert!(max_plane_f32_diff(&g6, &cpu6) < GPU_CPU_HAL_FLOAT_EPS);
    let mid = (IMPULSE_DIM as usize) / 2;
    let wide_idx = mid * (IMPULSE_DIM as usize) + mid + 24;
    assert!(
        g6[wide_idx][0] > g1[wide_idx][0] + 5.0e-4,
        "6-bounce halation must reach wider than 1-bounce"
    );

    let bright_flat = vec![[2.0_f32, 2.0, 2.0]; (GRADE_W * GRADE_H) as usize];
    let add_rec = FilmRecipe {
        halation_amount: 0.9,
        halation_bounces: 3,
        halation_energy_conserving: HalationResponseMode::Additive,
        ..clean_linear_raw_recipe()
    };
    let g_add = pipe
        .apply_multiscale_pyramid_f32(
            &bright_flat,
            GRADE_W,
            GRADE_H,
            &MultiscalePyramidConfig::from_recipe(&add_rec, (GRADE_W, GRADE_H), None, None, true),
        )
        .expect("additive halation");
    let g_ec = pipe
        .apply_multiscale_pyramid_f32(
            &bright_flat,
            GRADE_W,
            GRADE_H,
            &MultiscalePyramidConfig::from_recipe(&hal6_rec, (GRADE_W, GRADE_H), None, None, true),
        )
        .expect("energy-conserving halation");
    assert!(
        g_add[0][0] > 2.2,
        "legacy additive halation boosts uniform bright field"
    );
    assert!(
        g_ec[0][0] <= 2.0,
        "energy-conserving halation must never amplify uniform bright energy"
    );
}

#[test]
fn s79_4_negative_scan_stage_order_7param_calibration_and_border_dmin_simd() {
    let (pipe, backend) = open_gpu_pipeline();
    let neg_cfg = custom_neg_config();
    let neg_plane = build_negative_halation_polarity_plane(neg_cfg.dmin_rgb);

    // 1. P0 stage-order proof: halation triggers on dense negative highlight (positive white),
    //    NOT unexposed clear orange film base (positive black)!
    let neg_no_hal = FilmRecipe {
        negative_scan_config: Some(neg_cfg),
        ..clean_linear_raw_recipe()
    };
    let neg_with_hal = FilmRecipe {
        halation_amount: 0.90,
        ..neg_no_hal.clone()
    };
    let gpu_base =
        s79_4_test_support::gpu_grade_rec2020(&pipe, &neg_plane, GRADE_W, GRADE_H, &neg_no_hal);
    let gpu_hal =
        s79_4_test_support::gpu_grade_rec2020(&pipe, &neg_plane, GRADE_W, GRADE_H, &neg_with_hal);
    let cpu_hal = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &neg_plane,
        GRADE_W,
        GRADE_H,
        &neg_with_hal,
        None,
        None,
    );
    assert!(
        max_u8_diff(&gpu_hal, &cpu_hal) <= MAX_PARITY_LSB,
        "{backend} negative+halation GPU/CPU > 1 LSB"
    );
    // Left surround (22, 32) next to clear orange film-base (16, 32) must NOT glow with halation;
    // Right surround (54, 32) next to dense negative highlight (48, 32) MUST glow warmly!
    let left_delta = rgb8_at(&gpu_hal, GRADE_W, 22, 32)[0]
        .saturating_sub(rgb8_at(&gpu_base, GRADE_W, 22, 32)[0]);
    let right_delta = rgb8_at(&gpu_hal, GRADE_W, 54, 32)[0]
        .saturating_sub(rgb8_at(&gpu_base, GRADE_W, 54, 32)[0]);
    assert!(
        left_delta <= MAX_BORDER_FALSE_HALO_U8,
        "clear film border must NOT trigger halation (got +{left_delta} LSB)"
    );
    assert!(
        right_delta >= MIN_NEG_HALATION_GLOW_U8,
        "dense negative highlight MUST trigger positive halation glow (got +{right_delta} LSB)"
    );

    // Non-pyramid pregrade optics (DIR + diffusion) AND mist+halation + SDR negative parity.
    for extra in [
        FilmRecipe {
            dir_coupler_strength: 0.9,
            diffusion_amount: 0.65,
            ..neg_no_hal.clone()
        },
        FilmRecipe {
            optical_mist_strength: 1.0,
            halation_amount: 0.6,
            ..neg_no_hal.clone()
        },
    ] {
        let u = FilmSimUniforms::from_recipe(&extra, (GRADE_W, GRADE_H), None);
        let g = pipe
            .process_float_plane_with_uniforms(&neg_plane, GRADE_W, GRADE_H, &extra, None, u)
            .expect("GPU neg+optics");
        let c = cpu_grade_float_plane_with_uniforms_reference(
            &neg_plane, GRADE_W, GRADE_H, &extra, None, &u,
        );
        assert!(
            max_u8_diff(&g, &c) <= MAX_PARITY_LSB,
            "{backend} neg+optics parity > 1 LSB"
        );
    }
    let sdr_rec = neg_no_hal.for_rgb_input();
    let sdr_in = vec![120_u8; (GRADE_W * GRADE_H) as usize * RGB_CHANNELS];
    let sdr_u = FilmSimUniforms::from_recipe(&sdr_rec, (GRADE_W, GRADE_H), None);
    let sdr_g = pipe
        .process_rgb_with_uniforms(&sdr_in, GRADE_W, GRADE_H, &sdr_rec, None, sdr_u)
        .expect("GPU SDR neg");
    let sdr_c =
        cpu_grade_rgb_with_uniforms_reference(&sdr_in, GRADE_W, GRADE_H, &sdr_rec, None, &sdr_u);
    assert!(max_u8_diff(&sdr_g, &sdr_c) <= MAX_PARITY_LSB);
}

#[test]
fn s79_4_negative_scan_7param_calibration_gpu_cpu_parity() {
    let (pipe, _backend) = open_gpu_pipeline();
    let neg_cfg = custom_neg_config();
    // 2. Verify all 7 NegativeScanConfig params propagate from FilmRecipe -> GPU & CPU (<= 1 LSB).
    let mid_neg =
        vec![negative_transmittance_from_density(neg_cfg.dmin_rgb, [NEG_MID_DENSITY; 3]); 16 * 16];
    let eval_cfg = |cfg: NegativeScanConfig| -> [u8; 3] {
        let rec = FilmRecipe {
            negative_scan_config: Some(cfg),
            ..clean_linear_raw_recipe()
        };
        let u = FilmSimUniforms::from_recipe(&rec, (16, 16), None);
        let g = pipe
            .process_float_plane_with_uniforms(&mid_neg, 16, 16, &rec, None, u)
            .expect("g");
        let c = cpu_grade_float_plane_with_uniforms_reference(&mid_neg, 16, 16, &rec, None, &u);
        assert!(max_u8_diff(&g, &c) <= MAX_PARITY_LSB);
        rgb8_at(&g, 16, 8, 8)
    };
    let p0 = eval_cfg(neg_cfg);
    assert!(
        eval_cfg(NegativeScanConfig {
            print_exposure: 2.2,
            ..neg_cfg
        })[1]
            > p0[1] + 20
    );
    assert!(
        eval_cfg(NegativeScanConfig {
            density_offset: 0.25,
            ..neg_cfg
        })[1]
            < p0[1] - 20
    );
    assert!(
        eval_cfg(NegativeScanConfig {
            d_max: 1.65,
            ..neg_cfg
        })[1]
            < p0[1] - 20
    );
    assert!(
        eval_cfg(NegativeScanConfig {
            paper_gamma: 2.8,
            ..neg_cfg
        })[1]
            < p0[1] - 15
    );
    assert!(
        eval_cfg(NegativeScanConfig {
            dmin_rgb: [0.60, 0.49, 0.27],
            ..neg_cfg
        })[0]
            < p0[0] - 15
    );
    assert_ne!(
        eval_cfg(NegativeScanConfig {
            paper_shoulder: 1.8,
            print_exposure: 1.8,
            ..neg_cfg
        })[1],
        eval_cfg(NegativeScanConfig {
            paper_shoulder: 0.0,
            print_exposure: 1.8,
            ..neg_cfg
        })[1]
    );
    assert!(
        eval_cfg(NegativeScanConfig {
            paper_toe: 1.0,
            d_max: 0.65,
            paper_gamma: 0.9,
            ..neg_cfg
        })[1]
            > eval_cfg(NegativeScanConfig {
                paper_toe: 0.0,
                d_max: 0.65,
                paper_gamma: 0.9,
                ..neg_cfg
            })[1]
    );
}

#[test]
fn s79_4_border_dmin_simd_and_recipe_sparse_link_roundtrip() {
    let neg_cfg = custom_neg_config();
    // 3. Robust trimmed-median SIMD film-border Dmin sampler + JSON/sparse-link round-trip.
    let border_neg = build_contaminated_border_negative();
    let est = sample_negative_film_border_dmin_simd(
        &border_neg,
        (DMIN_W, DMIN_H),
        (0, 0, DMIN_W, DMIN_BORDER_ROWS),
    );
    let est_auto =
        sample_negative_film_border_dmin_default_border_simd(&border_neg, (DMIN_W, DMIN_H));
    for c in 0..RGB_CHANNELS {
        assert!(
            (est[c] - C41_TEST_DMIN[c]).abs() < DMIN_RECOVERY_EPS,
            "est={est:?}"
        );
        assert!(
            (est_auto[c] - C41_TEST_DMIN[c]).abs() < DMIN_RECOVERY_EPS,
            "auto={est_auto:?}"
        );
    }

    let rich = sanitize_recipe(FilmRecipe {
        optical_mist_profile: OpticalMistProfile::AtmosphericBloom,
        optical_mist_strength: 1.0,
        optical_mist_scale: 1.75,
        optical_mist_warmth: -0.25,
        spectral_glass_filter: SpectralGlassFilter::DidymiumSodiumNotch,
        negative_scan_config: Some(neg_cfg),
        dir_coupler_mode: DirCouplerMode::FullDensityNeutralPreserving,
        spectral_emulsion_mode: SpectralEmulsionMode::AnalyticalPrintCascade,
        spectral_enlarger_config: Some(SpectralEnlargerConfig {
            preflash_ev: PREFLASH_DISABLED_EV,
            filter_y: 0.2,
            ..SpectralEnlargerConfig::default()
        }),
        halation_bounces: 5,
        halation_energy_conserving: HalationResponseMode::EnergyConserving,
        ..FilmRecipe::default()
    });
    assert_eq!(rich.optical_mist_profile.slug(), "atmospheric-bloom");
    let json = rich.to_json().expect("serialize recipe");
    assert_eq!(
        FilmRecipe::from_json(&json).expect("deserialize recipe"),
        rich
    );
    let sparse = to_sparse_link_json(&rich).expect("sparse link");
    let delta: SparseRecipeDelta = serde_json::from_str(&sparse).expect("parse sparse delta");
    assert_eq!(delta.into_recipe(), rich);
    assert!((FILM_GAUGE_FULL_FRAME_35_MM - 36.0).abs() < STOP_CURVE_EPS);
}
