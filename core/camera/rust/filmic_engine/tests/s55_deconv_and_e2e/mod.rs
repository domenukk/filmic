//! 4-iteration clip-safe Richardson-Lucy capture deconvolution (`s55_4`) and end-to-end
//! Camera Capture / Darkroom / fused GPU `CommandStream` / 16-bit DNG roundtrip (`s55_5a`, `s55_5b`)
//! verification submodules for `tests/demosaic_rcd_and_deconv_s55_test.rs`.

use std::path::PathBuf;

use filmic_engine::{
    api::{
        capture::{CaptureDeliveryOptions, CaptureTier, develop_capture_file_with_delivery},
        develop_dng_bytes, develop_dng_bytes_with_format, inspect_raw_dng_bytes,
    },
    capture::finishing::{AspectFrame, CaptureFinishing, FramingSpec, OutputResolution},
    color_science::{PhotoDeliveryFormat, compress_out_of_gamut_rec2020_in_place_simd},
    constants::{DNG_PHOTOMETRIC_CFA, DNG_PHOTOMETRIC_LINEAR_RAW, RGB_CHANNELS},
    cpu_reference::cpu_grade_scene_rec2020_plane_with_noise_reference,
    gpu_compute_kernels::FilmicComputePipeline,
    pipeline::{
        cfa::BayerCfa,
        dng_opcode::DngNoiseModel,
        export_dng,
        grading::shared_compute_device,
        negative::{
            decode_and_normalize_mosaic, transform_camera_rgb_to_linear_rec2020_in_place_simd,
        },
        raw::{CaptureDeconvConfig, cpu_capture_deconv_rl},
    },
    recipe::FilmRecipe,
};

use super::{
    ARCHIVAL_QUALITY, CHROMATICITY_TOLERANCE, DECONV_H, DECONV_W, DISC_CENTER_X, DISC_CENTER_Y,
    DISC_RADIUS_PX, DISC_SKY_BG, DISC_SPECULAR_PEAK, DUAL_SPLIT_X, E2E_DNG_H, E2E_DNG_W,
    EDGE_COL_SPLIT, FLOAT_PARITY_TOLERANCE, IDENTITY_3X3, MAX_FUSED_GRADE_MEAN_LSB,
    MIN_MTF_SLOPE_GAIN, OLPF_TEST_SIGMA_PX, PRNG_SEED_SHADOW, ROUNDTRIP_H, ROUNDTRIP_W,
    SHADOW_BASE_LINEAR, SHADOW_Y_SPLIT, assert_plane_parity, build_calibrated_test_dng,
    convolve_rgb_gaussian_7x7, next_standard_normal, quantize_unit_u16, sample_cfa,
};

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("filmic_s55_{tag}_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if let Err(err) = std::fs::remove_dir_all(&self.0) {
            eprintln!("TempDirGuard cleanup warning: {err}");
        }
    }
}

fn build_olpf_deconv_fixture(
    chroma_ratio: [f32; 3],
    nm: DngNoiseModel,
) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let gt_clean: Vec<[f32; RGB_CHANNELS]> = (0..(DECONV_W * DECONV_H))
        .map(|i| {
            let (x, y) = (i % DECONV_W, i / DECONV_W);
            let (xf, yf) = (
                f32::from(u16::try_from(x).unwrap()),
                f32::from(u16::try_from(y).unwrap()),
            );
            if x >= DUAL_SPLIT_X {
                let (dx, dy) = (xf - DISC_CENTER_X, yf - DISC_CENTER_Y);
                let v = if dx * dx + dy * dy <= DISC_RADIUS_PX * DISC_RADIUS_PX {
                    DISC_SPECULAR_PEAK
                } else {
                    DISC_SKY_BG
                };
                [v, v, v]
            } else if y < SHADOW_Y_SPLIT {
                let g = if xf >= f32::from(u16::try_from(EDGE_COL_SPLIT).unwrap()) + 0.125 * yf {
                    0.84
                } else {
                    0.18
                };
                chroma_ratio.map(|c| g * c)
            } else {
                [SHADOW_BASE_LINEAR; RGB_CHANNELS]
            }
        })
        .collect();
    let mut blurred = convolve_rgb_gaussian_7x7(&gt_clean, DECONV_W, DECONV_H, OLPF_TEST_SIGMA_PX);
    let sigma_sh = (nm.noise_a * SHADOW_BASE_LINEAR + nm.noise_b).sqrt() * 0.5;
    let mut prng = PRNG_SEED_SHADOW;
    for y in (SHADOW_Y_SPLIT + 2)..DECONV_H {
        for x in 0..DUAL_SPLIT_X {
            blurred[y * DECONV_W + x] =
                blurred[y * DECONV_W + x].map(|v| v + sigma_sh * next_standard_normal(&mut prng));
        }
    }
    (gt_clean, blurred)
}

#[test]
fn s55_4_clip_safe_rl_capture_deconv_restores_mtf_protects_highlights_and_shadows_and_matches_gpu()
{
    let chroma_ratio = [0.666_666_7_f32, 1.0_f32, 0.555_555_6_f32];
    let nm = DngNoiseModel::from_iso(800);
    let (gt_clean, blurred) = build_olpf_deconv_fixture(chroma_ratio, nm);
    let (w_u32, h_u32) = (
        u32::try_from(DECONV_W).unwrap(),
        u32::try_from(DECONV_H).unwrap(),
    );
    let bypass_cfg = CaptureDeconvConfig::new(OLPF_TEST_SIGMA_PX, 0.0, nm.noise_a, nm.noise_b);
    assert_eq!(
        cpu_capture_deconv_rl(&blurred, w_u32, h_u32, &bypass_cfg),
        blurred
    );

    let rl_cfg = CaptureDeconvConfig::new(OLPF_TEST_SIGMA_PX, 1.0, nm.noise_a, nm.noise_b);
    let deconvolved = cpu_capture_deconv_rl(&blurred, w_u32, h_u32, &rl_cfg);

    let edge_metrics = |plane: &[[f32; RGB_CHANNELS]]| -> (f32, f32) {
        let (mut slope_sum, mut mse_sum, mut rows) = (0.0_f32, 0.0_f32, 0.0_f32);
        for y in 6..(SHADOW_Y_SPLIT - 6) {
            let mut max_s = 0.0_f32;
            for x in 14..36 {
                max_s =
                    max_s.max((plane[y * DECONV_W + x + 1][1] - plane[y * DECONV_W + x][1]).abs());
                mse_sum += (plane[y * DECONV_W + x][1] - gt_clean[y * DECONV_W + x][1]).powi(2);
            }
            slope_sum += max_s;
            rows += 1.0;
        }
        (slope_sum / rows, mse_sum / rows)
    };
    let (slope_blur, mse_blur) = edge_metrics(&blurred);
    let (slope_rl, mse_rl) = edge_metrics(&deconvolved);
    assert!(slope_rl > slope_blur * MIN_MTF_SLOPE_GAIN && mse_rl < mse_blur * 0.72);

    for y in 6..(SHADOW_Y_SPLIT - 6) {
        for x in 14..36 {
            let p = deconvolved[y * DECONV_W + x];
            assert!((p[0] / p[1] - chroma_ratio[0]).abs() <= CHROMATICITY_TOLERANCE);
            assert!((p[2] / p[1] - chroma_ratio[2]).abs() <= CHROMATICITY_TOLERANCE);
        }
    }

    let mut max_halo_ring = 0.0_f32;
    for y in 4..(DECONV_H - 4) {
        for x in (DUAL_SPLIT_X + 4)..(DECONV_W - 4) {
            let dx = f32::from(u16::try_from(x).unwrap()) - DISC_CENTER_X;
            let dy = f32::from(u16::try_from(y).unwrap()) - DISC_CENTER_Y;
            let dist = (dx * dx + dy * dy).sqrt();
            if (DISC_RADIUS_PX + 0.5..=DISC_RADIUS_PX + 5.0).contains(&dist) {
                max_halo_ring = max_halo_ring
                    .max((deconvolved[y * DECONV_W + x][1] - blurred[y * DECONV_W + x][1]).abs());
            }
        }
    }
    assert!(
        max_halo_ring <= FLOAT_PARITY_TOLERANCE,
        "max_halo_ring={max_halo_ring:.6}"
    );

    let shadow_std = |plane: &[[f32; RGB_CHANNELS]]| -> f32 {
        let vals: Vec<f32> = ((SHADOW_Y_SPLIT + 5)..(DECONV_H - 5))
            .flat_map(|y| (5..(DUAL_SPLIT_X - 5)).map(move |x| plane[y * DECONV_W + x][1]))
            .collect();
        let n = f32::from(u16::try_from(vals.len()).unwrap());
        let mean = vals.iter().sum::<f32>() / n;
        (vals.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / n).sqrt()
    };
    assert!(shadow_std(&deconvolved) <= shadow_std(&blurred) * 1.005);

    let (device, backend) = shared_compute_device().expect("Vulkan / Lavapipe device");
    let pipeline = FilmicComputePipeline::new(device).unwrap();
    let gpu_deconv = pipeline
        .capture_deconv_rl_f32(&blurred, w_u32, h_u32, &rl_cfg)
        .unwrap();
    assert_plane_parity(
        &gpu_deconv,
        &deconvolved,
        DECONV_W,
        FLOAT_PARITY_TOLERANCE,
        backend,
    );
}

fn make_e2e_blurred_rgb() -> Vec<[f32; RGB_CHANNELS]> {
    let (w, h) = (E2E_DNG_W as usize, E2E_DNG_H as usize);
    let clean_rgb: Vec<[f32; RGB_CHANNELS]> = (0..(w * h))
        .map(|i| [if (i % w) >= w / 2 { 0.68 } else { 0.14 }; RGB_CHANNELS])
        .collect();
    convolve_rgb_gaussian_7x7(&clean_rgb, w, h, OLPF_TEST_SIGMA_PX)
}

#[test]
fn s55_5a_end_to_end_capture_and_darkroom_rcd_rl_wiring_bayer_and_linear_raw() {
    let (w, h) = (E2E_DNG_W as usize, E2E_DNG_H as usize);
    let blurred_rgb = make_e2e_blurred_rgb();
    let bayer_samples: Vec<u16> = (0..h)
        .flat_map(|y| {
            let b_ref = &blurred_rgb;
            (0..w)
                .map(move |x| quantize_unit_u16(sample_cfa(b_ref[y * w + x], BayerCfa::Rggb, x, y)))
        })
        .collect();
    let bayer_dng =
        build_calibrated_test_dng(E2E_DNG_W, E2E_DNG_H, 1, DNG_PHOTOMETRIC_CFA, &bayer_samples);
    let lr_u16: Vec<u16> = blurred_rgb
        .iter()
        .flatten()
        .map(|&v| quantize_unit_u16(v))
        .collect();
    let lr_dng =
        build_calibrated_test_dng(E2E_DNG_W, E2E_DNG_H, 3, DNG_PHOTOMETRIC_LINEAR_RAW, &lr_u16);

    let rec_0 = FilmRecipe {
        sharpening: 0.0,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default()
    };
    let rec_s = FilmRecipe {
        sharpening: 0.85,
        ..rec_0.clone()
    };
    let edge_jump = |jpeg_bytes: &[u8]| -> f32 {
        let rgb = image::load_from_memory(jpeg_bytes).unwrap().to_rgb8();
        let mid_y = E2E_DNG_H / 2;
        (f32::from(rgb.get_pixel(E2E_DNG_W / 2, mid_y)[1])
            - f32::from(rgb.get_pixel(E2E_DNG_W / 2 - 1, mid_y)[1]))
        .abs()
    };

    for (label, blob) in [("bayer_cfa", &bayer_dng), ("linear_raw_cpp3", &lr_dng)] {
        let dev_j = |r: &FilmRecipe| {
            develop_dng_bytes_with_format(
                blob.clone(),
                r.clone(),
                None,
                PhotoDeliveryFormat::Jpeg,
                ARCHIVAL_QUALITY,
            )
            .unwrap()
            .jpeg_bytes
        };
        assert!(
            edge_jump(&dev_j(&rec_s)) > edge_jump(&dev_j(&rec_0)) + 6.0,
            "{label}"
        );
    }

    let tmp = TempDirGuard::new("capture");
    let finishing = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: 1.0,
            aspect: AspectFrame::Native,
        },
        orientation: filmic_engine::capture::transform::TiffOrientation::TopLeft,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    };
    let delivery = CaptureDeliveryOptions {
        format: PhotoDeliveryFormat::Jpeg,
        quality: ARCHIVAL_QUALITY,
        capture_timestamp: None,
    };
    for (idx, blob) in [&bayer_dng, &lr_dng].into_iter().enumerate() {
        let src_p = tmp.0.join(format!("in_{idx}.dng"));
        std::fs::write(&src_p, blob).unwrap();
        let dev_cap = |tag: &str, r: &FilmRecipe| {
            let out_p = tmp.0.join(format!("{tag}_{idx}.jpg"));
            let res = develop_capture_file_with_delivery(
                src_p.to_string_lossy().into_owned(),
                out_p.to_string_lossy().into_owned(),
                r.clone(),
                None,
                finishing,
                delivery,
            )
            .unwrap();
            assert_eq!(res.developed.tier, CaptureTier::Raw);
            edge_jump(&std::fs::read(&out_p).unwrap())
        };
        assert!(dev_cap("s", &rec_s) > dev_cap("u", &rec_0) + 6.0);
    }
}

#[test]
fn s55_5b_fused_gpu_scene_linear_bayer_parity_and_dng_roundtrip_16bit() {
    let (w, h) = (E2E_DNG_W as usize, E2E_DNG_H as usize);
    let blurred_rgb = make_e2e_blurred_rgb();
    let scene_cfa: Vec<f32> = (0..h)
        .flat_map(|y| {
            let b_ref = &blurred_rgb;
            (0..w).map(move |x| sample_cfa(b_ref[y * w + x], BayerCfa::Rggb, x, y))
        })
        .collect();
    let rec_s = FilmRecipe {
        sharpening: 0.85,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default()
    };

    let (device, backend) = shared_compute_device().expect("Vulkan / Lavapipe device");
    let pipeline = FilmicComputePipeline::new(device).unwrap();
    let gpu_graded = pipeline
        .process_scene_linear_bayer_with_noise(
            &filmic_engine::gpu_compute_kernels::SceneLinearBayerInput {
                cfa_f32: &scene_cfa,
                width: E2E_DNG_W,
                height: E2E_DNG_H,
                cfa: BayerCfa::Rggb,
                cam_to_rec2020: &IDENTITY_3X3,
                baseline_exposure_gain: 1.0,
            },
            &rec_s,
            None,
            Some(DngNoiseModel::from_iso(400)),
        )
        .unwrap();
    let mut cpu_cam = filmic_engine::pipeline::raw::demosaic_scene_linear_cfa_f32_for_recipe(
        &scene_cfa,
        E2E_DNG_W,
        E2E_DNG_H,
        BayerCfa::Rggb,
        &rec_s,
        Some(DngNoiseModel::from_iso(400)),
    )
    .unwrap();
    transform_camera_rgb_to_linear_rec2020_in_place_simd(&mut cpu_cam, &IDENTITY_3X3, 1.0);
    compress_out_of_gamut_rec2020_in_place_simd(&mut cpu_cam);
    let cpu_graded = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &cpu_cam,
        E2E_DNG_W,
        E2E_DNG_H,
        &rec_s.for_raw_input(),
        None,
        Some(DngNoiseModel::from_iso(400)),
    );
    let total_ch = f32::from(u16::try_from(E2E_DNG_W * E2E_DNG_H * 3).unwrap());
    let mean_lsb: f32 = gpu_graded
        .iter()
        .zip(&cpu_graded)
        .map(|(&g, &c)| f32::from(g.abs_diff(c)))
        .sum::<f32>()
        / total_ch;
    assert!(
        mean_lsb <= MAX_FUSED_GRADE_MEAN_LSB,
        "{backend} mean_lsb={mean_lsb:.3}"
    );

    let rt_samples: Vec<u16> = (0..(ROUNDTRIP_W * ROUNDTRIP_H))
        .map(|i| u16::try_from((i * 257) % 65_535).unwrap())
        .collect();
    let rt_le: Vec<u8> = rt_samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let dng_16 = export_dng(rt_le, ROUNDTRIP_W, ROUNDTRIP_H).expect("export 16-bit DNG");
    let decoded_16 = decode_and_normalize_mosaic(&dng_16).expect("decode 16-bit DNG");
    assert_eq!(decoded_16.samples, rt_samples);
    let meta = inspect_raw_dng_bytes(dng_16.clone()).expect("inspect 16-bit DNG");
    assert_eq!((meta.width, meta.height), (ROUNDTRIP_W, ROUNDTRIP_H));
    assert!(meta.wb_coeffs.iter().all(|w| w.is_finite()));
    assert_ne!(
        develop_dng_bytes(dng_16, FilmRecipe::default(), None, ARCHIVAL_QUALITY)
            .unwrap()
            .jpeg_bytes
            .len(),
        0
    );
}
