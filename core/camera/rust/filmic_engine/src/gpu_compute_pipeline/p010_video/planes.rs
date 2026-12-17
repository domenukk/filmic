//! Plane validation, tile ROI planning, BGRA/RGB8 tile unpacking, and global airlight sampling
//! for direct GPU 10-bit `P010` video grading.

use gpu_compute::{DeviceError, Result};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use super::{
    BGRA_CHANNELS, CHROMA_PAIR_BYTES, CHROMA_SUBSAMPLE, P010_BYTES_PER_SAMPLE, P010ChromaLayout,
    P010DispatchEnv, P010VideoFrameInput,
};
use crate::{
    color_science::{
        GLOBAL_AIRLIGHT_SAMPLE_MAX_EDGE, estimate_global_airlight_for_owned_float_plane_with_radius,
    },
    constants::{
        P010_10BIT_EXTRACTION_SHIFT, REC2020_LUMA_B, REC2020_LUMA_G, REC2020_LUMA_R, RGB_CHANNELS,
        VST_STANDALONE_TILE_HALO_PX,
    },
    gpu_compute_kernels::FilmSimUniforms,
    optics::{
        BackprojectedSourceRoi, backproject_tile_source_roi_with_keystone,
        required_source_blur_halo_px,
    },
    recipe::FilmRecipe,
    tiling::{
        TileRect, expand_and_align_roi_for_pyramid_bounded, plan_tiles_for_recipe, requires_tiling,
    },
    video_pipeline::LogTransferKind,
};

pub(super) const OPAQUE_ALPHA_U8: u8 = 0xFF;
const VST_HALVING_MIN_BINDING_BYTES: u64 = 256 * 256 * 16;
#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_SWIZZLE_ROWS: usize = 64;
const P010_MAX_10BIT_F32: f32 = 1023.0;
const P010_VIDEO_Y_OFFSET: f32 = 64.0;
const P010_VIDEO_Y_SCALE: f32 = 876.0;
const P010_VIDEO_C_OFFSET: f32 = 512.0;
const P010_VIDEO_C_SCALE: f32 = 896.0;
const P010_BT2020_R_CR: f32 = 1.4746;
const P010_BT2020_G_CB: f32 = 0.164_553;
const P010_BT2020_G_CR: f32 = 0.571_353;
const P010_BT2020_B_CB: f32 = 1.8814;
const P010_HLG10_CAMERA_OOTF_EXP: f32 = 0.2;
const P010_HLG10_CAMERA_OOTF_GAIN: f32 = 2.4616;

pub(super) fn backend_err(message: String) -> DeviceError {
    DeviceError::Backend { message }
}

pub(super) fn check_plane_span(
    name: &str,
    len: usize,
    stride: usize,
    row_b: usize,
    rows: usize,
) -> Result<usize> {
    if stride < row_b {
        return Err(backend_err(format!(
            "P010 {name} stride {stride} < row width {row_b}"
        )));
    }
    let needed = stride
        .checked_mul(rows.saturating_sub(1))
        .and_then(|p| p.checked_add(row_b))
        .ok_or_else(|| backend_err(format!("P010 {name} span overflow ({rows} rows)")))?;
    if len < needed {
        return Err(backend_err(format!(
            "P010 {name} too small: {len} B (need {needed} B)"
        )));
    }
    Ok(needed)
}

#[inline]
fn swizzle_rgb_row_to_bgra(src_rgb: &[u8], dst_bgra: &mut [u8]) {
    let (rgb_px, _) = src_rgb.as_chunks::<RGB_CHANNELS>();
    let (bgra_px, _) = dst_bgra.as_chunks_mut::<BGRA_CHANNELS>();
    for (dst, &[r, g, b]) in bgra_px.iter_mut().zip(rgb_px.iter()) {
        *dst = [b, g, r, OPAQUE_ALPHA_U8];
    }
}

pub(super) fn write_tile_rgb_words_to_bgra(
    words: &[u32],
    tile: &TileRect,
    #[cfg(not(target_arch = "wasm32"))] full_w: u32,
    dst_bgra: &mut [u8],
    dst_stride: usize,
) {
    let rgb: &[u8] = bytemuck::cast_slice(words);
    let (lx, ly) = (
        tile.interior_x.saturating_sub(tile.padded_x) as usize,
        tile.interior_y.saturating_sub(tile.padded_y) as usize,
    );
    let (cols, rows, tile_row) = (
        tile.interior_w as usize,
        tile.interior_h as usize,
        (tile.padded_w as usize) * RGB_CHANNELS,
    );
    let (copy_rgb, copy_bgra) = (cols * RGB_CHANNELS, cols * BGRA_CHANNELS);
    #[cfg(not(target_arch = "wasm32"))]
    if (lx, ly, tile.interior_x, tile.interior_y, tile.interior_w) == (0, 0, 0, 0, full_w)
        && rows >= MIN_PARALLEL_SWIZZLE_ROWS
        && rows.saturating_mul(dst_stride) <= dst_bgra.len()
    {
        dst_bgra[..rows * dst_stride]
            .par_chunks_exact_mut(dst_stride)
            .enumerate()
            .for_each(|(iy, dst_row)| {
                if let Some(src) = rgb.get(iy * tile_row..iy * tile_row + copy_rgb) {
                    swizzle_rgb_row_to_bgra(src, &mut dst_row[..copy_bgra]);
                }
            });
        return;
    }
    for iy in 0..rows {
        let s0 = (ly + iy) * tile_row + lx * RGB_CHANNELS;
        let d0 = (tile.interior_y as usize + iy) * dst_stride
            + (tile.interior_x as usize) * BGRA_CHANNELS;
        if let (Some(s), Some(d)) = (
            rgb.get(s0..s0 + copy_rgb),
            dst_bgra.get_mut(d0..d0 + copy_bgra),
        ) {
            swizzle_rgb_row_to_bgra(s, d);
        }
    }
}

pub(super) fn write_tile_rgb_words_to_rgb8(
    words: &[u32],
    tile: &TileRect,
    full_w: u32,
    dst_rgb: &mut [u8],
) {
    let rgb: &[u8] = bytemuck::cast_slice(words);
    let (lx, ly) = (
        tile.interior_x.saturating_sub(tile.padded_x) as usize,
        tile.interior_y.saturating_sub(tile.padded_y) as usize,
    );
    let (rows, copy_rgb) = (
        tile.interior_h as usize,
        (tile.interior_w as usize) * RGB_CHANNELS,
    );
    if (lx, ly, tile.interior_x, tile.interior_y, tile.interior_w) == (0, 0, 0, 0, full_w)
        && rows * copy_rgb <= rgb.len().min(dst_rgb.len())
    {
        dst_rgb[..rows * copy_rgb].copy_from_slice(&rgb[..rows * copy_rgb]);
        return;
    }
    let (tile_row, dst_row) = (
        (tile.padded_w as usize) * RGB_CHANNELS,
        (full_w as usize) * RGB_CHANNELS,
    );
    for iy in 0..rows {
        let s0 = (ly + iy) * tile_row + lx * RGB_CHANNELS;
        let d0 =
            (tile.interior_y as usize + iy) * dst_row + (tile.interior_x as usize) * RGB_CHANNELS;
        if let (Some(s), Some(d)) = (
            rgb.get(s0..s0 + copy_rgb),
            dst_rgb.get_mut(d0..d0 + copy_rgb),
        ) {
            d.copy_from_slice(s);
        }
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "bounded video frame dimensions (< 65536) fit losslessly in f32"
)]
pub(super) fn plan_p010_tile_rois(
    full_dims: (u32, u32),
    grade_recipe: &FilmRecipe,
    base_u: &FilmSimUniforms,
    vst_active: bool,
    max_binding_bytes: u64,
) -> Vec<(TileRect, BackprojectedSourceRoi)> {
    let (w, h) = full_dims;
    if !requires_tiling(w, h, max_binding_bytes) {
        let full = TileRect {
            interior_x: 0,
            interior_y: 0,
            interior_w: w,
            interior_h: h,
            padded_x: 0,
            padded_y: 0,
            padded_w: w,
            padded_h: h,
        };
        return vec![(
            full,
            BackprojectedSourceRoi {
                src_x: 0,
                src_y: 0,
                src_w: w,
                src_h: h,
            },
        )];
    }
    let limit = if vst_active && max_binding_bytes >= VST_HALVING_MIN_BINDING_BYTES {
        (max_binding_bytes / 2).max(1)
    } else {
        max_binding_bytes
    };
    let plan = plan_tiles_for_recipe(w, h, limit, grade_recipe);
    let halo =
        required_source_blur_halo_px(w, h, grade_recipe, false).saturating_add(if vst_active {
            VST_STANDALONE_TILE_HALO_PX.min(plan.max_tile_side / 4)
        } else {
            0
        });
    let aspect = (w.max(1) as f32) / (h.max(1) as f32);
    let keystone_opt = base_u.keystone_inv_matrix_for_aspect(aspect);
    plan.tiles
        .into_iter()
        .map(|tile| {
            let roi = backproject_tile_source_roi_with_keystone(
                &tile,
                full_dims,
                grade_recipe,
                halo,
                keystone_opt.as_ref(),
            );
            (
                tile,
                expand_and_align_roi_for_pyramid_bounded(
                    roi,
                    full_dims,
                    grade_recipe,
                    false,
                    max_binding_bytes,
                ),
            )
        })
        .collect()
}

#[inline]
fn read_p010_u10_at(plane: &[u8], off: usize, trailing_cr: Option<[u8; 2]>) -> f32 {
    let pair = plane
        .get(off..off + P010_BYTES_PER_SAMPLE)
        .map(|s| [s[0], s[1]])
        .or_else(|| (off == plane.len()).then_some(trailing_cr).flatten())
        .unwrap_or([0, 0]);
    f32::from(u16::from_le_bytes(pair) >> P010_10BIT_EXTRACTION_SHIFT)
}

#[inline]
fn sample_p010_uv10(chroma: P010ChromaLayout<'_>, cx: usize, cy: usize) -> [f32; 2] {
    match chroma {
        P010ChromaLayout::Interleaved {
            uv_plane,
            uv_stride,
            trailing_cr,
            uv_swapped,
        } => {
            let base = cy
                .saturating_mul(uv_stride)
                .saturating_add(cx * CHROMA_PAIR_BYTES);
            let c0 = read_p010_u10_at(uv_plane, base, None);
            let c1 = read_p010_u10_at(uv_plane, base + P010_BYTES_PER_SAMPLE, trailing_cr);
            if uv_swapped { [c1, c0] } else { [c0, c1] }
        }
        P010ChromaLayout::Planar {
            u_plane,
            u_stride,
            v_plane,
            v_stride,
        } => {
            let col_b = cx * P010_BYTES_PER_SAMPLE;
            [
                read_p010_u10_at(
                    u_plane,
                    cy.saturating_mul(u_stride).saturating_add(col_b),
                    None,
                ),
                read_p010_u10_at(
                    v_plane,
                    cy.saturating_mul(v_stride).saturating_add(col_b),
                    None,
                ),
            ]
        }
    }
}

fn decode_p010_sensor_pixel_linear_rec2020(
    input: &P010VideoFrameInput<'_>,
    fx: usize,
    fy: usize,
) -> [f32; RGB_CHANNELS] {
    let y_off = fy
        .saturating_mul(input.y_stride)
        .saturating_add(fx * P010_BYTES_PER_SAMPLE);
    let y10 = read_p010_u10_at(input.y_plane, y_off, None);
    let uv_w = (input.width as usize).div_ceil(CHROMA_SUBSAMPLE).max(1);
    let uv_h = (input.height as usize).div_ceil(CHROMA_SUBSAMPLE).max(1);
    let (cx0, cy0) = ((fx >> 1).min(uv_w - 1), (fy >> 1).min(uv_h - 1));
    let mut uv10 = sample_p010_uv10(input.chroma, cx0, cy0);
    if input.bilinear_chroma {
        let (cx1, cy1) = ((cx0 + 1).min(uv_w - 1), (cy0 + 1).min(uv_h - 1));
        let (wx, wy) = (
            if (fx & 1) != 0 { 0.5_f32 } else { 0.0_f32 },
            if (fy & 1) != 0 { 0.5_f32 } else { 0.0_f32 },
        );
        let east = sample_p010_uv10(input.chroma, cx1, cy0);
        let south = sample_p010_uv10(input.chroma, cx0, cy1);
        let diag = sample_p010_uv10(input.chroma, cx1, cy1);
        uv10 = std::array::from_fn(|i| {
            let top = uv10[i] + (east[i] - uv10[i]) * wx;
            let bot = south[i] + (diag[i] - south[i]) * wx;
            top + (bot - top) * wy
        });
    }
    let (y_u, cb, cr) = if input.full_range {
        (
            y10 / P010_MAX_10BIT_F32,
            (uv10[0] - P010_VIDEO_C_OFFSET) / P010_MAX_10BIT_F32,
            (uv10[1] - P010_VIDEO_C_OFFSET) / P010_MAX_10BIT_F32,
        )
    } else {
        (
            (y10 - P010_VIDEO_Y_OFFSET) / P010_VIDEO_Y_SCALE,
            (uv10[0] - P010_VIDEO_C_OFFSET) / P010_VIDEO_C_SCALE,
            (uv10[1] - P010_VIDEO_C_OFFSET) / P010_VIDEO_C_SCALE,
        )
    };
    let rgb_log = [
        (y_u + P010_BT2020_R_CR * cr).clamp(0.0, 1.0),
        (y_u - P010_BT2020_G_CB * cb - P010_BT2020_G_CR * cr).clamp(0.0, 1.0),
        (y_u + P010_BT2020_B_CB * cb).clamp(0.0, 1.0),
    ];
    match input.transfer {
        LogTransferKind::AcesCctAp1 => {
            let ap1 = rgb_log.map(cube_lut::aces_cct_decode);
            let m = &yuv_log::AP1_TO_REC2020_MATRIX;
            std::array::from_fn(|r| m[r][0] * ap1[0] + m[r][1] * ap1[1] + m[r][2] * ap1[2])
        }
        LogTransferKind::Hlg10Bt2020 => {
            let scaled = rgb_log.map(yuv_log::decode_hlg_bt2408);
            if !input.camera_hlg10_ootf {
                return scaled;
            }
            let norm = scaled.map(|c| (c / yuv_log::HLG_BT2408_DIFFUSE_WHITE_SCALE).max(0.0));
            let ys = REC2020_LUMA_R * norm[0] + REC2020_LUMA_G * norm[1] + REC2020_LUMA_B * norm[2];
            if ys <= 0.0 {
                return [0.0; RGB_CHANNELS];
            }
            let gain =
                (P010_HLG10_CAMERA_OOTF_EXP * ys.log2()).exp2() * P010_HLG10_CAMERA_OOTF_GAIN;
            norm.map(|c| c * gain)
        }
        LogTransferKind::AppleLogBt2020 => rgb_log.map(yuv_log::decode_apple_log_channel),
    }
}

pub(super) fn estimate_p010_global_airlight(
    env: &P010DispatchEnv<'_>,
) -> Option<[f32; RGB_CHANNELS]> {
    if !env.multi_tile || !env.grade_recipe.has_active_guided_dehaze() {
        return None;
    }
    let (w, h) = (env.input.width, env.input.height);
    if w == 0 || h == 0 {
        return None;
    }
    let step = w.max(h).div_ceil(GLOBAL_AIRLIGHT_SAMPLE_MAX_EDGE).max(1);
    let sample_w = w.div_ceil(step).max(1);
    let sample_h = h.div_ceil(step).max(1);
    let (max_x, max_y) = (
        (w as usize).saturating_sub(1),
        (h as usize).saturating_sub(1),
    );
    let mut sampled = Vec::with_capacity((sample_w as usize).saturating_mul(sample_h as usize));
    for sy in 0..sample_h {
        let fy = (sy.saturating_mul(step) as usize).min(max_y);
        for sx in 0..sample_w {
            let fx = (sx.saturating_mul(step) as usize).min(max_x);
            sampled.push(decode_p010_sensor_pixel_linear_rec2020(env.input, fx, fy));
        }
    }
    let cfg = env.grade_recipe.guided_dehaze_config();
    let scaled_radius = if cfg.patch_radius == 0 {
        0
    } else {
        (cfg.patch_radius / (step as usize).max(1)).max(1)
    };
    estimate_global_airlight_for_owned_float_plane_with_radius(
        sampled,
        sample_w,
        sample_h,
        &env.grade_recipe,
        env.base_u.negative_scan_config(),
        Some(scaled_radius),
    )
}
