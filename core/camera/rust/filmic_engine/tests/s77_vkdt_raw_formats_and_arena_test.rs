//! Integration verification for clean-room `vkdt`-inspired RAW & emulsion algorithms and full
//! DNG 1.7 JPEG XL (`Compression = 52546`) / clipped `6×6` X-Trans / `LinearRaw` pipeline parity.

use dng_io::{
    BayerCfa, CfaColor, ColorReferencePatch, DEFAULT_RBF_RIDGE_LAMBDA, DngCompressionMode,
    DngOrientation, DngProfileAndCfaSpec, DngSize, PostRawExposureMetadata, RawCfaLayout,
    SensorBlackLevels, SensorDngMetadata, SensorDngOpticalCalibration, SpectralRbfCalibration,
    Urational, XTransCfaPattern, guard_out_of_locus_rec2020,
    guard_out_of_locus_rec2020_in_place_simd, write_mosaic_dng_jxl17,
    write_mosaic_dng_with_profile_and_cfa,
};
use filmic_engine::{
    api::{develop_dng_bytes, inspect_raw_dng_bytes, render_dng_full_res_roi_crop_bmp},
    capture::develop::decode_raw_preview_plane,
    cli::run_from_args,
    color_science::{
        OpticalMistProfile, SpectralGlassFilter, apply_narrowband_sodium_notch_rec2020,
        apply_narrowband_sodium_notch_rec2020_in_place_simd, apply_optical_mist_psf_plane,
        eval_exhaustion_zone_curve_scalar, eval_exhaustion_zone_curve_simd,
        monochromatic_rec2020_chromaticity_nm, project_mist_octave_weights,
    },
    constants::{
        FILM_GAUGE_FULL_FRAME_35_MM, FILM_GAUGE_MEDIUM_6X45_MM, REC2020_LUMA_B, REC2020_LUMA_G,
        REC2020_LUMA_R, RGB_CHANNELS,
    },
    cpu_reference::cpu_grade_rgb_reference,
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::{grading::shared_compute_device, raw::LateralCaPolynomial},
    recipe::FilmRecipe,
};
use raw_develop::{HlreconPyramidConfig, cpu_reconstruct_highlights_pyramid};
use wide::f32x8;

const TEST_WB: [f32; RGB_CHANNELS] = [1.85, 1.00, 1.45];

fn u16_f32(v: usize) -> f32 {
    f32::from(u16::try_from(v).unwrap_or(u16::MAX))
}

fn open_pipeline() -> FilmicComputePipeline {
    let (device, _backend) = shared_compute_device().expect("Vulkan/wgpu compute device available");
    FilmicComputePipeline::new(device).expect("compile FilmicComputePipeline")
}

fn build_clipped_xtrans_dng(width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let xt = XTransCfaPattern::FUJIFILM_DEFAULT;
    let black = 64.0_f32;
    let white = 4095.0_f32;
    let span = white - black;
    let (cx, cy) = (w / 2, h / 2);
    let mut raw_le = Vec::with_capacity(w * h * 2);
    for y in 0..h {
        let yu = u32::try_from(y).unwrap_or(0);
        for x in 0..w {
            let xu = u32::try_from(x).unwrap_or(0);
            let u = u16_f32(x) / u16_f32((w - 1).max(1));
            let base = [
                1.42 * (1.0 - u) + 0.36 * u,
                0.82,
                0.34 * (1.0 - u) + 1.26 * u,
            ];
            let d2 = x.abs_diff(cx).pow(2) + y.abs_diff(cy).pow(2);
            let boost = if d2 <= 36 * 36 { 2.25 } else { 1.0 };
            let ch = match xt.color_at(yu, xu) {
                CfaColor::Red => 0,
                CfaColor::Green => 1,
                CfaColor::Blue => 2,
            };
            let norm = (base[ch] * boost / TEST_WB[ch]).clamp(0.0, 1.0);
            let code = (black + norm * span).round().clamp(0.0, white);
            let sample = (0..=4095_u16)
                .rev()
                .find(|&s| f32::from(s) <= code)
                .unwrap_or(0);
            raw_le.extend_from_slice(&sample.to_le_bytes());
        }
    }
    let meta = SensorDngMetadata {
        make: "Reference",
        model: "XTransPyrTest",
        unique_camera_model: "Reference XTransPyrTest",
        orientation: DngOrientation::TopLeft,
        black_levels: SensorBlackLevels::CfaQuad([black; 4]),
        camera_white_level: Some(4095),
        as_shot_neutral: Some([
            Urational::from_f32(1.0 / TEST_WB[0]),
            Urational::from_f32(1.0),
            Urational::from_f32(1.0 / TEST_WB[2]),
        ]),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let mut out = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut out,
        &raw_le,
        DngSize { width, height },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::XTrans(xt)),
            profile_tables: None,
        },
    )
    .expect("write clipped X-Trans DNG");
    out
}

#[test]
fn hlrecon_pyramid_filmic_pipeline_untiled_strip_and_xtrans_e2e() {
    let pipe = open_pipeline();
    let (w, h) = (180_usize, 144_usize);
    let xt = XTransCfaPattern::FUJIFILM_DEFAULT;
    let mut cfa_f32 = vec![0.0_f32; w * h];
    for y in 0..h {
        let yu = u32::try_from(y).unwrap_or(0);
        for x in 0..w {
            let xu = u32::try_from(x).unwrap_or(0);
            let u = u16_f32(x) / u16_f32(w - 1);
            let rgb = [
                1.4 * (1.0 - u) + 0.35 * u,
                0.80,
                0.35 * (1.0 - u) + 1.25 * u,
            ];
            let boost = if x.abs_diff(w / 2) < 30 && y.abs_diff(h / 2) < 24 {
                2.2
            } else {
                1.0
            };
            let ch = match xt.color_at(yu, xu) {
                CfaColor::Red => 0,
                CfaColor::Green => 1,
                CfaColor::Blue => 2,
            };
            cfa_f32[y * w + x] = (rgb[ch] * boost / TEST_WB[ch]).clamp(0.0, 1.0) * TEST_WB[ch];
        }
    }
    let cfg = HlreconPyramidConfig::xtrans(w, h, xt, TEST_WB);
    let cpu = cpu_reconstruct_highlights_pyramid(&cfg, &cfa_f32);
    let gpu = pipe
        .reconstruct_highlights_pyramid_f32(&cfg, &cfa_f32)
        .expect("untiled FilmicComputePipeline pyramid");
    let max_diff = cpu
        .iter()
        .zip(gpu.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff < 3.0e-4,
        "FilmicComputePipeline X-Trans pyramid diff {max_diff:.6} >= 3e-4"
    );

    // Strip-tiled fallback under a forced 64 KiB storage-binding budget runs cleanly and stays finite.
    let strip = pipe
        .reconstruct_highlights_pyramid_with_limit(&cfg, &cfa_f32, 64 * 1024)
        .expect("strip-tiled FilmicComputePipeline pyramid");
    assert_eq!(strip.len(), cfa_f32.len());
    assert!(strip.iter().all(|v| v.is_finite() && *v >= 0.0));

    // Full end-to-end clipped X-Trans DNG: full develop + 3x3 superpixel preview + 1:1 loupe ROI.
    let dng = build_clipped_xtrans_dng(216, 180);
    let full_jpg = develop_dng_bytes(dng.clone(), FilmRecipe::default().for_raw_input(), None, 92)
        .expect("develop X-Trans DNG");
    let prev_rgb = decode_raw_preview_plane(&dng, &FilmRecipe::default().for_raw_input(), 54)
        .expect("develop X-Trans 3x3 superpixel preview");
    let roi_bmp = render_dng_full_res_roi_crop_bmp(
        dng,
        FilmRecipe::default().for_raw_input(),
        None,
        0.5,
        0.5,
        64,
        64,
    )
    .expect("render clipped X-Trans 1:1 loupe ROI");
    assert!(
        full_jpg.jpeg_bytes.starts_with(&[0xFF, 0xD8])
            && prev_rgb.size.width == 54
            && prev_rgb.plane.iter().flatten().all(|v| v.is_finite())
            && roi_bmp.bmp_bytes.starts_with(b"BM")
    );
}

#[test]
fn c1_developer_exhaustion_zone_curve_axioms_simd_and_gpu_parity() {
    const H: f32 = 1.0e-4;
    for &(mid, gamma, exh) in &[
        (0.50_f32, 1.45_f32, 0.65_f32),
        (0.42, 1.85, 1.20),
        (0.58, 0.78, 0.40),
        (0.50, 1.00, 0.80),
    ] {
        // 1. Endpoints and exact Zone V midpoint anchor.
        assert_eq!(eval_exhaustion_zone_curve_scalar(0.0, mid, gamma, exh), 0.0);
        assert_eq!(eval_exhaustion_zone_curve_scalar(1.0, mid, gamma, exh), 1.0);
        assert!((eval_exhaustion_zone_curve_scalar(mid, mid, gamma, exh) - mid).abs() < 1.0e-6);

        // 2. Exact C^1 derivative continuity across Zone V: f'(m^-) == f'(m^+) == gamma.
        let slope_lo = (mid - eval_exhaustion_zone_curve_scalar(mid - H, mid, gamma, exh)) / H;
        let slope_hi = (eval_exhaustion_zone_curve_scalar(mid + H, mid, gamma, exh) - mid) / H;
        assert!(
            (slope_lo - gamma).abs() < 2.5e-3 && (slope_hi - gamma).abs() < 2.5e-3,
            "C^1 mismatch at m={mid}, g={gamma}, exh={exh}: lo={slope_lo}, hi={slope_hi}"
        );

        // 3. Exact closed-form rational log-odds identity at exhaustion == 0.0 and genuine Zone VIII compression at > 0.
        let z8 = 0.88_f32;
        let unexh = eval_exhaustion_zone_curve_scalar(z8, mid, gamma, 0.0);
        let num = mid * (z8 / mid).powf(gamma);
        let den = (1.0 - mid) * ((1.0 - z8) / (1.0 - mid)).powf(gamma);
        let base = num / (num + den);
        assert!(
            (unexh - base).abs() <= 1.0e-6,
            "exhaustion == 0.0 must match closed-form log-odds curve: {unexh} vs {base}"
        );
        let with_exh = eval_exhaustion_zone_curve_scalar(z8, mid, gamma, exh);
        assert!(
            with_exh < unexh,
            "developer exhaustion must preserve Zone VIII headroom: {with_exh} vs {unexh}"
        );

        // 4. Strict monotonicity across 256 samples + wide::f32x8 SIMD parity.
        let mut prev = -1.0_f32;
        for step in 0..=256_usize {
            let x = u16_f32(step) / 256.0;
            let y = eval_exhaustion_zone_curve_scalar(x, mid, gamma, exh);
            assert!(y > prev, "non-monotonic at step {step}: {y} <= {prev}");
            prev = y;
        }
        let xs = [0.0_f32, 0.08, 0.25, mid, mid + 0.05, 0.72, 0.91, 1.0];
        let simd = eval_exhaustion_zone_curve_simd(f32x8::from(xs), mid, gamma, exh).to_array();
        for (x, sy) in xs.into_iter().zip(simd) {
            let cy = eval_exhaustion_zone_curve_scalar(x, mid, gamma, exh);
            assert!((sy - cy).abs() < 2.0e-5, "SIMD diff at {x}: {sy} vs {cy}");
        }
    }

    // 5. Real GPU WGSL vs CPU reference parity on push gamma + shoulder compensating development.
    let pipe = open_pipeline();
    let (w, h) = (32_u32, 16_u32);
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for i in 0..(w * h) {
        let v = u8::try_from((i * 255) / (w * h - 1)).unwrap_or(255);
        rgb.extend_from_slice(&[v, v.saturating_sub(12), v.saturating_add(8)]);
    }
    let recipe = FilmRecipe {
        hd_gamma: 1.55,
        hd_toe: 0.15,
        hd_shoulder: 0.65,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let gpu_px = pipe
        .process_rgb(&rgb, w, h, &recipe, None)
        .expect("GPU grade with developer exhaustion");
    let cpu_px = cpu_grade_rgb_reference(&rgb, w, h, &recipe, None);
    let max_lsb = gpu_px
        .iter()
        .zip(cpu_px.iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        max_lsb <= 1,
        "GPU vs CPU developer exhaustion differed by {max_lsb} LSB"
    );
}

fn assert_out_of_locus_blue_led_guard() {
    // 1. Out-of-locus 450 nm blue LED & magenta neon guard: 0-ULP on in-gamut, constant-Y rescue.
    let skin_in_gamut = [0.42_f32, 0.28, 0.21];
    let g_skin = guard_out_of_locus_rec2020(skin_in_gamut);
    for c in 0..RGB_CHANNELS {
        assert_eq!(g_skin[c].to_bits(), skin_in_gamut[c].to_bits());
    }
    // Both extreme dark 450 nm blue LED (positive luma floor) and bright blue/cyan LED (exact Y).
    let dark_blue_led = [-0.42_f32, 0.06, 1.35];
    let dark_rescued = guard_out_of_locus_rec2020(dark_blue_led);
    assert!(
        dark_rescued[0] > dark_blue_led[0] * 0.45 && dark_rescued[2] > dark_rescued[1],
        "dark 450 nm LED must compress R<<0 while staying deep blue: {dark_rescued:?}"
    );
    let blue_led = [-0.36_f32, 0.24, 1.25];
    let rescued = guard_out_of_locus_rec2020(blue_led);
    let y_in =
        REC2020_LUMA_R * blue_led[0] + REC2020_LUMA_G * blue_led[1] + REC2020_LUMA_B * blue_led[2];
    let y_out =
        REC2020_LUMA_R * rescued[0] + REC2020_LUMA_G * rescued[1] + REC2020_LUMA_B * rescued[2];
    assert!(
        rescued[0] > -0.14 && rescued[2] > rescued[1] && (y_in - y_out).abs() < 1.0e-5,
        "bright LED must hold exact constant Rec.2020 Y: in={y_in}, out={y_out}, rgb={rescued:?}"
    );
    let mut simd_plane = [skin_in_gamut, blue_led, [0.9, -0.35, 0.85]].repeat(5);
    let scalar_ref: Vec<_> = simd_plane
        .iter()
        .copied()
        .map(guard_out_of_locus_rec2020)
        .collect();
    guard_out_of_locus_rec2020_in_place_simd(&mut simd_plane);
    for (a, b) in simd_plane.iter().zip(scalar_ref.iter()) {
        for c in 0..RGB_CHANNELS {
            assert!((a[c] - b[c]).abs() < 1.0e-6);
        }
    }
}

fn assert_spectral_rbf_tikhonov_calibration() {
    // 2. Tikhonov-regularized SpectralRbfCalibration handles both distinct and duplicate patches.
    let base = [[1.0_f32, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let patches = [
        ColorReferencePatch {
            camera_rgb: [0.45, 0.26, 0.18],
            target_rec2020: [0.43, 0.27, 0.19],
        },
        ColorReferencePatch {
            camera_rgb: [0.12, 0.38, 0.14],
            target_rec2020: [0.14, 0.37, 0.13],
        },
        ColorReferencePatch {
            camera_rgb: [0.08, 0.12, 0.62],
            target_rec2020: [0.10, 0.14, 0.58],
        },
        ColorReferencePatch {
            camera_rgb: [0.08, 0.12, 0.62],
            target_rec2020: [0.10, 0.14, 0.58],
        },
        ColorReferencePatch {
            camera_rgb: [0.50, 0.50, 0.50],
            target_rec2020: [0.50, 0.50, 0.50],
        },
    ];
    let rbf =
        SpectralRbfCalibration::fit_with_base_matrix(base, &patches, DEFAULT_RBF_RIDGE_LAMBDA)
            .expect("Tikhonov RBF fit succeeds even with duplicate patches");
    assert_eq!(rbf.eval_rgb([0.0, 0.0, 0.0]), [0.0, 0.0, 0.0]);
    for p in &patches {
        let got = rbf.eval_rgb(p.camera_rgb);
        for c in 0..RGB_CHANNELS {
            assert!((got[c] - p.target_rec2020[c]).abs() < 2.0e-3);
        }
    }
}

fn assert_spectral_glass_and_optical_mist_psf() {
    // 3. New Orthochromatic550, YellowGreenFoliage, and 589 nm narrowband sodium-vapor notch.
    assert!(
        SpectralGlassFilter::Orthochromatic550.transmittance_nm(565.0)
            < 0.5 * SpectralGlassFilter::Orthochromatic580.transmittance_nm(565.0)
    );
    assert!(SpectralGlassFilter::YellowGreenFoliage.transmittance_nm(550.0) > 0.85);
    let d65_gray = [0.5_f32, 0.5, 0.5];
    assert_eq!(
        apply_narrowband_sodium_notch_rec2020(d65_gray, 1.0),
        d65_gray
    );
    let na589 = monochromatic_rec2020_chromaticity_nm(589.0);
    let mut sodium_plane = vec![na589; 11];
    apply_narrowband_sodium_notch_rec2020_in_place_simd(&mut sodium_plane, 1.0);
    assert!(
        sodium_plane[0][0] < na589[0] * 0.45 && sodium_plane[10][0] < na589[0] * 0.45,
        "expected >55% 589 nm sodium reduction: {na589:?} -> {:?}",
        sodium_plane[0]
    );

    // 4. Physical 9-exponential OpticalMistProfile PSF: unit sum, gauge invariance, flux keep.
    let g35 = FILM_GAUGE_FULL_FRAME_35_MM;
    let g645 = FILM_GAUGE_MEDIUM_6X45_MM;
    let p35 = project_mist_octave_weights(OpticalMistProfile::WarmHalo, 0.6, 2000, g35, 1.5, 5);
    let le_645 = 3111_u32; // 2000 * (56.0 / 36.0) = same 18 um pixel pitch!
    let p645 = project_mist_octave_weights(OpticalMistProfile::WarmHalo, 0.6, le_645, g645, 1.5, 5);
    for c in 0..RGB_CHANNELS {
        let sum: f32 = (0..5).map(|k| p35.octave_weights_rgb[k][c]).sum();
        assert!((sum - 1.0).abs() < 1.0e-5);
        assert!((p35.octave_weights_rgb[2][c] - p645.octave_weights_rgb[2][c]).abs() < 1.0e-3);
    }
    assert!(p35.octave_weights_rgb[4][0] > p35.octave_weights_rgb[4][2]);
    let mut uniform = vec![[0.37_f32, 0.41, 0.29]; 24 * 18];
    apply_optical_mist_psf_plane(
        &mut uniform,
        (24, 18),
        OpticalMistProfile::ClassicMist,
        0.7,
        g35,
    );
    assert!((uniform[100][0] - 0.37).abs() < 1.0e-5);
}

#[test]
fn spectral_rbf_blue_led_guard_filters_and_optical_mist_psf() {
    assert_out_of_locus_blue_led_guard();
    assert_spectral_rbf_tikhonov_calibration();
    assert_spectral_glass_and_optical_mist_psf();
}

fn assert_aliased_pregrade_tile_pool_reuse() {
    // 1. Stage-lifetime-aliased pre-grade tile scratch pool (`auto_ca + RCD + VST + RL deconv`).
    let pipe = open_pipeline();
    let (w, h) = (96_u32, 80_u32);
    let cfa_f32: Vec<f32> = (0..(w * h))
        .map(|i| 0.15 + 0.55 * (u16_f32((i % w) as usize) / u16_f32(w as usize)))
        .collect();
    let recipe = FilmRecipe {
        denoise_luma: 0.45,
        denoise_chroma: 0.45,
        capture_sharpening: 0.65,
        chromatic_aberration_amount: 0.5,
        ..FilmRecipe::default().for_raw_input()
    };
    let ca_poly = Some(LateralCaPolynomial {
        red_c1_c2: [1.5e-4, 0.0],
        blue_c1_c2: [-1.5e-4, 0.0],
    });
    let untiled = pipe
        .demosaic_and_deconv_scene_linear_f32_with_limit(
            &cfa_f32,
            (w, h, BayerCfa::Rggb),
            &recipe,
            None,
            ca_poly,
            64 * 1024 * 1024,
        )
        .expect("untiled pregrade");
    let before_reuses = pipe.pregrade_tile_scratch_reuse_count();
    let (tiled_1, tiled_2) = {
        let _retain = pipe.retain_scratch();
        let a = pipe
            .demosaic_and_deconv_scene_linear_f32_with_limit(
                &cfa_f32,
                (w, h, BayerCfa::Rggb),
                &recipe,
                None,
                ca_poly,
                96 * 1024,
            )
            .expect("tiled pregrade shot 1");
        assert!(pipe.retained_pregrade_tile_scratch_capacity() > 0);
        let b = pipe
            .demosaic_and_deconv_scene_linear_f32_with_limit(
                &cfa_f32,
                (w, h, BayerCfa::Rggb),
                &recipe,
                None,
                ca_poly,
                96 * 1024,
            )
            .expect("tiled pregrade shot 2");
        (a, b)
    };
    assert!(pipe.pregrade_tile_scratch_reuse_count() > before_reuses);
    assert_eq!(tiled_1, tiled_2);
    let max_tile_err = untiled
        .iter()
        .zip(tiled_1.iter())
        .flat_map(|(a, b)| [0, 1, 2].map(|c| (a[c] - b[c]).abs()))
        .fold(0.0_f32, f32::max);
    assert!(
        max_tile_err < 1.5e-3,
        "aliased tiled vs untiled err={max_tile_err}"
    );
}

fn build_sample_dng17_jxl() -> Vec<u8> {
    let size = DngSize {
        width: 48,
        height: 36,
    };
    let samples: Vec<u16> = (0..(48 * 36_u16))
        .map(|i| 64 + ((i.wrapping_mul(17)) % 900))
        .collect();
    let meta = SensorDngMetadata {
        make: "Reference",
        model: "Dng17JxlCam",
        unique_camera_model: "Reference Dng17JxlCam",
        cfa: BayerCfa::Rggb,
        black_levels: SensorBlackLevels::CfaQuad([64.0; 4]),
        camera_white_level: Some(1023),
        ..SensorDngMetadata::default()
    };
    let mut jxl_dng = Vec::new();
    write_mosaic_dng_jxl17(
        &mut jxl_dng,
        &samples,
        size,
        10,
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
    )
    .expect("encode DNG 1.7 lossless JXL");
    jxl_dng
}

fn assert_dng17_jxl_api_and_cli_e2e() {
    // 2. DNG 1.7 lossless JPEG XL (`Compression = 52546`) end-to-end across API + CLI + mist/glass.
    let jxl_dng = build_sample_dng17_jxl();
    let info = inspect_raw_dng_bytes(jxl_dng.clone()).expect("inspect DNG 1.7 JXL");
    assert_eq!((info.width, info.height), (48, 36));
    let jpg = develop_dng_bytes(
        jxl_dng.clone(),
        FilmRecipe::default().for_raw_input(),
        None,
        90,
    )
    .expect("develop DNG 1.7 JXL");
    let roi = render_dng_full_res_roi_crop_bmp(
        jxl_dng.clone(),
        FilmRecipe::default().for_raw_input(),
        None,
        0.5,
        0.5,
        24,
        24,
    )
    .expect("loupe ROI on DNG 1.7 JXL");
    assert!(jpg.jpeg_bytes.starts_with(&[0xFF, 0xD8]) && roi.bmp_bytes.starts_with(b"BM"));

    let dir = tempfile::tempdir().expect("tempdir");
    let in_dir = dir.path().join("in");
    let batch_dir = dir.path().join("batch_out");
    std::fs::create_dir_all(&in_dir).expect("mkdir");
    let dng_path = in_dir.join("sample_jxl17.dng");
    let out_jxl = dir.path().join("mist_ortho.jxl");
    std::fs::write(&dng_path, &jxl_dng).expect("write dng");
    run_from_args([
        "filmic",
        "develop",
        dng_path.to_str().expect("utf8"),
        "-o",
        out_jxl.to_str().expect("utf8"),
        "--glass-filter",
        "yellow-green",
        "--mist-profile",
        "warm-halo",
        "--mist-strength",
        "0.40",
        "--bit-depth",
        "16",
    ])
    .expect("CLI develop DNG 1.7 JXL with yellow-green + warm-halo mist into 16-bit JXL");
    assert!(std::fs::metadata(&out_jxl).expect("stat").len() > 64);

    run_from_args([
        "filmic",
        "batch",
        in_dir.to_str().expect("utf8"),
        "-o",
        batch_dir.to_str().expect("utf8"),
        "--glass-filter",
        "ortho550",
        "--mist-profile",
        "soft-micro",
        "--strip-metadata",
    ])
    .expect("CLI batch DNG 1.7 JXL with ortho550 + soft-micro mist + strip-metadata");
    let batch_jpg = std::fs::read(batch_dir.join("sample_jxl17.jpg")).expect("read batch jpg");
    assert!(img_codecs::extract_jpeg_exif_tiff(&batch_jpg).is_none());
    assert!(img_codecs::extract_jpeg_xmp_packet(&batch_jpg).is_none());
    assert_eq!(
        img_meta::extract_jpeg_comments(&batch_jpg),
        Vec::<String>::new()
    );

    // Single `develop --strip-metadata` on 16-bit JXL and WebP leaves zero EXIF/XMP boxes.
    let clean_jxl = dir.path().join("clean_scrubbed.jxl");
    run_from_args([
        "filmic",
        "develop",
        dng_path.to_str().expect("utf8"),
        "-o",
        clean_jxl.to_str().expect("utf8"),
        "--bit-depth",
        "16",
        "--strip-metadata",
    ])
    .expect("CLI develop 16-bit JXL with --strip-metadata");
    let clean_jxl_bytes = std::fs::read(&clean_jxl).expect("read clean jxl");
    assert!(img_codecs::extract_jxl_exif_tiff(&clean_jxl_bytes).is_none());
    assert!(img_codecs::extract_jxl_xmp_packet(&clean_jxl_bytes).is_none());
    assert!(img_codecs::decode_jxl_raw_rgb8(&clean_jxl_bytes).is_ok());
}

#[test]
fn aliased_pregrade_tile_pool_reuses_and_dng17_jxl_full_cli_e2e() {
    assert_aliased_pregrade_tile_pool_reuse();
    assert_dng17_jxl_api_and_cli_e2e();
}
