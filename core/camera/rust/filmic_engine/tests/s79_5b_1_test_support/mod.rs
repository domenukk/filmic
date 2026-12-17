//! Shared synthetic fixtures, GPU dispatch helpers, and `OKLab` metrics for the `S79.5b-1`
//! guided `OKLab` chroma smoothing, `PCHIP` curves, and monitoring-overlay integration tests.

use std::sync::{Arc, OnceLock};

use filmic_engine::{
    color_science::quantize_rgb_tpdf_dither_scalar,
    constants::RGB_CHANNELS,
    cpu_reference::oklch_science::srgb_to_oklab_cpu,
    gpu_compute_kernels::{FilmSimUniforms, RgbaPixel, create_push_constants},
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::grading::shared_compute_device,
    recipe::FilmRecipe,
};
use gpu_compute::TypedBuffer;

pub const TEST_W: u32 = 64;
pub const TEST_H: u32 = 48;
pub const OVERLAY_PATCH_SIZE: usize = 16;
pub const OVERLAY_PATCH_COLS: usize = 5;
pub const OVERLAY_W: u32 = 80;
pub const OVERLAY_H: u32 = 32;
pub const MAX_PARITY_LSB: u8 = 1;
pub const MIN_CHROMA_VARIANCE_REDUCTION: f64 = 0.40;
pub const PUSH_CONSTANTS_BYTES: usize = 128;
pub const U8_MAX_F: f32 = 255.0;
pub const PCHIP_SAMPLES: u16 = 500;
pub const PCHIP_SAMPLES_F: f32 = 500.0;
pub const DERIV_STEP_H: f32 = 1.0e-3;
pub const C1_DERIV_TOL: f32 = 0.08;
pub const MONOTONE_TOL: f32 = 1.0e-6;
pub const PLATEAU_TOL: f32 = 1.0e-5;
pub const FLOAT_EPS: f32 = 1.0e-4;
pub const SELECTIVE_RED_BOOST: f32 = 64.0 / 127.0;
pub const CHECKER_MAGENTA: [u8; RGB_CHANNELS] = [255, 0, 217];
pub const CHECKER_CYAN: [u8; RGB_CHANNELS] = [0, 242, 255];
pub const CHECKER_CELL_PX: usize = 8;
pub const CHECKER_TOL_U8: u8 = 2;
pub const MIN_EDGE_MARGIN_PX: usize = 2;
pub const LUT_33_DIM: u32 = 33;
pub const LUT_33_TEXELS: usize = 33 * 33 * 33;

const NOISE_PRIME_X: u32 = 374_761_393;
const NOISE_PRIME_Y: u32 = 668_265_263;
const NOISE_PRIME_C: u32 = 2_246_822_519;
const NOISE_MIX_MULT: u32 = 668_265_263;
const NOISE_SHIFT_13: u32 = 13;
const NOISE_SHIFT_16: u32 = 16;
const NOISE_U16_MASK: u32 = 0xFFFF;
const NOISE_U16_SCALE: f32 = 65_535.0;
const NOISE_AMPLITUDE: f32 = 0.10;
const RED_BASE_R: f32 = 0.68;
const RED_BASE_G: f32 = 0.24;
const RED_BASE_B: f32 = 0.24;
const EDGE_DARK_GRAY: f32 = 0.14;
const EDGE_PURE_BLACK: f32 = 0.02;
const EDGE_PURE_WHITE: f32 = 0.96;
const EDGE_RED_R: f32 = 0.86;
const EDGE_RED_G: f32 = 0.16;
const EDGE_RED_B: f32 = 0.16;
const LUT_FALLBACK_TEXELS: usize = 8;
const BMP_MIN_HEADER_BYTES: usize = 54;
const BMP_PIXEL_OFFSET_POS: usize = 10;

pub fn shared_pipeline() -> &'static FilmicComputePipeline {
    static PIPELINE: OnceLock<FilmicComputePipeline> = OnceLock::new();
    PIPELINE.get_or_init(|| {
        let (device, _label) =
            shared_compute_device().expect("Vulkan / Lavapipe device required for parity test");
        FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new")
    })
}

pub fn max_abs_lsb(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len(), "RGB8 lengths must match");
    a.iter()
        .zip(b.iter())
        .map(|(&lhs, &rhs)| lhs.abs_diff(rhs))
        .max()
        .unwrap_or(0)
}

pub fn signed_hash_unit(px: u32, py: u32, salt: u32) -> f32 {
    let mut hash = px
        .wrapping_mul(NOISE_PRIME_X)
        .wrapping_add(py.wrapping_mul(NOISE_PRIME_Y))
        .wrapping_add(salt.wrapping_mul(NOISE_PRIME_C));
    hash ^= hash >> NOISE_SHIFT_13;
    hash = hash.wrapping_mul(NOISE_MIX_MULT);
    hash ^= hash >> NOISE_SHIFT_16;
    let unit = f32::from(u16::try_from(hash & NOISE_U16_MASK).unwrap_or(0)) / NOISE_U16_SCALE;
    unit * 2.0 - 1.0
}

pub fn float_to_u8_rounded(val: f32) -> u8 {
    let scaled = (val.clamp(0.0, 1.0) * U8_MAX_F).round();
    let mut lo = 0_u8;
    let mut hi = u8::MAX;
    while lo < hi {
        let mid = lo.midpoint(hi);
        if f32::from(mid) + 0.5 <= scaled {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

pub fn build_gradient_and_color_ramp_rgb8(width: u32, height: u32) -> Vec<u8> {
    let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * RGB_CHANNELS);
    let width_span = f32::from(u16::try_from(width.saturating_sub(1).max(1)).unwrap_or(1));
    let height_span = f32::from(u16::try_from(height.saturating_sub(1).max(1)).unwrap_or(1));
    for row in 0..height {
        let norm_y = f32::from(u16::try_from(row).unwrap_or(0)) / height_span;
        for col in 0..width {
            let norm_x = f32::from(u16::try_from(col).unwrap_or(0)) / width_span;
            let red = (0.06 + 0.88 * norm_x).clamp(0.0, 1.0);
            let green = (0.08 + 0.78 * norm_y * (1.0 - 0.35 * norm_x)).clamp(0.0, 1.0);
            let blue = (0.10 + 0.82 * (1.0 - norm_x) * (0.35 + 0.65 * norm_y)).clamp(0.0, 1.0);
            rgb.push(float_to_u8_rounded(red));
            rgb.push(float_to_u8_rounded(green));
            rgb.push(float_to_u8_rounded(blue));
        }
    }
    rgb
}

pub fn build_noisy_red_and_step_edge_rgb8(width: u32, height: u32) -> Vec<u8> {
    let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * RGB_CHANNELS);
    let half_w = width / 2;
    let third_h = height / 3;
    for row in 0..height {
        for col in 0..width {
            let pixel = if row < height / 2 {
                let noise_rg = signed_hash_unit(col, row, 1) * NOISE_AMPLITUDE;
                let noise_by = signed_hash_unit(col, row, 2) * NOISE_AMPLITUDE;
                let red = (RED_BASE_R + noise_rg).clamp(0.0, 1.0);
                let green = (RED_BASE_G - 0.30 * noise_rg - 0.10 * noise_by).clamp(0.0, 1.0);
                let blue = (RED_BASE_B + noise_by).clamp(0.0, 1.0);
                [red, green, blue]
            } else if col < half_w {
                let luma = if row < half_w.min(height / 2 + third_h / 2) {
                    EDGE_PURE_BLACK
                } else if row < height - third_h / 2 {
                    EDGE_DARK_GRAY
                } else {
                    EDGE_PURE_WHITE
                };
                [luma, luma, luma]
            } else {
                [EDGE_RED_R, EDGE_RED_G, EDGE_RED_B]
            };
            rgb.push(float_to_u8_rounded(pixel[0]));
            rgb.push(float_to_u8_rounded(pixel[1]));
            rgb.push(float_to_u8_rounded(pixel[2]));
        }
    }
    rgb
}

pub fn build_noisy_high_iso_raw_plane(width: u32, height: u32) -> Vec<[f32; RGB_CHANNELS]> {
    let mut plane = Vec::with_capacity((width as usize) * (height as usize));
    for row in 0..height {
        for col in 0..width {
            let noise_rg = signed_hash_unit(col, row, 11) * 0.08;
            let noise_by = signed_hash_unit(col, row, 23) * 0.08;
            let r = (0.36 + noise_rg).max(0.01);
            let g = (0.12 - 0.25 * noise_rg - 0.10 * noise_by).max(0.01);
            let b = (0.12 + noise_by).max(0.01);
            plane.push([r, g, b]);
        }
    }
    plane
}

pub fn oklab_chroma_of_u8(px: &[u8]) -> f32 {
    let lab = srgb_to_oklab_cpu([
        f32::from(px[0]) / U8_MAX_F,
        f32::from(px[1]) / U8_MAX_F,
        f32::from(px[2]) / U8_MAX_F,
    ]);
    lab[1].hypot(lab[2])
}

pub fn oklab_chroma_variance_in_rect(
    rgb: &[u8],
    width: usize,
    x_range: std::ops::Range<usize>,
    y_range: std::ops::Range<usize>,
) -> f64 {
    let mut vals_a = Vec::new();
    let mut vals_b = Vec::new();
    for py in y_range {
        for px in x_range.clone() {
            let idx = (py * width + px) * RGB_CHANNELS;
            let lab = srgb_to_oklab_cpu([
                f32::from(rgb[idx]) / U8_MAX_F,
                f32::from(rgb[idx + 1]) / U8_MAX_F,
                f32::from(rgb[idx + 2]) / U8_MAX_F,
            ]);
            vals_a.push(f64::from(lab[1]));
            vals_b.push(f64::from(lab[2]));
        }
    }
    variance_sum_ab(&vals_a, &vals_b)
}

pub fn oklab_chroma_variance_f32_in_rect(
    rgb_f32: &[[f32; RGB_CHANNELS]],
    width: usize,
    x_range: std::ops::Range<usize>,
    y_range: std::ops::Range<usize>,
) -> f64 {
    let mut vals_a = Vec::new();
    let mut vals_b = Vec::new();
    for py in y_range {
        for px in x_range.clone() {
            let lab = srgb_to_oklab_cpu(rgb_f32[py * width + px]);
            vals_a.push(f64::from(lab[1]));
            vals_b.push(f64::from(lab[2]));
        }
    }
    variance_sum_ab(&vals_a, &vals_b)
}

fn variance_sum_ab(vals_a: &[f64], vals_b: &[f64]) -> f64 {
    let var = |xs: &[f64]| {
        let count = f64::from(u32::try_from(xs.len()).unwrap_or(1));
        let mean = xs.iter().sum::<f64>() / count;
        xs.iter()
            .map(|val| (val - mean) * (val - mean))
            .sum::<f64>()
            / count
    };
    var(vals_a) + var(vals_b)
}

pub fn dispatch_gpu_float_plane(
    pipeline: &FilmicComputePipeline,
    src_plane: &[[f32; RGB_CHANNELS]],
    dims: (u32, u32),
    recipe: &FilmRecipe,
    uniforms: FilmSimUniforms,
    preview_mode: bool,
) -> Vec<u8> {
    let dev = pipeline.device_arc();
    let pixel_count = (dims.0 as usize) * (dims.1 as usize);
    let src_rgba: Vec<RgbaPixel> = src_plane.iter().map(|&[r, g, b]| [r, g, b, 1.0]).collect();
    let in_buf = TypedBuffer::<RgbaPixel>::storage_from(&dev, &src_rgba).expect("in_buf");
    let out_buf = TypedBuffer::<RgbaPixel>::storage(&dev, pixel_count).expect("out_buf");
    let lut_buf =
        TypedBuffer::<RgbaPixel>::storage_from(&dev, &[[0.0_f32; 4]; LUT_FALLBACK_TEXELS])
            .expect("lut_buf");
    let ubo_buf = TypedBuffer::<FilmSimUniforms>::uniform_from(&dev, &[uniforms]).expect("ubo_buf");
    let pc = create_push_constants(dims.0, dims.1, recipe, recipe.time, false);
    let kernel = if preview_mode {
        Arc::clone(
            pipeline
                .kernels()
                .film_grade_preview
                .kernel()
                .expect("film_grade_preview kernel"),
        )
    } else {
        Arc::clone(
            pipeline
                .kernels()
                .film_grade_capture
                .kernel()
                .expect("film_grade_capture kernel"),
        )
    };
    let mut stream = gpu_compute::CommandStream::recording(Arc::clone(&dev)).expect("stream");
    stream
        .dispatch_pushed(
            kernel.as_ref(),
            kernel.grid(dims.0, dims.1),
            &[&in_buf, &out_buf, &lut_buf, &in_buf, &ubo_buf],
            &pc,
        )
        .expect("dispatch film_grade kernel");
    stream.submit_and_wait().expect("submit film_grade kernel");
    let rgba_out = out_buf.read().expect("read rgba");
    let mut out_rgb = Vec::with_capacity(pixel_count * RGB_CHANNELS);
    for (idx, px) in rgba_out.iter().enumerate() {
        let gx = i32::try_from(idx % (dims.0 as usize)).unwrap_or(0);
        let gy = i32::try_from(idx / (dims.0 as usize)).unwrap_or(0);
        let quantized = quantize_rgb_tpdf_dither_scalar([px[0], px[1], px[2]], (gx, gy));
        out_rgb.extend_from_slice(&quantized);
    }
    out_rgb
}

pub fn decode_24bit_bmp_to_rgb8(bmp: &[u8], width: u32, height: u32) -> Vec<u8> {
    assert!(bmp.len() >= BMP_MIN_HEADER_BYTES, "BMP header truncated");
    let pixel_offset = u32::from_le_bytes([
        bmp[BMP_PIXEL_OFFSET_POS],
        bmp[BMP_PIXEL_OFFSET_POS + 1],
        bmp[BMP_PIXEL_OFFSET_POS + 2],
        bmp[BMP_PIXEL_OFFSET_POS + 3],
    ]) as usize;
    let w = width as usize;
    let h = height as usize;
    let stride = (w * RGB_CHANNELS).next_multiple_of(4);
    let mut rgb = vec![0_u8; w * h * RGB_CHANNELS];
    for row in 0..h {
        let bmp_row = h - 1 - row;
        let src_start = pixel_offset + bmp_row * stride;
        for col in 0..w {
            let s = src_start + col * RGB_CHANNELS;
            let d = (row * w + col) * RGB_CHANNELS;
            rgb[d] = bmp[s + 2];
            rgb[d + 1] = bmp[s + 1];
            rgb[d + 2] = bmp[s];
        }
    }
    rgb
}

pub fn is_checker_pixel(px: &[u8]) -> bool {
    let near_magenta = px[0].abs_diff(CHECKER_MAGENTA[0]) <= CHECKER_TOL_U8
        && px[1].abs_diff(CHECKER_MAGENTA[1]) <= CHECKER_TOL_U8
        && px[2].abs_diff(CHECKER_MAGENTA[2]) <= CHECKER_TOL_U8;
    let near_cyan = px[0].abs_diff(CHECKER_CYAN[0]) <= CHECKER_TOL_U8
        && px[1].abs_diff(CHECKER_CYAN[1]) <= CHECKER_TOL_U8
        && px[2].abs_diff(CHECKER_CYAN[2]) <= CHECKER_TOL_U8;
    near_magenta || near_cyan
}
