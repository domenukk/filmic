//! Shared constants, colorimetry helpers, and test submodules for Track S74.1.

pub mod compact_ccd;
pub mod vignette_skin_and_iso;

use std::sync::Arc;

use filmic_engine::{
    constants::{
        RGB_CHANNELS, SRGB_GAMMA_OFFSET, SRGB_GAMMA_SCALE, SRGB_INV_GAMMA, SRGB_LINEAR_CUT,
        SRGB_LINEAR_SLOPE, U8_MAX_F32,
    },
    cpu_reference::oklch_science::srgb_to_oklab_cpu,
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::{dng_opcode::CIE_D65_WHITE_XYZ, grading::shared_compute_device},
    presets::{FilmStockId, preset_for_stock},
    recipe::FilmRecipe,
};

pub const PATCH_W: u32 = 32;
pub const PATCH_H: u32 = 32;
pub const PATCH_BORDER: usize = 6;
pub const VIG_W: u32 = 96;
pub const VIG_H: u32 = 64;
pub const VIG_CORNER_INSET: usize = 2;
pub const VIG_PATCH_SIDE: usize = 4;
pub const SWEEP_W: u32 = 128;
pub const SWEEP_H: u32 = 16;
pub const NOISE_W: u32 = 64;
pub const NOISE_H: u32 = 48;
pub const NOISE_BORDER: usize = 6;

pub const FULL_TURN_DEG: f32 = 360.0;
pub const HALF_TURN_DEG: f32 = 180.0;
pub const MAX_PARITY_LSB: u8 = 1;
pub const MAX_SCENE_PARITY_LSB: u8 = 2;

pub const WHITE_CARD_SRGB: [u8; 3] = [243, 243, 242];
pub const HIGHLIGHT_NEUTRAL_SRGB: [u8; 3] = [224, 224, 224];
pub const LIGHT_GREY_SRGB: [u8; 3] = [200, 200, 200];
pub const NEAR_BLACK_HAIR_SRGB: [u8; 3] = [14, 14, 14];
pub const PURE_BLACK_SRGB: [u8; 3] = [0, 0, 0];
pub const BLACK_TRAP_SRGB: [u8; 3] = [6, 6, 6];
pub const MID_SHADOW_SRGB: [u8; 3] = [76, 76, 76];
pub const DEEP_BLACK_LINEAR: [f32; 3] = [0.000_5, 0.000_5, 0.000_5];
pub const MID_SHADOW_LINEAR: [f32; 3] = [0.065, 0.065, 0.065];
pub const WARM_ORANGE_SRGB: [u8; 3] = [172, 104, 42];
pub const COOL_SKY_SRGB: [u8; 3] = [98, 122, 157];

pub const TEST_GRAIN_TIME_SEC: f32 = 1.75;

const LINEAR_SRGB_TO_XYZ_D65: [[f32; 3]; 3] = [
    [0.412_456_4, 0.357_576_1, 0.180_437_5],
    [0.212_672_9, 0.715_152_2, 0.072_175],
    [0.019_333_9, 0.119_192, 0.950_304_1],
];
const LAB_EPSILON: f32 = 216.0 / 24_389.0;
const LAB_KAPPA: f32 = 24_389.0 / 27.0;
const LAB_L_SCALE: f32 = 116.0;
const LAB_L_OFFSET: f32 = 16.0;
const LAB_A_SCALE: f32 = 500.0;
const LAB_B_SCALE: f32 = 200.0;
const LAB_CUBE_ROOT: f32 = 1.0 / 3.0;

pub fn srgb_decode(encoded: f32) -> f32 {
    if encoded <= SRGB_LINEAR_CUT * SRGB_LINEAR_SLOPE {
        encoded / SRGB_LINEAR_SLOPE
    } else {
        ((encoded + SRGB_GAMMA_OFFSET) / SRGB_GAMMA_SCALE).powf(1.0 / SRGB_INV_GAMMA)
    }
}

pub fn srgb_to_cielab(srgb01: [f32; 3]) -> [f32; 3] {
    let lin = srgb01.map(srgb_decode);
    let xyz: [f32; 3] = std::array::from_fn(|row| {
        LINEAR_SRGB_TO_XYZ_D65[row]
            .iter()
            .zip(lin)
            .map(|(m, c)| m * c)
            .sum::<f32>()
    });
    let f = |t: f32| {
        if t > LAB_EPSILON {
            t.powf(LAB_CUBE_ROOT)
        } else {
            (LAB_KAPPA * t + LAB_L_OFFSET) / LAB_L_SCALE
        }
    };
    let [fx, fy, fz] = std::array::from_fn(|i| f(xyz[i] / CIE_D65_WHITE_XYZ[i]));
    [
        LAB_L_SCALE * fy - LAB_L_OFFSET,
        LAB_A_SCALE * (fx - fy),
        LAB_B_SCALE * (fy - fz),
    ]
}

pub fn cielab_chroma(lab: [f32; 3]) -> f32 {
    lab[1].hypot(lab[2])
}

pub fn delta_e76(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub fn oklab_hue_deg(srgb01: [f32; 3]) -> f32 {
    let lab = srgb_to_oklab_cpu(srgb01);
    let mut deg = lab[2].atan2(lab[1]).to_degrees();
    if deg < 0.0 {
        deg += FULL_TURN_DEG;
    }
    deg
}

pub fn hsv_hue_deg(rgb: [f32; 3]) -> f32 {
    const SIXTY_DEG: f32 = 60.0;
    let max_c = rgb[0].max(rgb[1]).max(rgb[2]);
    let min_c = rgb[0].min(rgb[1]).min(rgb[2]);
    let span = max_c - min_c;
    if span <= 1.0e-6 {
        return 0.0;
    }
    let raw = if (max_c - rgb[0]).abs() <= f32::EPSILON {
        ((rgb[1] - rgb[2]) / span).rem_euclid(6.0)
    } else if (max_c - rgb[1]).abs() <= f32::EPSILON {
        (rgb[2] - rgb[0]) / span + 2.0
    } else {
        (rgb[0] - rgb[1]) / span + 4.0
    };
    (raw * SIXTY_DEG).rem_euclid(FULL_TURN_DEG)
}

pub fn abs_hue_delta_deg(h0: f32, h1: f32) -> f32 {
    ((h1 - h0 + HALF_TURN_DEG).rem_euclid(FULL_TURN_DEG) - HALF_TURN_DEG).abs()
}

pub fn build_solid_rgb8(w: u32, h: u32, color: [u8; 3]) -> Vec<u8> {
    let px_count = (w as usize) * (h as usize);
    let mut out = Vec::with_capacity(px_count * RGB_CHANNELS);
    for _ in 0..px_count {
        out.extend_from_slice(&color);
    }
    out
}

pub fn pixel_rgb01(buf: &[u8], w: u32, x: usize, y: usize) -> [f32; 3] {
    let off = (y * (w as usize) + x) * RGB_CHANNELS;
    [
        f32::from(buf[off]) / U8_MAX_F32,
        f32::from(buf[off + 1]) / U8_MAX_F32,
        f32::from(buf[off + 2]) / U8_MAX_F32,
    ]
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "normalized [0.0, 1.0] block mean fits in f32"
)]
pub fn patch_mean_rgb01(buf: &[u8], w: u32, x0: usize, y0: usize, side: usize) -> [f32; 3] {
    let mut sum = [0.0_f64; RGB_CHANNELS];
    let mut count = 0_u32;
    for dy in 0..side {
        for dx in 0..side {
            let px = pixel_rgb01(buf, w, x0 + dx, y0 + dy);
            sum[0] += f64::from(px[0]);
            sum[1] += f64::from(px[1]);
            sum[2] += f64::from(px[2]);
            count = count.saturating_add(1);
        }
    }
    let denom = f64::from(count.max(1));
    [
        (sum[0] / denom) as f32,
        (sum[1] / denom) as f32,
        (sum[2] / denom) as f32,
    ]
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "normalized [0.0, 1.0] channel mean fits in f32"
)]
pub fn interior_mean_rgb01(rgb: &[u8], w: u32, h: u32, border: usize) -> [f32; 3] {
    let (wu, hu) = (w as usize, h as usize);
    let mut sum = [0.0_f64; RGB_CHANNELS];
    let mut count = 0_u32;
    for y in border..(hu - border) {
        for x in border..(wu - border) {
            let off = (y * wu + x) * RGB_CHANNELS;
            sum[0] += f64::from(rgb[off]);
            sum[1] += f64::from(rgb[off + 1]);
            sum[2] += f64::from(rgb[off + 2]);
            count = count.saturating_add(1);
        }
    }
    let denom = f64::from(count.max(1)) * f64::from(U8_MAX_F32);
    [
        (sum[0] / denom) as f32,
        (sum[1] / denom) as f32,
        (sum[2] / denom) as f32,
    ]
}

pub fn max_u8_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len(), "parity buffer length mismatch");
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

pub fn clean_stock_srgb_recipe(stock: FilmStockId) -> FilmRecipe {
    let mut r = preset_for_stock(stock).recipe.for_rgb_input();
    r.grain_amount = 0.0;
    r.vignette_amount = 0.0;
    r.halation_amount = 0.0;
    r.light_leak_intensity = 0.0;
    r
}

pub fn pcg_signed_unit(idx: u32, salt: u32) -> f32 {
    const LCG_MUL: u32 = 747_796_405;
    const LCG_INC: u32 = 2_891_336_453;
    const PERM_MUL: u32 = 277_803_737;
    const INV_U16_SCALE: f32 = 1.0 / 32_768.0;
    let mut v = (idx ^ salt).wrapping_mul(LCG_MUL).wrapping_add(LCG_INC);
    let word = ((v >> ((v >> 28).wrapping_add(4))) ^ v).wrapping_mul(PERM_MUL);
    v = (word >> 22) ^ word;
    let u = u16::try_from(v >> 16).unwrap_or(0);
    f32::from(u) * INV_U16_SCALE - 1.0
}

pub fn gpu_pipeline_if_available() -> Option<FilmicComputePipeline> {
    let (device, _backend) = shared_compute_device()?;
    match FilmicComputePipeline::new(Arc::clone(&device)) {
        Ok(pipeline) => Some(pipeline),
        Err(err) => {
            eprintln!("skipping GPU parity in s74_1 test: {err}");
            None
        }
    }
}
