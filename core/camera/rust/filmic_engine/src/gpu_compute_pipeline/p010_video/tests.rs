use super::{planes::OPAQUE_ALPHA_U8, *};
use crate::{
    constants::P010_10BIT_EXTRACTION_SHIFT,
    native_video_bridge::develop_session::rgb10_to_ycbcr10_video,
    presets::{FilmStockId, get_preset_lut_33},
    video_pipeline::encode_linear_rec2020_pixel_to_log_rgb10,
};

const TEST_W: u32 = 128;
const TEST_H: u32 = 96;
const FORCED_BINDING_LIMIT: u64 = 64 * 64 * 16;
const STRIDE_PAD_BYTES: usize = 16;
const SENTINEL_PAD_BYTE: u8 = 0x5A;
const MAX_CPU_PARITY_MEAN_LSB: f32 = 2.0;
const MAX_TILED_PARITY_LSB: u8 = 1;

#[expect(
    clippy::cast_precision_loss,
    reason = "small test dimensions fit exact f32"
)]
fn build_p010_fixture(
    transfer: LogTransferKind,
) -> (Vec<[f32; 3]>, Vec<u8>, usize, Vec<u8>, usize) {
    let (w, h) = (TEST_W as usize, TEST_H as usize);
    let (y_stride, uv_stride) = (
        w * 2 + STRIDE_PAD_BYTES,
        w.div_ceil(2) * 4 + STRIDE_PAD_BYTES,
    );
    let (mut y_p, mut uv_p) = (
        vec![0_u8; y_stride * h],
        vec![0_u8; uv_stride * h.div_ceil(2)],
    );
    let mut rec = vec![[0.0_f32; 3]; w * h];
    for py in 0..h {
        for px in 0..w {
            let (bx, by) = (
                ((px / 2) * 2) as f32 / w as f32,
                ((py / 2) * 2) as f32 / h as f32,
            );
            let lin = [
                0.04 + 1.8 * bx + 0.25 * by,
                0.05 + 1.1 * by + 0.30 * (1.0 - bx),
                0.03 + 0.9 * (1.0 - by) + 0.40 * bx,
            ];
            rec[py * w + px] = lin;
            let ycc =
                rgb10_to_ycbcr10_video(encode_linear_rec2020_pixel_to_log_rgb10(lin, transfer));
            let y0 = py * y_stride + px * 2;
            y_p[y0..y0 + 2].copy_from_slice(&(ycc[0] << P010_10BIT_EXTRACTION_SHIFT).to_le_bytes());
            if (px & 1) == 0 && (py & 1) == 0 {
                let u0 = (py / 2) * uv_stride + (px / 2) * 4;
                uv_p[u0..u0 + 2]
                    .copy_from_slice(&(ycc[1] << P010_10BIT_EXTRACTION_SHIFT).to_le_bytes());
                uv_p[u0 + 2..u0 + 4]
                    .copy_from_slice(&(ycc[2] << P010_10BIT_EXTRACTION_SHIFT).to_le_bytes());
            }
        }
    }
    (rec, y_p, y_stride, uv_p, uv_stride)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small test pixel count fits cleanly in f32"
)]
fn assert_p010_transfer_parity(
    pipeline: &FilmicComputePipeline,
    recipe: &FilmRecipe,
    lut: &[f32],
    transfer: LogTransferKind,
) {
    let (rec, y_p, y_s, uv_p, uv_s) = build_p010_fixture(transfer);
    let input = P010VideoFrameInput {
        width: TEST_W,
        height: TEST_H,
        y_plane: &y_p,
        y_stride: y_s,
        chroma: P010ChromaLayout::Interleaved {
            uv_plane: &uv_p,
            uv_stride: uv_s,
            trailing_cr: None,
            uv_swapped: false,
        },
        transfer,
        full_range: false,
        bilinear_chroma: true,
        rotation: P010Rotation::Deg0,
        camera_hlg10_ootf: false,
        reframe: VideoFrameReframe::IDENTITY,
    };
    let dst_row = (TEST_W as usize) * BGRA_CHANNELS;
    let dst_stride = dst_row + STRIDE_PAD_BYTES;
    let mut untiled = vec![SENTINEL_PAD_BYTE; dst_stride * (TEST_H as usize)];
    let mut tiled = vec![SENTINEL_PAD_BYTE; dst_stride * (TEST_H as usize)];
    pipeline
        .develop_p010_frame_to_bgra8(&input, recipe, Some(lut), &mut untiled, dst_stride)
        .expect("untiled");
    pipeline
        .develop_p010_frame_to_bgra8_with_limit(
            &input,
            recipe,
            Some(lut),
            &mut tiled,
            dst_stride,
            FORCED_BINDING_LIMIT,
        )
        .expect("tiled");
    let ref_rgb = pipeline
        .process_scene_rec2020_plane_with_noise(&rec, TEST_W, TEST_H, recipe, Some(lut), None)
        .expect("ref");
    let (mut max_tiled, mut sum_ref, mut total_ch) = (0_u8, 0_u64, 0_u64);
    for row in 0..(TEST_H as usize) {
        let (u_row, t_row) = (
            &untiled[row * dst_stride..(row + 1) * dst_stride],
            &tiled[row * dst_stride..(row + 1) * dst_stride],
        );
        assert!(
            u_row[dst_row..].iter().all(|&b| b == SENTINEL_PAD_BYTE)
                && t_row[dst_row..].iter().all(|&b| b == SENTINEL_PAD_BYTE)
        );
        for col in 0..(TEST_W as usize) {
            let (u_px, t_px) = (
                &u_row[col * 4..(col + 1) * 4],
                &t_row[col * 4..(col + 1) * 4],
            );
            assert_eq!((u_px[3], t_px[3]), (OPAQUE_ALPHA_U8, OPAQUE_ALPHA_U8));
            for ch in 0..4 {
                max_tiled = max_tiled.max(u_px[ch].abs_diff(t_px[ch]));
            }
            let r0 = (row * (TEST_W as usize) + col) * 3;
            sum_ref += u64::from(u_px[2].abs_diff(ref_rgb[r0]))
                + u64::from(u_px[1].abs_diff(ref_rgb[r0 + 1]))
                + u64::from(u_px[0].abs_diff(ref_rgb[r0 + 2]));
            total_ch += 3;
        }
    }
    assert!(
        max_tiled <= MAX_TILED_PARITY_LSB,
        "{transfer:?}: tiled max diff {max_tiled}"
    );
    assert!(
        (sum_ref as f32) / (total_ch as f32) <= MAX_CPU_PARITY_MEAN_LSB,
        "{transfer:?}: mean diff too high"
    );
}

#[test]
fn gpu_p010_video_matches_scene_linear_grade_across_transfers_and_tiled_parity() {
    let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let lut = get_preset_lut_33(FilmStockId::Golden200).expect("Golden200 LUT");
    let recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        contrast: 1.12,
        saturation: 1.08,
        clarity: 0.25,
        halation_amount: 0.20,
        vignette_amount: 0.25,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    for t in [
        LogTransferKind::AcesCctAp1,
        LogTransferKind::Hlg10Bt2020,
        LogTransferKind::AppleLogBt2020,
    ] {
        assert_p010_transfer_parity(&pipeline, &recipe, &lut, t);
    }
}

fn assert_p010_rotation_parity(
    pipeline: &FilmicComputePipeline,
    full_in: &P010VideoFrameInput<'_>,
    lut: &[f32],
    rgb_len: usize,
) {
    let flat_recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        clarity: 0.0,
        halation_amount: 0.0,
        vignette_amount: 0.0,
        denoise_chroma: 0.0,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let mut base0 = vec![0_u8; rgb_len];
    pipeline
        .develop_p010_frame_to_rgb8(full_in, &flat_recipe, Some(lut), &mut base0)
        .expect("rot0");
    let (w, h) = (TEST_W as usize, TEST_H as usize);
    for rot in [
        P010Rotation::Deg90,
        P010Rotation::Deg180,
        P010Rotation::Deg270,
    ] {
        let rot_in = P010VideoFrameInput {
            rotation: rot,
            ..*full_in
        };
        let mut got = vec![0_u8; rgb_len];
        pipeline
            .develop_p010_frame_to_rgb8(&rot_in, &flat_recipe, Some(lut), &mut got)
            .expect("rotated rgb8");
        let (uw, uh) = rot.upright_dimensions(TEST_W, TEST_H);
        for oy in 0..(uh as usize) {
            for ox in 0..(uw as usize) {
                let (sx, sy) = match rot {
                    P010Rotation::Deg90 => (oy, h - 1 - ox),
                    P010Rotation::Deg180 => (w - 1 - ox, h - 1 - oy),
                    P010Rotation::Deg270 => (w - 1 - oy, ox),
                    P010Rotation::Deg0 => (ox, oy),
                };
                let g0 = (oy * (uw as usize) + ox) * 3;
                let s0 = (sy * w + sx) * 3;
                for ch in 0..3 {
                    // Independent R2-TPDF dither at `(ox, oy)` vs `(sx, sy)` can differ by at most 2 LSB.
                    assert!(
                        got[g0 + ch].abs_diff(base0[s0 + ch]) <= 2,
                        "rotation {rot:?} pixel mismatch at ({ox},{oy}) ch={ch}: got={} want={}",
                        got[g0 + ch],
                        base0[s0 + ch]
                    );
                }
            }
        }
    }
}

fn assert_hlg10_camera_ootf_parity(
    pipeline: &FilmicComputePipeline,
    rec: &[[f32; 3]],
    recipe: &FilmRecipe,
    lut: &[f32],
    rgb_full: &[u8],
) {
    let inv_white = 1.0 / yuv_log::HLG_BT2408_DIFFUSE_WHITE_SCALE;
    let rec_ootf: Vec<[f32; 3]> = rec
        .iter()
        .map(|&[r, g, b]| {
            let (rn, gn, bn) = (
                (r * inv_white).max(0.0),
                (g * inv_white).max(0.0),
                (b * inv_white).max(0.0),
            );
            let ys = 0.2627 * rn + 0.6780 * gn + 0.0593 * bn;
            if ys > 0.0 {
                let gain = ys.powf(0.2) * 2.461_6;
                [rn * gain, gn * gain, bn * gain]
            } else {
                [0.0; 3]
            }
        })
        .collect();
    let expected_graded = pipeline
        .process_scene_rec2020_plane_with_noise(&rec_ootf, TEST_W, TEST_H, recipe, Some(lut), None)
        .expect("expected graded ootf");
    let diff_sum: u32 = rgb_full
        .iter()
        .zip(expected_graded.iter())
        .map(|(&a, &b)| u32::from(a.abs_diff(b)))
        .sum();
    let count_u32 = u32::try_from(rgb_full.len()).expect("test rgb fits u32");
    let mean_ootf = f64::from(diff_sum) / f64::from(count_u32);
    assert!(
        mean_ootf <= f64::from(MAX_CPU_PARITY_MEAN_LSB),
        "GPU HLG10 OOTF + VideoFast mean delta too high: {mean_ootf}"
    );
}

#[test]
fn gpu_p010_rgb8_matches_rotations_hlg10_ootf_trimmed_android_uv_and_planar_uv() {
    let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let (rec, y_p, y_s, uv_p, uv_s) = build_p010_fixture(LogTransferKind::Hlg10Bt2020);
    let lut = get_preset_lut_33(FilmStockId::Golden200).expect("Golden200 LUT");
    let recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        contrast: 1.05,
        saturation: 1.12,
        clarity: 0.04,
        halation_amount: 0.02,
        denoise_chroma: 0.05,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let trimmed_u = &uv_p[..uv_p.len() - 2];
    let tail_cr = [uv_p[uv_p.len() - 2], uv_p[uv_p.len() - 1]];
    let full_in = P010VideoFrameInput {
        width: TEST_W,
        height: TEST_H,
        y_plane: &y_p,
        y_stride: y_s,
        chroma: P010ChromaLayout::Interleaved {
            uv_plane: &uv_p,
            uv_stride: uv_s,
            trailing_cr: None,
            uv_swapped: false,
        },
        transfer: LogTransferKind::Hlg10Bt2020,
        full_range: false,
        bilinear_chroma: true,
        rotation: P010Rotation::Deg0,
        camera_hlg10_ootf: true,
        reframe: VideoFrameReframe::IDENTITY,
    };
    let trimmed_in = P010VideoFrameInput {
        chroma: P010ChromaLayout::Interleaved {
            uv_plane: trimmed_u,
            uv_stride: uv_s,
            trailing_cr: Some(tail_cr),
            uv_swapped: false,
        },
        ..full_in
    };
    let rgb_len = (TEST_W as usize) * (TEST_H as usize) * RGB_CHANNELS;
    let (mut rgb_full, mut rgb_trimmed) = (vec![0_u8; rgb_len], vec![0_u8; rgb_len]);
    pipeline
        .develop_p010_frame_to_rgb8(&full_in, &recipe, Some(&lut), &mut rgb_full)
        .expect("full rgb8");
    pipeline
        .develop_p010_frame_to_rgb8(&trimmed_in, &recipe, Some(&lut), &mut rgb_trimmed)
        .expect("trimmed rgb8");
    assert_eq!(
        rgb_full, rgb_trimmed,
        "trimmed Android U + trailing_cr must match full UV"
    );

    let (uv_w, uv_h) = ((TEST_W as usize).div_ceil(2), (TEST_H as usize).div_ceil(2));
    let (mut u_planar, mut v_planar) = (vec![0_u8; uv_w * 2 * uv_h], vec![0_u8; uv_w * 2 * uv_h]);
    for row in 0..uv_h {
        for col in 0..uv_w {
            let s = row * uv_s + col * 4;
            let d = (row * uv_w + col) * 2;
            u_planar[d..d + 2].copy_from_slice(&uv_p[s..s + 2]);
            v_planar[d..d + 2].copy_from_slice(&uv_p[s + 2..s + 4]);
        }
    }
    let planar_in = P010VideoFrameInput {
        chroma: P010ChromaLayout::Planar {
            u_plane: &u_planar,
            u_stride: uv_w * 2,
            v_plane: &v_planar,
            v_stride: uv_w * 2,
        },
        ..full_in
    };
    let mut rgb_planar = vec![0_u8; rgb_len];
    pipeline
        .develop_p010_frame_to_rgb8(&planar_in, &recipe, Some(&lut), &mut rgb_planar)
        .expect("planar rgb8");
    assert_eq!(
        rgb_full, rgb_planar,
        "planar 10-bit U/V must match interleaved P010"
    );

    assert_hlg10_camera_ootf_parity(&pipeline, &rec, &recipe, &lut, &rgb_full);
    assert_p010_rotation_parity(&pipeline, &full_in, &lut, rgb_len);
}

#[test]
fn gpu_p010_video_applies_color_balance_three_way_and_color_slices_on_gpu() {
    let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let lut = get_preset_lut_33(FilmStockId::Golden200).expect("Golden200 LUT");
    let mut recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        contrast: 1.08,
        grain_amount: 0.0,
        color_balance_three_way: crate::recipe::ColorBalanceThreeWay {
            shadow_luma: -0.07,
            midtone_hue_deg: 38.0,
            midtone_saturation: 0.35,
            midtone_luma: 0.06,
            highlight_luma: 0.04,
        },
        ..FilmRecipe::default()
    };
    recipe.color_slices.push(crate::recipe::TargetedColorSlice {
        target_hue_deg: 40.0,
        target_chroma: 0.10,
        target_lightness: 0.55,
        smoothness_deg: 65.0,
        hue_shift_deg: 18.0,
        saturation_delta: 0.30,
        lightness_delta: 0.08,
        uniformity: 0.20,
        isolate_range_preview: false,
    });
    assert_p010_transfer_parity(&pipeline, &recipe, &lut, LogTransferKind::AcesCctAp1);
}

#[test]
fn gpu_p010_crcb_uv_swapped_matches_cbcr_including_trimmed_tail() {
    use crate::{
        native_video_bridge::decoded_frame::{
            DecodedFrameFormat, DecodedSampleBits, DecodedTransfer, DecodedYuvMatrix,
            resolve_gpu_p010_chroma,
        },
        yuv_preview::YuvPlane,
    };

    let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let (_rec, y_p, y_s, uv_p, uv_s) = build_p010_fixture(LogTransferKind::Hlg10Bt2020);
    let (uv_w, uv_h) = ((TEST_W as usize).div_ceil(2), (TEST_H as usize).div_ceil(2));
    let mut vu_p = uv_p.clone();
    for row in 0..uv_h {
        for col in 0..uv_w {
            let off = row * uv_s + col * 4;
            let (cb0, cb1, cr0, cr1) = (vu_p[off], vu_p[off + 1], vu_p[off + 2], vu_p[off + 3]);
            vu_p[off..off + 4].copy_from_slice(&[cr0, cr1, cb0, cb1]);
        }
    }
    let uv_needed = uv_s * (uv_h - 1) + uv_w * 4;
    // Simulate Android MediaCodec semi-planar CrCb where `u.ptr == v.ptr + 2` and `v` ends 2 B short.
    let v_short = YuvPlane {
        data: &vu_p[..uv_needed - 2],
        row_stride: uv_s,
        pixel_stride: 4,
    };
    let u_after_v = YuvPlane {
        data: &vu_p[2..uv_needed],
        row_stride: uv_s,
        pixel_stride: 4,
    };
    let y_view = YuvPlane {
        data: &y_p,
        row_stride: y_s,
        pixel_stride: 2,
    };
    let fmt = DecodedFrameFormat {
        width: TEST_W,
        height: TEST_H,
        bits: DecodedSampleBits::TenInSixteen,
        matrix: DecodedYuvMatrix::Bt2020,
        full_range: false,
        transfer: DecodedTransfer::Hlg10Bt2020,
        rotation_degrees: 0,
    };
    let resolved = resolve_gpu_p010_chroma([y_view, u_after_v, v_short], &fmt)
        .expect("resolve semi-planar CrCb with 2-byte-trimmed V slice");
    assert!(matches!(
        resolved,
        P010ChromaLayout::Interleaved {
            trailing_cr: Some(_),
            uv_swapped: true,
            ..
        }
    ));

    let lut = get_preset_lut_33(FilmStockId::Chrome64).expect("Chrome64 LUT");
    let recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        contrast: 1.08,
        saturation: 1.18,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let cbcr_in = P010VideoFrameInput {
        width: TEST_W,
        height: TEST_H,
        y_plane: &y_p,
        y_stride: y_s,
        chroma: P010ChromaLayout::Interleaved {
            uv_plane: &uv_p,
            uv_stride: uv_s,
            trailing_cr: None,
            uv_swapped: false,
        },
        transfer: LogTransferKind::Hlg10Bt2020,
        full_range: false,
        bilinear_chroma: true,
        rotation: P010Rotation::Deg0,
        camera_hlg10_ootf: true,
        reframe: VideoFrameReframe::IDENTITY,
    };
    let crcb_in = P010VideoFrameInput {
        chroma: resolved,
        ..cbcr_in
    };
    let rgb_len = (TEST_W as usize) * (TEST_H as usize) * RGB_CHANNELS;
    let (mut cbcr_out, mut crcb_out) = (vec![0_u8; rgb_len], vec![0_u8; rgb_len]);
    pipeline
        .develop_p010_frame_to_rgb8(&cbcr_in, &recipe, Some(&lut), &mut cbcr_out)
        .expect("cbcr rgb8");
    pipeline
        .develop_p010_frame_to_rgb8(&crcb_in, &recipe, Some(&lut), &mut crcb_out)
        .expect("crcb rgb8");
    assert_eq!(
        cbcr_out, crcb_out,
        "CrCb (uv_swapped=true) must be bit-identical to CbCr"
    );
}

fn mean_bgra_vs_rgb_lsb_diff(bgra: &[u8], rgb: &[u8], total_px: usize) -> f64 {
    let diff_sum: u64 = (0..total_px)
        .map(|idx| {
            u64::from(bgra[idx * 4 + 2].abs_diff(rgb[idx * 3]))
                + u64::from(bgra[idx * 4 + 1].abs_diff(rgb[idx * 3 + 1]))
                + u64::from(bgra[idx * 4].abs_diff(rgb[idx * 3 + 2]))
        })
        .sum();
    let total_ch = u32::try_from(total_px * 3).expect("fits u32");
    f64::from(u32::try_from(diff_sum).expect("fits u32")) / f64::from(total_ch)
}

fn verify_rot90_reframe_and_keystone(
    pipeline: &FilmicComputePipeline,
    rec: &[[f32; 3]],
    base_input: &P010VideoFrameInput<'_>,
    base_recipe: &FilmRecipe,
    lut: &[f32],
    reframe: VideoFrameReframe,
) {
    use crate::native_video_bridge::decoded_frame::apply_reframe_bilinear_rec2020_in_place;

    let (w, h) = (TEST_W as usize, TEST_H as usize);
    let mut rot90_rec = vec![[0.0_f32; 3]; w * h];
    for oy in 0..w {
        for ox in 0..h {
            rot90_rec[oy * h + ox] = rec[(h - 1 - ox) * w + oy];
        }
    }
    apply_reframe_bilinear_rec2020_in_place(&mut rot90_rec, TEST_H, TEST_W, reframe);
    let ks_recipe = FilmRecipe {
        horizon_roll_deg: 3.2,
        keystone_pitch: 0.08,
        keystone_yaw: -0.06,
        ..base_recipe.clone()
    };
    let rot90_expected = pipeline
        .process_scene_rec2020_plane_with_noise(
            &rot90_rec,
            TEST_H,
            TEST_W,
            &ks_recipe,
            Some(lut),
            None,
        )
        .expect("rot90 ref");
    let rot90_in = P010VideoFrameInput {
        rotation: P010Rotation::Deg90,
        ..*base_input
    };
    let rot_stride = (TEST_H as usize) * BGRA_CHANNELS;
    let mut rot_untiled = vec![0_u8; rot_stride * (TEST_W as usize)];
    let mut rot_tiled = vec![0_u8; rot_stride * (TEST_W as usize)];
    pipeline
        .develop_p010_frame_to_bgra8(
            &rot90_in,
            &ks_recipe,
            Some(lut),
            &mut rot_untiled,
            rot_stride,
        )
        .expect("rot90 ks untiled");
    pipeline
        .develop_p010_frame_to_bgra8_with_limit(
            &rot90_in,
            &ks_recipe,
            Some(lut),
            &mut rot_tiled,
            rot_stride,
            FORCED_BINDING_LIMIT,
        )
        .expect("rot90 ks tiled");
    let total_px = w * h;
    let (untiled_s, tiled_s) = (rot_untiled.as_slice(), rot_tiled.as_slice());
    let max_ks_tiled = (0..total_px)
        .flat_map(|idx| {
            (0..3).map(move |ch| untiled_s[idx * 4 + ch].abs_diff(tiled_s[idx * 4 + ch]))
        })
        .max()
        .unwrap_or(0);
    assert!(
        max_ks_tiled <= MAX_TILED_PARITY_LSB,
        "multi-tile P010 reframe + horizon_keystone max diff vs untiled = {max_ks_tiled}"
    );
    let rot_mean = mean_bgra_vs_rgb_lsb_diff(&rot_untiled, &rot90_expected, total_px);
    assert!(
        rot_mean <= f64::from(MAX_CPU_PARITY_MEAN_LSB),
        "90° CW P010 reframe + horizon_keystone mean diff vs CPU = {rot_mean:.3}"
    );
}

#[test]
fn gpu_p010_reframe_and_horizon_keystone_match_cpu_bilinear_and_tiled() {
    use crate::native_video_bridge::decoded_frame::apply_reframe_bilinear_rec2020_in_place;

    let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let (rec, y_p, y_s, uv_p, uv_s) = build_p010_fixture(LogTransferKind::Hlg10Bt2020);
    let lut = get_preset_lut_33(FilmStockId::Golden200).expect("Golden200 LUT");
    let reframe = VideoFrameReframe {
        crop_zoom: 1.45,
        pan_x: -0.30,
        pan_y: 0.25,
    };
    let recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        contrast: 1.06,
        saturation: 1.10,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };

    // 0-degree GPU P010 bilinear reframe vs CPU apply_reframe_bilinear_rec2020_in_place.
    let mut rec_reframed = rec.clone();
    apply_reframe_bilinear_rec2020_in_place(&mut rec_reframed, TEST_W, TEST_H, reframe);
    let cpu_reframed_graded = pipeline
        .process_scene_rec2020_plane_with_noise(
            &rec_reframed,
            TEST_W,
            TEST_H,
            &recipe,
            Some(&lut),
            None,
        )
        .expect("ref reframed grade");

    let input = P010VideoFrameInput {
        width: TEST_W,
        height: TEST_H,
        y_plane: &y_p,
        y_stride: y_s,
        chroma: P010ChromaLayout::Interleaved {
            uv_plane: &uv_p,
            uv_stride: uv_s,
            trailing_cr: None,
            uv_swapped: false,
        },
        transfer: LogTransferKind::Hlg10Bt2020,
        full_range: false,
        bilinear_chroma: true,
        rotation: P010Rotation::Deg0,
        camera_hlg10_ootf: false,
        reframe,
    };
    let dst_stride = (TEST_W as usize) * BGRA_CHANNELS;
    let mut gpu_bgra = vec![0_u8; dst_stride * (TEST_H as usize)];
    pipeline
        .develop_p010_frame_to_bgra8(&input, &recipe, Some(&lut), &mut gpu_bgra, dst_stride)
        .expect("gpu p010 reframed");
    let mean_diff =
        mean_bgra_vs_rgb_lsb_diff(&gpu_bgra, &cpu_reframed_graded, (TEST_W * TEST_H) as usize);
    assert!(
        mean_diff <= f64::from(MAX_CPU_PARITY_MEAN_LSB),
        "GPU P010 bilinear reframe mean diff vs CPU apply_reframe_bilinear_rec2020_in_place = {mean_diff:.3}"
    );
    verify_rot90_reframe_and_keystone(&pipeline, &rec, &input, &recipe, &lut, reframe);
}

fn assert_semi_planar_exact_match(
    rgb: &[u8],
    order: yuv_log::SemiPlanarChromaOrder,
    got: &[u8],
    yuv_len: usize,
    label: &str,
) {
    let mut want = vec![0_u8; yuv_len];
    let req = crate::native_video_bridge::YuvEncodeRequest {
        rgb,
        src_width: TEST_W,
        src_height: TEST_H,
        dst_width: TEST_W,
        dst_height: TEST_H,
        format: YuvSampleFormat::Sdr8,
    };
    let written = yuv_log::encode_rgb8_to_semi_planar_buffer(&req, order, &mut want)
        .expect("cpu semi-planar encode");
    assert_eq!(written, yuv_len);
    assert_eq!(got, want.as_slice(), "{label} must be bit-exact");
}

#[test]
fn gpu_chained_p010_and_sdr_video_to_nv12_and_nv21_match_exact_yuv_encode() {
    use yuv_log::SemiPlanarChromaOrder;

    let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let (_rec, y_p, y_s, uv_p, uv_s) = build_p010_fixture(LogTransferKind::Hlg10Bt2020);
    let lut = get_preset_lut_33(FilmStockId::Golden200).expect("Golden200 LUT");
    let log_recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        contrast: 1.06,
        saturation: 1.12,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let input = P010VideoFrameInput {
        width: TEST_W,
        height: TEST_H,
        y_plane: &y_p,
        y_stride: y_s,
        chroma: P010ChromaLayout::Interleaved {
            uv_plane: &uv_p,
            uv_stride: uv_s,
            trailing_cr: None,
            uv_swapped: false,
        },
        transfer: LogTransferKind::Hlg10Bt2020,
        full_range: false,
        bilinear_chroma: true,
        rotation: P010Rotation::Deg0,
        camera_hlg10_ootf: true,
        reframe: VideoFrameReframe::IDENTITY,
    };
    let mut ref_rgb = vec![0_u8; (TEST_W as usize) * (TEST_H as usize) * RGB_CHANNELS];
    pipeline
        .develop_p010_frame_to_rgb8(&input, &log_recipe, Some(&lut), &mut ref_rgb)
        .expect("p010 to rgb8");

    let sdr_recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Rgb,
        contrast: 1.08,
        saturation: 1.14,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let mut sdr_graded = ref_rgb.clone();
    pipeline
        .process_rgb_video_in_place(&mut sdr_graded, TEST_W, TEST_H, &sdr_recipe, Some(&lut))
        .expect("process_rgb_video_in_place");

    let yuv_len = YuvSampleFormat::Sdr8.semi_planar_frame_bytes(TEST_W as usize, TEST_H as usize);
    for (swap_uv, order) in [
        (false, SemiPlanarChromaOrder::Uv),
        (true, SemiPlanarChromaOrder::Vu),
    ] {
        let mut got_p010 = Vec::new();
        pipeline
            .develop_p010_frame_to_nv12(
                &input,
                &log_recipe,
                Some(&lut),
                (TEST_W, TEST_H),
                swap_uv,
                |bytes| got_p010.extend_from_slice(bytes),
            )
            .expect("develop_p010_frame_to_nv12");
        assert_semi_planar_exact_match(
            &ref_rgb,
            order,
            &got_p010,
            yuv_len,
            &format!("chained P010->NV12/NV21 (swap_uv={swap_uv})"),
        );

        let mut got_sdr = Vec::new();
        pipeline
            .grade_rgb_video_fast_to_nv12(
                &ref_rgb,
                crate::gpu_compute_pipeline::RgbVideoNv12Target {
                    src_dims: (TEST_W, TEST_H),
                    dst_dims: (TEST_W, TEST_H),
                    swap_chroma_uv: swap_uv,
                },
                &sdr_recipe,
                Some(&lut),
                |bytes| got_sdr.extend_from_slice(bytes),
            )
            .expect("grade_rgb_video_fast_to_nv12");
        assert_semi_planar_exact_match(
            &sdr_graded,
            order,
            &got_sdr,
            yuv_len,
            &format!("chained SDR->NV12/NV21 (swap_uv={swap_uv})"),
        );
    }
}
