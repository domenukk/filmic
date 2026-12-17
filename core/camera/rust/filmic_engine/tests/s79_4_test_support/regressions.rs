//! Round-2 adversarial regression tests verifying Fixes #2–#6 (Fix #1 `exposure_match` lives in
//! `gpu_compute_pipeline::exposure_match::tests` alongside its resident-session harness).

use filmic_engine::{
    cli::lut_ops::export_lut_with_options,
    color_science::{
        NegativeScanConfig, OpticalMistProfile, PREFLASH_DISABLED_EV, SpectralCustomFilter,
        SpectralEmulsionMode, SpectralEnlargerConfig, SpectralFilterShape, SpectralGlassFilter,
        apply_spectral_emulsion_cascade_pixel, invert_dir_neutral_density_closed_form_scalar,
        invert_dir_neutral_density_closed_form_simd, monochromatic_rec2020_chromaticity_nm,
        project_mist_for_burt_adelson_pyramid,
        sample_negative_film_border_dmin_default_border_simd,
        sample_negative_film_border_dmin_simd,
    },
    constants::{
        PYRAMID_L5_FIR_HALO_PX, PYRAMID_MAX_OCTAVES, RGB_CHANNELS, RGBA_F32_BYTES_PER_PIXEL,
    },
    cpu_reference::cpu_grade_scene_rec2020_plane_with_noise_reference,
    gpu_compute_kernels::{FILM_SIM_UNIFORMS_BYTES, FilmSimUniforms},
    optics::{backproject_tile_source_roi, required_source_blur_halo_px, required_spatial_halo_px},
    recipe::{FilmRecipe, HalationResponseMode},
    tiling::{expand_and_align_roi_for_pyramid_bounded, plan_tiles_for_recipe},
};
use wide::f32x8;

use super::{
    DARK_BG_LINEAR, GRADE_H, GRADE_W, MAX_PARITY_LSB, NEUTRAL_MID_PATCH, clean_linear_raw_recipe,
    gpu_grade_rec2020, max_u8_diff, open_gpu_pipeline, rgb8_at,
};

const BORDER_W: usize = 32;
const BORDER_H: usize = 24;
const VALID_NON_DEFAULT_DMIN: [f32; RGB_CHANNELS] = [0.62, 0.37, 0.19];
const EXTREME_DIR_YS: [f32; 4] = [1.0e20, 1.0e30, 1.0e37, f32::MAX];
const EXTREME_DIR_ALPHAS: [f32; 2] = [1.25, 50.0];
const MIB: u64 = 1024 * 1024;
const FRAME_50MP_DIMS: (u32, u32) = (8_192, 6_144);
const FRAME_12MP_DIMS: (u32, u32) = (4_000, 3_000);
const MAX_MOBILE_32M_RAW_TILES: usize = 200;
const EXPECTED_DESKTOP_256M_TILE_SIDE: u32 = 2_880;
const PYRAMID_L6_ALIGN_PX: u32 = 64;
const TILED_STRIP_W: u32 = 1_536;
const TILED_STRIP_H: u32 = 256;
const SUBFRAME_PARITY_LIMIT_BYTES: u64 = 24 * MIB;
const BRIGHT_SUN_LINEAR: [f32; RGB_CHANNELS] = [40.0, 38.0, 34.0];
const GREEN_NOTCH_NM: f64 = 532.0;
const EXPECTED_UBO_BYTES_S794: usize = 256;
const PREFLASH_DEEP_EV: f32 = -14.0;
const PREFLASH_MID_EV: f32 = -12.0;
const PREFLASH_EV_TOL: f32 = 1.0e-3;
const ENLARGER_FIELD_TOL: f32 = 3.0e-3;
const SIMD_PARITY_REL_TOL: f32 = 1.0e-5;

fn default_c41_dmin() -> [f32; RGB_CHANNELS] {
    NegativeScanConfig::DEFAULT_C41_ORANGE_MASK.dmin_rgb
}

#[test]
fn s79_4_border_dmin_rejects_empty_oob_zero_nan_and_dir_inverse_never_overflows() {
    let default_dmin = default_c41_dmin();
    let valid_plane = vec![VALID_NON_DEFAULT_DMIN; BORDER_W * BORDER_H];
    for bad_roi in [
        (0, 0, 0, 0),
        (0, 0, 8, 0),
        (0, 0, 0, 4),
        (BORDER_W, 0, 4, 4),
        (0, BORDER_H, 4, 4),
        (BORDER_W + 10, BORDER_H + 10, 4, 4),
    ] {
        assert_eq!(
            sample_negative_film_border_dmin_simd(&valid_plane, (BORDER_W, BORDER_H), bad_roi),
            default_dmin,
            "empty or OOB ROI {bad_roi:?} must return DEFAULT_C41_DMIN without clamping into image"
        );
    }
    assert_eq!(
        sample_negative_film_border_dmin_default_border_simd(&[], (0, 0)),
        default_dmin
    );

    for bad_px in [
        [0.0, 0.0, 0.0],
        [-0.25, -1.0, 0.0],
        [f32::NAN, f32::NAN, f32::NAN],
        [f32::INFINITY, f32::NEG_INFINITY, f32::NAN],
    ] {
        let bad_plane = vec![bad_px; BORDER_W * BORDER_H];
        assert_eq!(
            sample_negative_film_border_dmin_simd(&bad_plane, (BORDER_W, BORDER_H), (0, 0, 16, 4)),
            default_dmin,
            "degenerate border {bad_px:?} must return DEFAULT_C41_DMIN (never 1e-4)"
        );
    }

    for &alpha in &EXTREME_DIR_ALPHAS {
        for &y in &EXTREME_DIR_YS {
            let inv = invert_dir_neutral_density_closed_form_scalar(y, alpha);
            assert!(
                inv.is_finite() && inv > 0.0,
                "DIR inverse overflowed at y={y:e}, alpha={alpha}: got {inv}"
            );
        }
    }

    let lanes = [0.0_f32, -0.5, 0.25, 1.0, 1.0e20, 1.0e37, f32::MAX, f32::NAN];
    for alpha in [1.25_f32, 50.0, f32::NAN] {
        let simd =
            invert_dir_neutral_density_closed_form_simd(f32x8::from(lanes), alpha).to_array();
        for (i, &y) in lanes.iter().enumerate() {
            let scalar = invert_dir_neutral_density_closed_form_scalar(y, alpha);
            if scalar.is_nan() {
                assert!(simd[i].is_nan(), "lane {i} alpha={alpha}: expected NaN");
            } else {
                let scale = scalar.abs().max(1.0);
                assert!(
                    simd[i].is_finite() && (simd[i] - scalar).abs() <= SIMD_PARITY_REL_TOL * scale,
                    "lane {i} y={y:e} alpha={alpha}: simd={} vs scalar={scalar}",
                    simd[i]
                );
            }
        }
    }
}

struct TileBudgetCase<'a> {
    label: &'a str,
    dims: (u32, u32),
    limit: u64,
    recipe: &'a FilmRecipe,
    bayer: bool,
    max_tiles: usize,
}

fn assert_tile_budget_case(c: &TileBudgetCase<'_>) {
    let plan = plan_tiles_for_recipe(c.dims.0, c.dims.1, c.limit, c.recipe);
    if c.label == "50MP_rgb_256M" {
        assert_eq!(plan.max_tile_side, EXPECTED_DESKTOP_256M_TILE_SIDE);
    }
    assert!(
        plan.tiles.len() <= c.max_tiles,
        "{}: {} tiles exceeded cap {}",
        c.label,
        plan.tiles.len(),
        c.max_tiles
    );
    let src_blur = required_source_blur_halo_px(c.dims.0, c.dims.1, c.recipe, c.bayer);
    for tile in &plan.tiles {
        let base = backproject_tile_source_roi(tile, c.dims, c.recipe, src_blur);
        let roi =
            expand_and_align_roi_for_pyramid_bounded(base, c.dims, c.recipe, c.bayer, c.limit);
        let roi_bytes = u64::from(roi.src_w)
            .saturating_mul(u64::from(roi.src_h))
            .saturating_mul(RGBA_F32_BYTES_PER_PIXEL);
        assert!(
            roi_bytes <= c.limit,
            "{}: src_roi {}x{} ({roi_bytes} B) exceeded limit {} B",
            c.label,
            roi.src_w,
            roi.src_h,
            c.limit
        );
        assert_eq!(
            roi.src_x % PYRAMID_L6_ALIGN_PX,
            0,
            "{}: src_x unaligned",
            c.label
        );
        assert_eq!(
            roi.src_y % PYRAMID_L6_ALIGN_PX,
            0,
            "{}: src_y unaligned",
            c.label
        );
    }
}

#[test]
fn s79_4_tiled_src_roi_budget_enforcement_across_all_gpu_tiers() {
    let rgb_mist = FilmRecipe {
        optical_mist_profile: OpticalMistProfile::AtmosphericBloom,
        optical_mist_strength: 1.0,
        optical_mist_scale: 1.5,
        ..FilmRecipe::default().for_rgb_input()
    };
    let raw_dn_mist = FilmRecipe {
        denoise_luma: 0.4,
        denoise_chroma: 0.5,
        ..rgb_mist.clone().for_raw_input()
    };
    assert!(
        required_spatial_halo_px(FRAME_12MP_DIMS.0, FRAME_12MP_DIMS.1, &rgb_mist)
            < PYRAMID_L5_FIR_HALO_PX,
        "output TileRect halo must NOT double-add pyramid FIR halo"
    );

    let cases = [
        TileBudgetCase {
            label: "50MP_rgb_256M",
            dims: FRAME_50MP_DIMS,
            limit: 256 * MIB,
            recipe: &rgb_mist,
            bayer: false,
            max_tiles: 64,
        },
        TileBudgetCase {
            label: "50MP_rgb_128M",
            dims: FRAME_50MP_DIMS,
            limit: 128 * MIB,
            recipe: &rgb_mist,
            bayer: false,
            max_tiles: 64,
        },
        TileBudgetCase {
            label: "12MP_rgb_64M",
            dims: FRAME_12MP_DIMS,
            limit: 64 * MIB,
            recipe: &rgb_mist,
            bayer: false,
            max_tiles: 64,
        },
        TileBudgetCase {
            label: "12MP_rgb_32M",
            dims: FRAME_12MP_DIMS,
            limit: 32 * MIB,
            recipe: &rgb_mist,
            bayer: false,
            max_tiles: 128,
        },
        TileBudgetCase {
            label: "12MP_raw_dn_32M",
            dims: FRAME_12MP_DIMS,
            limit: 32 * MIB,
            recipe: &raw_dn_mist,
            bayer: true,
            max_tiles: MAX_MOBILE_32M_RAW_TILES,
        },
        TileBudgetCase {
            label: "12MP_rgb_16M",
            dims: FRAME_12MP_DIMS,
            limit: 16 * MIB,
            recipe: &rgb_mist,
            bayer: false,
            max_tiles: 128,
        },
    ];
    for case in &cases {
        assert_tile_budget_case(case);
    }
}

#[test]
fn s79_4_tiled_gpu_parity_7octave_mist_and_6bounce_halation() {
    let (pipe, backend) = open_gpu_pipeline();
    let base = clean_linear_raw_recipe();
    let dims = (TILED_STRIP_W, TILED_STRIP_H);
    let mist_rec = FilmRecipe {
        optical_mist_profile: OpticalMistProfile::AtmosphericBloom,
        optical_mist_strength: 1.0,
        optical_mist_scale: 3.5,
        ..base.clone()
    };
    let hal6_rec = FilmRecipe {
        halation_amount: 0.85,
        halation_bounces: 6,
        halation_energy_conserving: HalationResponseMode::EnergyConserving,
        ..base
    };

    let mut strip_plane = vec![DARK_BG_LINEAR; (TILED_STRIP_W * TILED_STRIP_H) as usize];
    for &(sx, sy) in &[(300_u32, 128_u32), (1_236_u32, 128_u32)] {
        for dy in -12_i32..=12 {
            for dx in -12_i32..=12 {
                let x = sx.saturating_add_signed(dx) as usize;
                let y = sy.saturating_add_signed(dy) as usize;
                strip_plane[y * (TILED_STRIP_W as usize) + x] = BRIGHT_SUN_LINEAR;
            }
        }
    }

    for (label, rec) in [("1536x256_mist", &mist_rec), ("1536x256_hal6", &hal6_rec)] {
        let plan = plan_tiles_for_recipe(dims.0, dims.1, SUBFRAME_PARITY_LIMIT_BYTES, rec);
        assert!(plan.tiles.len() >= 2, "{label} must execute multi-tile");
        let src_blur = required_source_blur_halo_px(dims.0, dims.1, rec, false);
        for tile in &plan.tiles {
            let base_roi = backproject_tile_source_roi(tile, dims, rec, src_blur);
            let roi = expand_and_align_roi_for_pyramid_bounded(
                base_roi,
                dims,
                rec,
                false,
                SUBFRAME_PARITY_LIMIT_BYTES,
            );
            let roi_bytes = u64::from(roi.src_w)
                .saturating_mul(u64::from(roi.src_h))
                .saturating_mul(RGBA_F32_BYTES_PER_PIXEL);
            assert!(roi_bytes <= SUBFRAME_PARITY_LIMIT_BYTES);
            assert!(
                roi.src_w < dims.0 || roi.src_h < dims.1,
                "{label}: tile src_roi {}x{} was not strictly sub-frame of {}x{}",
                roi.src_w,
                roi.src_h,
                dims.0,
                dims.1
            );
            assert_eq!(roi.src_x % PYRAMID_L6_ALIGN_PX, 0);
        }
        let untiled = gpu_grade_rec2020(&pipe, &strip_plane, dims.0, dims.1, rec);
        let tiled = pipe
            .grade_scene_rec2020_plane_tiled_with_noise(
                &strip_plane,
                dims,
                rec,
                None,
                None,
                SUBFRAME_PARITY_LIMIT_BYTES,
            )
            .expect("tiled GPU render failed");
        let diff = max_u8_diff(&untiled, &tiled);
        assert!(
            diff <= MAX_PARITY_LSB,
            "{backend} {label} tiled vs untiled drift {diff} > {MAX_PARITY_LSB} LSB"
        );
    }
}

fn assert_enlarger_and_notch_ubo_roundtrip(
    combined: &FilmRecipe,
    full_enl: SpectralEnlargerConfig,
) {
    assert_eq!(size_of::<FilmSimUniforms>(), EXPECTED_UBO_BYTES_S794);
    assert_eq!(FILM_SIM_UNIFORMS_BYTES, EXPECTED_UBO_BYTES_S794);
    let u = FilmSimUniforms::from_recipe(combined, (GRADE_W, GRADE_H), None);
    let rt_enl = u.spectral_enlarger_config();
    assert!(u.custom_narrowband_params().is_some());
    assert!((rt_enl.filter_y - full_enl.filter_y).abs() < ENLARGER_FIELD_TOL);
    assert!((rt_enl.print_exposure_ev - full_enl.print_exposure_ev).abs() < ENLARGER_FIELD_TOL);
    assert!(
        (rt_enl.developer_exhaustion - full_enl.developer_exhaustion).abs() < ENLARGER_FIELD_TOL
    );
    assert!(
        (rt_enl.preflash_ev - PREFLASH_DEEP_EV).abs() < PREFLASH_EV_TOL,
        "preflash -14.0 EV must not clamp to -12.0 EV (got {})",
        rt_enl.preflash_ev
    );
    let pf_sample = |ev: f32| {
        let c = SpectralEnlargerConfig {
            preflash_ev: ev,
            ..full_enl
        };
        apply_spectral_emulsion_cascade_pixel([8.0, 8.0, 8.0], &c)[1]
    };
    let (r_off, r_deep, r_mid) = (
        pf_sample(PREFLASH_DISABLED_EV),
        pf_sample(PREFLASH_DEEP_EV),
        pf_sample(PREFLASH_MID_EV),
    );
    assert!(
        r_off > r_deep && r_deep > r_mid,
        "preflash ordering: {r_off} > {r_deep} > {r_mid}"
    );
}

#[test]
fn s79_4_enlarger_and_custom_notch_coexist_with_full_exposure_exhaustion_preflash() {
    let full_enl = SpectralEnlargerConfig {
        filter_c: 0.12,
        filter_m: 0.08,
        filter_y: 0.60,
        preflash_ev: PREFLASH_DEEP_EV,
        print_exposure_ev: 1.50,
        developer_exhaustion: 0.55,
        ..SpectralEnlargerConfig::default()
    };
    let notch = SpectralCustomFilter {
        shape: SpectralFilterShape::Notch,
        lo_nm: 520.0,
        hi_nm: 545.0,
        lo_roll_nm: 8.0,
        hi_roll_nm: 8.0,
        floor: 0.05,
        strength: 0.80,
        compensate_exposure: true,
    };
    let combined = FilmRecipe {
        spectral_emulsion_mode: SpectralEmulsionMode::AnalyticalPrintCascade,
        spectral_enlarger_config: Some(full_enl),
        spectral_custom_filter: Some(notch),
        ..clean_linear_raw_recipe()
    };
    assert_enlarger_and_notch_ubo_roundtrip(&combined, full_enl);

    let (pipe, backend) = open_gpu_pipeline();
    let green532 = monochromatic_rec2020_chromaticity_nm(GREEN_NOTCH_NM);
    let plane: Vec<[f32; RGB_CHANNELS]> = (0..(GRADE_W * GRADE_H))
        .map(|i| match (i % GRADE_W) * 4 / GRADE_W {
            0 => NEUTRAL_MID_PATCH,
            1 => [4.5, 4.5, 4.5],
            2 => green532,
            _ => [0.55, 0.35, 0.20],
        })
        .collect();
    let eval_pair = |rec: &FilmRecipe| -> Vec<u8> {
        let gpu = gpu_grade_rec2020(&pipe, &plane, GRADE_W, GRADE_H, rec);
        let cpu = cpu_grade_scene_rec2020_plane_with_noise_reference(
            &plane, GRADE_W, GRADE_H, rec, None, None,
        );
        let diff = max_u8_diff(&gpu, &cpu);
        assert!(
            diff <= MAX_PARITY_LSB,
            "{backend} combined cascade+notch drift {diff} > 1 LSB"
        );
        gpu
    };

    let base_out = eval_pair(&combined);
    let no_y = eval_pair(&FilmRecipe {
        spectral_enlarger_config: Some(SpectralEnlargerConfig {
            filter_y: 0.0,
            ..full_enl
        }),
        ..combined.clone()
    });
    let no_ev = eval_pair(&FilmRecipe {
        spectral_enlarger_config: Some(SpectralEnlargerConfig {
            print_exposure_ev: 0.0,
            ..full_enl
        }),
        ..combined.clone()
    });
    let low_exh = eval_pair(&FilmRecipe {
        spectral_enlarger_config: Some(SpectralEnlargerConfig {
            developer_exhaustion: 0.05,
            ..full_enl
        }),
        ..combined.clone()
    });
    let no_notch = eval_pair(&FilmRecipe {
        spectral_custom_filter: None,
        ..combined.clone()
    });
    let strong_pf = eval_pair(&FilmRecipe {
        spectral_enlarger_config: Some(SpectralEnlargerConfig {
            preflash_ev: -2.5,
            ..full_enl
        }),
        ..combined
    });
    assert!(rgb8_at(&base_out, GRADE_W, 4, 4)[2] > rgb8_at(&no_y, GRADE_W, 4, 4)[2] + 8);
    assert!(rgb8_at(&base_out, GRADE_W, 4, 4)[1] + 15 < rgb8_at(&no_ev, GRADE_W, 4, 4)[1]);
    assert_ne!(
        rgb8_at(&base_out, GRADE_W, 20, 4),
        rgb8_at(&low_exh, GRADE_W, 20, 4)
    );
    assert!(rgb8_at(&base_out, GRADE_W, 36, 4)[1] + 10 < rgb8_at(&no_notch, GRADE_W, 36, 4)[1]);
    assert!(rgb8_at(&strong_pf, GRADE_W, 20, 4)[1] < rgb8_at(&base_out, GRADE_W, 20, 4)[1]);
}

#[test]
fn s79_4_mist_profile_physical_ordering_and_cli_lut_sodium_notch_export() {
    let ordered = [
        OpticalMistProfile::SoftMicro,
        OpticalMistProfile::WarmHalo,
        OpticalMistProfile::ClassicMist,
        OpticalMistProfile::AtmosphericBloom,
    ];
    let wide_weights: Vec<f32> = ordered
        .iter()
        .map(|&profile| {
            let p = filmic_engine::color_science::OpticalMistParams {
                profile,
                strength: 1.0,
                scale: 1.0,
                warmth: 0.0,
                film_gauge_mm: 36.0,
            };
            let proj = project_mist_for_burt_adelson_pyramid(p, 2048, PYRAMID_MAX_OCTAVES);
            proj.scatter_fraction * (proj.octave_weights_rgb[5][1] + proj.octave_weights_rgb[6][1])
        })
        .collect();
    for pair in wide_weights.windows(2) {
        assert!(
            pair[1] > pair[0],
            "expected strictly increasing wide veil energy across profiles: {wide_weights:?}"
        );
    }

    // Verify CLI 3D .cube LUT export wires DidymiumSodiumNotch onto `recipe.spectral_glass_filter`
    // (preserving live 589 nm purity-gated attenuation beyond 3x3 matrix alone).
    let pid = std::process::id();
    let base_path = std::env::temp_dir().join(format!("filmic_s79_4_base_lut_{pid}.cube"));
    let sod_path = std::env::temp_dir().join(format!("filmic_s79_4_sodium_lut_{pid}.cube"));
    let sod_args = filmic_engine::cli::args::EmulsionOverrideArgs {
        glass_filter: Some(filmic_engine::cli::args::GlassFilterArg::SodiumNotch),
        ..filmic_engine::cli::args::EmulsionOverrideArgs::default()
    };
    export_lut_with_options(Some(&base_path), None, None, Some("Base"), None, true)
        .expect("export base cube");
    export_lut_with_options(
        Some(&sod_path),
        None,
        None,
        Some("Sodium"),
        Some(&sod_args),
        true,
    )
    .expect("export sodium cube");
    let base_txt = std::fs::read_to_string(&base_path).expect("read base cube");
    let sod_txt = std::fs::read_to_string(&sod_path).expect("read sodium cube");
    std::fs::remove_file(&base_path).expect("cleanup base temp cube");
    std::fs::remove_file(&sod_path).expect("cleanup sodium temp cube");
    assert_ne!(
        base_txt, sod_txt,
        "DidymiumSodiumNotch CLI .cube export must apply filter"
    );

    let mut mat_only = FilmRecipe::default().for_rgb_input();
    SpectralGlassFilter::DidymiumSodiumNotch.apply_to_recipe_matrix(&mut mat_only);
    let mat_cube =
        filmic_engine::color_science::aces_cct::export_look_cube_lut(&mat_only, None, "MatOnly")
            .expect("export matrix-only cube");
    assert_ne!(
        sod_txt.replace("TITLE \"Sodium\"", "TITLE \"MatOnly\""),
        mat_cube,
        "CLI .cube export with sodium-notch must include live 589 nm purity-gated notch beyond 3x3 matrix"
    );
}

fn assert_apply_to_recipe_matrix_clears_sodium(sodium: &FilmRecipe) {
    use filmic_engine::color_science::apply_recipe_spectral_glass_to_color_matrix_4x4;

    for is_rec2020 in [true, false] {
        let seeded = if is_rec2020 {
            sodium.for_raw_input()
        } else {
            sodium.for_rgb_input()
        };
        let mut cleared_none = seeded.clone();
        SpectralGlassFilter::None.apply_to_recipe_matrix(&mut cleared_none);
        assert_eq!(
            cleared_none.spectral_glass_filter,
            SpectralGlassFilter::None
        );
        assert_eq!(cleared_none.color_matrix, seeded.color_matrix);
        assert_eq!(
            apply_recipe_spectral_glass_to_color_matrix_4x4(
                cleared_none.color_matrix_array(),
                &cleared_none,
                is_rec2020,
            ),
            cleared_none.color_matrix_array(),
        );

        let mut cleared_yellow = seeded.clone();
        SpectralGlassFilter::Wratten8Yellow.apply_to_recipe_matrix(&mut cleared_yellow);
        assert_eq!(
            cleared_yellow.spectral_glass_filter,
            SpectralGlassFilter::None
        );
        assert_ne!(cleared_yellow.color_matrix, seeded.color_matrix);
        assert_eq!(
            apply_recipe_spectral_glass_to_color_matrix_4x4(
                cleared_yellow.color_matrix_array(),
                &cleared_yellow,
                is_rec2020,
            ),
            cleared_yellow.color_matrix_array(),
        );
    }
}

#[test]
fn s79_4_sodium_notch_recipe_cleared_by_matrix_and_cli_framed_and_batch_overrides() {
    use filmic_engine::{capture::exif_xmp::extract_recipe_from_photo_xmp, cli::run_from_args};

    const PATCH_SIDE: u32 = 32;
    const PATCH_RGB: [u8; RGB_CHANNELS] = [220, 185, 90];

    let sodium = FilmRecipe {
        spectral_glass_filter: SpectralGlassFilter::DidymiumSodiumNotch,
        ..FilmRecipe::default()
    };
    assert_apply_to_recipe_matrix_clears_sodium(&sodium);

    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("filmic_s79_4_sodium_override_{pid}"));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("clean stale temp dir");
    }
    let in_dir = dir.join("in");
    std::fs::create_dir_all(&in_dir).expect("create input dir");

    let recipe_path = dir.join("sodium.filmic");
    let recipe_str = recipe_path.to_str().expect("utf8 recipe path");
    sodium
        .save_to_file(recipe_str)
        .expect("write sodium.filmic");

    let input_png = in_dir.join("scene.png");
    let input_str = input_png.to_str().expect("utf8 input png");
    image::RgbImage::from_pixel(PATCH_SIDE, PATCH_SIDE, image::Rgb(PATCH_RGB))
        .save(&input_png)
        .expect("write input png");

    for slug in ["none", "yellow8"] {
        let framed_out = dir.join(format!("framed_{slug}.jpg"));
        let framed_str = framed_out.to_str().expect("utf8 framed out");
        run_from_args([
            "filmic",
            "develop",
            input_str,
            "-o",
            framed_str,
            "--recipe",
            recipe_str,
            "--frame-style",
            "gallery-white",
            "--glass-filter",
            slug,
            "--grain",
            "0.0",
        ])
        .expect("framed CLI develop override");
        let framed_bytes = std::fs::read(&framed_out).expect("read framed output");
        let framed_xmp =
            extract_recipe_from_photo_xmp(&framed_bytes).expect("extract framed output XMP");
        assert_eq!(
            framed_xmp.spectral_glass_filter,
            SpectralGlassFilter::None,
            "framed develop --glass-filter {slug} must clear DidymiumSodiumNotch"
        );

        let batch_out_dir = dir.join(format!("batch_{slug}"));
        let batch_out_str = batch_out_dir.to_str().expect("utf8 batch out dir");
        let in_dir_str = in_dir.to_str().expect("utf8 input dir");
        run_from_args([
            "filmic",
            "batch",
            in_dir_str,
            "-o",
            batch_out_str,
            "--recipe",
            recipe_str,
            "--glass-filter",
            slug,
            "--grain",
            "0.0",
            "--threads",
            "1",
        ])
        .expect("batch CLI override");
        let batch_bytes =
            std::fs::read(batch_out_dir.join("scene.jpg")).expect("read batch output");
        let batch_xmp =
            extract_recipe_from_photo_xmp(&batch_bytes).expect("extract batch output XMP");
        assert_eq!(
            batch_xmp.spectral_glass_filter,
            SpectralGlassFilter::None,
            "batch --glass-filter {slug} must clear DidymiumSodiumNotch"
        );
    }

    std::fs::remove_dir_all(&dir).expect("cleanup sodium override temp dir");
}
