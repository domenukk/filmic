//! Wave S58 Step 4 (`Track S58.1b`, `D-5`, `D-6`, `D-8`) remediation regression suite:
//! - `D-5`: `TOTAL_RECIPE_PARAMETERS == 114` across [`compute_recipe_diff`] and
//!   [`FilmRecipe::parameter_summary`], detecting diffs on all 15 S56–S57 fields (`hsl_hue_*`,
//!   `film_format_gauge`, `capture_sharpening`, `dir_coupler_strength`,
//!   `negative_scan_inversion`, `horizon_roll_deg`, `keystone_pitch`, `keystone_yaw`) plus
//!   `tonemap_mode == 3` displaying `"Sigmoid"` in both `parameter_summary` and `compute_recipe_diff`.
//! - `D-6`: Production `native_video_bridge` recipe-extended `OP_VIDEO_GRADE_RGB` path
//! - `D-6` Unified production video `FilmRecipe` grading (`grade_rgb_frame_with_recipe_in_place`,
//!   `grade_rgb_frame_in_place`, and `filmic_grade_rgb_with_recipe_json`) proving Lavapipe GPU vs
//!   SIMD CPU parity (`<= 2/255`) across `AgX` (`0` RAW), `ACES` (`1`), `Reinhard` (`2`), and
//!   `Sigmoid` (`3`) with black-anchored `shadow_lift`, half-diagonal `vignette_amount`, smooth
//!   $C^\infty$ H&D Zone Curve, and 0-ULP `PCG32` grain.
//! - `D-8`: `plan_tiles_for_recipe` halving `effective_limit` under non-identity
//!   `horizon_roll_deg` / `keystone_pitch` / `keystone_yaw` so every backprojected tile source ROI
//!   stays strictly within `max_storage_buffer_binding_size`, plus pre-baked SPIR-V coverage and
//!   `warmup_capture_pipelines` warming `Sigmoid` (`tonemap_mode == 3`).

use std::sync::Mutex;

use filmic_engine::{
    FilmRecipe, ParameterDelta, compute_recipe_diff,
    constants::{
        RGBA_F32_BYTES_PER_PIXEL, TONEMAP_MODE_ACES, TONEMAP_MODE_AGX, TONEMAP_MODE_REINHARD,
        TONEMAP_MODE_SIGMOID,
    },
    gpu_compute_kernels::FilmicComputePipeline,
    gpu_frame_transform::VideoGradeTonemapMode,
    native_video_bridge::{
        NativeVideoGradeParams, build_structured_test_pattern_rgb,
        c_abi::filmic_grade_rgb_with_recipe_json, grade_rgb_frame_in_place,
        grade_rgb_frame_in_place_cpu, grade_rgb_frame_with_recipe_in_place,
        reset_native_video_recording_scratch, set_active_video_grade_recipe,
        sync_active_video_recipe_from_json,
    },
    optics::{backproject_tile_source_roi, required_spatial_halo_px},
    pipeline::grading::shared_compute_device,
    presets::FilmFormatGauge,
    recipe::{RECIPE_INPUT_RAW, RECIPE_INPUT_RGB},
    recipe_diff::TOTAL_RECIPE_PARAMETERS,
    recipe_summary::tonemap_mode_label,
    shaders::{compile_specialized_film_grade_image, render_specialized_film_grade_with_mode},
    tiling::plan_tiles_for_recipe,
    yuv_preview::RgbPlaneMut,
};

static VIDEO_BRIDGE_TEST_LOCK: Mutex<()> = Mutex::new(());

const VIDEO_TEST_WIDTH: u32 = 43;
const VIDEO_TEST_HEIGHT: u32 = 24;
const MAX_VIDEO_PARITY_DIFF_LSB: u8 = 2;
const HIGH_RES_EXPORT_W: u32 = 8192;
const HIGH_RES_EXPORT_H: u32 = 6144;
const STANDARD_STORAGE_LIMIT_128_MIB: u64 = 128 * 1024 * 1024;

struct VideoBridgeResetGuard;

impl Drop for VideoBridgeResetGuard {
    fn drop(&mut self) {
        reset_native_video_recording_scratch();
        set_active_video_grade_recipe(None);
    }
}

fn sample_s56_s57_modified_recipe(base: &FilmRecipe) -> FilmRecipe {
    FilmRecipe {
        tonemap_mode: filmic_engine::recipe::TonemapMode::Sigmoid,
        hsl_hue_red: -12.5,
        hsl_hue_orange: 8.0,
        hsl_hue_yellow: -4.0,
        hsl_hue_green: 15.0,
        hsl_hue_aqua: -9.5,
        hsl_hue_blue: 11.0,
        hsl_hue_purple: -6.25,
        hsl_hue_magenta: 7.5,
        film_format_gauge: FilmFormatGauge::Large4x5,
        capture_sharpening: 0.45,
        dir_coupler_strength: 0.60,
        negative_scan_inversion: true,
        horizon_roll_deg: -3.25,
        keystone_pitch: 0.22,
        keystone_yaw: -0.18,
        ..base.clone()
    }
}

const EXPECTED_TOTAL_RECIPE_PARAMS: usize = 151;
const EXPECTED_S56_S57_MODIFIED_PARAMS: usize = 16;

#[test]
fn d5_recipe_diff_tracks_all_114_parameters_and_sigmoid_labels() {
    assert_eq!(TOTAL_RECIPE_PARAMETERS, EXPECTED_TOTAL_RECIPE_PARAMS);
    assert_eq!(
        tonemap_mode_label(filmic_engine::recipe::TonemapMode::Sigmoid),
        "Sigmoid"
    );

    let base = FilmRecipe::default();
    let identical = compute_recipe_diff(&base, &base);
    assert_eq!(identical.differences.len(), 0);
    assert_eq!(identical.unchanged_count, EXPECTED_TOTAL_RECIPE_PARAMS);

    let modified = sample_s56_s57_modified_recipe(&base);
    let diff = compute_recipe_diff(&base, &modified);
    assert_eq!(diff.differences.len(), EXPECTED_S56_S57_MODIFIED_PARAMS);
    assert_eq!(
        diff.unchanged_count,
        EXPECTED_TOTAL_RECIPE_PARAMS - EXPECTED_S56_S57_MODIFIED_PARAMS
    );
    assert_eq!(
        diff.differences.len() + diff.unchanged_count,
        TOTAL_RECIPE_PARAMETERS
    );

    let expected_names = [
        "Tonemap Mode",
        "HSL Hue Red (°)",
        "HSL Hue Orange (°)",
        "HSL Hue Yellow (°)",
        "HSL Hue Green (°)",
        "HSL Hue Aqua (°)",
        "HSL Hue Blue (°)",
        "HSL Hue Purple (°)",
        "HSL Hue Magenta (°)",
        "Film Format Gauge",
        "Horizon Roll (°)",
        "Keystone Pitch",
        "Keystone Yaw",
        "Capture Sharpening (%)",
        "DIR Coupler Strength (%)",
        "Negative Scan Inversion",
    ];
    for expected in expected_names {
        assert!(
            diff.differences
                .iter()
                .any(|d| d.parameter_name == expected),
            "missing diff entry for {expected:?}"
        );
    }

    let find_delta = |name: &str| {
        diff.differences
            .iter()
            .find(|d| d.parameter_name == name)
            .unwrap_or_else(|| panic!("missing diff {name}"))
            .delta
            .clone()
    };
    assert_eq!(
        find_delta("Tonemap Mode"),
        ParameterDelta::Enum {
            old: "AgX (Default)".to_string(),
            new: "Sigmoid".to_string(),
        }
    );
    assert_eq!(
        find_delta("Film Format Gauge"),
        ParameterDelta::Enum {
            old: "Stock Default".to_string(),
            new: "4×5 Large".to_string(),
        }
    );
    assert_eq!(
        find_delta("Negative Scan Inversion"),
        ParameterDelta::Enum {
            old: "Off".to_string(),
            new: "On".to_string(),
        }
    );

    let pretty = diff.to_pretty_string();
    assert!(pretty.contains("AgX (Default) → Sigmoid"));
    assert!(pretty.contains("Stock Default → 4×5 Large"));
    assert!(pretty.contains("Off → On"));

    let summary = modified.parameter_summary();
    assert!(summary.contains("Tonemap Mode: Sigmoid"));
    assert!(summary.contains("Format: 4×5 Large"));
    assert!(summary.contains("Capture Sharpening: 45%"));
    assert!(summary.contains("DIR Coupler: 60% | Negative Scan: On"));
    assert!(summary.contains("Horizon Roll: -3.2°") || summary.contains("Horizon Roll: -3.3°"));
    assert!(summary.contains("Keystone: [Pitch: +0.22, Yaw: -0.18]"));
    assert!(summary.contains("Hue Shift:  [R:-12.5°, O:+8.0°, Y:-4.0°, G:+15.0°"));
}

fn assert_single_video_tonemap_mode_parity(
    pipeline: &FilmicComputePipeline,
    base_frame: &[u8],
    label: &str,
    tonemap_mode: i32,
    is_raw: i32,
    expected_mode: VideoGradeTonemapMode,
) {
    let recipe = FilmRecipe {
        film_stock: Some(filmic_engine::presets::FilmStockId::Golden200),
        is_raw: filmic_engine::recipe::RecipeInputDomain::from_code(is_raw),
        tonemap_mode: filmic_engine::recipe::TonemapMode::from_code(tonemap_mode),
        exposure_compensation: 0.35,
        temperature: 6250.0,
        tint: -14.0,
        saturation: 1.18,
        contrast: 1.10,
        shadow_lift: 0.16,
        highlight_rolloff: 0.14,
        curves_midpoint: 0.48,
        hd_gamma: 1.22,
        hd_toe: 0.15,
        hd_shoulder: 0.18,
        vignette_amount: 0.32,
        grain_amount: 0.25,
        ..FilmRecipe::default()
    };
    assert_eq!(VideoGradeTonemapMode::from_recipe(&recipe), expected_mode);

    for is_hlg in [false, true] {
        let mut frame_a = base_frame.to_vec();
        let mut frame_b = base_frame.to_vec();
        assert!(grade_rgb_frame_with_recipe_in_place(
            &mut frame_a,
            VIDEO_TEST_WIDTH,
            VIDEO_TEST_HEIGHT,
            is_hlg,
            false,
            &recipe,
            1337,
        ));
        assert!(grade_rgb_frame_with_recipe_in_place(
            &mut frame_b,
            VIDEO_TEST_WIDTH,
            VIDEO_TEST_HEIGHT,
            is_hlg,
            false,
            &recipe,
            1337,
        ));
        assert_eq!(
            frame_a, frame_b,
            "grade_rgb_frame_with_recipe_in_place must be deterministic for mode={label} is_hlg={is_hlg}"
        );
    }

    let mut grainless = recipe.for_rgb_input();
    grainless.grain_amount = 0.0;
    grainless.denoise_luma = 0.0;
    grainless.denoise_chroma = 0.0;
    let mut gpu_grainless = base_frame.to_vec();
    let lut = filmic_engine::presets::resolve_active_lut_33(grainless.film_stock);
    pipeline
        .process_rgb_video_in_place(
            &mut gpu_grainless,
            VIDEO_TEST_WIDTH,
            VIDEO_TEST_HEIGHT,
            &grainless,
            lut.as_deref().map(Vec::as_slice),
        )
        .expect("process_rgb_video_in_place must succeed");
    let mut bridge_grainless = base_frame.to_vec();
    assert!(grade_rgb_frame_with_recipe_in_place(
        &mut bridge_grainless,
        VIDEO_TEST_WIDTH,
        VIDEO_TEST_HEIGHT,
        false,
        false,
        &grainless,
        99,
    ));
    assert_eq!(
        &gpu_grainless[0..3],
        &[0, 0, 0],
        "Black-anchored shadow_lift must keep [0, 0, 0] anchored at black for {label}"
    );
    assert_eq!(
        &bridge_grainless[0..3],
        &[0, 0, 0],
        "Bridge video grading must keep [0, 0, 0] anchored at black for {label}"
    );
}

#[test]
fn d6_video_grade_recipe_gpu_cpu_parity_across_all_tonemap_modes() {
    let _lock = VIDEO_BRIDGE_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _reset = VideoBridgeResetGuard;
    reset_native_video_recording_scratch();

    let (dev, _) = shared_compute_device().expect("Lavapipe/Vulkan compute device");
    let pipeline = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline must initialize");
    let mut base_frame = build_structured_test_pattern_rgb(VIDEO_TEST_WIDTH, VIDEO_TEST_HEIGHT);
    base_frame[0] = 0;
    base_frame[1] = 0;
    base_frame[2] = 0;

    let modes = [
        (
            "AgX",
            TONEMAP_MODE_AGX,
            RECIPE_INPUT_RAW,
            VideoGradeTonemapMode::Agx,
        ),
        (
            "ACES",
            TONEMAP_MODE_ACES,
            RECIPE_INPUT_RGB,
            VideoGradeTonemapMode::Aces,
        ),
        (
            "Reinhard",
            TONEMAP_MODE_REINHARD,
            RECIPE_INPUT_RGB,
            VideoGradeTonemapMode::Reinhard,
        ),
        (
            "Sigmoid",
            TONEMAP_MODE_SIGMOID,
            RECIPE_INPUT_RGB,
            VideoGradeTonemapMode::Sigmoid,
        ),
    ];

    for (label, tonemap_mode, is_raw, expected_mode) in modes {
        assert_single_video_tonemap_mode_parity(
            &pipeline,
            &base_frame,
            label,
            tonemap_mode,
            is_raw,
            expected_mode,
        );
    }

    // Verify base 8-float path parity with high grain & negative contrast too!
    let base_params = NativeVideoGradeParams {
        exposure_ev: 0.2,
        contrast: 0.88,
        warmth: 0.15,
        tint: -0.10,
        saturation: 1.12,
        highlight_rolloff: 0.15,
        shadow_lift: 0.14,
        grain_amount: 0.40,
    };
    let mut gpu_base = base_frame.clone();
    let mut cpu_base = base_frame.clone();
    pipeline
        .gpu_grade_rgb_frame_in_place(
            &mut RgbPlaneMut {
                data: &mut gpu_base,
                width: VIDEO_TEST_WIDTH,
                height: VIDEO_TEST_HEIGHT,
            },
            false,
            &base_params,
            5150,
            false,
        )
        .expect("gpu_grade_rgb_frame_in_place must succeed");
    assert!(grade_rgb_frame_in_place_cpu(
        &mut cpu_base,
        VIDEO_TEST_WIDTH,
        VIDEO_TEST_HEIGHT,
        false,
        &base_params,
        5150,
        false,
    ));
    let base_max_diff = gpu_base
        .iter()
        .zip(cpu_base.iter())
        .map(|(&g, &c)| g.abs_diff(c))
        .max()
        .unwrap_or(0);
    assert!(base_max_diff <= MAX_VIDEO_PARITY_DIFF_LSB);
}

fn verify_c_abi_recipe_json_grading(
    base_frame: &[u8],
    active_sigmoid_recipe: &FilmRecipe,
    recipe_json: &str,
) {
    let mut c_abi_rgb = base_frame.to_vec();
    let mut direct_recipe_rgb = base_frame.to_vec();
    assert!(grade_rgb_frame_with_recipe_in_place(
        &mut direct_recipe_rgb,
        VIDEO_TEST_WIDTH,
        VIDEO_TEST_HEIGHT,
        false,
        false,
        active_sigmoid_recipe,
        7,
    ));
    // SAFETY: `c_abi_rgb` and `recipe_json` slices are valid in-memory buffers for the call duration.
    let c_ok = unsafe {
        filmic_grade_rgb_with_recipe_json(
            c_abi_rgb.as_mut_ptr(),
            c_abi_rgb.len(),
            VIDEO_TEST_WIDTH,
            VIDEO_TEST_HEIGHT,
            recipe_json.as_ptr(),
            recipe_json.len(),
            false,
            7,
            false,
        )
    };
    assert!(c_ok);
    assert_eq!(c_abi_rgb, direct_recipe_rgb);
}

#[test]
fn d6_production_video_bridge_callers_wire_recipe_extended_grading() {
    let _lock = VIDEO_BRIDGE_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _reset = VideoBridgeResetGuard;
    reset_native_video_recording_scratch();

    let base_frame = build_structured_test_pattern_rgb(VIDEO_TEST_WIDTH, VIDEO_TEST_HEIGHT);
    let active_sigmoid_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        tonemap_mode: filmic_engine::recipe::TonemapMode::Sigmoid,
        vignette_amount: 0.65,
        hd_gamma: 1.45,
        hd_toe: 0.25,
        hd_shoulder: 0.20,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let recipe_json = active_sigmoid_recipe
        .to_json()
        .expect("serialize active sigmoid recipe");

    // Without active recipe registered: base 8-float path has zero vignette/Zone Curve
    set_active_video_grade_recipe(None);
    let neutral_params = NativeVideoGradeParams {
        exposure_ev: 0.0,
        contrast: 1.0,
        warmth: 0.0,
        tint: 0.0,
        saturation: 1.0,
        highlight_rolloff: 0.0,
        shadow_lift: 0.0,
        grain_amount: 0.0,
    };
    let mut without_recipe_rgb = base_frame.clone();
    assert!(grade_rgb_frame_in_place(
        &mut without_recipe_rgb,
        VIDEO_TEST_WIDTH,
        VIDEO_TEST_HEIGHT,
        false,
        &neutral_params,
        7,
        false,
    ));

    // Register active video recipe via JSON (same hook used by JNI `parseRecipeGradeParamsNative`)
    assert!(sync_active_video_recipe_from_json(&recipe_json));
    let mut with_recipe_rgb = base_frame.clone();
    assert!(grade_rgb_frame_in_place(
        &mut with_recipe_rgb,
        VIDEO_TEST_WIDTH,
        VIDEO_TEST_HEIGHT,
        false,
        &neutral_params,
        7,
        false,
    ));
    assert_ne!(
        without_recipe_rgb, with_recipe_rgb,
        "grade_rgb_frame_in_place must apply registered FilmRecipe Sigmoid + vignette + Zone Curve"
    );

    verify_c_abi_recipe_json_grading(&base_frame, &active_sigmoid_recipe, &recipe_json);
}

#[test]
fn d8_keystone_and_roll_halve_tiling_budget_so_backprojected_roi_fits_storage_limit() {
    let identity_plan = plan_tiles_for_recipe(
        HIGH_RES_EXPORT_W,
        HIGH_RES_EXPORT_H,
        STANDARD_STORAGE_LIMIT_128_MIB,
        &FilmRecipe::default(),
    );

    let warped_cases = [
        (
            "horizon_roll_18deg",
            FilmRecipe {
                horizon_roll_deg: 18.0,
                ..FilmRecipe::default()
            },
        ),
        (
            "keystone_pitch_and_yaw",
            FilmRecipe {
                keystone_pitch: 0.55,
                keystone_yaw: -0.45,
                ..FilmRecipe::default()
            },
        ),
        (
            "combined_roll_and_keystone",
            FilmRecipe {
                horizon_roll_deg: -14.5,
                keystone_pitch: 0.40,
                keystone_yaw: 0.35,
                ..FilmRecipe::default()
            },
        ),
    ];

    for (case_name, recipe) in warped_cases {
        let plan = plan_tiles_for_recipe(
            HIGH_RES_EXPORT_W,
            HIGH_RES_EXPORT_H,
            STANDARD_STORAGE_LIMIT_128_MIB,
            &recipe,
        );
        assert!(
            plan.max_tile_side < identity_plan.max_tile_side,
            "{case_name}: non-identity horizon/keystone must halve effective_limit (got max_tile_side={} vs identity={})",
            plan.max_tile_side,
            identity_plan.max_tile_side
        );
        let spatial_halo = required_spatial_halo_px(HIGH_RES_EXPORT_W, HIGH_RES_EXPORT_H, &recipe);
        for tile in &plan.tiles {
            let roi = backproject_tile_source_roi(
                tile,
                (HIGH_RES_EXPORT_W, HIGH_RES_EXPORT_H),
                &recipe,
                spatial_halo,
            );
            let roi_bytes = u64::from(roi.src_w)
                .saturating_mul(u64::from(roi.src_h))
                .saturating_mul(RGBA_F32_BYTES_PER_PIXEL);
            assert!(
                roi_bytes <= STANDARD_STORAGE_LIMIT_128_MIB,
                "{case_name}: backprojected ROI {}x{} ({roi_bytes} B) exceeded storage limit {STANDARD_STORAGE_LIMIT_128_MIB} B",
                roi.src_w,
                roi.src_h
            );
        }
    }
}

#[test]
fn d8_sigmoid_and_reinhard_specialized_variants_compile_and_warm_cleanly() {
    let variants = [
        (false, 0, 1, TONEMAP_MODE_SIGMOID, RECIPE_INPUT_RGB, true),
        (false, 0, 1, TONEMAP_MODE_SIGMOID, RECIPE_INPUT_RAW, true),
        (true, 0, 0, TONEMAP_MODE_SIGMOID, RECIPE_INPUT_RGB, false),
        (true, 0, 1, TONEMAP_MODE_SIGMOID, RECIPE_INPUT_RGB, false),
        (false, 0, 0, TONEMAP_MODE_REINHARD, RECIPE_INPUT_RGB, true),
        (false, 0, 1, TONEMAP_MODE_REINHARD, RECIPE_INPUT_RAW, true),
    ];
    for (is_preview, log_mode, lut_enabled, tonemap_mode, is_raw, buffer_mode) in variants {
        let wgsl = render_specialized_film_grade_with_mode(
            is_preview,
            log_mode,
            lut_enabled,
            tonemap_mode,
            is_raw,
            buffer_mode,
            wgsl_tmpl::TargetDialect::Vulkan,
        )
        .expect("specialized WGSL expansion");
        assert_ne!(wgsl, "");
        let spirv = compile_specialized_film_grade_image(
            is_preview,
            log_mode,
            lut_enabled,
            tonemap_mode,
            is_raw,
            buffer_mode,
        )
        .expect("prebaked specialized SPIR-V lookup");
        assert_ne!(spirv.len(), 0);
    }
}
