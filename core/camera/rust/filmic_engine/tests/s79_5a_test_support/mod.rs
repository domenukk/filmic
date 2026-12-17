//! Shared test helpers, synthetic DNG builders, and live WGSL probe dispatchers for
//! `tests/s79_5a_locus_rbf_agx_reinhard_and_simd_test.rs`.

use std::sync::Arc;

use dng_io::{
    BayerCfa, ColorReferencePatch, DngCompressionMode, DngOrientation, DngSize, DngStage3LensSpec,
    PostRawExposureMetadata, SensorBlackLevels, SensorDngMetadata, SensorDngOpticalCalibration,
    SpectralRbfCalibration, Srational, Urational, write_mosaic_dng_with_calibration,
};
use filmic_engine::{
    FilmRecipe,
    capture::transform::{PixelRect, PixelSize, TiffOrientation},
    constants::{REC2020_LUMA_B, REC2020_LUMA_G, REC2020_LUMA_R, RGB_CHANNELS},
    cpu_reference::cpu_grade_scene_rec2020_plane_with_noise_reference,
    gpu_compute_kernels::Stage3ColorMatrix,
    gpu_compute_pipeline::{FilmicComputePipeline, Stage3WarpDispatchSpec},
    native_video_bridge::{
        NativeVideoGradeParams, grade_rgb_frame_in_place_cpu, grade_rgb_frame_with_recipe_in_place,
    },
    pipeline::grading::shared_compute_device,
    recipe::TonemapMode,
    yuv_preview::RgbPlaneMut,
};
use gpu_compute::{CommandStream, ComputeDevice, KernelId, KernelSpec, TypedBuffer};

pub const IDENTITY_MAT3: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
pub const STAGE3_LOCUS_TOL: f32 = 1.0e-5;
pub const STAGE3_GAIN: f32 = 1.25;
pub const AGGRESSIVE_CAM_TO_REC2020: [[f32; 3]; 3] = [
    [1.65, -0.25, -0.40],
    [-0.18, 1.32, -0.14],
    [0.04, -0.24, 1.20],
];
pub const BLUE_LED_CM1_NUMS: [i32; 9] =
    [10_000, 1_500, 3_500, 1_200, 9_500, 1_200, 200, 1_200, 9_200];
pub const DNG_WHITE_U16: u16 = 65_535;
const DNG_PHOTOMETRIC_LINEAR_RAW: u16 = 34_892;
const DNG_ILLUM_D65_CODE: u16 = 21;
const RATIONAL_SCALE_I32: i32 = 10_000;
const RATIONAL_SCALE_U32: u32 = 10_000;
const RBF_RMS_IMPROVEMENT: f64 = 10.0;
const NEUTRAL_ONE_THIRD: f64 = 1.0 / 3.0;
pub const GPU_CPU_MAX_LSB: u8 = 1;
pub const TEST_SEED: i32 = 17;

pub const COLORCHECKER_CHROMATIC_18: [[f32; 3]; 18] = [
    [0.17, 0.08, 0.06],
    [0.55, 0.31, 0.23],
    [0.14, 0.20, 0.34],
    [0.10, 0.16, 0.06],
    [0.24, 0.22, 0.44],
    [0.18, 0.50, 0.42],
    [0.68, 0.23, 0.04],
    [0.10, 0.12, 0.38],
    [0.54, 0.09, 0.10],
    [0.12, 0.05, 0.15],
    [0.36, 0.48, 0.06],
    [0.76, 0.38, 0.04],
    [0.05, 0.06, 0.28],
    [0.08, 0.30, 0.08],
    [0.45, 0.05, 0.05],
    [0.82, 0.62, 0.04],
    [0.48, 0.09, 0.32],
    [0.06, 0.24, 0.36],
];
pub const COLORCHECKER_NEUTRAL_6: [f32; 6] = [0.88, 0.58, 0.36, 0.19, 0.09, 0.03];

#[must_use]
pub fn max_u8_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len(), "byte buffer length mismatch");
    a.iter()
        .zip(b)
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

#[must_use]
pub fn mat3_mul_f32(a: &[[f32; 3]; 3], b: &[[f32; 3]; 3]) -> [[f32; 3]; 3] {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c])
    })
}

#[must_use]
pub fn clean_tonemap_recipe(mode: TonemapMode) -> FilmRecipe {
    FilmRecipe {
        tonemap_mode: mode,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        smart_awb: false,
        smart_exposure: false,
        ..FilmRecipe::default()
    }
}

#[must_use]
pub fn synth_rgb8_pattern(pixels: u32, steps: (u32, u32, u32), bias: (u32, u32, u32)) -> Vec<u8> {
    (0..pixels)
        .flat_map(|i| {
            [
                u8::try_from((i * steps.0 + bias.0) % 256).expect("r"),
                u8::try_from((i * steps.1 + bias.1) % 256).expect("g"),
                u8::try_from((i * steps.2 + bias.2) % 256).expect("b"),
            ]
        })
        .collect()
}

pub fn assert_rec2020_gpu_cpu_parity(
    pipe: &FilmicComputePipeline,
    backend: &str,
    plane: &[[f32; 3]],
    (w, h): (u32, u32),
    recipe: &FilmRecipe,
    label: &str,
) -> (Vec<u8>, Vec<u8>) {
    let gpu = pipe
        .process_scene_rec2020_plane_with_noise(plane, w, h, recipe, None, None)
        .expect("GPU Rec.2020 grade");
    let cpu = cpu_grade_scene_rec2020_plane_with_noise_reference(plane, w, h, recipe, None, None);
    let diff = max_u8_diff(&gpu, &cpu);
    assert!(
        diff <= GPU_CPU_MAX_LSB,
        "{backend} {label} diff {diff} > {GPU_CPU_MAX_LSB}"
    );
    (gpu, cpu)
}

pub fn assert_video_gpu_cpu_parity(
    pipe: &FilmicComputePipeline,
    backend: &str,
    base: &[u8],
    (w, h): (u32, u32),
    is_log: bool,
    recipe: &FilmRecipe,
    label: &str,
) {
    let params = NativeVideoGradeParams::from_recipe(recipe);
    let (mut gpu_vid, mut cpu_vid) = (base.to_vec(), base.to_vec());
    let mut dst = RgbPlaneMut {
        data: &mut gpu_vid,
        width: w,
        height: h,
    };
    pipe.gpu_grade_rgb_frame_in_place(&mut dst, false, &params, TEST_SEED, is_log)
        .expect("GPU video_grade");
    assert!(grade_rgb_frame_in_place_cpu(
        &mut cpu_vid,
        w,
        h,
        false,
        &params,
        TEST_SEED,
        is_log,
    ));
    let diff = max_u8_diff(&gpu_vid, &cpu_vid);
    assert!(
        diff <= GPU_CPU_MAX_LSB,
        "{backend} {label} (log={is_log}) diff {diff} > {GPU_CPU_MAX_LSB}"
    );
    let mut recipe_vid = base.to_vec();
    assert!(grade_rgb_frame_with_recipe_in_place(
        &mut recipe_vid,
        w,
        h,
        false,
        is_log,
        recipe,
        TEST_SEED,
    ));
}

pub fn assert_rgb_slice_rel_close(got: &[[f32; 3]], want: &[[f32; 3]], tol: f32, label: &str) {
    assert_eq!(got.len(), want.len(), "{label} length mismatch");
    for (idx, (&a, &b)) in got.iter().zip(want).enumerate() {
        for ch in 0..RGB_CHANNELS {
            let bound = tol * (1.0 + b[ch].abs());
            assert!(
                a[ch].is_finite() && b[ch].is_finite() && (a[ch] - b[ch]).abs() <= bound,
                "{label}[{idx}][{ch}] got={} want={}",
                a[ch],
                b[ch]
            );
        }
    }
}

pub fn assert_stage3_matrix_gpu_parity(
    src: &[[f32; 3]],
    (width, height): (u32, u32),
    cam_to_rec2020_d65: [[f32; 3]; 3],
    baseline_exposure_gain: f32,
    expected: &[[f32; 3]],
    label: &str,
) {
    let Some((dev, backend)) = shared_compute_device() else {
        return;
    };
    let pipe = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline::new");
    let src_size = PixelSize { width, height };
    let spec = Stage3WarpDispatchSpec {
        lens_spec: DngStage3LensSpec::EMPTY,
        apply_lens_warp: false,
        src_size,
        crop: PixelRect::full(src_size),
        orientation: TiffOrientation::TopLeft,
        color_matrix: Some(Stage3ColorMatrix {
            cam_to_rec2020_d65,
            baseline_exposure_gain,
        }),
    };
    let (gpu_out, _) = pipe
        .apply_stage3_lens_warp_f32(src, &spec)
        .expect("GPU stage3_lens_warp")
        .expect("Stage-3 must execute on GPU");
    assert_rgb_slice_rel_close(
        &gpu_out,
        expected,
        STAGE3_LOCUS_TOL,
        &format!("{backend} {label}"),
    );
}

#[must_use]
pub fn build_synthetic_linear_raw_dng(width: u32, height: u32, samples_u16: &[u16]) -> Vec<u8> {
    const IFD_COUNT: u16 = 14;
    const EXTRA_OFF: u32 = 8 + 2 + (IFD_COUNT as u32) * 12 + 4;
    let mut extra = Vec::new();
    let bps_off = EXTRA_OFF;
    extra.extend(
        [16_u16; RGB_CHANNELS]
            .into_iter()
            .flat_map(u16::to_le_bytes),
    );
    let white_off = EXTRA_OFF + u32::try_from(extra.len()).expect("white");
    extra.extend(
        [u32::from(DNG_WHITE_U16); RGB_CHANNELS]
            .into_iter()
            .flat_map(u32::to_le_bytes),
    );
    let cm1_off = EXTRA_OFF + u32::try_from(extra.len()).expect("cm1");
    for &num in &BLUE_LED_CM1_NUMS {
        extra.extend(
            num.to_le_bytes()
                .into_iter()
                .chain(RATIONAL_SCALE_I32.to_le_bytes()),
        );
    }
    let neutral_off = EXTRA_OFF + u32::try_from(extra.len()).expect("neutral");
    extra.extend(
        [RATIONAL_SCALE_U32; RGB_CHANNELS * 2]
            .into_iter()
            .flat_map(u32::to_le_bytes),
    );
    let strip_off = EXTRA_OFF + u32::try_from(extra.len()).expect("strip");
    let strip_bytes = u32::try_from(samples_u16.len() * 2).expect("strip_bytes");
    let entries: [(u16, u16, u32, u32); IFD_COUNT as usize] = [
        (0x00FE, 4, 1, 0),
        (0x0100, 4, 1, width),
        (0x0101, 4, 1, height),
        (0x0102, 3, 3, bps_off),
        (0x0103, 3, 1, 1),
        (0x0106, 3, 1, u32::from(DNG_PHOTOMETRIC_LINEAR_RAW)),
        (0x0111, 4, 1, strip_off),
        (0x0115, 3, 1, 3),
        (0x0116, 4, 1, height),
        (0x0117, 4, 1, strip_bytes),
        (0xC612, 1, 4, u32::from_le_bytes([1, 4, 0, 0])),
        (0xC61D, 4, 3, white_off),
        (0xC621, 10, 9, cm1_off),
        (0xC628, 5, 3, neutral_off),
    ];
    let mut dng = Vec::with_capacity((strip_off + strip_bytes) as usize);
    dng.extend_from_slice(b"II\x2A\x00");
    dng.extend_from_slice(&8_u32.to_le_bytes());
    dng.extend_from_slice(&IFD_COUNT.to_le_bytes());
    for (tag, ty, count, val) in entries {
        dng.extend(tag.to_le_bytes().into_iter().chain(ty.to_le_bytes()));
        dng.extend(count.to_le_bytes().into_iter().chain(val.to_le_bytes()));
    }
    dng.extend_from_slice(&0_u32.to_le_bytes());
    dng.extend_from_slice(&extra);
    dng.extend(samples_u16.iter().copied().flat_map(u16::to_le_bytes));
    dng
}

#[must_use]
pub fn build_synthetic_bayer_blue_led_dng(width: u32, height: u32) -> Vec<u8> {
    let raw_le: Vec<u8> = (0..height)
        .flat_map(|y| {
            (0..width).flat_map(move |x| {
                let val: u16 = match (x >= width / 2, y & 1, x & 1) {
                    (true, _, _) => 18_000,
                    (false, 0, 0) => 120,
                    (false, 0, 1) | (false, 1, 0) => 600,
                    (false, _, _) => 58_000,
                };
                val.to_le_bytes()
            })
        })
        .collect();
    let meta = SensorDngMetadata {
        make: "FilmicTest",
        model: "BlueLedSensor",
        unique_camera_model: "FilmicTest BlueLedSensor",
        cfa: BayerCfa::Rggb,
        orientation: DngOrientation::TopLeft,
        black_levels: SensorBlackLevels::Scalar(0),
        camera_white_level: Some(u32::from(DNG_WHITE_U16)),
        color_matrix_1: Some(BLUE_LED_CM1_NUMS.map(|n| Srational(n, RATIONAL_SCALE_I32))),
        calibration_illuminant_1: Some(DNG_ILLUM_D65_CODE),
        as_shot_neutral: Some([Urational(RATIONAL_SCALE_U32, RATIONAL_SCALE_U32); 3]),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let mut dng_bytes = Vec::new();
    write_mosaic_dng_with_calibration(
        &mut dng_bytes,
        &raw_le,
        DngSize { width, height },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
    )
    .expect("write synthetic Bayer blue-LED DNG");
    dng_bytes
}

#[must_use]
pub fn synthetic_nonlinear_sensor_target(cam: [f32; 3]) -> [f32; 3] {
    let sum = f64::from(cam[0]) + f64::from(cam[1]) + f64::from(cam[2]);
    let (cr, cg) = (f64::from(cam[0]) / sum, f64::from(cam[1]) / sum);
    let dr = 0.08 * (4.0 * (cr - NEUTRAL_ONE_THIRD)).sin() * (cg - NEUTRAL_ONE_THIRD)
        - 0.04 * (cr - NEUTRAL_ONE_THIRD).powi(2);
    let dg = -0.06 * (cr - NEUTRAL_ONE_THIRD) * (cg - NEUTRAL_ONE_THIRD)
        + 0.05 * (3.0 * (cg - NEUTRAL_ONE_THIRD)).sin();
    let db = -dr - dg;
    [
        cam[0] + (sum * dr).to_string().parse::<f32>().expect("f32"),
        cam[1] + (sum * dg).to_string().parse::<f32>().expect("f32"),
        cam[2] + (sum * db).to_string().parse::<f32>().expect("f32"),
    ]
}

fn det3_f64(m: [[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn solve_3x3_f64(a: [[f64; 3]; 3], b: [f64; 3]) -> [f64; 3] {
    let inv_det = 1.0 / det3_f64(a);
    std::array::from_fn(|col| {
        let m =
            std::array::from_fn(|r| std::array::from_fn(|c| if c == col { b[r] } else { a[r][c] }));
        det3_f64(m) * inv_det
    })
}

pub fn assert_rbf_beats_optimal_3x3(patches: &[ColorReferencePatch], rbf: &SpectralRbfCalibration) {
    let (mut xtx, mut xty) = ([[0.0_f64; 3]; 3], [[0.0_f64; 3]; 3]);
    for p in patches {
        for r in 0..3 {
            for c in 0..3 {
                xtx[r][c] += f64::from(p.camera_rgb[r]) * f64::from(p.camera_rgb[c]);
                xty[c][r] += f64::from(p.camera_rgb[r]) * f64::from(p.target_rec2020[c]);
            }
        }
    }
    let opt = [
        solve_3x3_f64(xtx, xty[0]),
        solve_3x3_f64(xtx, xty[1]),
        solve_3x3_f64(xtx, xty[2]),
    ];
    let (mut sq_3x3, mut sq_rbf) = (0.0_f64, 0.0_f64);
    for p in patches {
        let out = rbf.eval_rgb(p.camera_rgb);
        for ch in 0..RGB_CHANNELS {
            let lin = opt[ch][0] * f64::from(p.camera_rgb[0])
                + opt[ch][1] * f64::from(p.camera_rgb[1])
                + opt[ch][2] * f64::from(p.camera_rgb[2]);
            sq_3x3 += (lin - f64::from(p.target_rec2020[ch])).powi(2);
            sq_rbf += (f64::from(out[ch]) - f64::from(p.target_rec2020[ch])).powi(2);
        }
    }
    let denom = f64::from(u16::try_from(patches.len() * RGB_CHANNELS).expect("fits"));
    assert!((sq_rbf / denom).sqrt() * RBF_RMS_IMPROVEMENT < (sq_3x3 / denom).sqrt());
}

#[must_use]
pub fn dispatch_reinhard_wgsl_probe(
    dev: &Arc<dyn ComputeDevice>,
    cases: &[[f32; 4]],
) -> Vec<[f32; 4]> {
    let agx_src = include_str!("../../src/shaders/include/agx_tonemap.tmpl.wgsl");
    let (_, after) = agx_src
        .split_once("const REINHARD_EXTENDED_WHITE_POINT:")
        .expect("Reinhard start");
    let (body, _) = after
        .split_once("fn reinhard_tonemap(")
        .expect("Reinhard end");
    let wgsl = format!(
        "@group(0) @binding(0) var<storage, read> src: array<vec4<f32>>;\n\
         @group(0) @binding(1) var<storage, read_write> dst: array<vec4<f32>>;\n\
         const REINHARD_EXTENDED_WHITE_POINT:{body}\n\
         @compute @workgroup_size(8, 1, 1)\n\
         fn main(@builtin(global_invocation_id) gid: vec3<u32>) {{\n\
             let i = gid.x; if (i >= arrayLength(&src)) {{ return; }}\n\
             let p = src[i];\n\
             let rgb = reinhard_tonemap_with_luma(p.rgb, vec3<f32>({REC2020_LUMA_R}, {REC2020_LUMA_G}, {REC2020_LUMA_B}));\n\
             dst[i] = vec4<f32>(rgb, reinhard_extended_scalar(p.a));\n\
         }}"
    );
    let kernel = dev
        .compile(&KernelSpec::new(
            KernelId::new("s79_5a_reinhard_probe"),
            &wgsl,
        ))
        .expect("compile Reinhard probe");
    let in_buf = TypedBuffer::<[f32; 4]>::storage_from(dev, cases).expect("in_buf");
    let out_buf = TypedBuffer::<[f32; 4]>::storage(dev, cases.len()).expect("out_buf");
    let mut stream = CommandStream::recording(Arc::clone(dev)).expect("stream");
    let n = u32::try_from(cases.len()).expect("len");
    stream
        .dispatch(kernel.as_ref(), kernel.grid(n, 1), &[&in_buf, &out_buf])
        .expect("dispatch");
    stream.submit_and_wait().expect("wait");
    out_buf.with_slice(<[[f32; 4]]>::to_vec).expect("read")
}

#[must_use]
pub fn dispatch_gamut_compress_wgsl_probe(
    dev: &Arc<dyn ComputeDevice>,
    cases: &[[f32; 3]],
) -> Vec<[f32; 3]> {
    let gamut_src = include_str!("../../src/shaders/include/gamut_map_yrg.tmpl.wgsl");
    let (_, after_consts) = gamut_src
        .split_once("const GAMUT_COMPRESS_THRESHOLD:")
        .expect("gamut consts start");
    let (consts_block, _) = after_consts
        .split_once("const REC2020_LUMA_WEIGHTS:")
        .expect("gamut consts end");
    let (_, after_body) = gamut_src
        .split_once("const GAMUT_COMPRESS_PRESCALE:")
        .expect("gamut body start");
    let (body_block, _) = after_body
        .split_once("// Clean-room ITU-R BT.2020")
        .expect("gamut body end");
    let wgsl = format!(
        "@group(0) @binding(0) var<storage, read> src: array<vec4<f32>>;\n\
         @group(0) @binding(1) var<storage, read_write> dst: array<vec4<f32>>;\n\
         const GAMUT_COMPRESS_THRESHOLD:{consts_block}\n\
         const GAMUT_COMPRESS_PRESCALE:{body_block}\n\
         @compute @workgroup_size(8, 1, 1)\n\
         fn main(@builtin(global_invocation_id) gid: vec3<u32>) {{\n\
             let i = gid.x; if (i >= arrayLength(&src)) {{ return; }}\n\
             let out = compress_out_of_gamut_rec2020(src[i].rgb);\n\
             dst[i] = vec4<f32>(out, 1.0);\n\
         }}"
    );
    let rgba_in: Vec<[f32; 4]> = cases.iter().map(|&[r, g, b]| [r, g, b, 1.0]).collect();
    let kernel = dev
        .compile(&KernelSpec::new(
            KernelId::new("s79_5a_gamut_compress_probe"),
            &wgsl,
        ))
        .expect("compile gamut compress probe");
    let in_buf = TypedBuffer::<[f32; 4]>::storage_from(dev, &rgba_in).expect("in_buf");
    let out_buf = TypedBuffer::<[f32; 4]>::storage(dev, rgba_in.len()).expect("out_buf");
    let mut stream = CommandStream::recording(Arc::clone(dev)).expect("stream");
    let n = u32::try_from(rgba_in.len()).expect("len");
    stream
        .dispatch(kernel.as_ref(), kernel.grid(n, 1), &[&in_buf, &out_buf])
        .expect("dispatch");
    stream.submit_and_wait().expect("wait");
    out_buf
        .with_slice(|slice| slice.iter().map(|&[r, g, b, _]| [r, g, b]).collect())
        .expect("read")
}
