//! Shared synthetic fixtures, GPU/CPU parity helpers, and behavioral metrics for the `S79.5b-2`
//! `DarkChannelGuided` dehaze, Beer–Lambert `grad_nd`, and Fast Local Laplacian (`llap`) tests.

use std::sync::OnceLock;

use filmic_engine::{
    constants::{LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS, U8_MAX_F32, U8_MODULUS},
    gpu_compute_pipeline::{ExposureProbeSummary, FilmicComputePipeline},
    pipeline::grading::shared_compute_device,
    recipe::{FilmRecipe, LocalContrastMode, LocalLaplacianConfig},
};

pub const TEST_W: u32 = 96;
pub const TEST_H: u32 = 64;
pub const ODD_W: u32 = 73;
pub const ODD_H: u32 = 59;
pub const BAND_W: u32 = 128;
pub const BAND_H: u32 = 64;
pub const TILED_W: u32 = 160;
pub const TILED_H: u32 = 128;
pub const SKY_SPLIT_W: u32 = 160;
pub const SKY_SPLIT_H: u32 = 320;
pub const SKY_BOTTOM_Y: u32 = 32;
pub const BAYER_TEST_BLACK_LEVEL: f32 = 0.15;
/// Small binding limit (`256 KiB` = `16,384` `RGBA_F32` px) forcing multi-tile stitching on `160×128`.
pub const SMALL_TILE_BINDING_BYTES: u64 = 16_384 * 16;

pub const MAX_PARITY_LSB: u8 = 1;
pub const MAX_STANDALONE_DEHAZE_F32_DIFF: f32 = 2.0e-3;
pub const MAX_STANDALONE_GRAD_ND_F32_DIFF: f32 = 1.0e-4;
pub const MAX_STANDALONE_LLAP_F32_DIFF: f32 = 2.0e-3;
pub const MAX_IRE_DIFF: f32 = 0.7;
pub const MAX_CLIP_RATIO_DIFF: f32 = 0.02;
pub const MAX_HALO_OVERSHOOT_FRAC: f32 = 0.02;
pub const MAX_SKY_HALO_RING_DROP: f32 = 0.04;

pub const STEP_LOW: f32 = 0.05;
pub const STEP_HIGH: f32 = 0.85;
pub const NEG_SCAN_DMIN: [f32; RGB_CHANNELS] = [0.84, 0.49, 0.27];

const SKY_RGB: [f32; RGB_CHANNELS] = [0.78, 0.82, 0.88];
const BUILDING_RGB: [f32; RGB_CHANNELS] = [0.16, 0.17, 0.19];
const FOREGROUND_BASE_RGB: [f32; RGB_CHANNELS] = [0.22, 0.26, 0.23];
const HAZE_VEIL_FOREGROUND: f32 = 0.34;
const HAZE_VEIL_BUILDING: f32 = 0.28;
const DETAIL_STRIPE_AMP: f32 = 0.05;
const TWO_PI: f32 = std::f32::consts::TAU;

pub fn shared_pipeline() -> &'static FilmicComputePipeline {
    static PIPELINE: OnceLock<FilmicComputePipeline> = OnceLock::new();
    PIPELINE.get_or_init(|| {
        let (device, _label) =
            shared_compute_device().expect("Vulkan / Lavapipe device required for S79.5b-2 test");
        FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new")
    })
}

pub fn clean_neutral_recipe() -> FilmRecipe {
    FilmRecipe {
        smart_awb: false,
        smart_exposure: false,
        grain_amount: 0.0,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        clarity: 0.0,
        local_tonemap_strength: 0.0,
        halation_amount: 0.0,
        shadow_lift: 0.0,
        highlight_rolloff: 0.0,
        vignette_amount: 0.0,
        sharpening: 0.0,
        capture_sharpening: 0.0,
        ..FilmRecipe::default()
    }
}

pub fn u32_to_f32(v: u32) -> f32 {
    f32::from(u16::try_from(v).unwrap_or(u16::MAX))
}

pub fn float_to_u8_rounded(val: f32) -> u8 {
    let scaled = (val.clamp(0.0, 1.0) * U8_MAX_F32).round();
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

pub fn linear_plane_to_srgb8(plane: &[[f32; RGB_CHANNELS]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(plane.len() * RGB_CHANNELS);
    for &px in plane {
        for c in px {
            let lin = c.clamp(0.0, 1.0);
            let enc = if lin <= 0.003_130_8 {
                lin * 12.92
            } else {
                1.055 * lin.powf(1.0 / 2.4) - 0.055
            };
            out.push(float_to_u8_rounded(enc));
        }
    }
    out
}

pub fn rgb_f32_to_u8_rounded(plane: &[[f32; RGB_CHANNELS]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(plane.len() * RGB_CHANNELS);
    for &px in plane {
        for c in px {
            out.push(float_to_u8_rounded(c));
        }
    }
    out
}

pub fn max_abs_lsb(lhs: &[u8], rhs: &[u8]) -> u8 {
    assert_eq!(lhs.len(), rhs.len(), "RGB8 buffer lengths must match");
    lhs.iter()
        .zip(rhs.iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0)
}

pub fn max_abs_f32_plane(lhs: &[[f32; RGB_CHANNELS]], rhs: &[[f32; RGB_CHANNELS]]) -> f32 {
    assert_eq!(lhs.len(), rhs.len(), "float plane lengths must match");
    lhs.iter()
        .zip(rhs.iter())
        .flat_map(|(a, b)| (0..RGB_CHANNELS).map(move |ch| (a[ch] - b[ch]).abs()))
        .fold(0.0_f32, f32::max)
}

/// Builds a synthetic linear hazy cityscape: bright hazy sky in the top half, a sharp dark
/// rectangular building tower cutting into the sky (`x in [w/3 .. 2w/3]`, `y >= h/5`), and a
/// hazy textured foreground in the bottom half.
pub fn build_hazy_cityscape_linear(width: u32, height: u32) -> Vec<[f32; RGB_CHANNELS]> {
    let mut plane = Vec::with_capacity((width as usize) * (height as usize));
    let bldg_x0 = width / 3;
    let bldg_x1 = (width * 2) / 3;
    let bldg_top = height / 5;
    let horizon = (height * 3) / 5;
    let inv_w = 1.0 / u32_to_f32(width.max(1));
    let inv_h = 1.0 / u32_to_f32(height.max(1));
    for y in 0..height {
        let ny = u32_to_f32(y) * inv_h;
        for x in 0..width {
            let nx = u32_to_f32(x) * inv_w;
            let in_building = y >= bldg_top && y < horizon && x >= bldg_x0 && x < bldg_x1;
            let px = if y >= horizon {
                let wave =
                    ((nx * 12.0 * TWO_PI).sin() * (ny * 8.0 * TWO_PI).cos()) * DETAIL_STRIPE_AMP;
                std::array::from_fn(|ch| {
                    let clean = (FOREGROUND_BASE_RGB[ch] + wave + 0.04 * nx).max(0.02);
                    clean * (1.0 - HAZE_VEIL_FOREGROUND) + SKY_RGB[ch] * HAZE_VEIL_FOREGROUND
                })
            } else if in_building {
                let window = if (x % 6) < 2 && (y % 6) < 2 {
                    0.03
                } else {
                    0.0
                };
                std::array::from_fn(|ch| {
                    let clean = BUILDING_RGB[ch] + window;
                    clean * (1.0 - HAZE_VEIL_BUILDING) + SKY_RGB[ch] * HAZE_VEIL_BUILDING
                })
            } else {
                let sky_grad = 1.0 - 0.06 * ny;
                [
                    SKY_RGB[0] * sky_grad,
                    SKY_RGB[1] * sky_grad,
                    SKY_RGB[2] * sky_grad,
                ]
            };
            plane.push(px);
        }
    }
    plane
}

/// Builds a synthetic orange-masked color negative scan plane matching `NEG_SCAN_DMIN`.
pub fn encode_negative_scan_plane(pos_plane: &[[f32; RGB_CHANNELS]]) -> Vec<[f32; RGB_CHANNELS]> {
    pos_plane
        .iter()
        .map(|&[r, g, b]| {
            [
                (NEG_SCAN_DMIN[0] * 10.0_f32.powf(-(0.25 + 0.65 * r.clamp(0.0, 1.2))))
                    .clamp(1.0e-4, NEG_SCAN_DMIN[0]),
                (NEG_SCAN_DMIN[1] * 10.0_f32.powf(-(0.25 + 0.65 * g.clamp(0.0, 1.2))))
                    .clamp(1.0e-4, NEG_SCAN_DMIN[1]),
                (NEG_SCAN_DMIN[2] * 10.0_f32.powf(-(0.25 + 0.65 * b.clamp(0.0, 1.2))))
                    .clamp(1.0e-4, NEG_SCAN_DMIN[2]),
            ]
        })
        .collect()
}

/// Builds a uniform linear plane at `rgb` for exact analytical `grad_nd` verification.
pub fn build_uniform_linear(
    width: u32,
    height: u32,
    rgb: [f32; RGB_CHANNELS],
) -> Vec<[f32; RGB_CHANNELS]> {
    vec![rgb; (width as usize) * (height as usize)]
}

/// Builds a horizontal sharp step edge (`STEP_LOW` left half -> `STEP_HIGH` right half).
pub fn build_step_edge_linear(width: u32, height: u32) -> Vec<[f32; RGB_CHANNELS]> {
    let mut plane = Vec::with_capacity((width as usize) * (height as usize));
    let split = width / 2;
    for _y in 0..height {
        for x in 0..width {
            let v = if x < split { STEP_LOW } else { STEP_HIGH };
            plane.push([v, v, v]);
        }
    }
    plane
}

/// Builds a 2D checkerboard of `cell_px × cell_px` squares oscillating `base ± amp`.
pub fn build_checkerboard_linear(
    width: u32,
    height: u32,
    cell_px: u32,
    base: f32,
    amp: f32,
) -> Vec<[f32; RGB_CHANNELS]> {
    let cell = cell_px.max(1);
    let mut plane = Vec::with_capacity((width as usize) * (height as usize));
    for y in 0..height {
        for x in 0..width {
            let sign = if ((x / cell) + (y / cell)).is_multiple_of(2) {
                1.0
            } else {
                -1.0
            };
            let v = (base + sign * amp).max(0.005);
            plane.push([v, v, v]);
        }
    }
    plane
}

/// Builds horizontal sinusoidal waves of period `period_px` oscillating `base ± amp`.
pub fn build_sine_wave_linear(
    width: u32,
    height: u32,
    period_px: f32,
    base: f32,
    amp: f32,
) -> Vec<[f32; RGB_CHANNELS]> {
    let mut plane = Vec::with_capacity((width as usize) * (height as usize));
    for _y in 0..height {
        for x in 0..width {
            let phase = (u32_to_f32(x) / period_px) * TWO_PI;
            let v = (base + amp * phase.sin()).max(0.005);
            plane.push([v, v, v]);
        }
    }
    plane
}

/// Computes interior luminance standard deviation (avoiding `margin` border pixels).
pub fn interior_luma_std(
    plane: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    margin: u32,
) -> f64 {
    let mut sum = 0.0_f64;
    let mut sum_sq = 0.0_f64;
    let mut count = 0_u32;
    for y in margin..height.saturating_sub(margin) {
        for x in margin..width.saturating_sub(margin) {
            let px = plane[(y as usize) * (width as usize) + (x as usize)];
            let luma = f64::from(LUMA_R * px[0] + LUMA_G * px[1] + LUMA_B * px[2]);
            sum += luma;
            sum_sq += luma * luma;
            count = count.saturating_add(1);
        }
    }
    if count == 0 {
        return 0.0;
    }
    let count_f = f64::from(count);
    let mean = sum / count_f;
    (sum_sq / count_f - mean * mean).max(0.0).sqrt()
}

pub fn interior_luma_mean(
    plane: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    (x0, x1, y0, y1): (u32, u32, u32, u32),
) -> f64 {
    let mut sum = 0.0_f64;
    let mut count = 0_u32;
    for y in y0..y1.min(height) {
        for x in x0..x1.min(width) {
            let px = plane[(y as usize) * (width as usize) + (x as usize)];
            sum += f64::from(LUMA_R * px[0] + LUMA_G * px[1] + LUMA_B * px[2]);
            count = count.saturating_add(1);
        }
    }
    if count == 0 {
        return 0.0;
    }
    sum / f64::from(count)
}

pub fn cpu_summary_from_rgb8(rgb: &[u8]) -> ExposureProbeSummary {
    let mut hist = [0_u32; U8_MODULUS];
    for &[r, g, b] in rgb.as_chunks::<RGB_CHANNELS>().0 {
        let y = LUMA_R * f32::from(r) + LUMA_G * f32::from(g) + LUMA_B * f32::from(b);
        let bin = usize::from(float_to_u8_rounded(y / U8_MAX_F32));
        hist[bin] += 1;
    }
    ExposureProbeSummary::from_histogram(hist)
}

pub fn recipe_with_llap(base: &FilmRecipe, cfg: LocalLaplacianConfig) -> FilmRecipe {
    FilmRecipe {
        local_contrast_mode: LocalContrastMode::FastLocalLaplacian,
        local_laplacian_config: Some(cfg),
        ..base.clone()
    }
}

pub fn step_edge_overshoot_fractions(
    plane: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
) -> (f32, f32) {
    let row_y = (height as usize) / 2;
    let w_us = width as usize;
    let split = w_us / 2;
    let mid_row = &plane[row_y * w_us..(row_y + 1) * w_us];
    let max_bright = mid_row[split..]
        .iter()
        .map(|p| p[1])
        .fold(0.0_f32, f32::max);
    let min_dark = mid_row[..split]
        .iter()
        .map(|p| p[1])
        .fold(f32::INFINITY, f32::min);
    let span = STEP_HIGH - STEP_LOW;
    (
        (max_bright - STEP_HIGH) / span,
        (STEP_LOW - min_dark) / span,
    )
}

fn round_unit_to_u16(unit: f32) -> u16 {
    let scaled = (unit.clamp(0.0, 1.0) * 65_535.0).round();
    let mut lo = 0_u16;
    let mut hi = u16::MAX;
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

fn round_clamped_to_u10(val: f32) -> u16 {
    let clamped = val.clamp(0.0, 1023.0).round();
    let mut lo = 0_u16;
    let mut hi = 1023_u16;
    while lo < hi {
        let mid = lo.midpoint(hi);
        if f32::from(mid) + 0.5 <= clamped {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

fn rgb10_to_ycbcr10_bt2020_limited(rgb10: [u16; RGB_CHANNELS]) -> [u16; RGB_CHANNELS] {
    let r = f32::from(rgb10[0]) / 1023.0;
    let g = f32::from(rgb10[1]) / 1023.0;
    let b = f32::from(rgb10[2]) / 1023.0;
    let y = 0.2627 * r + 0.6780 * g + 0.0593 * b;
    let cb = (b - y) / 1.8814;
    let cr = (r - y) / 1.4746;
    [
        round_clamped_to_u10(64.0 + 876.0 * y),
        round_clamped_to_u10(512.0 + 896.0 * cb),
        round_clamped_to_u10(512.0 + 896.0 * cr),
    ]
}

/// Builds a tall bright-sky-strip (`y < sky_bottom_y`) + dark-veiled-ground (`y >= sky_bottom_y`)
/// linear scene guaranteeing bottom multi-tile ROIs contain zero sky pixels.
pub fn build_sky_strip_dark_ground_linear(
    width: u32,
    height: u32,
    sky_bottom_y: u32,
    sky_rgb: [f32; RGB_CHANNELS],
) -> Vec<[f32; RGB_CHANNELS]> {
    let mut plane = Vec::with_capacity((width as usize) * (height as usize));
    let inv_w = 1.0 / u32_to_f32(width.max(1));
    let inv_h = 1.0 / u32_to_f32(height.max(1));
    for y in 0..height {
        let ny = u32_to_f32(y) * inv_h;
        for x in 0..width {
            let nx = u32_to_f32(x) * inv_w;
            let px = if y < sky_bottom_y {
                sky_rgb
            } else {
                let wave = ((nx * 10.0 * TWO_PI).sin() * (ny * 12.0 * TWO_PI).cos()) * 0.025;
                [
                    (0.18 + wave + 0.03 * nx).clamp(0.05, 0.30),
                    (0.20 - 0.5 * wave + 0.02 * ny).clamp(0.05, 0.30),
                    (0.19 + 0.7 * wave).clamp(0.05, 0.30),
                ]
            };
            plane.push(px);
        }
    }
    plane
}

/// Encodes a linear `Rec.2020` plane (`width × height`) into 10-bit `P010` limited-range `Y` and
/// semi-planar interleaved `CbCr` planes.
pub fn encode_p010_planes_from_linear(
    plane: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    transfer: filmic_engine::video_pipeline::LogTransferKind,
) -> (Vec<u8>, usize, Vec<u8>, usize) {
    let (w, h) = (width as usize, height as usize);
    let y_stride = w * 2;
    let uv_stride = w.div_ceil(2) * 4;
    let mut y_plane = vec![0_u8; y_stride * h];
    let mut uv_plane = vec![0_u8; uv_stride * h.div_ceil(2)];
    for py in 0..h {
        for px in 0..w {
            let rgb10 = filmic_engine::video_pipeline::encode_linear_rec2020_pixel_to_log_rgb10(
                plane[py * w + px],
                transfer,
            );
            let ycc = rgb10_to_ycbcr10_bt2020_limited(rgb10);
            let y_off = py * y_stride + px * 2;
            y_plane[y_off..y_off + 2].copy_from_slice(&(ycc[0] << 6).to_le_bytes());
            if (px & 1) == 0 && (py & 1) == 0 {
                let uv_off = (py / 2) * uv_stride + (px / 2) * 4;
                uv_plane[uv_off..uv_off + 2].copy_from_slice(&(ycc[1] << 6).to_le_bytes());
                uv_plane[uv_off + 2..uv_off + 4].copy_from_slice(&(ycc[2] << 6).to_le_bytes());
            }
        }
    }
    (y_plane, y_stride, uv_plane, uv_stride)
}

/// Encodes a linear `[f32; 3]` plane (`width × height`) into 16-bit LE RGGB Bayer mosaic bytes
/// with an optional normalized sensor `black_level` pedestal (`raw = bl + (1 - bl) * scene`).
pub fn build_rggb_bayer_u16_with_black_level(
    plane: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    black_level: f32,
) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let span = (1.0 - black_level).max(0.0);
    let mut out = Vec::with_capacity(w * h * 2);
    for py in 0..h {
        for px in 0..w {
            let rgb = plane[py * w + px];
            let ch = match (py & 1, px & 1) {
                (0, 0) => rgb[0],
                (1, 1) => rgb[2],
                _ => rgb[1],
            };
            let raw = (black_level + span * ch.clamp(0.0, 1.0)).clamp(0.0, 1.0);
            out.extend_from_slice(&round_unit_to_u16(raw).to_le_bytes());
        }
    }
    out
}

/// Returns the maximum source-ROI `src_y` across all planned tiles for `(width, height)`, used to
/// verify at least one dark-ground tile has zero sky pixels (`max_src_y >= SKY_BOTTOM_Y`).
pub fn max_tile_source_roi_y(
    dims: (u32, u32),
    recipe: &FilmRecipe,
    bayer_input: bool,
    limit_bytes: u64,
) -> u32 {
    let plan = filmic_engine::tiling::plan_tiles_for_recipe(dims.0, dims.1, limit_bytes, recipe);
    let blur_halo =
        filmic_engine::optics::required_source_blur_halo_px(dims.0, dims.1, recipe, bayer_input);
    plan.tiles
        .iter()
        .map(|tile| {
            let base =
                filmic_engine::optics::backproject_tile_source_roi(tile, dims, recipe, blur_halo);
            filmic_engine::tiling::expand_and_align_roi_for_pyramid_bounded(
                base,
                dims,
                recipe,
                bayer_input,
                limit_bytes,
            )
            .src_y
        })
        .max()
        .unwrap_or(0)
}

/// Runs untiled vs multi-tile `P010` (`HLG10`, `dehaze + grad_nd + llap`) on a `SKY_SPLIT_W ×
/// SKY_SPLIT_H` bright-sky-strip + dark-ground scene, returning `(max_src_y, max_rgb_lsb_diff)`.
pub fn run_multitile_p010_sky_split(
    pipeline: &FilmicComputePipeline,
    sky_rgb: [f32; RGB_CHANNELS],
) -> (u32, u8) {
    let sky_split =
        build_sky_strip_dark_ground_linear(SKY_SPLIT_W, SKY_SPLIT_H, SKY_BOTTOM_Y, sky_rgb);
    let (y_plane, y_stride, uv_plane, uv_stride) = encode_p010_planes_from_linear(
        &sky_split,
        SKY_SPLIT_W,
        SKY_SPLIT_H,
        filmic_engine::video_pipeline::LogTransferKind::Hlg10Bt2020,
    );
    let p010_input = filmic_engine::gpu_compute_pipeline::P010VideoFrameInput {
        width: SKY_SPLIT_W,
        height: SKY_SPLIT_H,
        y_plane: &y_plane,
        y_stride,
        chroma: filmic_engine::gpu_compute_pipeline::P010ChromaLayout::Interleaved {
            uv_plane: &uv_plane,
            uv_stride,
            trailing_cr: None,
            uv_swapped: false,
        },
        transfer: filmic_engine::video_pipeline::LogTransferKind::Hlg10Bt2020,
        full_range: false,
        bilinear_chroma: true,
        rotation: filmic_engine::gpu_compute_kernels::P010Rotation::Deg0,
        camera_hlg10_ootf: false,
        reframe: filmic_engine::video_pipeline::VideoFrameReframe::IDENTITY,
    };
    let recipe = build_p010_combo_recipe();
    let max_src_y = max_tile_source_roi_y(
        (SKY_SPLIT_W, SKY_SPLIT_H),
        &recipe,
        false,
        SMALL_TILE_BINDING_BYTES,
    );
    let bgra_stride = (SKY_SPLIT_W as usize) * 4;
    let mut untiled_bgra = vec![0_u8; bgra_stride * (SKY_SPLIT_H as usize)];
    let mut tiled_bgra = vec![0_u8; bgra_stride * (SKY_SPLIT_H as usize)];
    pipeline
        .develop_p010_frame_to_bgra8(&p010_input, &recipe, None, &mut untiled_bgra, bgra_stride)
        .expect("untiled P010 dehaze+grad_nd+llap");
    pipeline
        .develop_p010_frame_to_bgra8_with_limit(
            &p010_input,
            &recipe,
            None,
            &mut tiled_bgra,
            bgra_stride,
            SMALL_TILE_BINDING_BYTES,
        )
        .expect("tiled P010 dehaze+grad_nd+llap");
    (max_src_y, max_abs_bgra_rgb_lsb(&untiled_bgra, &tiled_bgra))
}

/// Runs untiled vs multi-tile 16-bit Bayer `DarkChannelGuided` dehaze with non-zero `black_level`
/// on a `SKY_SPLIT_W × SKY_SPLIT_H` sky-strip + dark-ground scene, returning `(max_src_y, max_lsb)`.
pub fn run_multitile_bayer_black_level_sky_split(
    pipeline: &FilmicComputePipeline,
    sky_rgb: [f32; RGB_CHANNELS],
    black_level: f32,
) -> (u32, u8) {
    let plane = build_sky_strip_dark_ground_linear(SKY_SPLIT_W, SKY_SPLIT_H, SKY_BOTTOM_Y, sky_rgb);
    let bayer_u16 =
        build_rggb_bayer_u16_with_black_level(&plane, SKY_SPLIT_W, SKY_SPLIT_H, black_level);
    let recipe = FilmRecipe {
        dehaze_mode: filmic_engine::recipe::DehazeMode::DarkChannelGuided,
        dehaze_amount: 0.65,
        black_level,
        ..clean_neutral_recipe().for_raw_input()
    };
    let max_src_y = max_tile_source_roi_y(
        (SKY_SPLIT_W, SKY_SPLIT_H),
        &recipe,
        true,
        SMALL_TILE_BINDING_BYTES,
    );
    let untiled = pipeline
        .process(&bayer_u16, SKY_SPLIT_W, SKY_SPLIT_H, &recipe, None)
        .expect("untiled Bayer dehaze with black_level");
    let tiled = pipeline
        .develop_raw_tiled(
            &bayer_u16,
            SKY_SPLIT_W,
            SKY_SPLIT_H,
            &recipe,
            None,
            SMALL_TILE_BINDING_BYTES,
        )
        .expect("tiled Bayer dehaze with black_level");
    (max_src_y, max_abs_lsb(&untiled, &tiled))
}

pub fn max_abs_bgra_rgb_lsb(lhs: &[u8], rhs: &[u8]) -> u8 {
    assert_eq!(lhs.len(), rhs.len(), "BGRA8 lengths must match");
    lhs.as_chunks::<4>()
        .0
        .iter()
        .zip(rhs.as_chunks::<4>().0.iter())
        .map(|(a, b)| {
            a[0].abs_diff(b[0])
                .max(a[1].abs_diff(b[1]))
                .max(a[2].abs_diff(b[2]))
        })
        .max()
        .unwrap_or(0)
}

pub fn build_p010_combo_recipe() -> FilmRecipe {
    FilmRecipe {
        dehaze_mode: filmic_engine::recipe::DehazeMode::DarkChannelGuided,
        dehaze_amount: 0.65,
        graduated_nd: Some(filmic_engine::recipe::GraduatedNdRecipe::neutral(
            1.25, 0.5, 25.0, 0.25,
        )),
        local_contrast_mode: LocalContrastMode::FastLocalLaplacian,
        local_laplacian_config: Some(LocalLaplacianConfig {
            detail_fine: 0.5,
            detail_medium: 0.35,
            detail_coarse: 0.2,
            edge_sigma: 0.22,
            shadow_lift: 0.15,
            highlight_pull: 0.15,
        }),
        ..clean_neutral_recipe().for_raw_input()
    }
}

pub fn build_8k_dehaze_llap_rgb_recipe() -> FilmRecipe {
    FilmRecipe {
        dehaze_mode: filmic_engine::recipe::DehazeMode::DarkChannelGuided,
        dehaze_amount: 0.7,
        local_contrast_mode: LocalContrastMode::FastLocalLaplacian,
        local_laplacian_config: Some(LocalLaplacianConfig {
            detail_fine: 0.8,
            detail_medium: 0.5,
            detail_coarse: 0.3,
            edge_sigma: 0.22,
            shadow_lift: 0.2,
            highlight_pull: 0.2,
        }),
        ..clean_neutral_recipe().for_rgb_input()
    }
}

pub fn assert_exposure_match_probe_parity(
    pipeline: &FilmicComputePipeline,
    label: &str,
    src_plane: &[[f32; RGB_CHANNELS]],
    recipe_case: &FilmRecipe,
    probes: &[(f32, f32)],
) {
    let mut session = pipeline
        .create_exposure_match_session(src_plane, TEST_W, TEST_H, recipe_case, None)
        .expect("create_exposure_match_session");
    for &(ev, contrast) in probes {
        let gpu = session
            .evaluate_probe(ev, contrast)
            .expect("evaluate_probe");
        let mut probe = recipe_case.clone();
        probe.exposure_compensation = ev;
        probe.contrast = contrast;
        let cpu_rgb =
            filmic_engine::cpu_reference::cpu_grade_scene_rec2020_plane_with_noise_reference(
                src_plane, TEST_W, TEST_H, &probe, None, None,
            );
        let cpu = cpu_summary_from_rgb8(&cpu_rgb);
        assert!(
            (gpu.mean_luma_ire - cpu.mean_luma_ire).abs() <= MAX_IRE_DIFF,
            "{label} ({ev},{contrast}) mean IRE"
        );
        assert!(
            (gpu.std_luma_ire - cpu.std_luma_ire).abs() <= MAX_IRE_DIFF,
            "{label} ({ev},{contrast}) std IRE"
        );
        assert!(
            (gpu.shadow_clipping_ratio - cpu.shadow_clipping_ratio).abs() <= MAX_CLIP_RATIO_DIFF
        );
        assert!(
            (gpu.highlight_clipping_ratio - cpu.highlight_clipping_ratio).abs()
                <= MAX_CLIP_RATIO_DIFF
        );
    }
}
