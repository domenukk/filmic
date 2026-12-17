use super::*;
use crate::{
    constants::RGBA_F32_BYTES_PER_PIXEL,
    pipeline::{
        dng_opcode::apply_extracted_gain_maps_to_samples, grading::try_get_compute_pipeline,
        negative::cpu_calibrate_mosaic_reference_for_test, raw::RawWhiteBalance,
    },
    scopes::{SyntheticScenePreset, generate_synthetic_bayer_16bit_le},
};

const TEST_W: usize = 64;
const TEST_H: usize = 48;
const MAX_U16_LSB_DIFF: u16 = 1;
const MAX_FUSED_GAIN_MAP_U16_DIFF: u16 = 6;
const MAX_U8_LSB_DIFF: u8 = 1;
const FORCED_TILE_SIDE: u32 = 64;
const FORCED_BINDING_LIMIT: u64 =
    (FORCED_TILE_SIDE as u64) * (FORCED_TILE_SIDE as u64) * RGBA_F32_BYTES_PER_PIXEL;

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn test_bayer_calibrate_gpu_matches_cpu_reference_within_one_lsb() {
    let Some((pipeline, _)) = try_get_compute_pipeline() else {
        return;
    };

    let raw_cfa = dng_io::RawCfa::new("RGGB");
    let blacklevels = [64_u16, 64, 64, 64];
    let whitelevels = [16383_u16, 16383, 16383, 16383];
    let wb = RawWhiteBalance::from_rawloader_coeffs(&[2.05, 1.0, 1.55, f32::NAN]);
    let calibration = RawCalibration {
        cfa: &raw_cfa,
        blacklevels: &blacklevels,
        whitelevels: &whitelevels,
        white_balance: wb,
    };
    let cam_to_srgb: [[f32; 3]; 3] = [
        [1.65, -0.48, -0.17],
        [-0.22, 1.38, -0.16],
        [0.04, -0.44, 1.40],
    ];

    for cfa in [
        BayerCfa::Rggb,
        BayerCfa::Bggr,
        BayerCfa::Grbg,
        BayerCfa::Gbrg,
    ] {
        let mut base_samples = Vec::with_capacity(TEST_W * TEST_H);
        for y in 0..TEST_H {
            for x in 0..TEST_W {
                let ramp = ((y * TEST_W + x) * 5) % 16384;
                base_samples.push(u16::try_from(ramp).unwrap_or(0));
            }
        }

        // 1. Calibrated cam_to_srgb + ev_gain shoulder path:
        let mut cpu_samples = base_samples.clone();
        let mut gpu_samples = base_samples.clone();
        cpu_calibrate_mosaic_reference_for_test(
            TEST_W,
            TEST_H,
            cfa,
            &calibration,
            Some(&cam_to_srgb),
            1.25,
            &mut cpu_samples,
        );
        let req = BayerCalibRequest {
            width: TEST_W,
            height: TEST_H,
            cfa,
            calibration: &calibration,
            cam_to_srgb: Some(&cam_to_srgb),
            ev_gain: 1.25,
            gain_map: None,
        };
        pipeline
            .calibrate_bayer_mosaic(&req, &mut gpu_samples)
            .expect("GPU calibrate_bayer_mosaic should succeed");

        let max_diff = cpu_samples
            .iter()
            .zip(gpu_samples.iter())
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        assert!(
            max_diff <= MAX_U16_LSB_DIFF,
            "bayer_calibrate GPU vs CPU diff {max_diff} exceeds {MAX_U16_LSB_DIFF} LSB for {cfa:?}"
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn test_packed_dng_gain_map_end_to_end_gpu_vs_cpu_parity() {
    let Some((pipeline, _)) = try_get_compute_pipeline() else {
        return;
    };
    let raw_cfa = dng_io::RawCfa::new("RGGB");
    let blacklevels = [64_u16, 64, 64, 64];
    let whitelevels = [16383_u16, 16383, 16383, 16383];
    let wb = RawWhiteBalance::from_rawloader_coeffs(&[2.05, 1.0, 1.55, f32::NAN]);
    let calibration = RawCalibration {
        cfa: &raw_cfa,
        blacklevels: &blacklevels,
        whitelevels: &whitelevels,
        white_balance: wb,
    };
    let cam_to_srgb: [[f32; 3]; 3] = [
        [1.65, -0.48, -0.17],
        [-0.22, 1.38, -0.16],
        [0.04, -0.44, 1.40],
    ];

    let opcodes = vec![DngGainMapOpcode {
        top: 0,
        left: 0,
        bottom: TEST_H,
        right: TEST_W,
        plane: 0,
        planes: 1,
        row_pitch: 1,
        col_pitch: 1,
        points_v: 4,
        points_h: 4,
        map_spacing_v: 1.0 / 3.0,
        map_spacing_h: 1.0 / 3.0,
        map_origin_v: 0.0,
        map_origin_h: 0.0,
        map_planes: 1,
        gains: vec![
            1.35, 1.15, 1.15, 1.35, //
            1.15, 1.00, 1.00, 1.15, //
            1.15, 1.00, 1.00, 1.15, //
            1.35, 1.15, 1.15, 1.35,
        ],
    }];
    let packed = pack_dng_gain_maps_for_gpu(&opcodes, TEST_W, TEST_H)
        .expect("pack_dng_gain_maps_for_gpu should succeed");
    let gm_spec = GainMapGpuSpec {
        planes: &packed.planes,
        grid: packed.grid,
        geom: packed.geom,
        bounds: packed.bounds,
    };
    let mut cpu_gm_samples = vec![4096_u16; TEST_W * TEST_H];
    let mut gpu_gm_samples = cpu_gm_samples.clone();
    apply_extracted_gain_maps_to_samples(
        &opcodes,
        TEST_W,
        TEST_H,
        BayerCfa::Rggb,
        blacklevels,
        whitelevels,
        &mut cpu_gm_samples,
    );
    cpu_calibrate_mosaic_reference_for_test(
        TEST_W,
        TEST_H,
        BayerCfa::Rggb,
        &calibration,
        Some(&cam_to_srgb),
        1.0,
        &mut cpu_gm_samples,
    );
    let gm_req = BayerCalibRequest {
        width: TEST_W,
        height: TEST_H,
        cfa: BayerCfa::Rggb,
        calibration: &calibration,
        cam_to_srgb: Some(&cam_to_srgb),
        ev_gain: 1.0,
        gain_map: Some(&gm_spec),
    };
    pipeline
        .calibrate_bayer_mosaic(&gm_req, &mut gpu_gm_samples)
        .expect("GPU calibrate_bayer_mosaic with GainMap should succeed");
    let max_gm_diff = cpu_gm_samples
        .iter()
        .zip(gpu_gm_samples.iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    // Fused GPU execution avoids the intermediate u16 quantization between GainMap
    // multiplication and cam_to_srgb + sRGB gamma, differing by at most <= 6 u16 LSBs
    // (< 0.01% of 65535, < 0.025 of an 8-bit LSB).
    assert!(
        max_gm_diff <= MAX_FUSED_GAIN_MAP_U16_DIFF,
        "Fused GPU GainMap + Bayer calibration max diff {max_gm_diff} exceeds {MAX_FUSED_GAIN_MAP_U16_DIFF} LSB"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn test_demosaic_bayer_gpu_and_tiled_demosaic_parity() {
    let Some((pipeline, _)) = try_get_compute_pipeline() else {
        return;
    };

    let w = 128_u32;
    let h = 96_u32;
    let raw_16 = generate_synthetic_bayer_16bit_le(
        SyntheticScenePreset::ColorCheckerStudio,
        w,
        h,
        400,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let recipe = FilmRecipe {
        black_level: 0.02,
        dpc_threshold: 0.12,
        gic_threshold: 0.08,
        denoise_luma: 0.25,
        denoise_chroma: 0.20,
        ..FilmRecipe::default()
    };
    let untiled = pipeline
        .demosaic_bayer(&raw_16, w, h, &recipe)
        .expect("untiled demosaic_bayer should succeed");
    let tiled = pipeline
        .demosaic_bayer_tiled(&raw_16, w, h, &recipe, FORCED_BINDING_LIMIT)
        .expect("tiled demosaic_bayer_tiled should succeed");
    assert_eq!(untiled.len(), tiled.len());
    let max_diff = untiled
        .iter()
        .zip(tiled.iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        max_diff <= MAX_U8_LSB_DIFF,
        "demosaic_bayer_tiled max diff {max_diff} exceeds {MAX_U8_LSB_DIFF} LSB"
    );

    let no_denoise_recipe = FilmRecipe {
        black_level: 0.02,
        dpc_threshold: 0.12,
        gic_threshold: 0.08,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        ..FilmRecipe::default()
    };
    let gpu_mhc = pipeline
        .demosaic_bayer(&raw_16, w, h, &no_denoise_recipe)
        .expect("GPU demosaic_bayer should succeed");
    let cpu_mhc = crate::pipeline::raw::demosaic_rggb_u16_le_with_recipe(
        &raw_16,
        w,
        h,
        no_denoise_recipe.black_level,
        no_denoise_recipe.dpc_threshold,
        no_denoise_recipe.gic_threshold,
    )
    .expect("CPU MHC demosaic should succeed");
    assert_eq!(gpu_mhc.len(), cpu_mhc.len());
    let mhc_parity_diff = gpu_mhc
        .iter()
        .zip(cpu_mhc.iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        mhc_parity_diff <= MAX_U8_LSB_DIFF,
        "GPU vs CPU MHC demosaic max diff {mhc_parity_diff} exceeds {MAX_U8_LSB_DIFF} LSB"
    );
}
