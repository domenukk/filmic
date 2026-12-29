//! Shared constants, synthetic negative builders, and GPU/CLI helpers for Track `S79.2`.

mod dng_builders;

use std::{path::Path, process::Command, sync::Arc};

pub use dng_builders::*;
use dng_io::{
    BayerCfa, CfaColor, DngCalibrationInput, DngFixVignetteRadialOpcode, DngGainMapOpcode,
    DngHueSatEntry, DngHueSatMap, DngHueSatMapDims, DngProfileTableEncoding, DngProfileTables,
    DngStage3LensSpec, DngWarpRectilinear2Plane, DngWarpRectilinearOpcode, PackedDngGainMap,
};
use filmic_engine::{
    capture::transform::PixelSize, constants::RGB_CHANNELS, gpu_compute_kernels::Stage3ColorMatrix,
    gpu_compute_pipeline::FilmicComputePipeline, pipeline::grading::shared_compute_device,
};
use raw_develop::{HlreconMosaicCfa, HlreconPyramidConfig, HlreconPyramidStripPlan};

pub const WIDE_W: usize = 192;
pub const WIDE_H: usize = 168;
pub const TALL_STRIP_H: usize = 360;
pub const WIDE_WB: [f32; RGB_CHANNELS] = [1.85, 1.00, 1.45];
pub const WARM_SUNSET: [f32; RGB_CHANNELS] = [1.45, 0.82, 0.34];
pub const COOL_SKY: [f32; RGB_CHANNELS] = [0.36, 0.84, 1.28];
pub const WIDE_CLIP_BOOST: f32 = 2.15;
pub const WIDE_CIRCLE_RADIUS: usize = 48;
pub const RAW_BLACK_U16: u16 = 256;
pub const RAW_BLACK_F32: f32 = 256.0;
pub const RAW_WHITE_U16: u16 = 16_383;
pub const RAW_WHITE_U32: u32 = 16_383;
pub const RAW_SPAN_F32: f32 = 16_383.0 - 256.0;
pub const U16_MAX_F32: f32 = 65_535.0;
pub const GPU_CPU_PARITY_TOL: f32 = 5.0e-4;
pub const SIMD_SCALAR_TOL: f32 = 1.0e-5;
pub const TALL_STRIP_BINDING_BUDGET: u64 = (WIDE_W as u64) * 120 * 4;
pub const TEST_DEFAULT_BINDING_LIMIT: u64 = 128 * 1024 * 1024;

const PRNG_MULT: u64 = 6_364_136_223_846_793_005;
const PRNG_INC: u64 = 1_442_695_040_888_963_407;

#[expect(
    clippy::cast_precision_loss,
    reason = "small synthetic test coordinates fit exact f32 mantissa"
)]
#[inline]
#[must_use]
pub fn usize_to_f32(v: usize) -> f32 {
    v as f32
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0, 65535] pixel values fit losslessly in u16"
)]
#[inline]
#[must_use]
pub fn f32_to_u16_clamped(v: f32) -> u16 {
    v.round().clamp(0.0, U16_MAX_F32) as u16
}

#[inline]
#[must_use]
pub fn mosaic_color_idx_at(cfa: HlreconMosaicCfa, x: usize, y: usize) -> usize {
    let color = match cfa {
        HlreconMosaicCfa::Bayer(b) => b.cell()[((y & 1) << 1) | (x & 1)],
        HlreconMosaicCfa::XTrans(xt) => {
            xt.color_at(u32::try_from(y).expect("y"), u32::try_from(x).expect("x"))
        }
    };
    match color {
        CfaColor::Red => 0,
        CfaColor::Green => 1,
        CfaColor::Blue => 2,
    }
}

#[inline]
#[must_use]
pub const fn mosaic_block_size(cfa: HlreconMosaicCfa) -> usize {
    match cfa {
        HlreconMosaicCfa::Bayer(_) => 2,
        HlreconMosaicCfa::XTrans(_) => 3,
    }
}

#[inline]
#[must_use]
pub const fn hsm_total_entries(dims: DngHueSatMapDims) -> usize {
    (dims.hue_divisions as usize) * (dims.sat_divisions as usize) * (dims.val_divisions as usize)
}

/// Deterministic Box-Muller zero-mean unit-variance Gaussian PRNG for noise tests.
pub struct TestRng {
    state: u64,
}

impl TestRng {
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u32(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(PRNG_MULT).wrapping_add(PRNG_INC);
        (self.state >> 32) as u32
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "uniform 24-bit PRNG mantissa conversion"
    )]
    fn next_open01(&mut self) -> f32 {
        let bits = self.next_u32() >> 8;
        ((bits as f32) + 0.5) / ((1_u32 << 24) as f32)
    }

    pub fn next_normal(&mut self) -> f32 {
        let u1 = self.next_open01().max(1.0e-7);
        let u2 = self.next_open01();
        (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
    }
}

#[must_use]
pub fn open_test_pipeline() -> Option<FilmicComputePipeline> {
    let (dev, _backend) = shared_compute_device()?;
    Some(FilmicComputePipeline::new(Arc::clone(&dev)).expect("compile FilmicComputePipeline"))
}

#[must_use]
pub fn radial_gain_map(w: usize, h: usize) -> DngGainMapOpcode {
    DngGainMapOpcode {
        top: 0,
        left: 0,
        bottom: h,
        right: w,
        plane: 0,
        planes: 1,
        row_pitch: 1,
        col_pitch: 1,
        points_v: 3,
        points_h: 3,
        map_spacing_v: 0.5,
        map_spacing_h: 0.5,
        map_origin_v: 0.0,
        map_origin_h: 0.0,
        map_planes: 1,
        gains: vec![1.55, 1.25, 1.55, 1.25, 1.0, 1.25, 1.55, 1.25, 1.55],
    }
}

#[must_use]
pub fn sunset_gradient_rgb(x: usize, width: usize) -> [f32; RGB_CHANNELS] {
    let u = (usize_to_f32(x) / usize_to_f32(width.saturating_sub(1).max(1))).clamp(0.0, 1.0);
    std::array::from_fn(|c| WARM_SUNSET[c] * (1.0 - u) + COOL_SKY[c] * u)
}

#[must_use]
pub fn build_sunset_bayer_u16(width: usize, height: usize, cfa: BayerCfa) -> Vec<u16> {
    let mcfa = HlreconMosaicCfa::Bayer(cfa);
    let mut out = vec![0_u16; width * height];
    let (cx, cy) = (width / 2, height / 2);
    for y in 0..height {
        let dy = y.abs_diff(cy);
        for x in 0..width {
            let dx = x.abs_diff(cx);
            let boost = if dx * dx + dy * dy <= WIDE_CIRCLE_RADIUS * WIDE_CIRCLE_RADIUS {
                WIDE_CLIP_BOOST
            } else {
                1.0
            };
            let base = sunset_gradient_rgb(x, width);
            let ch = mosaic_color_idx_at(mcfa, x, y);
            let sensor = (base[ch] * boost / WIDE_WB[ch]).clamp(0.0, 1.0);
            out[y * width + x] = f32_to_u16_clamped(RAW_BLACK_F32 + sensor * RAW_SPAN_F32);
        }
    }
    out
}

#[must_use]
pub fn build_wide_sunset_bayer_u16(cfa: BayerCfa) -> Vec<u16> {
    build_sunset_bayer_u16(WIDE_W, WIDE_H, cfa)
}

#[must_use]
pub fn sample_block_rgb(
    cfa: HlreconMosaicCfa,
    buf: &[f32],
    (w, cx, cy): (usize, usize, usize),
) -> [f32; RGB_CHANNELS] {
    let blk = mosaic_block_size(cfa);
    let x0 = (cx / blk) * blk;
    let y0 = (cy / blk) * blk;
    let (mut sums, mut cnts) = ([0.0_f32; 3], [0.0_f32; 3]);
    for dy in 0..blk {
        for dx in 0..blk {
            let ch = mosaic_color_idx_at(cfa, x0 + dx, y0 + dy);
            sums[ch] += buf[(y0 + dy) * w + (x0 + dx)];
            cnts[ch] += 1.0;
        }
    }
    std::array::from_fn(|k| sums[k] / cnts[k].max(1.0))
}

#[must_use]
pub fn max_abs_diff_f32(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len(), "slice length mismatch");
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f32, f32::max)
}

#[must_use]
pub fn max_abs_diff_rgb(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
    assert_eq!(a.len(), b.len(), "RGB slice length mismatch");
    a.iter()
        .zip(b.iter())
        .flat_map(|(x, y)| (0..RGB_CHANNELS).map(move |c| (x[c] - y[c]).abs()))
        .fold(0.0_f32, f32::max)
}

#[must_use]
pub fn reconstruct_pyramid_cpu_strips(
    cfg: &HlreconPyramidConfig,
    prepared: &[f32],
    packed_gm: Option<&PackedDngGainMap>,
    strips: &[HlreconPyramidStripPlan],
) -> Vec<f32> {
    let w = cfg.width;
    let mut out = vec![0.0_f32; prepared.len()];
    for s in strips {
        let strip_cfg = HlreconPyramidConfig {
            height: s.pad1 - s.pad0,
            ..*cfg
        };
        let strip_out = strip_cfg.reconstruct_pyramid_cpu_with_gain_map(
            &prepared[s.pad0 * w..s.pad1 * w],
            packed_gm,
            s.pad0,
        );
        let keep_start = (s.y0 - s.pad0) * w;
        let keep_len = (s.y1 - s.y0) * w;
        out[s.y0 * w..s.y1 * w].copy_from_slice(&strip_out[keep_start..keep_start + keep_len]);
    }
    out
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "bounded small test dimensions"
)]
#[must_use]
pub fn roi_origin_from_norm(
    (fw, fh): (usize, usize),
    (rw, rh): (usize, usize),
    (nx, ny): (f32, f32),
) -> (usize, usize) {
    (
        ((nx * fw as f32).round() as usize)
            .saturating_sub(rw / 2)
            .min(fw - rw),
        ((ny * fh as f32).round() as usize)
            .saturating_sub(rh / 2)
            .min(fh - rh),
    )
}

pub fn run_filmic_develop_child(cli_bin: &str, raw_path: &Path, out_png: &Path, nprof_dir: &Path) {
    let out = Command::new(cli_bin)
        .env("FILMIC_NPROF_DIR", nprof_dir)
        .args([
            "develop",
            raw_path.to_str().expect("raw"),
            "-o",
            out_png.to_str().expect("png"),
            "--preset",
            "standard",
            "--grain",
            "0.0",
            "--denoise-luma",
            "1.0",
            "--denoise-chroma",
            "1.0",
        ])
        .output()
        .expect("spawn filmic develop");
    assert!(
        out.status.success(),
        "filmic develop child failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[must_use]
pub const fn sample_warp2_plane(
    radial: [f64; 15],
    tangential: [f64; 2],
) -> DngWarpRectilinear2Plane {
    DngWarpRectilinear2Plane {
        radial,
        tangential,
        valid_radius: [0.0, 2.0],
    }
}

#[must_use]
pub fn build_test_profile_tables() -> (
    DngHueSatMap,
    DngHueSatMap,
    DngProfileTables,
    DngCalibrationInput,
) {
    let hsm_dims = DngHueSatMapDims {
        hue_divisions: 12,
        sat_divisions: 5,
        val_divisions: 4,
    };
    let hsm_n = hsm_total_entries(hsm_dims);
    let hsm = DngHueSatMap {
        dims: hsm_dims,
        entries: (0..hsm_n)
            .map(|i| DngHueSatEntry {
                hue_shift_deg: (usize_to_f32(i % 7) - 3.0) * 3.5,
                sat_scale: 0.85 + 0.06 * usize_to_f32(i % 5),
                val_scale: 0.92 + 0.04 * usize_to_f32(i % 4),
            })
            .collect(),
        encoding: DngProfileTableEncoding::Linear,
    };
    let look = DngHueSatMap {
        dims: hsm_dims,
        entries: (0..hsm_n)
            .map(|i| DngHueSatEntry {
                hue_shift_deg: (usize_to_f32(i % 5) - 2.0) * 2.0,
                sat_scale: 0.90 + 0.05 * usize_to_f32(i % 4),
                val_scale: 0.95 + 0.03 * usize_to_f32(i % 3),
            })
            .collect(),
        encoding: DngProfileTableEncoding::Srgb,
    };
    let tables = DngProfileTables {
        hue_sat_map_1: Some(hsm.clone()),
        hue_sat_map_2: None,
        look_table: Some(look.clone()),
        tone_curve: None,
        warnings: Vec::new(),
    };
    let calib_in = DngCalibrationInput {
        color_matrix_1: Some([
            [0.67, -0.12, -0.06],
            [-0.43, 1.22, 0.22],
            [-0.07, 0.16, 0.64],
        ]),
        calib_illum_1: Some(21),
        as_shot_neutral: Some([0.54, 1.0, 0.69]),
        ..DngCalibrationInput::default()
    };
    (hsm, look, tables, calib_in)
}

#[must_use]
pub fn build_test_profile_pixels(n_px: usize) -> Vec<[f32; RGB_CHANNELS]> {
    (0..n_px)
        .map(|i| {
            let t = usize_to_f32(i) / usize_to_f32(n_px);
            match i % 7 {
                0 => [0.0, 0.0, 0.0],
                1 => [0.42, 0.42, 0.42],
                2 => [2.4, 0.9, 0.3],
                3 => [-0.04, 0.25, 0.65],
                _ => [
                    0.05 + 1.3 * t,
                    0.10 + 0.9 * (1.0 - t),
                    0.08 + 1.1 * (t * 7.0).sin().abs(),
                ],
            }
        })
        .collect()
}

#[must_use]
pub fn build_stage3_test_lens_and_matrix() -> (DngStage3LensSpec, Stage3ColorMatrix) {
    let vig = DngFixVignetteRadialOpcode {
        coeffs: [0.30, -0.09, 0.05, 0.0, 0.0],
        optical_center: (0.49, 0.51),
    };
    let rect_3p = DngWarpRectilinearOpcode {
        plane_coeffs: vec![
            [1.0, -0.04, 0.015, 0.0, 0.002, -0.001],
            [1.0, -0.035, 0.012, 0.0, 0.001, -0.001],
            [1.0, -0.03, 0.010, 0.0, 0.0, -0.002],
        ],
        optical_center: (0.51, 0.49),
    };
    let lens_spec = DngStage3LensSpec::from_slices(&[vig], &[rect_3p], &[]);
    let color_matrix = Stage3ColorMatrix {
        cam_to_rec2020_d65: [
            [1.10, -0.06, -0.04],
            [-0.04, 1.08, -0.04],
            [0.02, -0.10, 1.08],
        ],
        baseline_exposure_gain: 1.35,
    };
    (lens_spec, color_matrix)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small test image byte count fits exact f64 mantissa"
)]
#[must_use]
pub fn mean_abs_diff_u8(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let sum: u64 = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| u64::from(x.abs_diff(y)))
        .sum();
    (sum as f64) / (a.len().max(1) as f64)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small test image sample count fits exact f64 mantissa"
)]
#[must_use]
pub fn mean_adjacent_diff_u8(rgb: &[u8], width: usize, height: usize) -> f64 {
    let mut sum = 0_u64;
    let mut count = 0_usize;
    for y in 0..height {
        for x in 0..width.saturating_sub(1) {
            let i0 = (y * width + x) * RGB_CHANNELS;
            let i1 = i0 + RGB_CHANNELS;
            for c in 0..RGB_CHANNELS {
                sum += u64::from(rgb[i0 + c].abs_diff(rgb[i1 + c]));
                count += 1;
            }
        }
    }
    (sum as f64) / (count.max(1) as f64)
}

/// Builds a minimal uncompressed 16-bit LE Adobe DNG 1.4 buffer for `Monochrome` (`Photometric = 1`,
/// `cpp = 1`) or `LinearRaw` (`Photometric = 34892`, `cpp = 3`) `flashraw` bridge tests.
#[must_use]
pub fn build_synth_non_cfa_dng(
    width: u16,
    height: u16,
    cpp: u16,
    photometric: u16,
    bl: u16,
) -> Vec<u8> {
    const ENTRY_COUNT: u16 = 16;
    const IFD_START: u32 = 8;
    let pixel_count = usize::from(width) * usize::from(height) * usize::from(cpp);
    let pixels: Vec<u8> = vec![2048_u16; pixel_count]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    let (make, model, dng_ver) = (b"TestMake\0", b"TestModel\0", [1_u8, 4, 0, 0]);
    let u16s = |v: u16| -> Vec<u8> {
        vec![v; usize::from(cpp)]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect()
    };
    let mut cursor: u32 = IFD_START + 2 + u32::from(ENTRY_COUNT) * 12 + 4;
    let mut payload = Vec::new();
    let mut alloc = |data: &[u8]| -> u32 {
        if !payload.len().is_multiple_of(2) {
            payload.push(0);
            cursor += 1;
        }
        let off = cursor;
        payload.extend_from_slice(data);
        cursor += u32::try_from(data.len()).unwrap();
        off
    };
    let (make_off, model_off) = (alloc(make), alloc(model));
    let (bps_off, bl_off, wl_off) = (alloc(&u16s(16)), alloc(&u16s(bl)), alloc(&u16s(16_383)));
    let strip_off = alloc(&pixels);
    let entry = |tag: u16, ft: u16, cnt: u32, val: [u8; 4]| -> [u8; 12] {
        let mut e = [0_u8; 12];
        e[0..2].copy_from_slice(&tag.to_le_bytes());
        e[2..4].copy_from_slice(&ft.to_le_bytes());
        e[4..8].copy_from_slice(&cnt.to_le_bytes());
        e[8..12].copy_from_slice(&val);
        e
    };
    let s1 = |v: u16| [v.to_le_bytes()[0], v.to_le_bytes()[1], 0, 0];
    let inline_or_off = |v: u16, off: u32| if cpp == 1 { s1(v) } else { off.to_le_bytes() };
    let mut entries = [
        entry(0x00FE, 4, 1, 0_u32.to_le_bytes()),
        entry(0x0100, 3, 1, s1(width)),
        entry(0x0101, 3, 1, s1(height)),
        entry(0x0102, 3, u32::from(cpp), inline_or_off(16, bps_off)),
        entry(0x0103, 3, 1, s1(1)),
        entry(0x0106, 3, 1, s1(photometric)),
        entry(
            0x010F,
            2,
            u32::try_from(make.len()).unwrap(),
            make_off.to_le_bytes(),
        ),
        entry(
            0x0110,
            2,
            u32::try_from(model.len()).unwrap(),
            model_off.to_le_bytes(),
        ),
        entry(0x0111, 4, 1, strip_off.to_le_bytes()),
        entry(0x0112, 3, 1, s1(6)),
        entry(0x0115, 3, 1, s1(cpp)),
        entry(0x0116, 3, 1, s1(height)),
        entry(
            0x0117,
            4,
            1,
            u32::try_from(pixels.len()).unwrap().to_le_bytes(),
        ),
        entry(0xC612, 1, 4, dng_ver),
        entry(0xC61A, 3, u32::from(cpp), inline_or_off(bl, bl_off)),
        entry(0xC61D, 3, u32::from(cpp), inline_or_off(16_383, wl_off)),
    ];
    entries.sort_by_key(|e| u16::from_le_bytes([e[0], e[1]]));
    let mut out = Vec::new();
    out.extend_from_slice(b"II*\0");
    out.extend_from_slice(&IFD_START.to_le_bytes());
    out.extend_from_slice(&ENTRY_COUNT.to_le_bytes());
    for e in entries {
        out.extend_from_slice(&e);
    }
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&payload);
    out
}

/// Builds a synthetic uncompressed 16-bit Bayer or `6×6` X-Trans DNG for `flashraw` bridge tests.
#[must_use]
pub fn build_synth_cfa_dng(width: u32, height: u32, xtrans: bool) -> Vec<u8> {
    use dng_io::{
        DngCompressionMode, DngProfileAndCfaSpec, DngRect, DngSize, PostRawExposureMetadata,
        RawCfaLayout, SensorBlackLevels, SensorDngMetadata, SensorDngOpticalCalibration, Srational,
        Urational, XTransCfaPattern, write_mosaic_dng_with_profile_and_cfa,
    };
    let cm_a = [0.75, -0.19, -0.04, -0.38, 1.12, 0.28, -0.03, 0.12, 0.66].map(Srational::from_f32);
    let cm_d65 =
        [0.67, -0.12, -0.06, -0.43, 1.22, 0.22, -0.07, 0.16, 0.64].map(Srational::from_f32);
    let raw_le: Vec<u8> = vec![2048_u16; (width * height) as usize]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    let meta = SensorDngMetadata {
        make: "TestMake",
        model: if xtrans { "TestXTrans" } else { "TestModel" },
        unique_camera_model: "TestMake TestModel",
        cfa: BayerCfa::Rggb,
        black_levels: if xtrans {
            SensorBlackLevels::Scalar(1024)
        } else {
            SensorBlackLevels::CfaQuad([512.0, 514.0, 513.0, 515.0])
        },
        camera_white_level: Some(16_383),
        default_crop: (!xtrans).then_some(DngRect {
            x: 2,
            y: 2,
            width: width - 4,
            height: height - 4,
        }),
        color_matrix_1: Some(cm_a),
        color_matrix_2: Some(cm_d65),
        calibration_illuminant_1: Some(17),
        calibration_illuminant_2: Some(21),
        as_shot_neutral: Some([0.48, 1.0, 0.67].map(Urational::from_f32)),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };
    let mut dng = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut dng,
        &raw_le,
        DngSize { width, height },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: xtrans.then_some(RawCfaLayout::XTrans(XTransCfaPattern::FUJIFILM_DEFAULT)),
            profile_tables: None,
        },
    )
    .expect("write synthetic CFA DNG");
    dng
}

#[must_use]
pub fn make_stage3_test_scene(src_size: PixelSize) -> Vec<[f32; RGB_CHANNELS]> {
    (0..(src_size.width * src_size.height) as usize)
        .map(|i| {
            let x = i % (src_size.width as usize);
            let y = i / (src_size.width as usize);
            let (u, v) = (
                usize_to_f32(x) / usize_to_f32(src_size.width as usize),
                usize_to_f32(y) / usize_to_f32(src_size.height as usize),
            );
            [
                0.20 + 1.4 * u + 0.25 * (u * 11.0).sin(),
                0.18 + 1.1 * v + 0.20 * (v * 9.0).cos(),
                0.15 + 0.9 * (1.0 - u) + 0.22 * (u * 7.0 + v * 13.0).sin(),
            ]
        })
        .collect()
}

fn assert_trim_bounds_3_preview_and_loupe_parity(
    label: &str,
    dng: &[u8],
    clean_recipe: &filmic_engine::recipe::FilmRecipe,
) {
    use filmic_engine::{
        api::render_dng_full_res_roi_crop_bmp,
        capture::{
            develop::{OutputGeometry, decode_raw_preview_plane, develop_raw_or_fallback},
            image_ops::decode_upright_rgb_from_encoded_bytes,
        },
        presets::FilmStockId,
    };

    let prev = decode_raw_preview_plane(dng, clean_recipe, 36).expect("preview");
    assert_eq!(
        prev.size,
        PixelSize {
            width: 36,
            height: 36,
        },
        "{label} superpixel preview must preserve 1:1 trimmed geometry instead of 36×27 untrimmed"
    );

    let full = develop_raw_or_fallback(
        dng,
        clean_recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("full-res trim_bounds_3 develop");
    assert_eq!((full.graded.width, full.graded.height), (96, 96), "{label}");
    let roi = render_dng_full_res_roi_crop_bmp(
        dng.to_vec(),
        clean_recipe.clone(),
        Some(FilmStockId::Standard),
        0.5,
        0.5,
        48,
        48,
    )
    .expect("1:1 loupe trim_bounds_3 ROI");
    assert_eq!((roi.full_width, roi.full_height), (96, 96), "{label} full");
    assert_eq!((roi.width, roi.height), (48, 48), "{label} roi");
    let roi_rgb = decode_upright_rgb_from_encoded_bytes(&roi.bmp_bytes).expect("BMP");
    let (x0, y0) = roi_origin_from_norm((96, 96), (48, 48), (0.5, 0.5));
    let mut max_lsb = 0_u8;
    for ry in 4..44 {
        for rx in 4..44 {
            let fi = ((y0 + ry) * 96 + (x0 + rx)) * RGB_CHANNELS;
            let ri = (ry * 48 + rx) * RGB_CHANNELS;
            for c in 0..RGB_CHANNELS {
                max_lsb = max_lsb.max(full.graded.pixels[fi + c].abs_diff(roi_rgb.pixels[ri + c]));
            }
        }
    }
    assert!(
        max_lsb <= 3,
        "{label} 1:1 loupe trim_bounds_3 ROI diverged from full-res by {max_lsb} LSB"
    );
}

/// Verifies all 5 downstream `trim_bounds_3` production paths (fused GPU `Omit`, sub-frame cropped
/// Bayer with `LensCorrectionMode::Off`, Bayer & X-Trans superpixel `decode_raw_preview_plane`,
/// and Bayer & X-Trans `render_dng_full_res_roi_crop_bmp` loupe geometry & pixel parity).
pub fn verify_stage3_trim_bounds_downstream_paths() {
    use dng_io::DngTrimBoundsOpcode;
    use filmic_engine::{
        capture::{
            develop::{OutputGeometry, UngradedPreviewPolicy, develop_mosaic_with_ungraded_policy},
            finishing::{
                AspectFrame, CaptureFinishing, FramingSpec, OutputResolution, plan_finishing,
            },
            transform::TiffOrientation,
        },
        pipeline::negative::decode_dng_mosaic,
        presets::FilmStockId,
        recipe::{FilmRecipe, LensCorrectionMode},
    };

    // 144×108 (4:3) sensor trimmed by Stage-3 TrimBounds to 96×96 (1:1 square).
    let trim = DngTrimBoundsOpcode {
        top: 6,
        left: 24,
        bottom: 102,
        right: 120,
    };
    let bayer_dng = build_dng_with_stage3_trim_sized((144, 108), trim, false);
    let xtrans_dng = build_dng_with_stage3_trim_sized((144, 108), trim, true);
    let clean_recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        capture_sharpening: 0.0,
        chromatic_aberration_amount: 0.0,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };

    let mosaic = decode_dng_mosaic(&bayer_dng).expect("decode Bayer trim_bounds_3");
    let sl = mosaic.scene_linear.as_ref().expect("scene_linear payload");
    assert!(
        sl.has_post_demosaic_opcodes(),
        "trim_bounds_3-only DNG must set has_post_demosaic_opcodes() so fused GPU cannot bypass trim"
    );
    let omit_dev = develop_mosaic_with_ungraded_policy(
        &mosaic,
        &clean_recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
        UngradedPreviewPolicy::Omit,
    )
    .expect("Bayer trim_bounds_3 UngradedPreviewPolicy::Omit");
    assert_eq!((omit_dev.graded.width, omit_dev.graded.height), (96, 96));

    let off_recipe = FilmRecipe {
        lens_correction: LensCorrectionMode::Off,
        ..clean_recipe.clone()
    };
    let finishing = CaptureFinishing {
        framing: FramingSpec {
            aspect: AspectFrame::Ratio4x3,
            crop_factor: 1.2,
        },
        orientation: TiffOrientation::TopLeft,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    };
    let plan = plan_finishing(mosaic.size, finishing).expect("plan sub-frame crop");
    assert!(
        plan.sensor_crop.width > 96 && plan.sensor_crop.width < 144,
        "expected sub-frame crop wider than 96px trim, got {:?}",
        plan.sensor_crop
    );
    let cropped_off = develop_mosaic_with_ungraded_policy(
        &mosaic,
        &off_recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Finished(plan),
        UngradedPreviewPolicy::Omit,
    )
    .expect("cropped Bayer trim_bounds_3 with LensCorrectionMode::Off");
    assert_eq!(
        (cropped_off.graded.width, cropped_off.graded.height),
        (96, plan.sensor_crop.height),
        "sub-frame crop with LensCorrectionMode::Off must intersect with trim_bounds_3"
    );
    let expected_cropped = PixelSize {
        width: 96,
        height: plan.sensor_crop.height,
    };
    assert_trim_bounds_3_framed_profiled_and_delivery(
        &bayer_dng,
        trim,
        cropped_off,
        (&plan, finishing, expected_cropped),
        &clean_recipe,
    );

    assert_trim_bounds_3_preview_and_loupe_parity("Bayer", &bayer_dng, &clean_recipe);
    assert_trim_bounds_3_preview_and_loupe_parity("X-Trans", &xtrans_dng, &clean_recipe);
}

fn assert_trim_bounds_3_framed_profiled_and_delivery(
    bayer_dng: &[u8],
    trim: dng_io::DngTrimBoundsOpcode,
    cropped_off: filmic_engine::capture::develop::DevelopedImage,
    (plan, finishing, expected_cropped): (
        &filmic_engine::capture::finishing::FinishingPlan,
        filmic_engine::capture::finishing::CaptureFinishing,
        PixelSize,
    ),
    clean_recipe: &filmic_engine::recipe::FilmRecipe,
) {
    use filmic_engine::{
        capture::{
            develop::{develop_raw_with_framing, finish_developed},
            error::CaptureErrorKind,
        },
        pipeline::RgbBuffer,
        presets::FilmStockId,
    };

    let fin = finish_developed(cropped_off, plan).expect("finish_developed on trimmed Bayer crop");
    assert_eq!(
        (fin.output.width, fin.output.height),
        (expected_cropped.width, expected_cropped.height)
    );
    assert_eq!(
        (fin.preview.width, fin.preview.height),
        (expected_cropped.width, expected_cropped.height)
    );
    let bogus = filmic_engine::capture::develop::DevelopedImage::from_full(
        RgbBuffer {
            width: 144,
            height: 108,
            pixels: vec![0_u8; 144 * 108 * RGB_CHANNELS],
        },
        RgbBuffer {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        },
        "test".to_string(),
    );
    assert_eq!(
        finish_developed(bogus, plan)
            .expect_err("oversized uncropped buffer must still fail")
            .kind,
        CaptureErrorKind::DimensionMismatch
    );

    let prof_trim_dng = build_profiled_stage3_bayer_dng_with_trim((144, 108), true, Some(trim));
    let prof_framed = develop_raw_with_framing(
        &prof_trim_dng,
        clean_recipe,
        Some(FilmStockId::Standard),
        finishing.framing,
    )
    .expect("framed profiled Bayer DNG with ProfileHueSatMap + trim_bounds_3");
    assert_eq!(
        (prof_framed.graded.width, prof_framed.graded.height),
        (expected_cropped.width, expected_cropped.height)
    );
    let prof_fin = finish_developed(prof_framed, plan).expect("finish_developed profiled trim");
    assert_eq!(
        (prof_fin.output.width, prof_fin.output.height),
        (expected_cropped.width, expected_cropped.height)
    );

    assert_trim_bounds_3_capture_file_delivery(
        bayer_dng,
        finishing,
        expected_cropped,
        clean_recipe,
    );
}

fn assert_trim_bounds_3_capture_file_delivery(
    bayer_dng: &[u8],
    finishing: filmic_engine::capture::finishing::CaptureFinishing,
    expected_cropped: PixelSize,
    clean_recipe: &filmic_engine::recipe::FilmRecipe,
) {
    use filmic_engine::{
        api::capture::develop_capture_file,
        capture::{
            finishing::{AspectFrame, CaptureFinishing, FramingSpec},
            image_ops::decode_upright_rgb_from_encoded_bytes,
        },
        presets::FilmStockId,
    };

    let tmp = tempfile::tempdir().expect("tempdir");
    let dng_path = tmp.path().join("trim3.dng");
    let jpg_framed = tmp.path().join("trim3_framed.jpg");
    let jpg_native = tmp.path().join("trim3_native.jpg");
    std::fs::write(&dng_path, bayer_dng).expect("write trim3.dng");
    let cap_framed = develop_capture_file(
        dng_path.to_str().expect("dng").to_string(),
        jpg_framed.to_str().expect("jpg").to_string(),
        clean_recipe.clone(),
        Some(FilmStockId::Standard),
        finishing,
        92,
    )
    .expect("develop_capture_file framed on trim_bounds_3 DNG");
    assert_eq!(cap_framed.plan.output_size, expected_cropped);
    assert_eq!(
        (cap_framed.manifest.width, cap_framed.manifest.height),
        (expected_cropped.width, expected_cropped.height)
    );
    let dec_jpg =
        decode_upright_rgb_from_encoded_bytes(&std::fs::read(&jpg_framed).expect("read jpg"))
            .expect("decode delivered jpg");
    assert_eq!(
        (dec_jpg.width, dec_jpg.height),
        (expected_cropped.width, expected_cropped.height)
    );
    let cap_native = develop_capture_file(
        dng_path.to_str().expect("dng").to_string(),
        jpg_native.to_str().expect("jpg").to_string(),
        clean_recipe.clone(),
        Some(FilmStockId::Standard),
        CaptureFinishing {
            framing: FramingSpec {
                aspect: AspectFrame::Native,
                crop_factor: 1.0,
            },
            ..finishing
        },
        92,
    )
    .expect("develop_capture_file native on trim_bounds_3 DNG");
    assert_eq!(
        cap_native.plan.output_size,
        PixelSize {
            width: 96,
            height: 96
        }
    );
}
