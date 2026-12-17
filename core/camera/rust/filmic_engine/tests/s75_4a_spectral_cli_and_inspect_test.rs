//! Track `S75.4A` verification suite (zero magic literals):
//! 1. Stage-4 `apply_saturation` working-space luma parity (`Rec.2020` vs `Rec.709`, GPU == CPU).
//! 2. `SpectralGlassFilter` (`apply_to_recipe_matrix`) + `--mono-filter` / `--glass-filter` CLI
//!    end-to-end unframed & framed `develop`, `batch`, and `video develop` wiring (`ortho580`,
//!    `red25`, `sodium-notch`, `blue47`, `yellow8`) plus `--mist-profile` optical mist wiring.
//! 3. `6×6` Fujifilm X-Trans, `cpp == 3` `LinearRaw`, and Wave S74/S75 camera profile DNG
//!    inspection across `inspect_dng_bytes`, `api::inspect_raw_dng_bytes`, and `demosaic_xtrans`.

mod s75_4a_test_support;

use std::fs;

use dng_io::{
    DngCompressionMode, DngProfileAndCfaSpec, DngSize, PostRawExposureMetadata, RawCfaLayout,
    SensorBlackLevels, SensorDngMetadata, SensorDngOpticalCalibration, Srational, Urational,
    XTransCfaPattern, decode_dng_linear_raw, decode_dng_xtrans_mosaic,
    write_mosaic_dng_with_profile_and_cfa,
};
use filmic_engine::{
    api::inspect_raw_dng_bytes,
    capture::{
        develop::{OutputGeometry, develop_raw_or_fallback},
        exif_xmp::extract_recipe_from_photo_xmp,
    },
    cli::{
        GlassFilterArg, MonoContrastFilterArg,
        io::{load_input, process_gpu_rgb},
        run_from_args,
        video_ops::finalize_video_recipe_for_transfer,
    },
    color_science::{SpectralGlassFilter, aces_cct::export_look_cube_lut},
    constants::{RGB_CHANNELS, RGBA_CHANNELS, U8_MAX_F32},
    cpu_reference::{
        cpu_grade_float_plane_with_uniforms_reference, cpu_grade_rgb_with_uniforms_reference,
    },
    gpu_compute_kernels::FilmSimUniforms,
    gpu_compute_pipeline::FilmicComputePipeline,
    native_video_bridge::develop_session::NegativeTransfer,
    pipeline::{
        dng_inspect::{
            CFA_PATTERN_LINEAR_RAW, CFA_PATTERN_XTRANS_6X6, DNG_LINEAR_RAW_REPEAT_DIM,
            DNG_XTRANS_REPEAT_DIM, TIFF_TAG_PROFILE_GAIN_TABLE_MAP,
            TIFF_TAG_PROFILE_HUE_SAT_MAP_DATA_1, TIFF_TAG_PROFILE_HUE_SAT_MAP_DATA_2,
            TIFF_TAG_PROFILE_HUE_SAT_MAP_DIMS, TIFF_TAG_PROFILE_HUE_SAT_MAP_ENCODING,
            TIFF_TAG_PROFILE_LOOK_TABLE_DATA, TIFF_TAG_PROFILE_LOOK_TABLE_DIMS,
            TIFF_TAG_PROFILE_LOOK_TABLE_ENCODING, TIFF_TAG_PROFILE_NAME,
            TIFF_TAG_PROFILE_TONE_CURVE, inspect_dng_bytes,
        },
        grading::shared_compute_device,
    },
    presets::{CubeLut3D, FilmStockId, preset_for_stock},
    recipe::{FilmRecipe, MonoContrastFilter, RecipeInputDomain, TonemapMode},
    shaders::{compile_wgsl_to_spirv, shader_bindings::embedded::demosaic_xtrans},
};
use s75_4a_test_support::{
    ASN_B_NUM, ASN_DENOM, ASN_G_NUM, ASN_R_NUM, GlassDomainFixtures, GlassDomainRecipes,
    ILLUM_D65_ID, ILLUM_STD_A_ID, LINEAR_RAW_BLACK_U16, LINEAR_RAW_WHITE_U16, MATRIX_EPSILON,
    MAX_PARITY_LSB, MID_GREY_U8, MIN_MATRIX_DOMAIN_SEPARATION, MIN_MIST_DELTA_U8,
    MIN_WORKING_DOMAIN_GLASS_DELTA_U8, PURE_BLUE_U8, PURE_RED_U8, ScratchDir,
    TEST_BLACK_LEVEL_12BIT, TEST_DNG_H, TEST_DNG_W, TEST_GREEN_SIGNAL_U16, TEST_WHITE_LEVEL_12BIT,
    assert_cli_batch_mixed_glass_domain, assert_cli_develop_dng_glass_domain,
    assert_cli_develop_sdr_glass_domain, assert_framed_single_dng_glass_domain,
    assert_framed_single_sdr_glass_domain, assert_recipe_matches_glass_matrix,
    build_glass_domain_recipes, build_linear_raw_dng_with_profile_tags, build_multicolor_bayer_dng,
    build_multicolor_bgra_frame, build_multicolor_p010_frame, build_profile_tables_fixture,
    compute_gallery_white_inner_rect, extract_framed_inner_rgb, max_f32_diff, max_matrix_diff,
    max_u8_diff, mean_abs_u8_diff, run_reference_video_bgra, run_reference_video_p010,
    write_display_p3_tiff_fixture, write_glass_domain_fixtures, write_srgb_tiff_fixture,
};

const STRIP_W: u32 = 12;
const STRIP_H: u32 = 2;
const PARTIAL_DESATURATION: f32 = 0.35;
const CURVE_TOE_ASYMMETRY_R: f32 = 0.28;
const CURVE_SHOULDER_ASYMMETRY_B: f32 = -0.24;
const PURE_RED_F32: [f32; RGB_CHANNELS] = [0.85, 0.04, 0.03];
const PURE_BLUE_F32: [f32; RGB_CHANNELS] = [0.03, 0.06, 0.88];
const CYAN_SKY_F32: [f32; RGB_CHANNELS] = [0.05, 0.58, 0.82];
const WARM_SODIUM_F32: [f32; RGB_CHANNELS] = [0.76, 0.48, 0.04];
const MID_GREY_F32: [f32; RGB_CHANNELS] = [0.36, 0.36, 0.36];
const BRIGHT_GREY_F32: [f32; RGB_CHANNELS] = [0.72, 0.72, 0.72];
const MIN_REC2020_VS_709_CHANNEL_DELTA: u8 = 2;
const MIN_REC2020_VS_709_WEIGHT_DELTA: f32 = 0.04;
const GREY_PIXEL_BYTE_OFFSET: usize = 6;
const MIN_FILTER_SEPARATION_U8: u8 = 12;
const RED_PROBE_X: u32 = 2;
const AMBER_PROBE_X: u32 = 15;
const VIDEO_TEST_W: u32 = 18;
const VIDEO_TEST_H: u32 = 12;
const VIDEO_TEST_W_STR: &str = "18";
const VIDEO_TEST_H_STR: &str = "12";
const TEST_MIST_STRENGTH_STR: &str = "0.65";
const FRAMED_BATCH_JPEG_RATIO_FACTOR: f64 = 2.0;
const LUT_FLOAT_PARITY_EPS: f32 = 1.0e-4;
const MIN_LUT_DOMAIN_DELTA: f32 = 0.05;

#[test]
fn s75_4a_mono_filter_rec709_weights_match_41band_spectral_physics() {
    for &mono_filter in MonoContrastFilter::all() {
        let got = mono_filter.channel_weights();
        let spec = mono_filter
            .spectral_glass_filter()
            .monochrome_weights_rec709();
        let sum = got[0] + got[1] + got[2];
        assert!(
            (sum - 1.0).abs() <= MATRIX_EPSILON,
            "{mono_filter:?} Rec.709 weights must sum to 1.0, got {sum}"
        );
        for ch in 0..RGB_CHANNELS {
            assert!(
                (got[ch] - spec[ch]).abs() < MATRIX_EPSILON,
                "{mono_filter:?} Rec.709 channel {ch}: const={} vs 41-band={}",
                got[ch],
                spec[ch]
            );
        }
    }
}

#[test]
fn s75_4a_cli_glass_filter_rec709_for_sdr_vs_rec2020_for_dng() {
    let fixtures = write_glass_domain_fixtures("glass_domain_timing");
    let base_recipe = FilmRecipe {
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };

    for filter_arg in [GlassFilterArg::Ortho580, GlassFilterArg::Red25] {
        let slug = filter_arg.slug();
        let recipes =
            build_glass_domain_recipes(&base_recipe, filter_arg.to_spectral_glass_filter());
        assert_cli_develop_sdr_glass_domain(&fixtures, slug, &recipes);
        let (expected_dng, wrong_dng) =
            assert_cli_develop_dng_glass_domain(&fixtures, slug, &recipes);
        assert_cli_batch_mixed_glass_domain(&fixtures, slug, &recipes, &expected_dng, &wrong_dng);
    }
}

fn assert_framed_single_develop_glass_domains(
    fixtures: &GlassDomainFixtures,
    slug: &str,
    recipes: &GlassDomainRecipes,
) {
    let inner_rect = assert_framed_single_sdr_glass_domain(fixtures, slug, recipes);
    assert_framed_single_dng_glass_domain(fixtures, slug, recipes, inner_rect);
}

fn assert_framed_batch_mixed_glass_domains(
    fixtures: &GlassDomainFixtures,
    base_recipe: &FilmRecipe,
    filter_arg: GlassFilterArg,
    recipes: &GlassDomainRecipes,
) {
    let slug = filter_arg.slug();
    let flt = filter_arg.to_spectral_glass_filter();
    let batch_dir = fixtures.scratch.0.join(format!("framed_batch_{slug}"));
    run_from_args([
        "filmic",
        "batch",
        fixtures.sdr_png_path.to_str().expect("utf8"),
        fixtures.dng_path.to_str().expect("utf8"),
        "-o",
        batch_dir.to_str().expect("utf8"),
        "--grain",
        "0.0",
        "--glass-filter",
        slug,
        "--frame-style",
        "gallery-white",
        "-q",
        "100",
        "--overwrite",
        "-j",
        "2",
    ])
    .expect("CLI framed mixed batch with --glass-filter");

    let sdr_bytes = fs::read(batch_dir.join("sdr_scene.jpg")).expect("read framed batch SDR jpg");
    let dng_bytes = fs::read(batch_dir.join("raw_scene.jpg")).expect("read framed batch DNG jpg");
    let sdr_xmp = extract_recipe_from_photo_xmp(&sdr_bytes).expect("extract framed batch SDR XMP");
    let dng_xmp = extract_recipe_from_photo_xmp(&dng_bytes).expect("extract framed batch DNG XMP");
    assert_recipe_matches_glass_matrix(&sdr_xmp, base_recipe, flt.spectral_filter_matrix_rec709());
    assert!(
        max_matrix_diff(&sdr_xmp, &recipes.rec_2020) >= MIN_MATRIX_DOMAIN_SEPARATION,
        "framed batch {slug} SDR XMP matrix must diverge from Rec.2020"
    );
    assert_recipe_matches_glass_matrix(&dng_xmp, base_recipe, flt.spectral_filter_matrix_rec2020());
    assert!(
        max_matrix_diff(&dng_xmp, &recipes.rec_709) >= MIN_MATRIX_DOMAIN_SEPARATION,
        "framed batch {slug} DNG XMP matrix must diverge from Rec.709"
    );

    let expected_709 = process_gpu_rgb(
        load_input(&fixtures.sdr_png_path).expect("load sdr png"),
        &recipes.rec_709,
    )
    .expect("ref sdr 709");
    let wrong_2020 = process_gpu_rgb(
        load_input(&fixtures.sdr_png_path).expect("load sdr png"),
        &recipes.wrong_2020_on_sdr,
    )
    .expect("wrong sdr 2020");
    let inner_rect = compute_gallery_white_inner_rect(&expected_709);
    let batch_sdr_img = image::load_from_memory(&sdr_bytes)
        .expect("decode framed batch SDR jpg")
        .to_rgb8();
    let batch_sdr_inner = extract_framed_inner_rgb(&batch_sdr_img, inner_rect);
    let err_709 = mean_abs_u8_diff(&batch_sdr_inner, &expected_709.pixels);
    let err_2020 = mean_abs_u8_diff(&batch_sdr_inner, &wrong_2020.pixels);
    assert!(
        err_709 * FRAMED_BATCH_JPEG_RATIO_FACTOR < err_2020,
        "framed batch {slug} SDR inner pixels must track Rec.709 ({err_709:.2}) over Rec.2020 ({err_2020:.2})"
    );
}

#[test]
fn s75_4a_framed_cli_develop_and_batch_glass_filter_and_mist_domains() {
    let fixtures = write_glass_domain_fixtures("framed_glass_and_mist");
    let base_recipe = FilmRecipe {
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };

    for filter_arg in [GlassFilterArg::Ortho580, GlassFilterArg::Red25] {
        let recipes =
            build_glass_domain_recipes(&base_recipe, filter_arg.to_spectral_glass_filter());
        assert_framed_single_develop_glass_domains(&fixtures, filter_arg.slug(), &recipes);
        assert_framed_batch_mixed_glass_domains(&fixtures, &base_recipe, filter_arg, &recipes);
    }

    let plain_framed_out = fixtures.scratch.0.join("framed_no_mist.png");
    let mist_framed_out = fixtures.scratch.0.join("framed_with_mist.png");
    run_from_args([
        "filmic",
        "develop",
        fixtures.sdr_png_path.to_str().expect("utf8"),
        "-o",
        plain_framed_out.to_str().expect("utf8"),
        "--grain",
        "0.0",
        "--frame-style",
        "gallery-white",
    ])
    .expect("framed develop without mist");
    run_from_args([
        "filmic",
        "develop",
        fixtures.sdr_png_path.to_str().expect("utf8"),
        "-o",
        mist_framed_out.to_str().expect("utf8"),
        "--grain",
        "0.0",
        "--frame-style",
        "gallery-white",
        "--mist-profile",
        "classic-mist",
        "--mist-strength",
        TEST_MIST_STRENGTH_STR,
    ])
    .expect("framed develop with mist");
    let plain_img = image::open(&plain_framed_out)
        .expect("decode plain framed PNG")
        .to_rgb8();
    let mist_img = image::open(&mist_framed_out)
        .expect("decode mist framed PNG")
        .to_rgb8();
    assert_eq!(plain_img.dimensions(), mist_img.dimensions());
    assert!(
        max_u8_diff(plain_img.as_raw(), mist_img.as_raw()) >= MIN_MIST_DELTA_U8,
        "framed CLI develop must apply --mist-profile/--mist-strength to developed image"
    );
}

fn assert_framed_srgb_tiff_develop_matches_unframed_rec709(
    fixtures: &GlassDomainFixtures,
    tif_path: &std::path::Path,
    base_recipe: &FilmRecipe,
    recipes: &GlassDomainRecipes,
) -> filmic_engine::color_science::filmic_hdr::GainMapInnerRect {
    let slug = GlassFilterArg::Ortho580.slug();
    let flt = GlassFilterArg::Ortho580.to_spectral_glass_filter();
    let expected_709 = process_gpu_rgb(
        load_input(tif_path).expect("load srgb tif"),
        &recipes.rec_709,
    )
    .expect("ref tif 709");
    let wrong_2020 = process_gpu_rgb(
        load_input(tif_path).expect("load srgb tif"),
        &recipes.wrong_2020_on_sdr,
    )
    .expect("wrong tif 2020");
    assert!(
        max_u8_diff(&expected_709.pixels, &wrong_2020.pixels) >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
        "sRGB TIFF Rec.709 vs Rec.2020 ortho580 must separate"
    );
    let inner_rect = compute_gallery_white_inner_rect(&expected_709);

    let unframed_jpg = fixtures.scratch.0.join("unframed_srgb_tif.jpg");
    let unframed_png = fixtures.scratch.0.join("unframed_srgb_tif.png");
    let framed_jpg = fixtures.scratch.0.join("framed_srgb_tif.jpg");
    let framed_png = fixtures.scratch.0.join("framed_srgb_tif.png");
    let tif_s = tif_path.to_str().expect("utf8");
    for (out, framed) in [
        (&unframed_jpg, false),
        (&unframed_png, false),
        (&framed_jpg, true),
        (&framed_png, true),
    ] {
        let mut args = vec![
            "filmic",
            "develop",
            tif_s,
            "-o",
            out.to_str().expect("utf8"),
            "--grain",
            "0.0",
            "--glass-filter",
            slug,
            "-q",
            "100",
        ];
        if framed {
            args.extend(["--frame-style", "gallery-white"]);
        }
        run_from_args(args).expect("CLI develop sRGB TIFF");
    }

    let unframed_xmp =
        extract_recipe_from_photo_xmp(&fs::read(&unframed_jpg).expect("read unframed tif jpg"))
            .expect("unframed TIFF XMP");
    let framed_xmp =
        extract_recipe_from_photo_xmp(&fs::read(&framed_jpg).expect("read framed tif jpg"))
            .expect("framed TIFF XMP");
    assert_eq!(unframed_xmp.is_raw, RecipeInputDomain::Rgb);
    assert_eq!(framed_xmp.is_raw, RecipeInputDomain::Rgb);
    assert_recipe_matches_glass_matrix(
        &framed_xmp,
        base_recipe,
        flt.spectral_filter_matrix_rec709(),
    );
    assert!(
        max_matrix_diff(&framed_xmp, &recipes.rec_2020) >= MIN_MATRIX_DOMAIN_SEPARATION,
        "framed sRGB TIFF XMP matrix must diverge from Rec.2020"
    );
    assert!(
        max_matrix_diff(&framed_xmp, &unframed_xmp) <= MATRIX_EPSILON,
        "framed and unframed sRGB TIFF XMP matrices must match"
    );

    let unframed_px = image::open(&unframed_png)
        .expect("decode unframed tif png")
        .to_rgb8()
        .into_raw();
    let framed_img = image::open(&framed_png)
        .expect("decode framed tif png")
        .to_rgb8();
    let inner_px = extract_framed_inner_rgb(&framed_img, inner_rect);
    let diff_unframed = max_u8_diff(&inner_px, &unframed_px);
    let diff_709 = max_u8_diff(&inner_px, &expected_709.pixels);
    let diff_2020 = max_u8_diff(&inner_px, &wrong_2020.pixels);
    assert!(
        diff_unframed <= MAX_PARITY_LSB && diff_709 <= MAX_PARITY_LSB,
        "framed sRGB TIFF inner pixels must match unframed Rec.709 (diff_unframed={diff_unframed}, diff_709={diff_709}, diff_2020={diff_2020})"
    );
    assert!(
        diff_2020 >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
        "framed sRGB TIFF inner pixels must diverge from Rec.2020 (diff_2020={diff_2020})"
    );
    inner_rect
}

fn assert_framed_tiff_batch_p3_and_dng_domains(
    fixtures: &GlassDomainFixtures,
    tif_path: &std::path::Path,
    base_recipe: &FilmRecipe,
    recipes: &GlassDomainRecipes,
    inner_rect: filmic_engine::color_science::filmic_hdr::GainMapInnerRect,
) {
    let slug = GlassFilterArg::Ortho580.slug();
    let flt = GlassFilterArg::Ortho580.to_spectral_glass_filter();
    let batch_dir = fixtures.scratch.0.join("framed_batch_tif_dng");
    run_from_args([
        "filmic",
        "batch",
        tif_path.to_str().expect("utf8"),
        fixtures.dng_path.to_str().expect("utf8"),
        "-o",
        batch_dir.to_str().expect("utf8"),
        "--grain",
        "0.0",
        "--glass-filter",
        slug,
        "--frame-style",
        "gallery-white",
        "-q",
        "100",
        "--overwrite",
        "-j",
        "2",
    ])
    .expect("framed batch on sRGB TIFF + DNG");
    let tif_batch_xmp = extract_recipe_from_photo_xmp(
        &fs::read(batch_dir.join("sdr_scene.jpg")).expect("read batch tif jpg"),
    )
    .expect("batch TIFF XMP");
    let dng_batch_xmp = extract_recipe_from_photo_xmp(
        &fs::read(batch_dir.join("raw_scene.jpg")).expect("read batch dng jpg"),
    )
    .expect("batch DNG XMP");
    assert_eq!(tif_batch_xmp.is_raw, RecipeInputDomain::Rgb);
    assert_recipe_matches_glass_matrix(
        &tif_batch_xmp,
        base_recipe,
        flt.spectral_filter_matrix_rec709(),
    );
    assert!(max_matrix_diff(&tif_batch_xmp, &recipes.rec_2020) >= MIN_MATRIX_DOMAIN_SEPARATION);
    assert_eq!(dng_batch_xmp.is_raw, RecipeInputDomain::Raw);
    assert_recipe_matches_glass_matrix(
        &dng_batch_xmp,
        base_recipe,
        flt.spectral_filter_matrix_rec2020(),
    );

    let p3_tif = write_display_p3_tiff_fixture(&fixtures.scratch.0, "p3_scene.tif");
    let p3_out = fixtures.scratch.0.join("framed_p3_tif.jpg");
    run_from_args([
        "filmic",
        "develop",
        p3_tif.to_str().expect("utf8"),
        "-o",
        p3_out.to_str().expect("utf8"),
        "--grain",
        "0.0",
        "--glass-filter",
        slug,
        "--frame-style",
        "gallery-white",
        "-q",
        "100",
    ])
    .expect("framed develop Display P3 TIFF");
    let p3_xmp = extract_recipe_from_photo_xmp(&fs::read(&p3_out).expect("read framed p3 jpg"))
        .expect("framed Display P3 TIFF XMP");
    assert_eq!(p3_xmp.is_raw, RecipeInputDomain::Rgb);
    assert_recipe_matches_glass_matrix(&p3_xmp, base_recipe, flt.spectral_filter_matrix_rec2020());
    assert!(
        max_matrix_diff(&p3_xmp, &recipes.rec_709) >= MIN_MATRIX_DOMAIN_SEPARATION,
        "framed Display P3 TIFF must preserve wide-gamut Rec.2020 matrix"
    );

    assert_framed_single_dng_glass_domain(fixtures, slug, recipes, inner_rect);
}

#[test]
fn s75_4a_framed_cli_srgb_tiff_uses_rec709_and_dng_uses_rec2020() {
    let fixtures = write_glass_domain_fixtures("framed_rgb_tiff_domain");
    let tif_path = write_srgb_tiff_fixture(&fixtures.scratch.0, "sdr_scene.tif");
    let base_recipe = FilmRecipe {
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let recipes = build_glass_domain_recipes(
        &base_recipe,
        GlassFilterArg::Ortho580.to_spectral_glass_filter(),
    );
    let inner_rect = assert_framed_srgb_tiff_develop_matches_unframed_rec709(
        &fixtures,
        &tif_path,
        &base_recipe,
        &recipes,
    );
    assert_framed_tiff_batch_p3_and_dng_domains(
        &fixtures,
        &tif_path,
        &base_recipe,
        &recipes,
        inner_rect,
    );
}

fn assert_cli_lut_export_glass_and_mist_rejection(
    scratch: &ScratchDir,
    recipes: &GlassDomainRecipes,
) {
    let lut_out = scratch.0.join("ortho580.cube");
    run_from_args([
        "filmic",
        "lut",
        "export",
        "-o",
        lut_out.to_str().expect("utf8"),
        "--glass-filter",
        GlassFilterArg::Ortho580.slug(),
    ])
    .expect("CLI lut export --glass-filter ortho580");
    let cli_lut_text = fs::read_to_string(&lut_out).expect("read exported .cube");
    let cli_lut = CubeLut3D::parse(&cli_lut_text).expect("parse exported .cube");
    let ref_709_text =
        export_look_cube_lut(&recipes.rec_709, None, "Ref709").expect("ref 709 cube");
    let wrong_2020_text = export_look_cube_lut(&recipes.wrong_2020_on_sdr, None, "Wrong2020")
        .expect("wrong 2020 cube");
    let ref_709_lut = CubeLut3D::parse(&ref_709_text).expect("parse ref 709 cube");
    let wrong_2020_lut = CubeLut3D::parse(&wrong_2020_text).expect("parse wrong 2020 cube");
    assert!(
        max_f32_diff(&cli_lut.rgba_floats, &ref_709_lut.rgba_floats) <= LUT_FLOAT_PARITY_EPS,
        "CLI lut export --glass-filter ortho580 must bake Rec.709 filter matrix"
    );
    assert!(
        max_f32_diff(&cli_lut.rgba_floats, &wrong_2020_lut.rgba_floats) >= MIN_LUT_DOMAIN_DELTA,
        "CLI lut export --glass-filter ortho580 must not bake Rec.2020 filter matrix"
    );

    let mist_lut_out = scratch.0.join("rejected_mist.cube");
    let mist_err = run_from_args([
        "filmic",
        "lut",
        "export",
        "-o",
        mist_lut_out.to_str().expect("utf8"),
        "--mist-profile",
        "classic-mist",
    ])
    .expect_err("lut export must loudly reject --mist-profile");
    assert!(
        mist_err.to_ascii_lowercase().contains("mist"),
        "expected mist rejection message, got: {mist_err}"
    );
    assert!(!mist_lut_out.exists());
}

fn assert_cli_burst_glass_and_mist(scratch: &ScratchDir, recipes: &GlassDomainRecipes) {
    let dng_bytes = build_multicolor_bayer_dng();
    let f0 = scratch.0.join("burst_0.dng");
    let f1 = scratch.0.join("burst_1.dng");
    fs::write(&f0, &dng_bytes).expect("write burst_0.dng");
    fs::write(&f1, &dng_bytes).expect("write burst_1.dng");
    let burst_ortho_out = scratch.0.join("burst_ortho.png");
    let burst_mist_out = scratch.0.join("burst_mist.png");
    run_from_args([
        "filmic",
        "burst",
        f0.to_str().expect("utf8"),
        f1.to_str().expect("utf8"),
        "-o",
        burst_ortho_out.to_str().expect("utf8"),
        "--grain",
        "0.0",
        "--glass-filter",
        GlassFilterArg::Ortho580.slug(),
    ])
    .expect("CLI burst --glass-filter ortho580");
    run_from_args([
        "filmic",
        "burst",
        f0.to_str().expect("utf8"),
        f1.to_str().expect("utf8"),
        "-o",
        burst_mist_out.to_str().expect("utf8"),
        "--grain",
        "0.0",
        "--glass-filter",
        GlassFilterArg::Ortho580.slug(),
        "--mist-profile",
        "classic-mist",
        "--mist-strength",
        TEST_MIST_STRENGTH_STR,
    ])
    .expect("CLI burst --glass-filter ortho580 --mist-profile classic-mist");
    let burst_ortho = image::open(&burst_ortho_out)
        .expect("decode burst_ortho.png")
        .to_rgb8()
        .into_raw();
    let burst_mist = image::open(&burst_mist_out)
        .expect("decode burst_mist.png")
        .to_rgb8()
        .into_raw();
    let wrong_dng = develop_raw_or_fallback(
        &dng_bytes,
        &recipes.wrong_709_on_dng,
        None,
        OutputGeometry::Stored,
    )
    .expect("wrong dng 709")
    .graded;
    assert!(
        max_u8_diff(&burst_ortho, &wrong_dng.pixels) >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
        "CLI burst --glass-filter ortho580 must use Rec.2020 rather than Rec.709"
    );
    assert!(
        max_u8_diff(&burst_mist, &burst_ortho) >= MIN_MIST_DELTA_U8,
        "CLI burst must apply --mist-profile/--mist-strength"
    );
}

#[test]
fn s75_4a_cli_lut_export_rec709_and_burst_optical_overrides() {
    let scratch = ScratchDir::new("lut_and_burst_overrides");
    let base_recipe = FilmRecipe {
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let flt = GlassFilterArg::Ortho580.to_spectral_glass_filter();
    let recipes = build_glass_domain_recipes(&base_recipe, flt);
    assert_cli_lut_export_glass_and_mist_rejection(&scratch, &recipes);
    assert_cli_burst_glass_and_mist(&scratch, &recipes);
}

fn assert_video_recipe_transfer_matrices(base_recipe: &FilmRecipe) {
    for filter_arg in [GlassFilterArg::Ortho580, GlassFilterArg::Red25] {
        let flt = filter_arg.to_spectral_glass_filter();
        let (sdr_rec, _) =
            finalize_video_recipe_for_transfer(base_recipe, NegativeTransfer::Sdr, Some(flt))
                .expect("finalize SDR video recipe");
        assert_eq!(sdr_rec.is_raw, RecipeInputDomain::Rgb);
        assert_recipe_matches_glass_matrix(
            &sdr_rec,
            base_recipe,
            flt.spectral_filter_matrix_rec709(),
        );
        for log_transfer in [
            NegativeTransfer::AppleLog,
            NegativeTransfer::Hlg10,
            NegativeTransfer::AcesCct,
        ] {
            let (log_rec, _) =
                finalize_video_recipe_for_transfer(base_recipe, log_transfer, Some(flt))
                    .expect("finalize Log video recipe");
            assert_eq!(log_rec.is_raw, RecipeInputDomain::Raw);
            assert_recipe_matches_glass_matrix(
                &log_rec,
                base_recipe,
                flt.spectral_filter_matrix_rec2020(),
            );
            assert!(
                max_matrix_diff(&sdr_rec, &log_rec) >= MIN_MATRIX_DOMAIN_SEPARATION,
                "{filter_arg:?} SDR vs {log_transfer:?} video matrices must diverge"
            );
        }
    }
}

fn assert_cli_video_sdr_glass_and_mist(scratch: &ScratchDir, recipes: &GlassDomainRecipes) {
    let bgra_in_bytes = build_multicolor_bgra_frame(VIDEO_TEST_W, VIDEO_TEST_H);
    let bgra_in = scratch.0.join("sdr_clip.bgra");
    let bgra_out = scratch.0.join("sdr_ortho.bgra");
    fs::write(&bgra_in, &bgra_in_bytes).expect("write sdr_clip.bgra");
    let expected_sdr =
        run_reference_video_bgra(&bgra_in_bytes, &recipes.rec_709, VIDEO_TEST_W, VIDEO_TEST_H);
    let wrong_sdr = run_reference_video_bgra(
        &bgra_in_bytes,
        &recipes.wrong_2020_on_sdr,
        VIDEO_TEST_W,
        VIDEO_TEST_H,
    );
    assert!(
        max_u8_diff(&expected_sdr, &wrong_sdr) >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
        "SDR video Rec.709 vs Rec.2020 ortho580 must separate"
    );
    run_from_args([
        "filmic",
        "video",
        "develop",
        bgra_in.to_str().expect("utf8"),
        "-o",
        bgra_out.to_str().expect("utf8"),
        "--raw-bgra",
        "--width",
        VIDEO_TEST_W_STR,
        "--height",
        VIDEO_TEST_H_STR,
        "--grain",
        "0.0",
        "--glass-filter",
        GlassFilterArg::Ortho580.slug(),
    ])
    .expect("CLI video develop --raw-bgra --glass-filter ortho580");
    let cli_sdr = fs::read(&bgra_out).expect("read sdr_ortho.bgra");
    assert!(
        max_u8_diff(&cli_sdr, &expected_sdr) <= MAX_PARITY_LSB,
        "CLI SDR video develop must apply Rec.709 glass matrix"
    );
    assert!(
        max_u8_diff(&cli_sdr, &wrong_sdr) >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
        "CLI SDR video develop must not apply Rec.2020 glass matrix"
    );

    let bgra_mist_out = scratch.0.join("sdr_mist.bgra");
    run_from_args([
        "filmic",
        "video",
        "develop",
        bgra_in.to_str().expect("utf8"),
        "-o",
        bgra_mist_out.to_str().expect("utf8"),
        "--raw-bgra",
        "--width",
        VIDEO_TEST_W_STR,
        "--height",
        VIDEO_TEST_H_STR,
        "--grain",
        "0.0",
        "--glass-filter",
        GlassFilterArg::Ortho580.slug(),
        "--mist-profile",
        "classic-mist",
        "--mist-strength",
        TEST_MIST_STRENGTH_STR,
    ])
    .expect("CLI video develop --raw-bgra with --mist-profile");
    let cli_mist = fs::read(&bgra_mist_out).expect("read sdr_mist.bgra");
    assert!(
        max_u8_diff(&cli_mist, &cli_sdr) >= MIN_MIST_DELTA_U8,
        "CLI video develop must apply --mist-profile/--mist-strength per frame"
    );
}

fn assert_cli_video_log_glass_domain(scratch: &ScratchDir, recipes: &GlassDomainRecipes) {
    let p010_in_bytes = build_multicolor_p010_frame(VIDEO_TEST_W, VIDEO_TEST_H);
    let p010_in = scratch.0.join("apple_log_clip.p010");
    let p010_out = scratch.0.join("apple_log_ortho.bgra");
    fs::write(&p010_in, &p010_in_bytes).expect("write apple_log_clip.p010");
    let expected_log = run_reference_video_p010(
        &p010_in_bytes,
        &recipes.rec_2020,
        NegativeTransfer::AppleLog,
        VIDEO_TEST_W,
        VIDEO_TEST_H,
    );
    let wrong_log = run_reference_video_p010(
        &p010_in_bytes,
        &recipes.wrong_709_on_dng,
        NegativeTransfer::AppleLog,
        VIDEO_TEST_W,
        VIDEO_TEST_H,
    );
    assert!(
        max_u8_diff(&expected_log, &wrong_log) >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
        "AppleLog video Rec.2020 vs Rec.709 ortho580 must separate"
    );
    run_from_args([
        "filmic",
        "video",
        "develop",
        p010_in.to_str().expect("utf8"),
        "-o",
        p010_out.to_str().expect("utf8"),
        "--raw-p010",
        "--log-profile",
        "apple-log",
        "--width",
        VIDEO_TEST_W_STR,
        "--height",
        VIDEO_TEST_H_STR,
        "--grain",
        "0.0",
        "--glass-filter",
        GlassFilterArg::Ortho580.slug(),
    ])
    .expect("CLI video develop --raw-p010 --log-profile apple-log --glass-filter ortho580");
    let cli_log = fs::read(&p010_out).expect("read apple_log_ortho.bgra");
    assert!(
        max_u8_diff(&cli_log, &expected_log) <= MAX_PARITY_LSB,
        "CLI AppleLog video develop must apply Rec.2020 glass matrix"
    );
    assert!(
        max_u8_diff(&cli_log, &wrong_log) >= MIN_WORKING_DOMAIN_GLASS_DELTA_U8,
        "CLI AppleLog video develop must not apply Rec.709 glass matrix"
    );
}

#[test]
fn s75_4a_cli_video_develop_glass_filter_sdr_rec709_vs_log_rec2020_and_mist() {
    let base_recipe = FilmRecipe {
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    assert_video_recipe_transfer_matrices(&base_recipe);
    let scratch = ScratchDir::new("video_glass_domain");
    let flt = GlassFilterArg::Ortho580.to_spectral_glass_filter();
    let recipes = build_glass_domain_recipes(&base_recipe, flt);
    assert_cli_video_sdr_glass_and_mist(&scratch, &recipes);
    assert_cli_video_log_glass_domain(&scratch, &recipes);
}

#[test]
fn s75_4a_stage4_saturation_rec2020_vs_rec709_gpu_cpu_parity() {
    let patches = [
        PURE_RED_F32,
        PURE_BLUE_F32,
        CYAN_SKY_F32,
        WARM_SODIUM_F32,
        MID_GREY_F32,
        BRIGHT_GREY_F32,
    ];
    let plane: Vec<[f32; RGB_CHANNELS]> = (0..(STRIP_W * STRIP_H) as usize)
        .map(|i| patches[i % patches.len()])
        .collect();
    let gpu_pipe = shared_compute_device()
        .map(|(dev, _)| FilmicComputePipeline::new(dev).expect("FilmicComputePipeline"));

    for &mono_filter in MonoContrastFilter::all() {
        let mut raw_rec = FilmRecipe::default().for_raw_input();
        raw_rec.grain_amount = 0.0;
        raw_rec.vignette_amount = 0.0;
        raw_rec.tonemap_mode = TonemapMode::Reinhard;
        raw_rec.saturation = PARTIAL_DESATURATION;
        raw_rec.mono_contrast_filter = mono_filter;

        for (sat, toe_r, sh_b) in [
            (PARTIAL_DESATURATION, 0.0, 0.0),
            (0.0, CURVE_TOE_ASYMMETRY_R, CURVE_SHOULDER_ASYMMETRY_B),
        ] {
            let mut rec = raw_rec.clone();
            rec.saturation = sat;
            rec.curves_toe_r = toe_r;
            rec.curves_shoulder_b = sh_b;
            let u = FilmSimUniforms::from_recipe(&rec, (STRIP_W, STRIP_H), None)
                .with_scene_linear_rec2020(rec.temperature, rec.tint);
            let cpu = cpu_grade_float_plane_with_uniforms_reference(
                &plane, STRIP_W, STRIP_H, &rec, None, &u,
            );
            if let Some(ref pipe) = gpu_pipe {
                let gpu = pipe
                    .process_float_plane_with_uniforms(&plane, STRIP_W, STRIP_H, &rec, None, u)
                    .expect("GPU SceneLinearRec2020 Stage-4 saturation");
                assert!(max_u8_diff(&cpu, &gpu) <= MAX_PARITY_LSB);
            }
        }
    }

    let rgb_strip: Vec<u8> = (0..(STRIP_W * STRIP_H) as usize)
        .flat_map(|i| [PURE_RED_U8, PURE_BLUE_U8, MID_GREY_U8][i % RGB_CHANNELS])
        .collect();
    let mut disp_rec = FilmRecipe::default().for_rgb_input();
    disp_rec.grain_amount = 0.0;
    disp_rec.vignette_amount = 0.0;
    disp_rec.saturation = PARTIAL_DESATURATION;
    let u_709 = FilmSimUniforms::from_recipe(&disp_rec, (STRIP_W, STRIP_H), None);
    let u_disp_2020 = u_709.with_display_rec2020();
    let cpu_709 = cpu_grade_rgb_with_uniforms_reference(
        &rgb_strip, STRIP_W, STRIP_H, &disp_rec, None, &u_709,
    );
    let disp_float: Vec<[f32; RGB_CHANNELS]> = rgb_strip
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .map(|px| px.map(|v| f32::from(v) / U8_MAX_F32))
        .collect();
    assert!(
        (MonoContrastFilter::None.channel_weights_for_space(true)[0]
            - MonoContrastFilter::None.channel_weights_for_space(false)[0])
            .abs()
            > MIN_REC2020_VS_709_WEIGHT_DELTA
    );
    let cpu_disp_2020 = cpu_grade_float_plane_with_uniforms_reference(
        &disp_float,
        STRIP_W,
        STRIP_H,
        &disp_rec,
        None,
        &u_disp_2020,
    );
    assert!(max_u8_diff(&cpu_709, &cpu_disp_2020) >= MIN_REC2020_VS_709_CHANNEL_DELTA);
    assert!(
        cpu_disp_2020[GREY_PIXEL_BYTE_OFFSET].abs_diff(cpu_disp_2020[GREY_PIXEL_BYTE_OFFSET + 1])
            <= MAX_PARITY_LSB
    );
    if let Some(ref pipe) = gpu_pipe {
        let gpu_disp_2020 = pipe
            .process_float_plane_with_uniforms(
                &disp_float,
                STRIP_W,
                STRIP_H,
                &disp_rec,
                None,
                u_disp_2020,
            )
            .expect("GPU DisplayRec2020 Stage-4 desaturation");
        assert!(max_u8_diff(&cpu_disp_2020, &gpu_disp_2020) <= MAX_PARITY_LSB);
    }
}

#[test]
fn s75_4a_cli_mono_filter_and_glass_filter_develop_and_batch_e2e() {
    let base_raw = preset_for_stock(FilmStockId::Chrome64)
        .recipe
        .for_raw_input();
    let mut none_copy = base_raw.clone();
    SpectralGlassFilter::None.apply_to_recipe_matrix(&mut none_copy);
    assert_eq!(none_copy.color_matrix, base_raw.color_matrix);

    for arg in [
        GlassFilterArg::None,
        GlassFilterArg::Yellow8,
        GlassFilterArg::Orange21,
        GlassFilterArg::Red25,
        GlassFilterArg::Green11,
        GlassFilterArg::Ortho580,
        GlassFilterArg::Blue47,
        GlassFilterArg::SodiumNotch,
    ] {
        let flt = arg.to_spectral_glass_filter();
        assert_ne!(arg.slug(), "");
        for (is_raw, mat3) in [
            (true, flt.spectral_filter_matrix_rec2020()),
            (false, flt.spectral_filter_matrix_rec709()),
        ] {
            let mut rec = if is_raw {
                base_raw.clone()
            } else {
                base_raw.for_rgb_input()
            };
            flt.apply_to_recipe_matrix(&mut rec);
            assert_recipe_matches_glass_matrix(&rec, &base_raw, mat3);
        }
    }
    assert_eq!(
        MonoContrastFilterArg::Red.to_mono_contrast_filter(),
        MonoContrastFilter::Red
    );

    let scratch = ScratchDir::new("cli_filters");
    let dng_path = scratch.0.join("scene.dng");
    fs::write(&dng_path, build_multicolor_bayer_dng()).expect("write scene.dng");
    let dng_s = dng_path.to_str().expect("utf8 dng");

    let run_dev = |name: &str, extra: &str| -> image::RgbImage {
        let out = scratch.0.join(name);
        let out_s = out.to_str().expect("utf8");
        let mut args = vec!["filmic", "develop", dng_s, "-o", out_s, "--grain", "0.0"];
        args.extend(extra.split_whitespace());
        run_from_args(args).expect("CLI develop with filter flags");
        image::open(&out).expect("decode output PNG").to_rgb8()
    };
    let img_none = run_dev("none.png", "--glass-filter none");
    let img_ortho = run_dev("ortho.png", "--glass-filter ortho580");
    let img_sodium = run_dev("sodium.png", "--glass-filter sodium-notch");
    let img_m_red = run_dev("m_red.png", "--preset classic-bw --mono-filter red");
    let img_m_green = run_dev("m_green.png", "--preset classic-bw --mono-filter green");

    let mid_y = TEST_DNG_H / 2;
    assert!(
        img_ortho.get_pixel(RED_PROBE_X, mid_y)[0] + MIN_FILTER_SEPARATION_U8
            < img_none.get_pixel(RED_PROBE_X, mid_y)[0]
    );
    assert_ne!(
        img_sodium.get_pixel(AMBER_PROBE_X, mid_y),
        img_none.get_pixel(AMBER_PROBE_X, mid_y)
    );
    let (mr, mg) = (
        img_m_red.get_pixel(RED_PROBE_X, mid_y),
        img_m_green.get_pixel(RED_PROBE_X, mid_y),
    );
    assert!(mr[0].abs_diff(mr[1]) <= MAX_PARITY_LSB && mr[1].abs_diff(mr[2]) <= MAX_PARITY_LSB);
    assert!(mr[0] > mg[0] + MIN_FILTER_SEPARATION_U8);

    let batch_dir = scratch.0.join("batch_out");
    let mut batch_args = vec![
        "filmic",
        "batch",
        dng_s,
        "-o",
        batch_dir.to_str().expect("utf8"),
    ];
    batch_args.extend(
        "--glass-filter blue47 --mono-filter yellow --format png --overwrite -j 2"
            .split_whitespace(),
    );
    run_from_args(batch_args).expect("CLI batch with --glass-filter blue47 --mono-filter yellow");
    assert!(batch_dir.join("scene.png").is_file());
}

#[test]
fn s75_4a_dng_inspect_and_raw_metadata_xtrans_and_profile_tags() {
    assert_ne!(demosaic_xtrans::TEST_MATRIX.len(), 0);
    let xtrans_wgsl = demosaic_xtrans::TEST_MATRIX[0]
        .expand_for(wgsl_tmpl::TargetDialect::Vulkan)
        .expect("expand demosaic_xtrans[0]");
    let spirv = compile_wgsl_to_spirv(xtrans_wgsl.as_str())
        .expect("resolve prebaked demosaic_xtrans SPIR-V");
    assert_ne!(spirv.len(), 0);

    let tables = build_profile_tables_fixture();
    let raw_le: Vec<u8> = (0..(TEST_DNG_W * TEST_DNG_H) as usize)
        .flat_map(|_| TEST_GREEN_SIGNAL_U16.to_le_bytes())
        .collect();
    let id_cm = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(Srational::from_f32);
    let meta = SensorDngMetadata {
        make: "FUJIFILM",
        model: "X-T5",
        unique_camera_model: "Fujifilm X-T5",
        black_levels: SensorBlackLevels::Scalar(TEST_BLACK_LEVEL_12BIT),
        camera_white_level: Some(TEST_WHITE_LEVEL_12BIT),
        color_matrix_1: Some(id_cm),
        color_matrix_2: Some(id_cm),
        calibration_illuminant_1: Some(ILLUM_STD_A_ID),
        calibration_illuminant_2: Some(ILLUM_D65_ID),
        as_shot_neutral: Some([
            Urational(ASN_R_NUM, ASN_DENOM),
            Urational(ASN_G_NUM, ASN_DENOM),
            Urational(ASN_B_NUM, ASN_DENOM),
        ]),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };
    let mut xtrans_dng = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut xtrans_dng,
        &raw_le,
        DngSize {
            width: TEST_DNG_W,
            height: TEST_DNG_H,
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::XTrans(XTransCfaPattern::FUJIFILM_DEFAULT)),
            profile_tables: Some(&tables),
        },
    )
    .expect("encode 6x6 X-Trans DNG with profile tables");

    assert!(
        decode_dng_xtrans_mosaic(&xtrans_dng)
            .expect("decode xtrans")
            .is_some()
    );
    let xt_rep = inspect_dng_bytes(&xtrans_dng).expect("inspect 6x6 X-Trans DNG");
    assert_eq!((xt_rep.width, xt_rep.height), (TEST_DNG_W, TEST_DNG_H));
    assert_eq!(xt_rep.cfa_repeat_dim, DNG_XTRANS_REPEAT_DIM);
    assert_eq!(xt_rep.cfa_pattern, CFA_PATTERN_XTRANS_6X6);
    assert!(xt_rep.to_pretty_string().contains(CFA_PATTERN_XTRANS_6X6));
    for tag in [
        TIFF_TAG_PROFILE_HUE_SAT_MAP_DIMS,
        TIFF_TAG_PROFILE_HUE_SAT_MAP_DATA_1,
        TIFF_TAG_PROFILE_HUE_SAT_MAP_DATA_2,
        TIFF_TAG_PROFILE_TONE_CURVE,
        TIFF_TAG_PROFILE_LOOK_TABLE_DIMS,
        TIFF_TAG_PROFILE_LOOK_TABLE_DATA,
        TIFF_TAG_PROFILE_HUE_SAT_MAP_ENCODING,
        TIFF_TAG_PROFILE_LOOK_TABLE_ENCODING,
    ] {
        assert!(
            xt_rep.ifd_tags.iter().any(|t| t.tag_hex == tag),
            "missing tag 0x{tag:04X}"
        );
    }
    let xt_api = inspect_raw_dng_bytes(xtrans_dng.clone()).expect("API inspect X-Trans DNG");
    assert_eq!(xt_api.cfa_pattern, CFA_PATTERN_XTRANS_6X6);
    assert_eq!((xt_api.width, xt_api.height), (TEST_DNG_W, TEST_DNG_H));
    assert!(xt_api.wb_coeffs[0] > 1.0 && xt_api.wb_coeffs[2] > 1.0);

    let scratch = ScratchDir::new("dng_inspect_cli");
    let xt_path = scratch.0.join("fuji_xt5.dng");
    fs::write(&xt_path, &xtrans_dng).expect("write fuji_xt5.dng");
    run_from_args([
        "filmic",
        "--json",
        "dng",
        "inspect",
        xt_path.to_str().expect("utf8"),
    ])
    .expect("CLI filmic --json dng inspect on 6x6 X-Trans DNG");
}

#[test]
fn s75_4a_dng_inspect_and_raw_metadata_linear_raw_and_profile_tags() {
    let linear_dng = build_linear_raw_dng_with_profile_tags();
    assert!(
        decode_dng_linear_raw(&linear_dng)
            .expect("decode LinearRaw")
            .is_some()
    );
    let lr_rep = inspect_dng_bytes(&linear_dng).expect("inspect LinearRaw DNG");
    assert_eq!((lr_rep.width, lr_rep.height), (TEST_DNG_W, TEST_DNG_H));
    assert_eq!(lr_rep.cfa_repeat_dim, DNG_LINEAR_RAW_REPEAT_DIM);
    assert_eq!(lr_rep.cfa_pattern, CFA_PATTERN_LINEAR_RAW);
    assert!(
        lr_rep
            .ifd_tags
            .iter()
            .any(|t| t.tag_hex == TIFF_TAG_PROFILE_NAME)
    );
    assert!(
        lr_rep
            .ifd_tags
            .iter()
            .any(|t| t.tag_hex == TIFF_TAG_PROFILE_GAIN_TABLE_MAP)
    );

    let lr_api = inspect_raw_dng_bytes(linear_dng).expect("API inspect LinearRaw DNG");
    assert_eq!(lr_api.cfa_pattern, CFA_PATTERN_LINEAR_RAW);
    assert_eq!((lr_api.width, lr_api.height), (TEST_DNG_W, TEST_DNG_H));
    assert_eq!(
        lr_api.black_levels,
        vec![LINEAR_RAW_BLACK_U16; RGBA_CHANNELS]
    );
    assert_eq!(
        lr_api.white_levels,
        vec![LINEAR_RAW_WHITE_U16; RGBA_CHANNELS]
    );
}
