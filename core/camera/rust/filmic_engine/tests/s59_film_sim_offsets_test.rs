//! Track S59.1 regression suite: Film Sim default offsets (`default_exposure_ev`,
//! `awb_shift_kelvin`, `awb_shift_tint`), `effective_temperature_k()` / `effective_tint()`
//! SSOT wiring across GPU + SIMD CPU + RAW DNG + `OP_VIDEO_GRADE_RGB`, XMP sidecar round-trip,
//! `compute_recipe_diff` (`147` params), `parameter_summary`, and calibrated 12-stock defaults.

use std::mem::size_of;

use filmic_engine::{
    FilmRecipe, FilmStockId, ParameterDelta, compute_recipe_diff,
    constants::{
        AWB_SHIFT_KELVIN_MAX, AWB_SHIFT_KELVIN_MIN, AWB_SHIFT_TINT_MAX, AWB_SHIFT_TINT_MIN,
        DEFAULT_EXPOSURE_EV_MAX, DEFAULT_EXPOSURE_EV_MIN, DEFAULT_TEMP_K, DEFAULT_TINT, MAX_TEMP_K,
        MAX_TINT, MIN_TEMP_K, MIN_TINT, PHOTO_QUALITY_ARCHIVAL, RGB_CHANNELS,
        XMP_ATTR_AWB_SHIFT_KELVIN, XMP_ATTR_AWB_SHIFT_TINT, XMP_ATTR_DEFAULT_EXPOSURE_EV,
    },
    cpu_reference::{cpu_grade_rgb_reference, cpu_grade_scene_rec2020_plane_with_noise_reference},
    gpu_compute_kernels::{FILM_SIM_UNIFORMS_BYTES, FilmSimUniforms, FilmicComputePipeline},
    native_video_bridge::{
        NativeVideoGradeParams, build_structured_test_pattern_rgb, grade_rgb_frame_in_place_cpu,
        grade_rgb_frame_with_recipe_in_place,
    },
    pipeline::{
        RgbBuffer,
        dng::{DngExportOptions, embed_or_update_dng_xmp, export_dng_with_options},
        encode_jpeg,
        grading::shared_compute_device,
    },
    presets::preset_for_stock,
    recipe::sanitize_recipe,
    recipe_diff::TOTAL_RECIPE_PARAMETERS,
    video_pipeline::VideoTemporalSmoother,
    yuv_preview::RgbPlaneMut,
};

const EXPECTED_UBO_BYTES: usize = 256;
const EXPECTED_TOTAL_RECIPE_PARAMS: usize = 151;
const FLOAT_EPS: f32 = 1e-5;
const TEST_W: u32 = 32;
const TEST_H: u32 = 24;
const PATCH_W: u32 = 12;
const PATCH_H: u32 = 12;
const VIDEO_SEED: i32 = 4242;
const MAX_PARITY_LSB: u8 = 2;

const TEST_DEFAULT_EV: f32 = 0.67;
const TEST_AWB_SHIFT_K: f32 = 450.0;
const TEST_AWB_SHIFT_TINT: f32 = -8.5;
const STALE_MANUAL_TEMP_K: f32 = 3100.0;
const STALE_MANUAL_TINT: f32 = 35.0;
const MANUAL_OVERRIDE_TEMP_K: f32 = 4100.0;
const MANUAL_OVERRIDE_TINT: f32 = 18.0;
const EXTREME_HIGH_EV: f32 = 9.5;
const EXTREME_LOW_SHIFT_K: f32 = -9500.0;
const EXTREME_HIGH_SHIFT_TINT: f32 = 240.0;
const MID_GRAY_U8: u8 = 128;
const WARM_CAST_R: u8 = 168;
const WARM_CAST_G: u8 = 128;
const WARM_CAST_B: u8 = 92;
const MID_GRAY_SCENE_LINEAR: f32 = 0.18;
const DNG_SAMPLE_STEP: u16 = 257;

fn shared_pipeline() -> FilmicComputePipeline {
    let (device, _name) = shared_compute_device().expect("Vulkan/Lavapipe ComputeDevice required");
    FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new must succeed")
}

fn assert_max_lsb_diff(a: &[u8], b: &[u8], context: &str) {
    assert_eq!(a.len(), b.len(), "{context}: byte length mismatch");
    let max_diff = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0);
    assert!(
        max_diff <= MAX_PARITY_LSB,
        "{context}: GPU/CPU parity exceeded {MAX_PARITY_LSB} LSB (got {max_diff})"
    );
}

#[test]
fn s59_ubo_budget_sanitize_validate_json_filmic_xmp_diff_and_summary() {
    assert_eq!(FILM_SIM_UNIFORMS_BYTES, EXPECTED_UBO_BYTES);
    assert_eq!(size_of::<FilmSimUniforms>(), FILM_SIM_UNIFORMS_BYTES);
    assert_eq!(TOTAL_RECIPE_PARAMETERS, EXPECTED_TOTAL_RECIPE_PARAMS);

    let out_of_bounds = FilmRecipe {
        default_exposure_ev: EXTREME_HIGH_EV,
        awb_shift_kelvin: EXTREME_LOW_SHIFT_K,
        awb_shift_tint: EXTREME_HIGH_SHIFT_TINT,
        ..FilmRecipe::default()
    };
    let warnings = out_of_bounds.validate_parameters();
    assert_eq!(warnings.len(), 3, "expected 3 warnings, got {warnings:?}");
    let clamped = sanitize_recipe(out_of_bounds);
    assert!(clamped.validate().is_ok());
    assert!((clamped.default_exposure_ev - DEFAULT_EXPOSURE_EV_MAX).abs() <= FLOAT_EPS);
    assert!((clamped.awb_shift_kelvin - AWB_SHIFT_KELVIN_MIN).abs() <= FLOAT_EPS);
    assert!((clamped.awb_shift_tint - AWB_SHIFT_TINT_MAX).abs() <= FLOAT_EPS);

    let clamped_low_tint = sanitize_recipe(FilmRecipe {
        awb_shift_tint: -EXTREME_HIGH_SHIFT_TINT,
        ..FilmRecipe::default()
    });
    assert!((clamped_low_tint.awb_shift_tint - AWB_SHIFT_TINT_MIN).abs() <= FLOAT_EPS);

    let non_finite = sanitize_recipe(FilmRecipe {
        default_exposure_ev: f32::NAN,
        awb_shift_kelvin: f32::INFINITY,
        awb_shift_tint: f32::NEG_INFINITY,
        ..FilmRecipe::default()
    });
    assert_eq!(non_finite.default_exposure_ev.to_bits(), 0.0_f32.to_bits());
    assert_eq!(non_finite.awb_shift_kelvin.to_bits(), 0.0_f32.to_bits());
    assert_eq!(non_finite.awb_shift_tint.to_bits(), DEFAULT_TINT.to_bits());

    let custom = FilmRecipe {
        name: "S59 Offset Roundtrip".to_string(),
        default_exposure_ev: TEST_DEFAULT_EV,
        exposure_compensation: TEST_DEFAULT_EV,
        awb_shift_kelvin: TEST_AWB_SHIFT_K,
        awb_shift_tint: TEST_AWB_SHIFT_TINT,
        ..FilmRecipe::default()
    };
    let json = custom.to_json().expect("JSON serialize");
    assert_eq!(FilmRecipe::from_json(&json).expect("JSON parse"), custom);

    let mut legacy_obj = serde_json::to_value(FilmRecipe::default()).expect("default JSON value");
    let map = legacy_obj.as_object_mut().expect("JSON object");
    map.remove("default_exposure_ev");
    map.remove("awb_shift_kelvin");
    map.remove("awb_shift_tint");
    let legacy = FilmRecipe::from_json(&serde_json::to_string(&legacy_obj).expect("legacy str"))
        .expect("legacy JSON parse");
    assert_eq!(legacy.default_exposure_ev.to_bits(), 0.0_f32.to_bits());
    assert_eq!(legacy.awb_shift_kelvin.to_bits(), 0.0_f32.to_bits());
    assert_eq!(legacy.awb_shift_tint.to_bits(), 0.0_f32.to_bits());

    let filmic_path = std::env::temp_dir().join("s59_offsets_roundtrip.filmic");
    let filmic_path_str = filmic_path.to_str().expect("UTF-8 temp path");
    custom.save_to_file(filmic_path_str).expect("save .filmic");
    let from_filmic = FilmRecipe::load_from_file(filmic_path_str).expect("load .filmic");
    std::fs::remove_file(&filmic_path).expect("remove temp .filmic");
    assert_eq!(from_filmic, custom);

    verify_xmp_jpeg_and_dng_roundtrip(&custom, &legacy_obj);
    verify_diff_and_summary(&custom);
}

fn verify_xmp_jpeg_and_dng_roundtrip(custom: &FilmRecipe, legacy_obj: &serde_json::Value) {
    use filmic_engine::capture::{
        exif_xmp::{
            PhotoExifMetadata, build_recipe_xmp_packet, embed_jpeg_exif_and_recipe_xmp,
            extract_recipe_from_photo_xmp,
        },
        transform::PixelSize,
    };

    let xmp = build_recipe_xmp_packet(custom, Some(FilmStockId::NostalgicSun)).expect("build XMP");
    assert!(xmp.contains(XMP_ATTR_DEFAULT_EXPOSURE_EV));
    assert!(xmp.contains(XMP_ATTR_AWB_SHIFT_KELVIN));
    assert!(xmp.contains(XMP_ATTR_AWB_SHIFT_TINT));

    let jpeg = encode_jpeg(
        &RgbBuffer {
            width: PATCH_W,
            height: PATCH_H,
            pixels: vec![MID_GRAY_U8; (PATCH_W * PATCH_H) as usize * RGB_CHANNELS],
        },
        PHOTO_QUALITY_ARCHIVAL,
    )
    .expect("encode JPEG");
    let stamped_jpeg = embed_jpeg_exif_and_recipe_xmp(
        &jpeg,
        &PhotoExifMetadata::default(),
        custom,
        Some(FilmStockId::NostalgicSun),
    )
    .expect("embed JPEG XMP");
    assert_eq!(
        extract_recipe_from_photo_xmp(&stamped_jpeg).expect("extract JPEG XMP"),
        *custom
    );

    let size = PixelSize {
        width: PATCH_W,
        height: PATCH_H,
    };
    let raw_le: Vec<u8> = (0_u16..)
        .take((PATCH_W * PATCH_H) as usize)
        .flat_map(|i| i.wrapping_mul(DNG_SAMPLE_STEP).to_le_bytes())
        .collect();
    let mut dng_bytes = Vec::new();
    export_dng_with_options(
        std::io::Cursor::new(&mut dng_bytes),
        &raw_le,
        size,
        &DngExportOptions::default(),
    )
    .expect("export DNG");
    let stamped_dng = embed_or_update_dng_xmp(&dng_bytes, xmp.as_bytes()).expect("embed DNG XMP");
    assert_eq!(
        extract_recipe_from_photo_xmp(&stamped_dng).expect("extract DNG XMP"),
        *custom
    );

    let legacy_json = serde_json::to_string(legacy_obj).expect("legacy JSON");
    let attr_only_xmp = format!(
        "<?xpacket begin=\"\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\
         <x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\
         <rdf:Description rdf:about=\"\" xmlns:filmic=\"https://filmic.app/ns/recipe/1.0/\" \
         filmic:FormatVersion=\"filmic-recipe-v1\" \
         {XMP_ATTR_DEFAULT_EXPOSURE_EV}=\"-0.5\" \
         {XMP_ATTR_AWB_SHIFT_KELVIN}=\"325\" \
         {XMP_ATTR_AWB_SHIFT_TINT}=\"-6.5\" \
         filmic:RecipeJson='{legacy_json}'/></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
    );
    let stamped_attr_dng = embed_or_update_dng_xmp(&dng_bytes, attr_only_xmp.as_bytes())
        .expect("embed attr-only DNG XMP");
    let parsed_attr =
        extract_recipe_from_photo_xmp(&stamped_attr_dng).expect("parse attr-only DNG XMP");
    assert!((parsed_attr.default_exposure_ev - (-0.5)).abs() <= FLOAT_EPS);
    assert!((parsed_attr.awb_shift_kelvin - 325.0).abs() <= FLOAT_EPS);
    assert!((parsed_attr.awb_shift_tint - (-6.5)).abs() <= FLOAT_EPS);

    verify_malformed_xmp_entities_and_floats(&dng_bytes, &legacy_json);
}

fn verify_malformed_xmp_entities_and_floats(dng_bytes: &[u8], legacy_json: &str) {
    use filmic_engine::capture::exif_xmp::extract_recipe_from_photo_xmp;

    let malformed_xmp = format!(
        "<?xpacket begin=\"\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\
         <x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\
         <rdf:Description rdf:about=\"\" xmlns:filmic=\"https://filmic.app/ns/recipe/1.0/\" \
         filmic:FormatVersion=\"filmic-recipe-v1\" \
         filmic:RecipeName=\"Bad &#xZZ; &amp; &#999999999999;\" \
         {XMP_ATTR_DEFAULT_EXPOSURE_EV}=\"not-a-float\" \
         {XMP_ATTR_AWB_SHIFT_KELVIN}=\"NaN\" \
         {XMP_ATTR_AWB_SHIFT_TINT}=\"&#45;4.25\" \
         filmic:RecipeJson='{legacy_json}'/></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
    );
    let stamped_dng =
        embed_or_update_dng_xmp(dng_bytes, malformed_xmp.as_bytes()).expect("embed malformed XMP");
    let parsed = extract_recipe_from_photo_xmp(&stamped_dng).expect("parse malformed XMP fallback");
    assert_eq!(parsed.default_exposure_ev.to_bits(), 0.0_f32.to_bits());
    assert_eq!(parsed.awb_shift_kelvin.to_bits(), 0.0_f32.to_bits());
    assert!((parsed.awb_shift_tint - (-4.25)).abs() <= FLOAT_EPS);
}

fn verify_diff_and_summary(custom: &FilmRecipe) {
    let neutral = FilmRecipe::default();
    let diff = compute_recipe_diff(&neutral, custom);
    assert_eq!(
        diff.differences.len() + diff.unchanged_count,
        TOTAL_RECIPE_PARAMETERS
    );
    let names: Vec<&str> = diff
        .differences
        .iter()
        .map(|d| d.parameter_name.as_str())
        .collect();
    assert!(names.contains(&"Default Exposure Offset (EV)"));
    assert!(names.contains(&"AWB Warmth Shift (K)"));
    assert!(names.contains(&"AWB Tint Shift"));
    let ev_diff = diff
        .differences
        .iter()
        .find(|d| d.parameter_name == "Default Exposure Offset (EV)")
        .expect("Default Exposure Offset diff entry");
    assert!(matches!(ev_diff.delta, ParameterDelta::Float { .. }));

    let summary = custom.parameter_summary();
    assert!(
        summary.contains("AWB Shift: +450K / -8.5"),
        "missing AWB Shift in summary:\n{summary}"
    );
    assert!(
        summary.contains("Default EV: +0.67 EV"),
        "missing Default EV in summary:\n{summary}"
    );
}

#[test]
fn s59_effective_wb_wiring_across_gpu_cpu_rgb_raw_rec2020_and_video() {
    let base = FilmRecipe::default();
    assert!(!base.has_custom_awb_shift());
    assert!((base.effective_temperature_k() - DEFAULT_TEMP_K).abs() <= FLOAT_EPS);
    assert!((base.effective_tint() - DEFAULT_TINT).abs() <= FLOAT_EPS);

    let shifted_awb = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        smart_awb: true,
        smart_exposure: false,
        face_priority_weight: 0.0,
        temperature: STALE_MANUAL_TEMP_K,
        tint: STALE_MANUAL_TINT,
        awb_shift_kelvin: TEST_AWB_SHIFT_K,
        awb_shift_tint: TEST_AWB_SHIFT_TINT,
        ..FilmRecipe::default()
    };
    assert!(shifted_awb.has_custom_awb_shift());
    assert!(
        (shifted_awb.effective_temperature_k() - (DEFAULT_TEMP_K + TEST_AWB_SHIFT_K)).abs()
            <= FLOAT_EPS
    );
    assert!((shifted_awb.effective_tint() - TEST_AWB_SHIFT_TINT).abs() <= FLOAT_EPS);

    let manual_wb = FilmRecipe {
        smart_awb: false,
        temperature: MANUAL_OVERRIDE_TEMP_K,
        tint: MANUAL_OVERRIDE_TINT,
        ..shifted_awb.clone()
    };
    assert!((manual_wb.effective_temperature_k() - MANUAL_OVERRIDE_TEMP_K).abs() <= FLOAT_EPS);
    assert!((manual_wb.effective_tint() - MANUAL_OVERRIDE_TINT).abs() <= FLOAT_EPS);

    let clamped_hi = FilmRecipe {
        smart_awb: true,
        awb_shift_kelvin: AWB_SHIFT_KELVIN_MAX * 2.0,
        awb_shift_tint: AWB_SHIFT_TINT_MAX * 2.0,
        ..FilmRecipe::default()
    };
    assert!(
        (clamped_hi.effective_temperature_k()
            - (DEFAULT_TEMP_K + AWB_SHIFT_KELVIN_MAX).clamp(MIN_TEMP_K, MAX_TEMP_K))
        .abs()
            <= FLOAT_EPS
    );
    assert!((clamped_hi.effective_tint() - AWB_SHIFT_TINT_MAX).abs() <= FLOAT_EPS);
    let clamped_manual_lo = FilmRecipe {
        smart_awb: false,
        temperature: 100.0,
        tint: -500.0,
        ..FilmRecipe::default()
    };
    assert!((clamped_manual_lo.effective_temperature_k() - MIN_TEMP_K).abs() <= FLOAT_EPS);
    assert!((clamped_manual_lo.effective_tint() - MIN_TINT).abs() <= FLOAT_EPS);
    let clamped_manual_hi = FilmRecipe {
        smart_awb: false,
        temperature: 99_000.0,
        tint: 500.0,
        ..FilmRecipe::default()
    };
    assert!((clamped_manual_hi.effective_temperature_k() - MAX_TEMP_K).abs() <= FLOAT_EPS);
    assert!((clamped_manual_hi.effective_tint() - MAX_TINT).abs() <= FLOAT_EPS);

    let pipeline = shared_pipeline();
    verify_rgb_and_smart_awb_shift(&pipeline, &shifted_awb, &manual_wb);
    verify_scene_rec2020_wb(&pipeline, &shifted_awb, &manual_wb);
    verify_video_wb(&pipeline, &shifted_awb, &manual_wb);
}

fn verify_rgb_and_smart_awb_shift(
    pipeline: &FilmicComputePipeline,
    shifted_awb: &FilmRecipe,
    manual_wb: &FilmRecipe,
) {
    let neutral_rgb = vec![MID_GRAY_U8; (TEST_W * TEST_H) as usize * RGB_CHANNELS];
    let unshifted_awb = FilmRecipe {
        awb_shift_kelvin: 0.0,
        awb_shift_tint: 0.0,
        ..shifted_awb.clone()
    };
    let gpu_unshifted = pipeline
        .process_rgb(&neutral_rgb, TEST_W, TEST_H, &unshifted_awb, None)
        .expect("GPU RGB unshifted");
    let gpu_shifted = pipeline
        .process_rgb(&neutral_rgb, TEST_W, TEST_H, shifted_awb, None)
        .expect("GPU RGB shifted");
    let cpu_shifted = cpu_grade_rgb_reference(&neutral_rgb, TEST_W, TEST_H, shifted_awb, None);
    let gpu_manual = pipeline
        .process_rgb(&neutral_rgb, TEST_W, TEST_H, manual_wb, None)
        .expect("GPU RGB manual");
    let cpu_manual = cpu_grade_rgb_reference(&neutral_rgb, TEST_W, TEST_H, manual_wb, None);

    assert_ne!(
        gpu_unshifted, gpu_shifted,
        "awb_shift must alter RGB output under smart_awb=true"
    );
    assert_ne!(
        gpu_shifted, gpu_manual,
        "smart_awb=false must switch from awb_shift to manual temperature/tint"
    );
    assert_max_lsb_diff(&gpu_shifted, &cpu_shifted, "RGB smart_awb + awb_shift");
    assert_max_lsb_diff(&gpu_manual, &cpu_manual, "RGB manual WB override");

    // Verify CPU `smart_awb` scene neutralization + creative `awb_shift` compose without cancellation:
    let warm_patch: Vec<u8> = [WARM_CAST_R, WARM_CAST_G, WARM_CAST_B]
        .into_iter()
        .cycle()
        .take((PATCH_W * PATCH_H) as usize * RGB_CHANNELS)
        .collect();
    let awb_neutral_only = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        smart_awb: true,
        smart_exposure: false,
        face_priority_weight: 1.0,
        temperature: STALE_MANUAL_TEMP_K,
        tint: STALE_MANUAL_TINT,
        awb_shift_kelvin: 0.0,
        awb_shift_tint: 0.0,
        ..FilmRecipe::default()
    };
    let awb_plus_shift = FilmRecipe {
        awb_shift_kelvin: TEST_AWB_SHIFT_K,
        awb_shift_tint: TEST_AWB_SHIFT_TINT,
        ..awb_neutral_only.clone()
    };
    let out_neutral =
        cpu_grade_rgb_reference(&warm_patch, PATCH_W, PATCH_H, &awb_neutral_only, None);
    let out_shifted = cpu_grade_rgb_reference(&warm_patch, PATCH_W, PATCH_H, &awb_plus_shift, None);
    assert_ne!(
        out_neutral, out_shifted,
        "awb_shift must apply cleanly on top of neutralized smart_awb"
    );
}

fn verify_scene_rec2020_wb(
    pipeline: &FilmicComputePipeline,
    shifted_awb: &FilmRecipe,
    manual_wb: &FilmRecipe,
) {
    let plane = vec![[MID_GRAY_SCENE_LINEAR; RGB_CHANNELS]; (TEST_W * TEST_H) as usize];
    let raw_unshifted = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        awb_shift_kelvin: 0.0,
        awb_shift_tint: 0.0,
        ..shifted_awb.clone()
    };
    let raw_shifted = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        ..shifted_awb.clone()
    };
    let raw_manual = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        ..manual_wb.clone()
    };
    let gpu_raw_unshifted = pipeline
        .process_scene_rec2020_plane_with_noise(&plane, TEST_W, TEST_H, &raw_unshifted, None, None)
        .expect("GPU scene_rec2020 unshifted");
    let gpu_raw_shifted = pipeline
        .process_scene_rec2020_plane_with_noise(&plane, TEST_W, TEST_H, &raw_shifted, None, None)
        .expect("GPU scene_rec2020 shifted");
    let cpu_raw_shifted = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &plane,
        TEST_W,
        TEST_H,
        &raw_shifted,
        None,
        None,
    );
    let gpu_raw_manual = pipeline
        .process_scene_rec2020_plane_with_noise(&plane, TEST_W, TEST_H, &raw_manual, None, None)
        .expect("GPU scene_rec2020 manual");
    let cpu_raw_manual = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &plane,
        TEST_W,
        TEST_H,
        &raw_manual,
        None,
        None,
    );
    assert_ne!(
        gpu_raw_unshifted, gpu_raw_shifted,
        "CAT16 RAW pipeline must apply awb_shift when smart_awb=true"
    );
    assert_ne!(
        gpu_raw_shifted, gpu_raw_manual,
        "CAT16 RAW pipeline must honor manual temperature/tint when smart_awb=false"
    );
    assert_max_lsb_diff(&gpu_raw_shifted, &cpu_raw_shifted, "RAW CAT16 awb_shift");
    assert_max_lsb_diff(&gpu_raw_manual, &cpu_raw_manual, "RAW CAT16 manual WB");
}

fn verify_video_wb(
    pipeline: &FilmicComputePipeline,
    shifted_awb: &FilmRecipe,
    manual_wb: &FilmRecipe,
) {
    let base_video = build_structured_test_pattern_rgb(TEST_W, TEST_H);
    let from_rec = NativeVideoGradeParams::from_recipe(shifted_awb);
    let mut gpu_vid_shift = base_video.clone();
    let mut cpu_vid_shift = base_video.clone();
    pipeline
        .gpu_grade_rgb_frame_in_place(
            &mut RgbPlaneMut {
                data: &mut gpu_vid_shift,
                width: TEST_W,
                height: TEST_H,
            },
            false,
            &from_rec,
            VIDEO_SEED,
            false,
        )
        .expect("GPU video grade shifted");
    assert!(grade_rgb_frame_in_place_cpu(
        &mut cpu_vid_shift,
        TEST_W,
        TEST_H,
        false,
        &from_rec,
        VIDEO_SEED,
        false,
    ));
    assert_max_lsb_diff(
        &gpu_vid_shift,
        &cpu_vid_shift,
        "OP_VIDEO_GRADE_RGB awb_shift",
    );

    let mut recipe_vid_shift = base_video.clone();
    let mut recipe_vid_manual = base_video;
    assert!(grade_rgb_frame_with_recipe_in_place(
        &mut recipe_vid_shift,
        TEST_W,
        TEST_H,
        false,
        false,
        shifted_awb,
        VIDEO_SEED,
    ));
    assert!(grade_rgb_frame_with_recipe_in_place(
        &mut recipe_vid_manual,
        TEST_W,
        TEST_H,
        false,
        false,
        manual_wb,
        VIDEO_SEED,
    ));
    assert_ne!(recipe_vid_shift, recipe_vid_manual);

    let from_json =
        NativeVideoGradeParams::from_recipe_json(&shifted_awb.to_json().expect("JSON str"));
    assert!((from_rec.warmth - from_json.warmth).abs() <= FLOAT_EPS);
    assert!((from_rec.tint - from_json.tint).abs() <= FLOAT_EPS);

    let mut temporal_ctrl = VideoTemporalSmoother::default();
    let frame_rec = temporal_ctrl.smooth_frame_recipe(shifted_awb, [1.0, 1.0, 1.0], 0.0, 0);
    assert!(
        (frame_rec.effective_temperature_k() - shifted_awb.effective_temperature_k()).abs()
            <= FLOAT_EPS
    );
}

#[test]
fn s59_extract_film_sim_apply_preserving_raw_and_stock_catalog_offsets() {
    const NOSTALGIC_SUN_EXPECTED_DEFAULT_EV: f32 = 0.34;
    const CHROME_64_EXPECTED_DEFAULT_EV: f32 = -0.14;
    const CHROME_64_EXPECTED_AWB_SHIFT_K: f32 = 75.0;
    const MANUAL_PUSH_EV: f32 = 1.25;
    const EXPECTED_STOCK_OFFSETS: [(FilmStockId, f32, f32, f32); 12] = [
        (
            FilmStockId::NostalgicSun,
            NOSTALGIC_SUN_EXPECTED_DEFAULT_EV,
            215.0,
            1.5,
        ),
        (FilmStockId::Golden200, 0.14, 125.0, 0.5),
        (FilmStockId::StreetNeg, -0.06, -65.0, 0.5),
        (FilmStockId::SundayMorning, 0.42, 135.0, 1.5),
        (
            FilmStockId::Chrome64,
            CHROME_64_EXPECTED_DEFAULT_EV,
            CHROME_64_EXPECTED_AWB_SHIFT_K,
            0.5,
        ),
        (FilmStockId::Vivid400, 0.12, 20.0, 0.0),
        (FilmStockId::Tungsten800T, -0.04, -450.0, -2.0),
        (FilmStockId::CompactCcd, 0.24, -110.0, 0.0),
        (FilmStockId::Standard, 0.0, 0.0, 0.0),
        (FilmStockId::IronAndSilver, -0.08, 0.0, 0.0),
        (FilmStockId::ClassicBw, 0.14, 0.0, 0.0),
        (FilmStockId::FadedNewsprint, 0.12, 0.0, 0.0),
    ];

    for (stock, exp_ev, exp_shift_k, exp_shift_tint) in EXPECTED_STOCK_OFFSETS {
        let recipe = preset_for_stock(stock).recipe;
        assert!(
            (recipe.default_exposure_ev - exp_ev).abs() <= FLOAT_EPS,
            "{stock:?} default_exposure_ev={} != {exp_ev}",
            recipe.default_exposure_ev
        );
        assert!(
            (recipe.exposure_compensation - exp_ev).abs() <= FLOAT_EPS,
            "{stock:?} exposure_compensation={} != {exp_ev}",
            recipe.exposure_compensation
        );
        assert!(
            (recipe.awb_shift_kelvin - exp_shift_k).abs() <= FLOAT_EPS,
            "{stock:?} awb_shift_kelvin={} != {exp_shift_k}",
            recipe.awb_shift_kelvin
        );
        assert!(
            (recipe.awb_shift_tint - exp_shift_tint).abs() <= FLOAT_EPS,
            "{stock:?} awb_shift_tint={} != {exp_shift_tint}",
            recipe.awb_shift_tint
        );
        assert!(recipe.smart_awb, "{stock:?} must default to smart_awb=true");
        let expected_sim = FilmRecipe {
            iso: FilmRecipe::default().iso,
            defringe_amount: 0.0,
            moire_suppression: 0.0,
            ..recipe.clone()
        };
        assert_eq!(recipe.extract_film_sim(), expected_sim);
    }

    // Switching from NostalgicSun (+0.24 EV) to Chrome64 (-0.33 EV) on an unedited RAW negative
    // adopts Chrome64's -0.33 EV, whereas an explicit per-shot +1.25 EV override is preserved:
    let nostalgic = preset_for_stock(FilmStockId::NostalgicSun).recipe;
    let chrome = preset_for_stock(FilmStockId::Chrome64).recipe;
    let switched_unedited = chrome.apply_film_sim_preserving_raw_develop(&nostalgic);
    assert!(
        (switched_unedited.exposure_compensation - CHROME_64_EXPECTED_DEFAULT_EV).abs()
            <= FLOAT_EPS
    );
    assert!(
        (switched_unedited.default_exposure_ev - CHROME_64_EXPECTED_DEFAULT_EV).abs() <= FLOAT_EPS
    );
    assert!(
        (switched_unedited.awb_shift_kelvin - CHROME_64_EXPECTED_AWB_SHIFT_K).abs() <= FLOAT_EPS
    );

    let manually_pushed_raw = FilmRecipe {
        smart_awb: false,
        temperature: MANUAL_OVERRIDE_TEMP_K,
        exposure_compensation: MANUAL_PUSH_EV,
        ..nostalgic.clone()
    };
    let switched_pushed = chrome.apply_film_sim_preserving_raw_develop(&manually_pushed_raw);
    assert!(!switched_pushed.smart_awb);
    assert!((switched_pushed.temperature - MANUAL_OVERRIDE_TEMP_K).abs() <= FLOAT_EPS);
    assert!((switched_pushed.exposure_compensation - MANUAL_PUSH_EV).abs() <= FLOAT_EPS);
    assert!(
        (switched_pushed.default_exposure_ev - CHROME_64_EXPECTED_DEFAULT_EV).abs() <= FLOAT_EPS
    );
    assert!((switched_pushed.awb_shift_kelvin - CHROME_64_EXPECTED_AWB_SHIFT_K).abs() <= FLOAT_EPS);

    verify_extract_film_sim_zero_dial_and_clamping(&nostalgic, NOSTALGIC_SUN_EXPECTED_DEFAULT_EV);
}

fn verify_extract_film_sim_zero_dial_and_clamping(
    nostalgic: &FilmRecipe,
    expected_nostalgic_default_ev: f32,
) {
    // Unmodified NostalgicSun (+0.24 EV) preserves +0.24 EV on extraction:
    let unmodified_sim = nostalgic.extract_film_sim();
    assert!(
        (unmodified_sim.default_exposure_ev - expected_nostalgic_default_ev).abs() <= FLOAT_EPS
    );
    assert!(
        (unmodified_sim.exposure_compensation - expected_nostalgic_default_ev).abs() <= FLOAT_EPS
    );

    // Dialing NostalgicSun (+0.24 EV) back to 0.0 EV and extracting a custom Film Sim must
    // produce default_exposure_ev == 0.0 and exposure_compensation == 0.0 (never snap to +0.24):
    let dialed_zero_nostalgic = FilmRecipe {
        exposure_compensation: 0.0,
        ..nostalgic.clone()
    };
    let dialed_zero_sim = dialed_zero_nostalgic.extract_film_sim();
    assert_eq!(
        dialed_zero_sim.default_exposure_ev.to_bits(),
        0.0_f32.to_bits()
    );
    assert_eq!(
        dialed_zero_sim.exposure_compensation.to_bits(),
        0.0_f32.to_bits()
    );

    // Non-finite exposure_compensation falls back to finite default_exposure_ev (+0.24 EV):
    let nan_ev_nostalgic = FilmRecipe {
        exposure_compensation: f32::NAN,
        ..nostalgic.clone()
    };
    let nan_fallback_sim = nan_ev_nostalgic.extract_film_sim();
    assert!(
        (nan_fallback_sim.default_exposure_ev - expected_nostalgic_default_ev).abs() <= FLOAT_EPS
    );
    assert!(
        (nan_fallback_sim.exposure_compensation - expected_nostalgic_default_ev).abs() <= FLOAT_EPS
    );

    // Extracting a custom Film Sim clamps exposure_compensation into [-2.0, +2.0] default_exposure_ev:
    let extreme_ev_photo = FilmRecipe {
        exposure_compensation: 3.5,
        smart_awb: true,
        awb_shift_kelvin: TEST_AWB_SHIFT_K,
        awb_shift_tint: TEST_AWB_SHIFT_TINT,
        shadow_lift: 0.4,
        denoise_luma: 0.5,
        ..FilmRecipe::default()
    };
    let extracted = extreme_ev_photo.extract_film_sim();
    assert!((extracted.default_exposure_ev - DEFAULT_EXPOSURE_EV_MAX).abs() <= FLOAT_EPS);
    assert!((extracted.exposure_compensation - DEFAULT_EXPOSURE_EV_MAX).abs() <= FLOAT_EPS);
    assert!((extracted.awb_shift_kelvin - TEST_AWB_SHIFT_K).abs() <= FLOAT_EPS);
    assert!((extracted.awb_shift_tint - TEST_AWB_SHIFT_TINT).abs() <= FLOAT_EPS);
    assert_eq!(extracted.shadow_lift.to_bits(), 0.0_f32.to_bits());
    assert!((extracted.denoise_luma - 0.5).abs() <= FLOAT_EPS);
    let min_ev_check = DEFAULT_EXPOSURE_EV_MIN;
    assert!((min_ev_check - (-2.0)).abs() <= FLOAT_EPS);
}
