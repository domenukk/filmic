//! Shared deterministic fixtures, image quality metrics, and GPU pipeline helpers for Track S79.3
//! integration tests.

use dng_io::{
    BayerCfa, CfaColor, DngCompressionMode, DngProfileAndCfaSpec, DngSize, ILLUMINANT_D65,
    ILLUMINANT_STD_A, PostRawExposureMetadata, RawCfaLayout, SensorBlackLevels, SensorDngMetadata,
    SensorDngOpticalCalibration, Srational, Urational, XTransCfaPattern,
    write_mosaic_dng_with_profile_and_cfa,
};
use filmic_engine::{
    api::render_dng_full_res_roi_crop_bmp,
    capture::image_ops::decode_upright_rgb_from_encoded_bytes,
    constants::RGB_CHANNELS,
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::{
        grading::shared_compute_device,
        raw::{RawWhiteBalance, develop_raw_to_rgb},
    },
    presets::FilmStockId,
    recipe::FilmRecipe,
};
use raw_develop::RawDevelopGpuExtPipeline;

pub const TEST_W: u32 = 96;
pub const TEST_H: u32 = 72;
pub const ODD_W: u32 = 37;
pub const ODD_H: u32 = 29;
pub const SMALL_W: u32 = 48;
pub const SMALL_H: u32 = 36;
pub const WIDE_W: u32 = 132;
pub const WIDE_H: u32 = 78;
pub const WIDE_ODD_W: u32 = 133;
pub const WIDE_ODD_H: u32 = 79;
pub const WIDE_ODD_XT_W: u32 = 135;
pub const WIDE_ODD_XT_H: u32 = 81;

pub const PARITY_MOSAIC_LIMIT: f32 = 5.0e-4;
pub const PARITY_DEFRINGE_LIMIT: f32 = 5.0e-4;
pub const PARITY_XTRANS_CA_LIMIT: f32 = 5.0e-4;
pub const PARITY_NEURAL_LIMIT: f32 = 1.0e-3;
pub const PARITY_BURST_LIMIT: f32 = 1.0e-3;
pub const PARITY_FLOW_LIMIT: f32 = 0.05;
pub const MAX_FLOW_MAE_PX: f32 = 0.25;
pub const MAX_FNNET_BYTES: usize = 32_768;

pub const HIGH_ISO_NOISE_A: f32 = 2.5e-3;
pub const HIGH_ISO_NOISE_B: f32 = 9.0e-4;
pub const MOSAIC_STRENGTH: f32 = 1.25;
pub const MIN_SNR_VAR_REDUCTION: f64 = 2.0;
pub const MIN_EDGE_PRESERVE_FRAC: f32 = 0.80;

pub const CA_SYNTH_RED_C1: f32 = 0.024;
pub const CA_SYNTH_BLUE_C1: f32 = -0.022;
pub const XTRANS_AUTO_CA_TILED_BUDGET_BYTES: u64 = 64 * 1024;
pub const XTRANS_AUTO_CA_RGBA_BINDING_SCALE: u64 = 4;
pub const XTRANS_DNG_TEST_W: u32 = 144;
pub const XTRANS_DNG_TEST_H: u32 = 108;
pub const XTRANS_DNG_BLACK_LEVEL: u16 = 64;
pub const XTRANS_DNG_WHITE_LEVEL: u32 = 4_095;
const XTRANS_DNG_BLACK_F32: f32 = 64.0;
const XTRANS_DNG_WHITE_F32: f32 = 4_095.0;
const XTRANS_DNG_SPAN_F32: f32 = XTRANS_DNG_WHITE_F32 - XTRANS_DNG_BLACK_F32;
const IDENTITY_MAT3: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
const D50_FORWARD_SRGB_MAT3: [f32; 9] = [
    0.436_074_7,
    0.385_064_9,
    0.143_080_4,
    0.222_504_5,
    0.716_878_6,
    0.060_616_9,
    0.013_932_2,
    0.097_104_5,
    0.714_173_3,
];
const NEUTRAL_AS_SHOT: [Urational; 3] = [Urational(10_000, 10_000); 3];
pub const DEFRINGE_AMOUNT: f32 = 0.90;
pub const DEFRINGE_EDGE_THRESH: f32 = 0.08;
pub const DEFRINGE_HALO_WIDTH: usize = 6;
pub const MAX_HALO_RESIDUAL_RATIO: f64 = 0.55;

pub const BURST_SHIFT_DX: f32 = 1.4;
pub const BURST_SHIFT_DY: f32 = -1.2;
pub const BURST_NOISE_SIGMA: f32 = 0.032;
pub const BURST_WB: [f32; 3] = [1.5, 1.0, 1.35];

pub const RNG_SEED_A: u64 = 0x9E37_79B9_7F4A_7C15;
pub const RNG_SEED_B: u64 = 0xD1B5_4A32_D192_ED03;

pub fn open_pipelines() -> (FilmicComputePipeline, RawDevelopGpuExtPipeline) {
    let (device, _backend) =
        shared_compute_device().expect("Vulkan or WGPU compute device must be available");
    let filmic = FilmicComputePipeline::new(std::sync::Arc::clone(&device))
        .expect("compile FilmicComputePipeline");
    let ext = RawDevelopGpuExtPipeline::new(device).expect("compile RawDevelopGpuExtPipeline");
    (filmic, ext)
}

pub fn u16_f32(v: usize) -> f32 {
    f32::from(u16::try_from(v).unwrap_or(u16::MAX))
}

pub struct DetRng(u64);

impl DetRng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn next_unit_f32(&mut self) -> f32 {
        let bits = u16::try_from(self.next_u64() >> 48).unwrap_or(0);
        f32::from(bits) * (1.0 / 65_536.0)
    }

    pub fn next_normal(&mut self) -> f32 {
        let u1 = self.next_unit_f32().max(1.0e-6);
        let u2 = self.next_unit_f32();
        (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
    }
}

pub fn cfa_color_at(layout: RawCfaLayout, x: usize, y: usize) -> usize {
    let col = match layout {
        RawCfaLayout::Bayer(b) => b.cell()[((y & 1) << 1) | (x & 1)],
        RawCfaLayout::XTrans(xt) => {
            xt.color_at(u32::try_from(y).unwrap_or(0), u32::try_from(x).unwrap_or(0))
        }
    };
    match col {
        CfaColor::Red => 0,
        CfaColor::Green => 1,
        CfaColor::Blue => 2,
    }
}

pub fn sample_cfa_from_rgb(rgb: &[[f32; 3]], w: usize, h: usize, layout: RawCfaLayout) -> Vec<f32> {
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            out.push(rgb[y * w + x][cfa_color_at(layout, x, y)]);
        }
    }
    out
}

pub fn build_textured_scene_rgb(width: usize, height: usize) -> Vec<[f32; 3]> {
    let mut out = Vec::with_capacity(width * height);
    let wf = u16_f32(width.max(1));
    let hf = u16_f32(height.max(1));
    for y in 0..height {
        let yf = u16_f32(y) / hf;
        for x in 0..width {
            let xf = u16_f32(x) / wf;
            let step = if x >= width / 2 { 0.56_f32 } else { 0.22_f32 };
            let wave = if y >= height / 2 {
                0.14 * ((xf * 18.0 + yf * 9.0).sin())
            } else {
                0.0
            };
            let base = (step + wave).clamp(0.06, 0.88);
            let red = (base * 1.08 + 0.06 * xf).clamp(0.04, 0.92);
            let green = base.clamp(0.04, 0.92);
            let blue = (base * 0.92 + 0.08 * (1.0 - yf)).clamp(0.04, 0.92);
            out.push([red, green, blue]);
        }
    }
    out
}

pub fn add_poisson_gaussian_noise(
    clean: &[f32],
    noise_a: f32,
    noise_b: f32,
    seed: u64,
) -> Vec<f32> {
    let mut rng = DetRng::new(seed);
    clean
        .iter()
        .map(|&v| {
            let sigma = (noise_a * v.max(0.0) + noise_b).max(1.0e-9).sqrt();
            (v + sigma * rng.next_normal()).clamp(0.0, 1.5)
        })
        .collect()
}

pub fn naive_bilinear_demosaic(
    cfa: &[f32],
    w: usize,
    h: usize,
    layout: RawCfaLayout,
) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0_f32; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let (mut sums, mut cnts) = ([0.0_f32; 3], [0.0_f32; 3]);
            for dy in -1_isize..=1 {
                let ny = y.saturating_add_signed(dy).min(h - 1);
                for dx in -1_isize..=1 {
                    let nx = x.saturating_add_signed(dx).min(w - 1);
                    let ch = cfa_color_at(layout, nx, ny);
                    sums[ch] += cfa[ny * w + nx];
                    cnts[ch] += 1.0;
                }
            }
            out[y * w + x] = std::array::from_fn(|c| sums[c] / cnts[c].max(1.0));
        }
    }
    out
}

pub fn interior_psnr_and_ssim(
    gt: &[[f32; 3]],
    est: &[[f32; 3]],
    width: usize,
    height: usize,
    margin: usize,
) -> (f64, f64) {
    const C1: f64 = 0.01 * 0.01;
    const C2: f64 = 0.03 * 0.03;
    let (mut mse, mut sum_ref, mut sum_est) = (0.0_f64, 0.0_f64, 0.0_f64);
    let (mut sq_ref, mut sq_est, mut prod_cross) = (0.0_f64, 0.0_f64, 0.0_f64);
    let mut sample_count = 0_u32;
    for row in margin..(height - margin) {
        for col in margin..(width - margin) {
            let px_ref = gt[row * width + col];
            let px_est = est[row * width + col];
            for ch in 0..3 {
                let v_ref = f64::from(px_ref[ch]);
                let v_est = f64::from(px_est[ch]);
                let diff = v_ref - v_est;
                mse += diff * diff;
                sum_ref += v_ref;
                sum_est += v_est;
                sq_ref += v_ref * v_ref;
                sq_est += v_est * v_est;
                prod_cross += v_ref * v_est;
                sample_count = sample_count.saturating_add(1);
            }
        }
    }
    let nf = f64::from(sample_count.max(1));
    let psnr = 10.0 * (1.0 / (mse / nf).max(1.0e-12)).log10();
    let mu_ref = sum_ref / nf;
    let mu_est = sum_est / nf;
    let var_ref = (sq_ref / nf - mu_ref * mu_ref).max(0.0);
    let var_est = (sq_est / nf - mu_est * mu_est).max(0.0);
    let cov = prod_cross / nf - mu_ref * mu_est;
    let ssim = ((2.0 * mu_ref * mu_est + C1) * (2.0 * cov + C2))
        / ((mu_ref * mu_ref + mu_est * mu_est + C1) * (var_ref + var_est + C2));
    (psnr, ssim)
}

pub fn max_slice_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f32, f32::max)
}

pub fn max_rgb_diff(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .flatten()
        .zip(b.iter().flatten())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f32, f32::max)
}

pub fn crop_plane<T: Copy>(
    src: &[T],
    src_w: usize,
    (ox, oy): (usize, usize),
    (cw, ch): (usize, usize),
) -> Vec<T> {
    let mut out = Vec::with_capacity(cw * ch);
    for y in oy..(oy + ch) {
        out.extend_from_slice(&src[y * src_w + ox..y * src_w + ox + cw]);
    }
    out
}

pub fn max_subcrop_rgb_diff(
    sub: &[[f32; 3]],
    full: &[[f32; 3]],
    full_w: usize,
    (ox, oy): (usize, usize),
    (cw, ch, margin): (usize, usize, usize),
) -> f32 {
    let mut peak = 0.0_f32;
    for dy in margin..(ch - margin) {
        for dx in margin..(cw - margin) {
            for c in 0..3 {
                peak = peak
                    .max((sub[dy * cw + dx][c] - full[(oy + dy) * full_w + (ox + dx)][c]).abs());
            }
        }
    }
    peak
}

pub fn render_shifted_burst_cfa(
    (wu, hu): (usize, usize),
    layout: RawCfaLayout,
    (dx, dy): (f32, f32),
) -> Vec<f32> {
    let mut out = Vec::with_capacity(wu * hu);
    for y in 0..hu {
        for x in 0..wu {
            let u = (u16_f32(x) + dx) / u16_f32(wu);
            let v = (u16_f32(y) + dy) / u16_f32(hu);
            let checker = ((u * 8.0).sin() * (v * 6.0).cos()) * 0.18;
            let blob = (-((u - 0.5).powi(2) + (v - 0.5).powi(2)) * 22.0).exp() * 0.35;
            let base = (0.36 + checker + blob).clamp(0.05, 0.85);
            let rgb = [base * 1.12, base, base * 0.90];
            out.push(rgb[cfa_color_at(layout, x, y)]);
        }
    }
    out
}

pub fn build_synthetic_xtrans_ca_pair(
    w: usize,
    h: usize,
    xt: XTransCfaPattern,
) -> (Vec<f32>, Vec<f32>) {
    let (cx, cy) = (0.5 * u16_f32(w) - 0.5, 0.5 * u16_f32(h) - 0.5);
    let inv_rm2 = 1.0 / (cx * cx + cy * cy);
    let eval_ring = |x: f32, y: f32| -> f32 { 0.45 + 0.30 * ((x - cx).hypot(y - cy) * 0.42).sin() };
    let mut xt_ca = vec![0.0_f32; w * h];
    let mut xt_clean = vec![0.0_f32; w * h];
    for y in 0..h {
        let yu = u32::try_from(y).unwrap();
        let yf = u16_f32(y);
        for x in 0..w {
            let xu = u32::try_from(x).unwrap();
            let xf = u16_f32(x);
            let (dx, dy) = (xf - cx, yf - cy);
            let r2 = (dx * dx + dy * dy) * inv_rm2;
            xt_clean[y * w + x] = eval_ring(xf, yf);
            let scale = match xt.color_at(yu, xu) {
                CfaColor::Red => 1.0 - CA_SYNTH_RED_C1 * r2,
                CfaColor::Blue => 1.0 - CA_SYNTH_BLUE_C1 * r2,
                CfaColor::Green => 1.0,
            };
            xt_ca[y * w + x] = eval_ring(cx + dx * scale, cy + dy * scale);
        }
    }
    (xt_ca, xt_clean)
}

pub fn write_synthetic_xtrans_ca_dng(
    cfa_f32: &[f32],
    width: u32,
    height: u32,
    xt: XTransCfaPattern,
) -> Vec<u8> {
    let mut raw_le = Vec::with_capacity(cfa_f32.len() * 2);
    for &sample in cfa_f32 {
        let clamped = (XTRANS_DNG_BLACK_F32 + sample.clamp(0.0, 1.0) * XTRANS_DNG_SPAN_F32)
            .clamp(0.0, XTRANS_DNG_WHITE_F32);
        let code_i32 = wide::f32x8::splat(clamped).fast_round_int().to_array()[0];
        let code = u16::try_from(code_i32).unwrap_or(0);
        raw_le.extend_from_slice(&code.to_le_bytes());
    }
    let fm = D50_FORWARD_SRGB_MAT3.map(Srational::from_f32);
    let cm = IDENTITY_MAT3.map(Srational::from_f32);
    let meta = SensorDngMetadata {
        make: "FUJIFILM",
        model: "Reference-S79-3",
        unique_camera_model: "FUJIFILM Reference-S79-3",
        cfa: BayerCfa::Rggb,
        black_levels: SensorBlackLevels::Scalar(XTRANS_DNG_BLACK_LEVEL),
        camera_white_level: Some(XTRANS_DNG_WHITE_LEVEL),
        color_matrix_1: Some(cm),
        color_matrix_2: Some(cm),
        forward_matrix_1: Some(fm),
        forward_matrix_2: Some(fm),
        calibration_illuminant_1: Some(u16::try_from(ILLUMINANT_STD_A).unwrap()),
        calibration_illuminant_2: Some(u16::try_from(ILLUMINANT_D65).unwrap()),
        as_shot_neutral: Some(NEUTRAL_AS_SHOT),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let mut dng_bytes = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut dng_bytes,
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
    .expect("write synthetic X-Trans CA DNG");
    dng_bytes
}

pub fn srgb_interior_chroma_fringe(
    pixels: &[u8],
    width: usize,
    height: usize,
    margin: usize,
) -> f64 {
    let mut sum = 0.0_f64;
    for row in margin..(height - margin) {
        for col in margin..(width - margin) {
            let off = (row * width + col) * RGB_CHANNELS;
            let red = i32::from(pixels[off]);
            let green = i32::from(pixels[off + 1]);
            let blue = i32::from(pixels[off + 2]);
            sum += f64::from((red - green).abs() + (blue - green).abs());
        }
    }
    sum
}

pub fn max_u8_slice_diff(lhs: &[u8], rhs: &[u8]) -> u8 {
    assert_eq!(lhs.len(), rhs.len());
    lhs.iter()
        .zip(rhs.iter())
        .map(|(&left, &right)| left.abs_diff(right))
        .max()
        .unwrap_or(0)
}

pub fn assert_xtrans_loupe_and_raw_to_rgb_no_double_ca(
    dng: &[u8],
    recipe_off: &FilmRecipe,
    recipe_slider: &FilmRecipe,
    recipe_auto: &FilmRecipe,
) {
    let loupe_off = render_dng_full_res_roi_crop_bmp(
        dng.to_vec(),
        recipe_off.clone(),
        Some(FilmStockId::Standard),
        0.5,
        0.5,
        XTRANS_DNG_TEST_W,
        XTRANS_DNG_TEST_H,
    )
    .expect("loupe X-Trans CA off");
    let loupe_slider = render_dng_full_res_roi_crop_bmp(
        dng.to_vec(),
        recipe_slider.clone(),
        Some(FilmStockId::Standard),
        0.5,
        0.5,
        XTRANS_DNG_TEST_W,
        XTRANS_DNG_TEST_H,
    )
    .expect("loupe X-Trans CA=0.20");
    let loupe_auto = render_dng_full_res_roi_crop_bmp(
        dng.to_vec(),
        recipe_auto.clone(),
        Some(FilmStockId::Standard),
        0.5,
        0.5,
        XTRANS_DNG_TEST_W,
        XTRANS_DNG_TEST_H,
    )
    .expect("loupe X-Trans LensCorrectionMode::Auto");
    let rgb_off = decode_upright_rgb_from_encoded_bytes(&loupe_off.bmp_bytes).expect("bmp");
    let rgb_slider = decode_upright_rgb_from_encoded_bytes(&loupe_slider.bmp_bytes).expect("bmp");
    let rgb_auto = decode_upright_rgb_from_encoded_bytes(&loupe_auto.bmp_bytes).expect("bmp");
    let (width, height) = (XTRANS_DNG_TEST_W as usize, XTRANS_DNG_TEST_H as usize);
    let loupe_fringe_off = srgb_interior_chroma_fringe(&rgb_off.pixels, width, height, 16);
    let loupe_fringe_slider = srgb_interior_chroma_fringe(&rgb_slider.pixels, width, height, 16);
    assert!(
        loupe_fringe_slider < loupe_fringe_off * 0.60,
        "loupe X-Trans CA=0.20 must reduce fringe ({loupe_fringe_slider:.1} vs {loupe_fringe_off:.1})"
    );
    let loupe_double_diff = max_u8_slice_diff(&rgb_slider.pixels, &rgb_auto.pixels);
    assert_eq!(
        loupe_double_diff, 0,
        "loupe X-Trans CA=0.20 must not double-apply post-grade CA (max sRGB diff {loupe_double_diff})"
    );

    let raw_off = develop_raw_to_rgb(
        dng,
        XTRANS_DNG_TEST_W,
        XTRANS_DNG_TEST_H,
        BayerCfa::Rggb,
        RawWhiteBalance::IDENTITY,
        recipe_off,
    )
    .expect("develop_raw_to_rgb X-Trans CA off");
    let raw_slider = develop_raw_to_rgb(
        dng,
        XTRANS_DNG_TEST_W,
        XTRANS_DNG_TEST_H,
        BayerCfa::Rggb,
        RawWhiteBalance::IDENTITY,
        recipe_slider,
    )
    .expect("develop_raw_to_rgb X-Trans CA=0.20");
    let raw_auto = develop_raw_to_rgb(
        dng,
        XTRANS_DNG_TEST_W,
        XTRANS_DNG_TEST_H,
        BayerCfa::Rggb,
        RawWhiteBalance::IDENTITY,
        recipe_auto,
    )
    .expect("develop_raw_to_rgb X-Trans LensCorrectionMode::Auto");
    let raw_fringe_off = srgb_interior_chroma_fringe(&raw_off.pixels, width, height, 16);
    let raw_fringe_slider = srgb_interior_chroma_fringe(&raw_slider.pixels, width, height, 16);
    assert!(
        raw_fringe_slider < raw_fringe_off * 0.60,
        "develop_raw_to_rgb X-Trans CA=0.20 must reduce fringe ({raw_fringe_slider:.1} vs {raw_fringe_off:.1})"
    );
    let raw_double_diff = max_u8_slice_diff(&raw_slider.pixels, &raw_auto.pixels);
    assert_eq!(
        raw_double_diff, 0,
        "develop_raw_to_rgb X-Trans CA=0.20 must not double-apply post-grade CA (max sRGB diff {raw_double_diff})"
    );
}
