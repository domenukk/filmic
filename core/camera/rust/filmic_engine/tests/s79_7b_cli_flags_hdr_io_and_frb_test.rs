//! Integration test suite for Wave `S79.7b`:
//! - All newly wired Wave S79 CLI flag groups & strict validation
//! - End-to-end HDR float output routing & round-trip (`.exr`, `.pfm`, `.hdr`, `f32` TIFF, `f16`/`f32` JXL)
//! - End-to-end RAW `--demosaic` & `--hilite-*` overrides
//! - End-to-end Cinema Log IDTs (`ARRI LogC4`, `RED Log3G10`, `DaVinci Intermediate`, `FilmLight T-Log`) & `PQ ST-2084`
//! - End-to-end `filmic calibrate-chart` (exposure-invariant 2D chromaticity RBF)
//! - FRB SSOT entrypoints (`KeyframeEasing` / `lerp_film_recipe_with_easing` & `FrbInteractiveLodMode`)

mod s79_7b_test_support;

use std::{fs, path::Path};

use clap::Parser;
use filmic_engine::{
    api::{
        FrbInteractiveLodKind, FrbInteractiveLodMode, KeyframeEasing, apply_interactive_lod_mode,
        evaluate_keyframe_easing, lerp_film_recipe_with_easing,
        resolve_interactive_lod_preview_dims,
    },
    cli::{
        ChartCalibrationInputFile, ChartCalibrationProfileDocument, ChartPatchInput, Cli, Commands,
        SPECTRAL_RBF_FORMAT_VERSION, apply_emulsion_overrides, resolve_cli_raw_develop_overrides,
        run_from_args,
    },
    color_science::{DirCouplerMode, OutputColorSpace, SpectralEmulsionMode},
    presets::FilmFormatGauge,
    recipe::{
        ChannelIsolationMode, DehazeMode, FilmRecipe, GamutWarningSpace, HalationResponseMode,
        LocalContrastMode, SensorLogMode,
    },
};
use raw_develop::{DemosaicMethod, HlreconMode};
use s79_7b_test_support::{
    BGRA_CHANNELS, IMG_H, IMG_W, VIDEO_FRAMES, VIDEO_H, VIDEO_W, write_synthetic_bayer_dng,
    write_synthetic_p010_stream, write_test_png,
};
use tempfile::TempDir;

const FLOAT_EPS: f32 = 1.0e-5;

fn parse_develop_recipe(
    extra_args: &[&str],
) -> (FilmRecipe, filmic_engine::cli::EmulsionOverrideArgs) {
    let mut argv = vec!["filmic", "develop", "in.dng", "-o", "out.jpg"];
    argv.extend_from_slice(extra_args);
    let cli = Cli::try_parse_from(argv).expect("parse develop CLI flags");
    let Commands::Develop { shared, .. } = cli.command.expect("develop subcommand") else {
        panic!("expected Commands::Develop");
    };
    let mut recipe = FilmRecipe::default();
    apply_emulsion_overrides(&mut recipe, &shared.emulsion).expect("apply overrides");
    (recipe, shared.emulsion)
}

#[test]
fn cli_wires_chemistry_enlarger_halation_and_all_7_negative_scan_flags() {
    let (recipe, _) = parse_develop_recipe(&[
        "--dir-coupler",
        "0.72",
        "--dir-coupler-mode",
        "full-density",
        "--spectral-emulsion",
        "print-cascade",
        "--enlarger-cmy",
        "0.35,0.20,0.45",
        "--enlarger-preflash-ev",
        "-6.5",
        "--enlarger-exposure-ev",
        "-0.75",
        "--enlarger-exhaustion",
        "0.40",
        "--halation-mode",
        "energy-conserving",
        "--halation-bounces",
        "5",
        "--negative-scan",
        "--neg-dmin",
        "0.82,0.46,0.26",
        "--neg-density-offset",
        "0.12",
        "--neg-dmax",
        "1.35",
        "--neg-gamma",
        "1.85",
        "--neg-print-exposure",
        "1.25",
        "--neg-paper-toe",
        "0.04",
        "--neg-paper-shoulder",
        "0.22",
    ]);

    assert!((recipe.dir_coupler_strength - 0.72).abs() < FLOAT_EPS);
    assert_eq!(
        recipe.dir_coupler_mode,
        DirCouplerMode::FullDensityNeutralPreserving
    );
    assert_eq!(
        recipe.spectral_emulsion_mode,
        SpectralEmulsionMode::AnalyticalPrintCascade
    );
    let enl = recipe.spectral_enlarger_config.expect("enlarger config");
    assert!((enl.filter_c - 0.35).abs() < FLOAT_EPS);
    assert!((enl.filter_m - 0.20).abs() < FLOAT_EPS);
    assert!((enl.filter_y - 0.45).abs() < FLOAT_EPS);
    assert!((enl.preflash_ev - (-6.5)).abs() < FLOAT_EPS);
    assert!((enl.print_exposure_ev - (-0.75)).abs() < FLOAT_EPS);
    assert!((enl.developer_exhaustion - 0.40).abs() < FLOAT_EPS);
    assert_eq!(
        recipe.halation_energy_conserving,
        HalationResponseMode::EnergyConserving
    );
    assert_eq!(recipe.halation_bounces, 5);

    assert!(recipe.negative_scan_inversion);
    let neg = recipe.negative_scan_config.expect("negative scan config");
    assert!(neg.enabled);
    assert!((neg.dmin_rgb[0] - 0.82).abs() < FLOAT_EPS);
    assert!((neg.dmin_rgb[1] - 0.46).abs() < FLOAT_EPS);
    assert!((neg.dmin_rgb[2] - 0.26).abs() < FLOAT_EPS);
    assert!((neg.density_offset - 0.12).abs() < FLOAT_EPS);
    assert!((neg.d_max - 1.35).abs() < FLOAT_EPS);
    assert!((neg.paper_gamma - 1.85).abs() < FLOAT_EPS);
    assert!((neg.print_exposure - 1.25).abs() < FLOAT_EPS);
    assert!((neg.paper_toe - 0.04).abs() < FLOAT_EPS);
    assert!((neg.paper_shoulder - 0.22).abs() < FLOAT_EPS);
}

#[test]
fn cli_wires_gauge_optics_grad_nd_raw_dehaze_llap_and_overlays() {
    let (recipe, emulsion) = parse_develop_recipe(&[
        "--film-gauge",
        "6x7",
        "--grain-roughness",
        "1.45",
        "--grain-color-corr",
        "0.65",
        "--defringe",
        "0.55",
        "--moire",
        "0.40",
        "--default-ev",
        "-0.75",
        "--awb-kelvin",
        "450",
        "--awb-tint",
        "-12.5",
        "--grad-nd-stops",
        "2.5",
        "--grad-nd-angle",
        "-15.0",
        "--grad-nd-softness",
        "0.35",
        "--grad-nd-anchor",
        "0.45,0.38",
        "--grad-nd-tint",
        "0.8,0.5,0.2",
        "--demosaic",
        "neural",
        "--hilite-mode",
        "force-pyramid",
        "--hilite-white-scale",
        "0.92",
        "--hilite-desat",
        "1.4",
        "--hilite-softness",
        "1.75",
        "--dehaze-mode",
        "dark-channel-guided",
        "--llap",
        "--llap-fine",
        "0.45",
        "--llap-medium",
        "-0.25",
        "--llap-coarse",
        "0.60",
        "--llap-sigma",
        "0.30",
        "--llap-shadow",
        "0.35",
        "--llap-highlight",
        "-0.40",
        "--gamut-warning",
        "display-p3",
        "--channel-iso",
        "luminance",
    ]);

    assert_eq!(recipe.film_format_gauge, FilmFormatGauge::Medium6x7);
    assert!((recipe.grain_roughness - 1.45).abs() < FLOAT_EPS);
    assert!((recipe.grain_color_correlation - 0.65).abs() < FLOAT_EPS);
    assert!((recipe.defringe_amount - 0.55).abs() < FLOAT_EPS);
    assert!((recipe.moire_suppression - 0.40).abs() < FLOAT_EPS);
    assert!((recipe.default_exposure_ev - (-0.75)).abs() < FLOAT_EPS);
    assert!((recipe.awb_shift_kelvin - 450.0).abs() < FLOAT_EPS);
    assert!((recipe.awb_shift_tint - (-12.5)).abs() < FLOAT_EPS);

    let grad = recipe.graduated_nd.expect("graduated ND");
    assert!((grad.density_stops - 2.5).abs() < FLOAT_EPS);
    assert!((grad.angle_deg - (-15.0)).abs() < FLOAT_EPS);
    assert!((grad.softness - 0.35).abs() < FLOAT_EPS);
    assert!((grad.anchor_x - 0.45).abs() < FLOAT_EPS);
    assert!((grad.anchor_y - 0.38).abs() < FLOAT_EPS);
    assert!((grad.tint_rgb[0] - 0.8).abs() < FLOAT_EPS);

    let raw_ov = resolve_cli_raw_develop_overrides(&emulsion.raw_develop).expect("raw overrides");
    assert_eq!(raw_ov.demosaic, Some(DemosaicMethod::NeuralJoint));
    let hl = raw_ov.hlrecon.expect("hlrecon");
    assert_eq!(hl.mode, HlreconMode::ForcePyramid);
    assert!((hl.white_level_scale - 0.92).abs() < FLOAT_EPS);
    assert!((hl.desat_strength - 1.4).abs() < FLOAT_EPS);
    assert!((hl.softness - 1.75).abs() < FLOAT_EPS);

    assert_eq!(recipe.dehaze_mode, DehazeMode::DarkChannelGuided);
    assert_eq!(
        recipe.local_contrast_mode,
        LocalContrastMode::FastLocalLaplacian
    );
    let llap = recipe.local_laplacian_config.expect("llap config");
    assert!((llap.detail_fine - 0.45).abs() < FLOAT_EPS);
    assert!((llap.detail_medium - (-0.25)).abs() < FLOAT_EPS);
    assert!((llap.detail_coarse - 0.60).abs() < FLOAT_EPS);
    assert!((llap.edge_sigma - 0.30).abs() < FLOAT_EPS);
    assert!((llap.shadow_lift - 0.35).abs() < FLOAT_EPS);
    assert!((llap.highlight_pull - (-0.40)).abs() < FLOAT_EPS);
    assert_eq!(recipe.gamut_warning_space, GamutWarningSpace::DisplayP3);
    assert_eq!(
        recipe.channel_isolation_mode,
        ChannelIsolationMode::Luminance
    );
}

#[test]
fn cli_wires_curves_8band_hsl_and_split_toning_flags() {
    let (recipe, _) = parse_develop_recipe(&[
        "--curves-master",
        "0:0,0.25:0.18,0.75:0.84,1:1",
        "--curves-red",
        "0:0,0.5:0.55,1:1",
        "--curves-green",
        "0:0,0.5:0.48,1:1",
        "--curves-blue",
        "0:0,0.5:0.42,1:1",
        "--curves-c-by-y",
        "0.8,0.9,1.0,1.1,1.15,1.05,0.95,0.85",
        "--curves-c-by-c",
        "1.0,1.1,1.2,1.1,1.0,0.9,0.8,0.7",
        "--guided-chroma-smooth",
        "0.55",
        "--hsl-band",
        "red:12,0.25,-0.10",
        "--hsl-band",
        "orange:-8,0.15,0.05",
        "--hsl-band",
        "yellow:6,-0.20,0.12",
        "--hsl-band",
        "green:-15,0.30,-0.05",
        "--hsl-band",
        "aqua:10,-0.15,0.08",
        "--hsl-band",
        "blue:-20,0.40,-0.25",
        "--hsl-band",
        "purple:14,-0.10,0.18",
        "--hsl-band",
        "magenta:-9,0.22,-0.14",
        "--split-shadow",
        "215:0.30",
        "--split-highlight",
        "38:0.25",
        "--split-balance",
        "-0.20",
    ]);

    let cc = recipe.color_curves.expect("color curves");
    assert_eq!(cc.master_luma.expect("master").points.len(), 4);
    assert_eq!(cc.red.expect("red").points.len(), 3);
    assert_eq!(cc.green.expect("green").points.len(), 3);
    assert_eq!(cc.blue.expect("blue").points.len(), 3);
    assert!((cc.chroma_by_luma.expect("C/Y")[4] - 1.15).abs() < FLOAT_EPS);
    assert!((cc.chroma_by_chroma.expect("C/C")[2] - 1.2).abs() < FLOAT_EPS);
    assert!((cc.guided_oklab_chroma_smooth - 0.55).abs() < FLOAT_EPS);

    assert!((recipe.hsl_hue_red - 12.0).abs() < FLOAT_EPS);
    assert!((recipe.hsl_sat_reds - 0.25).abs() < FLOAT_EPS);
    assert!((recipe.hsl_lum_reds - (-0.10)).abs() < FLOAT_EPS);
    assert!((recipe.hsl_hue_orange - (-8.0)).abs() < FLOAT_EPS);
    assert!((recipe.hsl_hue_yellow - 6.0).abs() < FLOAT_EPS);
    assert!((recipe.hsl_hue_green - (-15.0)).abs() < FLOAT_EPS);
    assert!((recipe.hsl_hue_aqua - 10.0).abs() < FLOAT_EPS);
    assert!((recipe.hsl_sat_cyans - (-0.15)).abs() < FLOAT_EPS);
    assert!((recipe.hsl_hue_blue - (-20.0)).abs() < FLOAT_EPS);
    assert!((recipe.hsl_hue_purple - 14.0).abs() < FLOAT_EPS);
    assert!((recipe.hsl_hue_magenta - (-9.0)).abs() < FLOAT_EPS);

    assert!((recipe.split_shadow_hue - 215.0).abs() < FLOAT_EPS);
    assert!((recipe.split_shadow_saturation - 0.30).abs() < FLOAT_EPS);
    assert!((recipe.split_highlight_hue - 38.0).abs() < FLOAT_EPS);
    assert!((recipe.split_highlight_saturation - 0.25).abs() < FLOAT_EPS);
    assert!((recipe.split_balance - (-0.20)).abs() < FLOAT_EPS);
}

#[test]
fn cli_develop_writes_and_decodes_exr_pfm_hdr_outputs() {
    let dir = TempDir::new().expect("create temp dir");
    let src_png = dir.path().join("source.png");
    write_test_png(&src_png, IMG_W, IMG_H);
    let src = src_png.to_str().expect("utf8");

    let out_exr = dir.path().join("graded.exr");
    let out_exr_f32 = dir.path().join("graded_f32.exr");
    let out_pfm = dir.path().join("graded.pfm");
    let out_hdr = dir.path().join("graded.hdr");

    run_from_args([
        "filmic",
        "develop",
        src,
        "-o",
        out_exr.to_str().expect("utf8"),
        "-p",
        "chrome-64",
    ])
    .expect("develop .exr");
    let exr_bytes = fs::read(&out_exr).expect("read .exr");
    assert!(img_codecs::is_exr(&exr_bytes), "valid OpenEXR magic");
    let exr_dec = img_codecs::decode_exr_to_linear_rgb(&exr_bytes).expect("decode .exr");
    assert_eq!((exr_dec.width, exr_dec.height), (IMG_W, IMG_H));
    assert!(
        exr_dec
            .pixels_linear_rgb
            .iter()
            .flatten()
            .all(|v| v.is_finite())
    );
    assert!(
        exr_dec
            .pixels_linear_rgb
            .iter()
            .flatten()
            .any(|&v| v > 0.05)
    );

    run_from_args([
        "filmic",
        "develop",
        src,
        "-o",
        out_exr_f32.to_str().expect("utf8"),
        "--format",
        "exr-f32",
    ])
    .expect("develop exr-f32");
    let exr32 = img_codecs::decode_exr_to_linear_rgb(&fs::read(&out_exr_f32).expect("read exr32"))
        .expect("decode exr32");
    assert_eq!((exr32.width, exr32.height), (IMG_W, IMG_H));

    run_from_args([
        "filmic",
        "develop",
        src,
        "-o",
        out_pfm.to_str().expect("utf8"),
    ])
    .expect("develop .pfm");
    let pfm_bytes = fs::read(&out_pfm).expect("read .pfm");
    assert!(pfm_bytes.starts_with(b"PF\n"), "valid PFM header");
    let pfm_dec = img_codecs::decode_pfm(&pfm_bytes).expect("decode .pfm");
    assert_eq!((pfm_dec.width, pfm_dec.height), (IMG_W, IMG_H));
    assert!(pfm_dec.pixels.iter().flatten().any(|&v| v > 0.05));

    run_from_args([
        "filmic",
        "develop",
        src,
        "-o",
        out_hdr.to_str().expect("utf8"),
    ])
    .expect("develop .hdr");
    let hdr_bytes = fs::read(&out_hdr).expect("read .hdr");
    assert!(
        hdr_bytes.starts_with(b"#?RADIANCE"),
        "valid Radiance HDR header"
    );
    let hdr_dec = img_codecs::decode_radiance_hdr(&hdr_bytes).expect("decode .hdr");
    assert_eq!((hdr_dec.width, hdr_dec.height), (IMG_W, IMG_H));

    assert_roundtrip_hdr_inputs(dir.path(), &out_exr, &out_pfm, &out_hdr);
}

fn assert_roundtrip_hdr_inputs(dir: &Path, exr: &Path, pfm: &Path, hdr: &Path) {
    let rt_jpg = dir.join("rt_exr.jpg");
    let rt_exr = dir.join("rt_pfm.exr");
    let rt_pfm = dir.join("rt_hdr.pfm");
    let run_dev = |inp: &Path, out: &Path| {
        run_from_args([
            "filmic",
            "develop",
            inp.to_str().expect("utf8"),
            "-o",
            out.to_str().expect("utf8"),
        ])
        .expect("HDR roundtrip develop");
    };
    run_dev(exr, &rt_jpg);
    assert!(
        fs::read(&rt_jpg)
            .expect("rt_jpg")
            .starts_with(&[0xFF, 0xD8])
    );
    run_dev(pfm, &rt_exr);
    assert!(img_codecs::is_exr(&fs::read(&rt_exr).expect("rt_exr")));
    run_dev(hdr, &rt_pfm);
    assert!(fs::read(&rt_pfm).expect("rt_pfm").starts_with(b"PF\n"));
}

#[test]
fn cli_develop_and_batch_write_tiff_f32_jxl_hdr_and_batch_exr() {
    let dir = TempDir::new().expect("create temp dir");
    let src_png = dir.path().join("source.png");
    write_test_png(&src_png, IMG_W, IMG_H);
    let src = src_png.to_str().expect("utf8");

    let out_tiff_f32 = dir.path().join("graded_f32.tif");
    let out_jxl_f16 = dir.path().join("graded_pq.jxl");
    let out_jxl_f32 = dir.path().join("graded_lin.jxl");

    run_from_args([
        "filmic",
        "develop",
        src,
        "-o",
        out_tiff_f32.to_str().expect("utf8"),
        "--tiff-f32",
    ])
    .expect("develop --tiff-f32");
    let tif_dec =
        img_codecs::decode_tiff_to_linear_rec2020(&fs::read(&out_tiff_f32).expect("read tif"))
            .expect("decode f32 tif");
    assert_eq!((tif_dec.width, tif_dec.height), (IMG_W, IMG_H));

    run_from_args([
        "filmic",
        "develop",
        src,
        "-o",
        out_jxl_f16.to_str().expect("utf8"),
        "--jxl-f16",
    ])
    .expect("develop --jxl-f16");
    let jxl_pq_bytes = fs::read(&out_jxl_f16).expect("read pq jxl");
    assert!(img_codecs::is_jxl(&jxl_pq_bytes), "valid JXL magic");
    let jxl_pq_dec =
        img_codecs::decode_jxl_to_linear_rec2020(&jxl_pq_bytes).expect("decode pq jxl");
    assert_eq!((jxl_pq_dec.width, jxl_pq_dec.height), (IMG_W, IMG_H));
    assert!(jxl_pq_dec.is_wide_gamut);

    run_from_args([
        "filmic",
        "develop",
        src,
        "-o",
        out_jxl_f32.to_str().expect("utf8"),
        "--format",
        "jxl-f32",
    ])
    .expect("develop jxl-f32");
    let jxl_lin_dec =
        img_codecs::decode_jxl_to_linear_rec2020(&fs::read(&out_jxl_f32).expect("read lin jxl"))
            .expect("decode linear f32 jxl");
    assert_eq!((jxl_lin_dec.width, jxl_lin_dec.height), (IMG_W, IMG_H));

    let batch_out = dir.path().join("batch_exr_out");
    run_from_args([
        "filmic",
        "batch",
        src,
        "-o",
        batch_out.to_str().expect("utf8"),
        "--exr",
        "-j",
        "2",
    ])
    .expect("batch --exr");
    assert!(img_codecs::is_exr(
        &fs::read(batch_out.join("source.exr")).expect("read batch exr")
    ));
}

#[test]
fn cli_raw_demosaic_and_hilite_overrides_execute_live_on_bayer_dng() {
    let dir = TempDir::new().expect("create temp dir");
    let dng_path = dir.path().join("synthetic.dng");
    write_synthetic_bayer_dng(&dng_path, 32, 24);
    let dng = dng_path.to_str().expect("utf8");

    let out_half = dir.path().join("half.png");
    let out_mhc = dir.path().join("mhc.png");
    let out_neural = dir.path().join("neural.png");

    run_from_args([
        "filmic",
        "develop",
        dng,
        "-o",
        out_half.to_str().expect("utf8"),
        "--demosaic",
        "half-size",
        "--hilite-mode",
        "off",
    ])
    .expect("develop DNG half-size");
    let half_img = image::open(&out_half).expect("open half-size PNG");
    assert_eq!((half_img.width(), half_img.height()), (16, 12));

    run_from_args([
        "filmic",
        "develop",
        dng,
        "-o",
        out_mhc.to_str().expect("utf8"),
        "--demosaic",
        "mhc",
        "--hilite-mode",
        "opposed",
        "--hilite-white-scale",
        "0.95",
        "--hilite-desat",
        "0.8",
        "--hilite-softness",
        "1.2",
    ])
    .expect("develop DNG mhc");
    let mhc_img = image::open(&out_mhc).expect("open MHC PNG");
    assert_eq!((mhc_img.width(), mhc_img.height()), (32, 24));

    run_from_args([
        "filmic",
        "develop",
        dng,
        "-o",
        out_neural.to_str().expect("utf8"),
        "--demosaic",
        "neural",
        "--hilite-mode",
        "force-pyramid",
    ])
    .expect("develop DNG neural");
    let neural_img = image::open(&out_neural).expect("open Neural PNG");
    assert_eq!((neural_img.width(), neural_img.height()), (32, 24));
}

#[test]
fn cli_video_develop_supports_cinema_log_idts_and_pq_st2084() {
    let dir = TempDir::new().expect("create temp dir");
    let raw_p010 = dir.path().join("clip.p010");
    write_synthetic_p010_stream(&raw_p010, VIDEO_W, VIDEO_H, VIDEO_FRAMES);

    let expected_bytes = (VIDEO_W as usize)
        * (VIDEO_H as usize)
        * BGRA_CHANNELS
        * usize::try_from(VIDEO_FRAMES).expect("fits");
    let mut outputs = Vec::new();
    for profile in [
        "s-log3",
        "f-log2",
        "v-log",
        "arri-logc3",
        "arri-logc4",
        "red-log3g10",
        "davinci-intermediate",
        "filmlight-tlog",
        "pq-st2084",
    ] {
        let out_bgra = dir.path().join(format!("graded_{profile}.bgra"));
        run_from_args([
            "filmic",
            "video",
            "develop",
            raw_p010.to_str().expect("utf8"),
            "-o",
            out_bgra.to_str().expect("utf8"),
            "--raw-p010",
            "--width",
            &VIDEO_W.to_string(),
            "--height",
            &VIDEO_H.to_string(),
            "--log-source",
            profile,
            "-p",
            "chrome-64",
        ])
        .unwrap_or_else(|err| panic!("video develop --log-source {profile} failed: {err}"));
        let bytes = fs::read(&out_bgra).expect("read graded BGRA");
        assert_eq!(
            bytes.len(),
            expected_bytes,
            "exact BGRA frame count for {profile}"
        );
        let (bgra_pixels, _) = bytes.as_chunks::<BGRA_CHANNELS>();
        assert!(
            bgra_pixels.iter().all(|px| px[3] == 0xFF),
            "opaque alpha for {profile}"
        );
        assert!(
            bgra_pixels
                .iter()
                .any(|px| px[0] > 0 || px[1] > 0 || px[2] > 0),
            "non-black graded pixels for {profile}"
        );
        outputs.push((profile, bytes));
    }
    assert_eq!(outputs.len(), 9);
    for (idx_a, (name_a, bytes_a)) in outputs.iter().enumerate() {
        for (name_b, bytes_b) in &outputs[(idx_a + 1)..] {
            assert_ne!(
                bytes_a, bytes_b,
                "Cinema Log/PQ profiles '{name_a}' and '{name_b}' must produce distinct pixels"
            );
        }
    }
}

#[test]
fn cli_calibrate_chart_improves_over_3x3_matrix_and_preserves_scale_invariance() {
    let dir = TempDir::new().expect("create temp dir");
    let chart_in = dir.path().join("colorchecker24.json");
    let chart_out = dir.path().join("calibrated_rbf.json");

    let base_m: [[f32; 3]; 3] = [
        [1.12, -0.09, -0.03],
        [-0.05, 1.08, -0.03],
        [0.02, -0.10, 1.08],
    ];
    let mut patches = Vec::with_capacity(24);
    for idx in 0_u32..24 {
        let angle = f32::from(u16::try_from(idx).expect("fits")) * (std::f32::consts::TAU / 24.0);
        let radius = if idx < 4 {
            0.0
        } else {
            0.14 + 0.04 * (angle * 2.0).sin()
        };
        let cr = (1.0 / 3.0 + radius * angle.cos()).clamp(0.08, 0.72);
        let cg = (1.0 / 3.0 + radius * angle.sin()).clamp(0.08, 0.72);
        let cb = (1.0 - cr - cg).max(0.06);
        let energy = 0.25 + 0.05 * f32::from(u16::try_from(idx % 6).expect("fits"));
        let cam = [cr * energy, cg * energy, cb * energy];
        let sum = cam[0] + cam[1] + cam[2];
        let dr = cam[0] / sum - (1.0 / 3.0);
        let dg = cam[1] / sum - (1.0 / 3.0);
        let nl = [
            0.22 * (dr * dr - dg * dg),
            -0.18 * (dr * dg),
            0.16 * (dr * dr + dg * dg),
        ];
        let lin = [
            base_m[0][0] * cam[0] + base_m[0][1] * cam[1] + base_m[0][2] * cam[2],
            base_m[1][0] * cam[0] + base_m[1][1] * cam[1] + base_m[1][2] * cam[2],
            base_m[2][0] * cam[0] + base_m[2][1] * cam[1] + base_m[2][2] * cam[2],
        ];
        let target = [
            (lin[0] + sum * nl[0]).max(0.001),
            (lin[1] + sum * nl[1]).max(0.001),
            (lin[2] + sum * nl[2]).max(0.001),
        ];
        patches.push(ChartPatchInput {
            name: Some(format!("Patch_{:02}", idx + 1)),
            observed: cam,
            reference: target,
        });
    }
    let input_doc = ChartCalibrationInputFile {
        camera_name: Some("Synthetic Test Sensor".to_string()),
        base_matrix: None,
        patches,
    };
    fs::write(
        &chart_in,
        serde_json::to_string_pretty(&input_doc).expect("serialize chart"),
    )
    .expect("write chart");

    run_from_args([
        "filmic",
        "calibrate-chart",
        chart_in.to_str().expect("utf8"),
        "-o",
        chart_out.to_str().expect("utf8"),
        "--lambda",
        "1e-4",
        "--json",
    ])
    .expect("filmic calibrate-chart succeeds");

    let out_doc: ChartCalibrationProfileDocument =
        serde_json::from_str(&fs::read_to_string(&chart_out).expect("read out json"))
            .expect("parse calibration output");
    assert_eq!(out_doc.format, SPECTRAL_RBF_FORMAT_VERSION);
    assert_eq!(out_doc.patch_count, 24);
    assert_eq!(out_doc.patches.len(), 24);
    assert!(out_doc.metrics.rbf_rms_error < out_doc.metrics.matrix_rms_error);
    assert!(out_doc.metrics.rms_improvement_ratio > 3.0);
    assert!(out_doc.metrics.scale_invariance_max_error < 1.0e-5);
}

#[test]
fn frb_ssot_keyframe_easing_helpers_behave_accurately() {
    let from = FilmRecipe {
        exposure_compensation: 0.0,
        contrast: 0.8,
        ..FilmRecipe::default()
    };
    let to = FilmRecipe {
        exposure_compensation: 2.0,
        contrast: 1.6,
        ..FilmRecipe::default()
    };

    let quarter_step = evaluate_keyframe_easing(KeyframeEasing::Step, 0.25);
    let quarter_ease_in = evaluate_keyframe_easing(KeyframeEasing::EaseIn, 0.25);
    let quarter_smooth = evaluate_keyframe_easing(KeyframeEasing::Smoothstep, 0.25);
    let quarter_linear = evaluate_keyframe_easing(KeyframeEasing::Linear, 0.25);
    let quarter_ease_out = evaluate_keyframe_easing(KeyframeEasing::EaseOut, 0.25);
    assert!(
        quarter_step < quarter_ease_in
            && quarter_ease_in < quarter_smooth
            && quarter_smooth < quarter_linear
            && quarter_linear < quarter_ease_out
    );

    let late_step = evaluate_keyframe_easing(KeyframeEasing::Step, 0.75);
    let late_ease_in = evaluate_keyframe_easing(KeyframeEasing::EaseIn, 0.75);
    let late_linear = evaluate_keyframe_easing(KeyframeEasing::Linear, 0.75);
    let late_smooth = evaluate_keyframe_easing(KeyframeEasing::Smoothstep, 0.75);
    let late_ease_out = evaluate_keyframe_easing(KeyframeEasing::EaseOut, 0.75);
    assert!(
        late_step < late_ease_in
            && late_ease_in < late_linear
            && late_linear < late_smooth
            && late_smooth < late_ease_out
    );

    for easing in KeyframeEasing::ALL {
        let start = lerp_film_recipe_with_easing(from.clone(), to.clone(), 0.0, easing);
        let mid = lerp_film_recipe_with_easing(from.clone(), to.clone(), 0.25, easing);
        let end = lerp_film_recipe_with_easing(from.clone(), to.clone(), 1.0, easing);
        assert!((start.exposure_compensation - 0.0).abs() < FLOAT_EPS);
        assert!((end.exposure_compensation - 2.0).abs() < FLOAT_EPS);
        let expected_ev = 2.0 * easing.apply(0.25);
        assert!((mid.exposure_compensation - expected_ev).abs() < 1.0e-4);
    }
}

#[test]
fn frb_ssot_interactive_lod_helpers_behave_accurately() {
    let full_mode = FrbInteractiveLodMode {
        kind: FrbInteractiveLodKind::Full,
        scrubbing_divisor: 1,
    };
    let scrub_2x = FrbInteractiveLodMode {
        kind: FrbInteractiveLodKind::Scrubbing,
        scrubbing_divisor: 2,
    };
    let scrub_low = FrbInteractiveLodMode {
        kind: FrbInteractiveLodKind::Scrubbing,
        scrubbing_divisor: 0,
    };
    let scrub_high = FrbInteractiveLodMode {
        kind: FrbInteractiveLodKind::Scrubbing,
        scrubbing_divisor: 99,
    };
    assert_eq!(
        resolve_interactive_lod_preview_dims(4000, 3000, full_mode, 0),
        (4000, 3000)
    );
    assert_eq!(
        resolve_interactive_lod_preview_dims(4000, 3000, full_mode, 1600),
        (1600, 1200)
    );
    assert_eq!(
        resolve_interactive_lod_preview_dims(4000, 3000, scrub_2x, 1600),
        (800, 600)
    );
    assert_eq!(
        resolve_interactive_lod_preview_dims(1600, 1200, scrub_low, 0),
        (800, 600)
    );
    assert_eq!(
        resolve_interactive_lod_preview_dims(1600, 1200, scrub_high, 0),
        (200, 150)
    );

    let p3_log_recipe = FilmRecipe {
        color_space: OutputColorSpace::DisplayP3,
        log_mode: SensorLogMode::AcesCct,
        denoise_chroma: 0.08,
        defringe_amount: 0.14,
        sharpening: 0.20,
        diffusion_amount: 0.02,
        grain_amount: 0.14,
        halation_amount: 0.12,
        clarity: 0.15,
        ..FilmRecipe::default()
    };
    let full_applied = apply_interactive_lod_mode(p3_log_recipe.clone(), full_mode);
    assert_eq!(full_applied.color_space, OutputColorSpace::DisplayP3);
    assert_eq!(full_applied.log_mode, SensorLogMode::AcesCct);
    assert!(full_applied.sharpening > 0.0);
    assert!(full_applied.defringe_amount > 0.0);
    let scrub_applied = apply_interactive_lod_mode(p3_log_recipe, scrub_2x);
    assert_eq!(scrub_applied.color_space, OutputColorSpace::Srgb);
    assert_eq!(scrub_applied.log_mode, SensorLogMode::LinearScene);
    assert_eq!(scrub_applied.denoise_chroma, 0.0);
    assert_eq!(scrub_applied.defringe_amount, 0.0);
    assert_eq!(scrub_applied.sharpening, 0.0);
    assert_eq!(scrub_applied.diffusion_amount, 0.0);
    assert!(scrub_applied.grain_amount > 0.0);
    assert!(scrub_applied.halation_amount > 0.0);
    assert!(scrub_applied.clarity > 0.0);
}

#[test]
fn cli_rejects_out_of_range_malformed_and_conflicting_flags_loudly() {
    let dir = TempDir::new().expect("create temp dir");
    let src_png = dir.path().join("src.png");
    let out_jpg = dir.path().join("out.jpg");
    write_test_png(&src_png, 8, 8);
    let s = src_png.to_str().expect("utf8");
    let o = out_jpg.to_str().expect("utf8");

    let bad_flag_pairs: &[&[&str]] = &[
        &["--dir-coupler", "1.5"],
        &["--halation-bounces", "0"],
        &["--halation-bounces", "7"],
        &["--enlarger-cmy", "0.5,0.5"],
        &["--enlarger-preflash-ev", "1.0"],
        &["--neg-dmin", "0.8,0.5"],
        &["--neg-dmax", "0.01"],
        &["--neg-gamma", "9.5"],
        &["--grain-roughness", "2.5"],
        &["--default-ev", "3.0"],
        &["--awb-kelvin", "2500"],
        &["--grad-nd-stops", "9.0"],
        &["--grad-nd-anchor", "0.5"],
        &["--hilite-white-scale", "2.0"],
        &["--llap-sigma", "0.01"],
        &["--curves-master", "0.5:0.5"],
        &["--curves-c-by-y", "1.0,1.0,1.0"],
        &["--hsl-band", "unknown:0,0,0"],
        &["--hsl-band", "red:45,0,0"],
        &["--split-shadow", "400:0.5"],
        &["--split-balance", "1.5"],
        &["--exr", "--pfm"],
        &["--frame-style", "gallery-white", "--exr"],
    ];
    for extra in bad_flag_pairs {
        let mut argv = vec!["filmic", "develop", s, "-o", o];
        argv.extend_from_slice(extra);
        let err = run_from_args(argv.clone()).expect_err(&format!(
            "expected invalid CLI invocation to fail loudly: {argv:?}"
        ));
        assert!(!err.trim().is_empty(), "non-empty error for {argv:?}");
    }

    let bad_chart = dir.path().join("bad_chart.json");
    fs::write(
        &bad_chart,
        r#"{"patches":[{"observed":[0.2,0.2,0.2],"reference":[0.2,0.2,0.2]}]}"#,
    )
    .expect("write minimal chart");
    let cal_err = run_from_args([
        "filmic",
        "calibrate-chart",
        bad_chart.to_str().expect("utf8"),
        "--lambda",
        "0.0",
    ])
    .expect_err("zero lambda must fail loudly");
    assert!(cal_err.contains("lambda"));
}
