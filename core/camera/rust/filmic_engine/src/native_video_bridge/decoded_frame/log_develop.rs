//! Unbounded `Linear Rec.2020 (D65)` (`SceneLinearRec2020`) post-development path for hardware
//! 10-bit Log (`HLG10` `BT.2020`) `MediaCodec` decoded frames (`S60.2`), delegating `Y'CbCr` ->
//! `Linear Rec.2020` SIMD decode + rotation to [`yuv_log::decode_log_yuv420_to_linear_rec2020_into`].

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use wide::f32x8;

use super::{DecodedFrameFormat, DecodedSampleBits, DecodedYuvMatrix};
use crate::{
    constants::{RGB_CHANNELS, Stopwatch},
    gpu_compute_kernels::P010Rotation,
    gpu_compute_pipeline::{P010ChromaLayout, P010VideoFrameInput},
    native_video_bridge::{
        video_scratch::{
            resolve_video_frame_recipe_and_stock_cached, resolve_video_frame_reframe_cached,
        },
        yuv_encode::{ResolvedSemiPlanarTarget, scatter_semi_planar_frame_into_target},
    },
    pipeline::grading::{
        ensure_compute_pipeline_ready,
        extensions::{has_pregrade_spatial_edits, resolve_stock_and_blended_lut},
        grade_p010_frame_to_rgb8_gpu, grade_scene_rec2020_plane_into_or_fallback,
        is_hardware_gpu_device, try_get_compute_pipeline,
    },
    video_pipeline::{LogTransferKind, VideoFrameReframe, prepare_log_video_frame_recipe},
    yuv_preview::YuvPlane,
};

const P010_LUMA_PIXEL_STRIDE: usize = 2;
const P010_SEMIPLANAR_CHROMA_STRIDE: usize = 4;
const P010_PLANAR_CHROMA_STRIDE: usize = 2;
const P010_INTERLEAVED_CR_OFFSET: usize = 2;
#[cfg(not(target_arch = "wasm32"))]
const OOTF_PAR_CHUNK_PIXELS: usize = 4096;
const REFRAME_SIMD_LANES: usize = 8;
const REFRAME_HALF: f32 = 0.5;
const REFRAME_LANE_OFFSETS: [f32; REFRAME_SIMD_LANES] = [0.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5];

/// Largest pooled `Linear Rec.2020` float buffer retained between clip developments (4K pixels).
const MAX_RETAINED_DEVELOP_REC2020_PIXELS: usize = 3840 * 2160;

/// ITU-R BT.2020 non-constant-luminance weights (`Kr = 0.2627`, `Kg = 0.6780`, `Kb = 0.0593`).
const BT2020_LUMA_R: f32 = 0.2627;
const BT2020_LUMA_G: f32 = 0.6780;
const BT2020_LUMA_B: f32 = 0.0593;

/// ITU-R BT.2100 Table 5 Note 5f HLG OOTF system gamma (`1.2` at `1000 cd/m²`) minus `1.0`.
const HLG10_CAMERA_OOTF_EXPONENT: f32 = 0.2;

/// Inverse of [`yuv_log::HLG_BT2408_DIFFUSE_WHITE_SCALE`] (`1.0 / 3.7741175`), recovering `[0, 1]`
/// inverse-OETF scene light from `decode_hlg_bt2408` output.
const INV_HLG_BT2408_DIFFUSE_WHITE_SCALE: f32 = 1.0 / yuv_log::HLG_BT2408_DIFFUSE_WHITE_SCALE;

/// Anchors Camera2 `DynamicRangeProfiles.HLG10` `75%` HLG reference diffuse white
/// (`inv_oetf(0.75)^1.2 = 0.20312`) to `0.50` scene-linear (`srgb_to_linear(0.75) = 0.522`),
/// matching the live SDR viewfinder tone curve 1:1 across shadows/midtones/walls while
/// preserving `2.46` scene-linear (`+3.8 EV`) of smooth specular highlight headroom at `100%` HLG.
const CAMERA_HLG10_OOTF_MIDGREY_GAIN: f32 = 2.461_6;

/// Pooled upright `Linear Rec.2020` working buffer reused across frames of a Log clip development.
static DEVELOP_REC2020_POOL: std::sync::Mutex<Vec<[f32; RGB_CHANNELS]>> =
    std::sync::Mutex::new(Vec::new());

/// Pooled source-copy / rotation-transpose scratch buffer reused across Log clip frames so
/// `90°` / `270°` rotated decode and in-place bilinear reframing allocate zero heap memory after
/// frame 0.
static DEVELOP_REC2020_REFRAME_POOL: std::sync::Mutex<Vec<[f32; RGB_CHANNELS]>> =
    std::sync::Mutex::new(Vec::new());

const OOTF_LUT_STEPS: usize = 1024;
const OOTF_LUT_LEN: usize = OOTF_LUT_STEPS + 1;
const OOTF_LUT_MAX_YS: f32 = 2.0;
const OOTF_LUT_MIN_YS: f32 = 4.0 / 1024.0;
const OOTF_LUT_SCALE: f32 = 512.0;

fn hlg10_ootf_gain_lut() -> &'static [f32; OOTF_LUT_LEN] {
    static LUT: std::sync::OnceLock<[f32; OOTF_LUT_LEN]> = std::sync::OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|idx| {
            if idx == 0 {
                0.0
            } else {
                let ys = f32::from(u16::try_from(idx).unwrap_or(u16::MAX)) / OOTF_LUT_SCALE;
                ys.powf(HLG10_CAMERA_OOTF_EXPONENT) * CAMERA_HLG10_OOTF_MIDGREY_GAIN
            }
        })
    })
}

#[inline]
fn eval_hlg10_ootf_gain(ys: f32, lut: &[f32; OOTF_LUT_LEN]) -> f32 {
    if (OOTF_LUT_MIN_YS..OOTF_LUT_MAX_YS).contains(&ys) {
        let scaled = ys * OOTF_LUT_SCALE;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "scaled is finite in [2.0, 1024.0), so integer index lies in 2..1024"
        )]
        let idx = scaled as usize;
        let idx_f = f32::from(u16::try_from(idx).unwrap_or(0));
        let frac = scaled - idx_f;
        let g0 = lut[idx];
        g0 + (lut[idx + 1] - g0) * frac
    } else {
        ys.powf(HLG10_CAMERA_OOTF_EXPONENT) * CAMERA_HLG10_OOTF_MIDGREY_GAIN
    }
}

fn calibrate_hlg10_chunk(chunk: &mut [[f32; RGB_CHANNELS]], lut: &[f32; OOTF_LUT_LEN]) {
    for px in chunk {
        let r = (px[0] * INV_HLG_BT2408_DIFFUSE_WHITE_SCALE).max(0.0);
        let g = (px[1] * INV_HLG_BT2408_DIFFUSE_WHITE_SCALE).max(0.0);
        let b = (px[2] * INV_HLG_BT2408_DIFFUSE_WHITE_SCALE).max(0.0);
        let ys = BT2020_LUMA_R * r + BT2020_LUMA_G * g + BT2020_LUMA_B * b;
        if ys > 0.0 {
            let gain = eval_hlg10_ootf_gain(ys, lut);
            *px = [r * gain, g * gain, b * gain];
        } else {
            *px = [0.0; RGB_CHANNELS];
        }
    }
}

/// Applies the ITU-R BT.2100 pure-luminance HLG OOTF (`Y_s^0.2`, preserving exact `BT.2020`
/// `R : G : B` chromaticity ratios) scaled by [`CAMERA_HLG10_OOTF_MIDGREY_GAIN`] (`2.461_6`),
/// calibrating Camera2 `HLG10` `75%` reference diffuse white (`E' = 0.75`) to `0.50` scene-linear.
fn calibrate_camera_hlg10_ootf_in_place(plane: &mut [[f32; RGB_CHANNELS]]) {
    let lut = hlg10_ootf_gain_lut();
    #[cfg(not(target_arch = "wasm32"))]
    if plane.len() >= crate::cpu_reference::MIN_CPU_PARALLEL_PIXELS {
        plane
            .par_chunks_mut(OOTF_PAR_CHUNK_PIXELS)
            .for_each(|chunk| calibrate_hlg10_chunk(chunk, lut));
        return;
    }
    calibrate_hlg10_chunk(plane, lut);
}

/// Extracts the direct GPU `P010` chroma layout when `src_planes` is semi-planar interleaved
/// `CbCr` (`v.ptr == u.ptr + 2`), semi-planar `CrCb` (`u.ptr == v.ptr + 2`, both handling Android
/// `Image.Plane`'s 2-byte-trimmed trailing companion slice), or planar 10-bit `U`/`V` (`pixel_stride == 2`).
pub(crate) fn resolve_gpu_p010_chroma<'a>(
    src_planes: [YuvPlane<'a>; 3],
    format: &DecodedFrameFormat,
) -> Option<P010ChromaLayout<'a>> {
    if format.bits != DecodedSampleBits::TenInSixteen || format.matrix != DecodedYuvMatrix::Bt2020 {
        return None;
    }
    let [y, u, v] = src_planes;
    if y.pixel_stride != P010_LUMA_PIXEL_STRIDE {
        return None;
    }
    let uv_w = (format.width as usize).div_ceil(2);
    let uv_h = (format.height as usize).div_ceil(2);
    if u.pixel_stride == P010_SEMIPLANAR_CHROMA_STRIDE
        && v.pixel_stride == P010_SEMIPLANAR_CHROMA_STRIDE
        && u.row_stride == v.row_stride
    {
        let u_addr = u.data.as_ptr().addr();
        let v_addr = v.data.as_ptr().addr();
        let semi_planar = if v_addr == u_addr.wrapping_add(P010_INTERLEAVED_CR_OFFSET) {
            Some((u, v, false))
        } else if u_addr == v_addr.wrapping_add(P010_INTERLEAVED_CR_OFFSET) {
            Some((v, u, true))
        } else {
            None
        };
        if let Some((lead, companion, uv_swapped)) = semi_planar {
            let uv_needed = lead
                .row_stride
                .checked_mul(uv_h.saturating_sub(1))?
                .checked_add(uv_w.checked_mul(P010_SEMIPLANAR_CHROMA_STRIDE)?)?;
            if lead.data.len() < uv_needed.saturating_sub(P010_INTERLEAVED_CR_OFFSET) {
                return None;
            }
            let trailing_cr = if lead.data.len() < uv_needed {
                let tail_off = uv_needed.checked_sub(P010_SEMIPLANAR_CHROMA_STRIDE)?;
                let slice = companion
                    .data
                    .get(tail_off..tail_off + P010_INTERLEAVED_CR_OFFSET)?;
                Some([slice[0], slice[1]])
            } else {
                None
            };
            return Some(P010ChromaLayout::Interleaved {
                uv_plane: lead.data,
                uv_stride: lead.row_stride,
                trailing_cr,
                uv_swapped,
            });
        }
    }
    if u.pixel_stride == P010_PLANAR_CHROMA_STRIDE && v.pixel_stride == P010_PLANAR_CHROMA_STRIDE {
        return Some(P010ChromaLayout::Planar {
            u_plane: u.data,
            u_stride: u.row_stride,
            v_plane: v.data,
            v_stride: v.row_stride,
        });
    }
    None
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "frame coordinates fit inside f32 mantissa and are clamped to 0..=width-1"
)]
fn sample_reframe_rec2020_row(
    row_lo: &[[f32; RGB_CHANNELS]],
    row_hi: &[[f32; RGB_CHANNELS]],
    dst_row: &mut [[f32; RGB_CHANNELS]],
    (x0, inv_zoom, max_x): (f32, f32, f32),
    (fy, rem_row): (f32, f32),
) {
    let max_col = row_lo.len().saturating_sub(1);
    let one_v = f32x8::ONE;
    let zero_v = f32x8::ZERO;
    let half_v = f32x8::splat(REFRAME_HALF);
    let x0_v = f32x8::splat(x0);
    let inv_zoom_v = f32x8::splat(inv_zoom);
    let max_x_v = f32x8::splat(max_x);
    let fy_v = f32x8::splat(fy);
    let rem_row_v = f32x8::splat(rem_row);
    let lane_v = f32x8::from(REFRAME_LANE_OFFSETS);

    let (dst_blocks, dst_tail) = dst_row.as_chunks_mut::<REFRAME_SIMD_LANES>();
    for (blk_idx, out_blk) in dst_blocks.iter_mut().enumerate() {
        let base_v = f32x8::splat((blk_idx * REFRAME_SIMD_LANES) as f32);
        let sx_v = ((base_v + lane_v) * inv_zoom_v + x0_v - half_v)
            .max(zero_v)
            .min(max_x_v);
        let sx_floor_v = sx_v.floor();
        let col_frac_v = sx_v - sx_floor_v;
        let rem_col_v = one_v - col_frac_v;
        let floor_arr = sx_floor_v.to_array();
        let x_lo: [usize; REFRAME_SIMD_LANES] =
            std::array::from_fn(|lane| (floor_arr[lane] as usize).min(max_col));
        let x_hi: [usize; REFRAME_SIMD_LANES] =
            std::array::from_fn(|lane| (x_lo[lane] + 1).min(max_col));
        let interp_channel = |ch: usize| -> [f32; REFRAME_SIMD_LANES] {
            let lo_lo = f32x8::from(std::array::from_fn(|lane| row_lo[x_lo[lane]][ch]));
            let lo_hi = f32x8::from(std::array::from_fn(|lane| row_lo[x_hi[lane]][ch]));
            let hi_lo = f32x8::from(std::array::from_fn(|lane| row_hi[x_lo[lane]][ch]));
            let hi_hi = f32x8::from(std::array::from_fn(|lane| row_hi[x_hi[lane]][ch]));
            let top = lo_lo.mul_add(rem_col_v, lo_hi * col_frac_v);
            let bot = hi_lo.mul_add(rem_col_v, hi_hi * col_frac_v);
            top.mul_add(rem_row_v, bot * fy_v).to_array()
        };
        let r_arr = interp_channel(0);
        let g_arr = interp_channel(1);
        let b_arr = interp_channel(2);
        *out_blk = std::array::from_fn(|lane| [r_arr[lane], g_arr[lane], b_arr[lane]]);
    }

    let tail_start = dst_blocks.len() * REFRAME_SIMD_LANES;
    for (offset, dst_px) in dst_tail.iter_mut().enumerate() {
        let dx = tail_start + offset;
        let sx = (x0 + ((dx as f32) + REFRAME_HALF) * inv_zoom - REFRAME_HALF).clamp(0.0, max_x);
        let x_lo = (sx.floor() as usize).min(max_col);
        let x_hi = (x_lo + 1).min(max_col);
        let fx = sx - (x_lo as f32);
        let rem_col = 1.0 - fx;
        let p00 = row_lo[x_lo];
        let p01 = row_lo[x_hi];
        let p10 = row_hi[x_lo];
        let p11 = row_hi[x_hi];
        *dst_px = std::array::from_fn(|ch| {
            let top = p00[ch].mul_add(rem_col, p01[ch] * fx);
            let bot = p10[ch].mul_add(rem_col, p11[ch] * fx);
            top.mul_add(rem_row, bot * fy)
        });
    }
}

/// Applies a subpixel bilinear crop & pan [`VideoFrameReframe`] in place over an upright
/// unbounded `Linear Rec.2020 (D65)` float plane prior to grading, preserving scene-linear HDR
/// headroom, crisp native `1:1` film grain, and full-frame optical `cos^4` vignetting.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "video frame dimensions fit inside f32 mantissa; sample rows are clamped to 0..height"
)]
pub(crate) fn apply_reframe_bilinear_rec2020_in_place(
    plane: &mut [[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    reframe: VideoFrameReframe,
) {
    let clean = reframe.sanitized();
    if width <= 1 || height <= 1 || clean.is_identity() {
        return;
    }
    let w = width as usize;
    let h = height as usize;
    let required = w.saturating_mul(h);
    if plane.len() < required {
        return;
    }
    let mut src = std::mem::take(
        &mut *DEVELOP_REC2020_REFRAME_POOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    src.resize(required, [0.0; RGB_CHANNELS]);
    src[..required].copy_from_slice(&plane[..required]);

    let w_f = width as f32;
    let h_f = height as f32;
    let inv_zoom = 1.0 / clean.crop_zoom;
    let win_w = w_f * inv_zoom;
    let win_h = h_f * inv_zoom;
    let x0 = REFRAME_HALF * (w_f - win_w) * (1.0 + clean.pan_x);
    let y0 = REFRAME_HALF * (h_f - win_h) * (1.0 + clean.pan_y);
    let max_x = (w - 1) as f32;
    let max_y = (h - 1) as f32;
    let max_row = h - 1;

    let sample_row = |(dy, dst_row): (usize, &mut [[f32; RGB_CHANNELS]])| {
        let sy = (y0 + ((dy as f32) + REFRAME_HALF) * inv_zoom - REFRAME_HALF).clamp(0.0, max_y);
        let y_lo = (sy.floor() as usize).min(max_row);
        let y_hi = (y_lo + 1).min(max_row);
        let fy = sy - (y_lo as f32);
        let rem_row = 1.0 - fy;
        let row_lo = &src[y_lo * w..(y_lo + 1) * w];
        let row_hi = &src[y_hi * w..(y_hi + 1) * w];
        sample_reframe_rec2020_row(
            row_lo,
            row_hi,
            dst_row,
            (x0, inv_zoom, max_x),
            (fy, rem_row),
        );
    };

    if super::should_reframe_parallel(required) {
        #[cfg(not(target_arch = "wasm32"))]
        plane[..required]
            .par_chunks_exact_mut(w)
            .enumerate()
            .for_each(sample_row);
    } else {
        plane[..required]
            .chunks_exact_mut(w)
            .enumerate()
            .for_each(sample_row);
    }

    if src.capacity() <= MAX_RETAINED_DEVELOP_REC2020_PIXELS {
        *DEVELOP_REC2020_REFRAME_POOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = src;
    }
}

fn decode_log_planes_into_rec2020(
    src_planes: [YuvPlane<'_>; 3],
    format: &DecodedFrameFormat,
    log_kind: LogTransferKind,
    rec2020: &mut [[f32; RGB_CHANNELS]],
) -> bool {
    let spec = format.as_yuv_log_spec();
    if format.quarter_turns_cw() % 2 == 1 {
        let mut rotate_scratch = std::mem::take(
            &mut *DEVELOP_REC2020_REFRAME_POOL
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        let ok = yuv_log::decode_log_yuv420_to_linear_rec2020_with_scratch(
            src_planes,
            &spec,
            log_kind,
            rec2020,
            &mut rotate_scratch,
        );
        if rotate_scratch.capacity() <= MAX_RETAINED_DEVELOP_REC2020_PIXELS {
            *DEVELOP_REC2020_REFRAME_POOL
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = rotate_scratch;
        }
        ok
    } else {
        yuv_log::decode_log_yuv420_to_linear_rec2020_into(src_planes, &spec, log_kind, rec2020)
    }
}

/// Fast single-submission hardware-GPU path developing a 10-bit `P010` Log frame (`CbCr`, `CrCb`,
/// or planar, including `0/90/180/270°` rotation, bilinear `reframe`, and `horizon_keystone`)
/// straight into `MediaCodec` `NV12` / `NV21` encoder planes (`1.5 B/px` readback, zero `RGB8` copy).
///
/// # Safety
/// `target` must point to live, exclusively writable, disjoint encoder `Y` and `UV`/`VU` planes.
pub(super) unsafe fn try_develop_log_frame_into_nv12_gpu(
    src_planes: [YuvPlane<'_>; 3],
    format: &DecodedFrameFormat,
    log_kind: LogTransferKind,
    recipe_json: &str,
    stock_name: Option<&str>,
    frame_index: u64,
    target: ResolvedSemiPlanarTarget,
) -> Option<f64> {
    let chroma = resolve_gpu_p010_chroma(src_planes, format)?;
    let (base_recipe, stock_id) =
        resolve_video_frame_recipe_and_stock_cached(recipe_json, stock_name, frame_index);
    let reframe = resolve_video_frame_reframe_cached(recipe_json, stock_name, frame_index);
    let frame_recipe = prepare_log_video_frame_recipe(&base_recipe, frame_index);
    if has_pregrade_spatial_edits(&frame_recipe) || frame_recipe.has_active_local_mask_overlays() {
        return None;
    }
    ensure_compute_pipeline_ready();
    let (pipeline, backend_name) = try_get_compute_pipeline()?;
    if !is_hardware_gpu_device(pipeline.device()) {
        return None;
    }
    let (Ok(dst_w), Ok(dst_h)) = (
        u32::try_from(target.dst_width),
        u32::try_from(target.dst_height),
    ) else {
        log::debug!("chained GPU P010->NV12 skipped: destination dimensions exceed u32");
        return None;
    };
    let mut effective_recipe = frame_recipe.for_raw_input();
    let (_resolved_stock_id, resolved_lut) =
        resolve_stock_and_blended_lut(&mut effective_recipe, stock_id, None);
    let input = P010VideoFrameInput {
        width: format.width,
        height: format.height,
        y_plane: src_planes[0].data,
        y_stride: src_planes[0].row_stride,
        chroma,
        transfer: log_kind,
        full_range: format.full_range,
        bilinear_chroma: true,
        rotation: P010Rotation::from_quarter_turns_cw(format.quarter_turns_cw()),
        camera_hlg10_ootf: log_kind == LogTransferKind::Hlg10Bt2020,
        reframe,
    };
    let gpu_sw = Stopwatch::start();
    match pipeline.develop_p010_frame_to_nv12(
        &input,
        &effective_recipe,
        resolved_lut.as_slice(),
        (dst_w, dst_h),
        target.swap_chroma_uv,
        |nv12_bytes| {
            // SAFETY: Upheld by the caller per this function's contract.
            unsafe { scatter_semi_planar_frame_into_target(nv12_bytes, target) };
        },
    ) {
        Ok(()) => {
            log::trace!(
                "developed MediaCodec P010 log frame {frame_index} to NV12 on {backend_name}"
            );
            Some(gpu_sw.elapsed_ms_f64())
        }
        Err(err) => {
            log::debug!("chained GPU develop_p010_frame_to_nv12 fallback on {backend_name}: {err}");
            None
        }
    }
}

/// Decodes a hardware Log `Y'CbCr` frame into upright unbounded `Linear Rec.2020 (D65)` and grades
/// it into `dst_rgb` (`upright_w × upright_h × 3`) through `SceneLinearRec2020`, returning
/// `(convert_ms, grade_ms)` on success.
pub(super) fn convert_and_grade_log_frame_into_rgb(
    src_planes: [YuvPlane<'_>; 3],
    format: &DecodedFrameFormat,
    log_kind: LogTransferKind,
    recipe_json: &str,
    stock_name: Option<&str>,
    frame_index: u64,
    dst_rgb: &mut [u8],
) -> Option<(f64, f64)> {
    let (upright_w, upright_h) = format.upright_dimensions();
    let total_pixels = (upright_w as usize).saturating_mul(upright_h as usize);
    let required_rgb = total_pixels.saturating_mul(RGB_CHANNELS);
    if total_pixels == 0 || dst_rgb.len() < required_rgb {
        return None;
    }

    let (base_recipe, stock_id) =
        resolve_video_frame_recipe_and_stock_cached(recipe_json, stock_name, frame_index);
    let reframe = resolve_video_frame_reframe_cached(recipe_json, stock_name, frame_index);
    let frame_recipe = prepare_log_video_frame_recipe(&base_recipe, frame_index);

    if let Some(chroma) = resolve_gpu_p010_chroma(src_planes, format) {
        let gpu_sw = Stopwatch::start();
        let input = P010VideoFrameInput {
            width: format.width,
            height: format.height,
            y_plane: src_planes[0].data,
            y_stride: src_planes[0].row_stride,
            chroma,
            transfer: log_kind,
            full_range: format.full_range,
            bilinear_chroma: true,
            rotation: P010Rotation::from_quarter_turns_cw(format.quarter_turns_cw()),
            camera_hlg10_ootf: log_kind == LogTransferKind::Hlg10Bt2020,
            reframe,
        };
        if let Some(backend) = grade_p010_frame_to_rgb8_gpu(
            &input,
            &mut dst_rgb[..required_rgb],
            &frame_recipe,
            None,
            stock_id,
        ) {
            log::trace!("developed MediaCodec P010 log frame {frame_index} directly on {backend}");
            return Some((0.0, gpu_sw.elapsed_ms_f64()));
        }
    }

    let mut rec2020 = std::mem::take(
        &mut *DEVELOP_REC2020_POOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    rec2020.resize(total_pixels, [0.0; RGB_CHANNELS]);

    let convert_sw = Stopwatch::start();
    let converted = decode_log_planes_into_rec2020(src_planes, format, log_kind, &mut rec2020);
    if converted && log_kind == LogTransferKind::Hlg10Bt2020 {
        calibrate_camera_hlg10_ootf_in_place(&mut rec2020[..total_pixels]);
    }
    if converted && !reframe.is_identity() {
        apply_reframe_bilinear_rec2020_in_place(
            &mut rec2020[..total_pixels],
            upright_w,
            upright_h,
            reframe,
        );
    }
    let convert_ms = convert_sw.elapsed_ms_f64();

    let timing = if converted {
        let grade_sw = Stopwatch::start();
        let execution_backend = grade_scene_rec2020_plane_into_or_fallback(
            &rec2020[..total_pixels],
            &mut dst_rgb[..required_rgb],
            (upright_w, upright_h),
            &frame_recipe,
            None,
            stock_id,
            None,
        );
        log::trace!("developed MediaCodec log frame {frame_index} via {execution_backend}");
        Some((convert_ms, grade_sw.elapsed_ms_f64()))
    } else {
        None
    };

    if rec2020.capacity() <= MAX_RETAINED_DEVELOP_REC2020_PIXELS {
        *DEVELOP_REC2020_POOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = rec2020;
    }
    timing
}
