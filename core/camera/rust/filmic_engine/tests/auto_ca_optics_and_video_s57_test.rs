//! Track S57.1b (`G-13a`) quantitative verification suite:
//! 1. Pre-demosaic Green-anchored radial polynomial lateral CA (`estimate_raw_lateral_ca_polynomial`,
//!    `auto_ca.tmpl.wgsl` vs `wide::f32x8` `apply_auto_ca_cfa_f32_simd`, 0-ULP Green invariance,
//!    and `>= 75%` R/B edge fringe reduction).
//! 2. Adobe DNG 1.7.1.0 `WarpRectilinear` (`ID=1`) & `FixVignetteRadial` (`ID=3`) binary stream
//!    round-trip, `extract_dng_tiff_metadata` IFD parsing, `< 1%` corner falloff flattening, and
//!    barrel-distortion rectilinear un-warping.
//! 3. $3\times 3$ `HorizonKeystoneConfig` homography (`auto_crop` corner containment, `6×6`
//!    `Lanczos3` MTF contrast superiority over bilinear, `<= 1 LSB` GPU-vs-CPU parity, and
//!    `<= 1 LSB` multi-tile `roi_backproject` seam parity).
//! 4. Aspect-normalized half-diagonal `vignette` & `lens_shading` (`16:9` physical circularity +
//!    exact `r == 1.0` corners), live GPU/CPU `pregrade_optics` 5-band Cauchy dispersion zero
//!    half-texel drift + parity, and unified `OP_VIDEO_GRADE_RGB` (`Sigmoid` `tonemap_mode == 3`,
//!    smooth $C^\infty$ Zone Curve, and black-anchored `shadow_lift`).

use std::sync::{Arc, OnceLock};

use filmic_engine::{
    FilmRecipe,
    constants::RGB_CHANNELS,
    cpu_reference::{
        cpu_grade_rgb_reference, cpu_grade_rgb_tiled_with_uniforms_reference,
        cpu_grade_rgb_with_uniforms_reference,
    },
    gpu_compute_kernels::{FilmSimUniforms, FilmicComputePipeline, VideoGradeTonemapMode},
    native_video_bridge::grade_rgb_frame_with_recipe_in_place,
    optics::{
        HorizonKeystoneConfig, apply_homography_uv, aspect_normalized_half_diag_r2,
        aspect_normalized_half_diag_radius, build_inverse_keystone_homography,
        invert_homography_3x3, is_identity_homography, resample_homography_lanczos3_rgb_f32_simd,
        resample_homography_mitchell_rgb_f32_simd,
    },
    pipeline::{
        cfa::{BayerCfa, CfaColor},
        dng_opcode::{
            DngFixVignetteRadialOpcode, DngWarpRectilinearOpcode, OpcodeId,
            apply_fix_vignette_radial_cfa_f32_simd, apply_fix_vignette_radial_rgb_f32_simd,
            apply_warp_rectilinear_rgb_f32_simd, encode_dng_opcode_list_stream,
            extract_dng_tiff_metadata, parse_dng_opcode_slice,
        },
        grading::shared_compute_device,
        raw::{
            apply_auto_ca_cfa_f32_simd, demosaic_scene_linear_cfa_f32_for_recipe,
            estimate_raw_lateral_ca_polynomial,
        },
    },
};

fn shared_test_pipeline() -> Arc<FilmicComputePipeline> {
    static PIPELINE: OnceLock<Arc<FilmicComputePipeline>> = OnceLock::new();
    Arc::clone(PIPELINE.get_or_init(|| {
        let (dev, _name) =
            shared_compute_device().expect("Mesa Lavapipe / Vulkan or WebGPU device required");
        Arc::new(
            FilmicComputePipeline::new(dev).expect("Tiered FilmicComputePipeline must initialize"),
        )
    }))
}

fn neutral_rgb_recipe() -> FilmRecipe {
    FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        smart_exposure: false,
        smart_awb: false,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default()
    }
}

fn max_u8_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

fn eval_achromatic_starburst_and_rings_scene(x: f32, y: f32, (cx, cy): (f32, f32)) -> f32 {
    let dx = x - cx;
    let dy = y - cy;
    let r = dx.hypot(dy);
    let theta = dy.atan2(dx);
    // Optical-PSF-smoothed concentric rings + rectilinear edge grid + outer-field starburst
    // spokes (gated to r >= 36 px so spoke pitch stays well above the 2 px Bayer CFA Nyquist!).
    let rings = 0.5 + 0.5 * ((r * 0.16).sin() * 1.45).tanh();
    let grid_x = ((x * 0.14).sin() * 1.45).tanh();
    let grid_y = ((y * 0.14).sin() * 1.45).tanh();
    let grid = 0.5 + 0.25 * (grid_x + grid_y);
    let hub_gate = ((r - 36.0) / 18.0).clamp(0.0, 1.0);
    let spokes = 0.5 + 0.5 * ((theta * 6.0).cos() * hub_gate * 1.2).tanh();
    (0.14 + 0.34 * rings + 0.22 * grid + 0.08 * spokes).clamp(0.12, 0.80)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "synthetic test image coordinates (< 4096) fit losslessly in f32"
)]
fn synthesize_ca_bayer_cfa(
    width: usize,
    height: usize,
    cfa: BayerCfa,
    red_corner_shift_px: f32,
    blue_corner_shift_px: f32,
) -> (Vec<f32>, Vec<f32>) {
    let cx = 0.5 * (width as f32) - 0.5;
    let cy = 0.5 * (height as f32) - 0.5;
    let r_max = cx.hypot(cy);
    let inv_rm2 = 1.0 / (r_max * r_max);
    let red_k1 = red_corner_shift_px / r_max;
    let blue_k1 = blue_corner_shift_px / r_max;

    let mut clean_cfa = vec![0.0_f32; width * height];
    let mut aberrated_cfa = vec![0.0_f32; width * height];
    for y in 0..height {
        for x in 0..width {
            let (xf, yf) = (x as f32, y as f32);
            let true_val = eval_achromatic_starburst_and_rings_scene(xf, yf, (cx, cy));
            clean_cfa[y * width + x] = true_val;

            let dx = xf - cx;
            let dy = yf - cy;
            let r2 = (dx * dx + dy * dy) * inv_rm2;
            let color = cfa.color_at(u32::try_from(y).unwrap_or(0), u32::try_from(x).unwrap_or(0));
            let scale = match color {
                CfaColor::Green => 1.0,
                CfaColor::Red => 1.0 / (1.0 + red_k1 * r2),
                CfaColor::Blue => 1.0 / (1.0 + blue_k1 * r2),
            };
            aberrated_cfa[y * width + x] = eval_achromatic_starburst_and_rings_scene(
                cx + dx * scale,
                cy + dy * scale,
                (cx, cy),
            );
        }
    }
    (clean_cfa, aberrated_cfa)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "test dimensions fit losslessly in f32"
)]
fn mean_outer_rb_fringe_error(
    rgb_plane: &[[f32; RGB_CHANNELS]],
    width: usize,
    height: usize,
) -> f32 {
    let margin = 10_usize;
    let cx = 0.5 * (width as f32) - 0.5;
    let cy = 0.5 * (height as f32) - 0.5;
    let min_r = 0.45 * cx.hypot(cy);
    let mut sum = 0.0_f32;
    let mut count = 0_u32;
    for y in margin..(height - margin) {
        for x in margin..(width - margin) {
            if ((x as f32) - cx).hypot((y as f32) - cy) < min_r {
                continue;
            }
            let [r, g, b] = rgb_plane[y * width + x];
            sum += (r - g).abs() + (b - g).abs();
            count += 1;
        }
    }
    sum / (count.max(1) as f32)
}

#[test]
#[expect(
    clippy::cast_precision_loss,
    reason = "test dimensions fit losslessly in f32"
)]
fn pre_demosaic_auto_lateral_ca_recovers_poly_matches_gpu_preserves_green_and_cuts_fringe() {
    let (width, height) = (192_usize, 144_usize);
    let cfa = BayerCfa::Rggb;
    let (_clean_cfa, aberrated_cfa) = synthesize_ca_bayer_cfa(width, height, cfa, 1.8, -1.4);

    let cx = 0.5 * (width as f32) - 0.5;
    let cy = 0.5 * (height as f32) - 0.5;
    let r_max = cx.hypot(cy);

    let est = estimate_raw_lateral_ca_polynomial(&aberrated_cfa, width, height, cfa);
    let est_red_corner_px = r_max * (est.red_c1_c2[0] + est.red_c1_c2[1]);
    let est_blue_corner_px = r_max * (est.blue_c1_c2[0] + est.blue_c1_c2[1]);
    assert!(
        (est_red_corner_px - 1.8).abs() < 0.30,
        "Expected ~+1.8 px Red corner shift, got {est_red_corner_px:.3} px ({est:?})"
    );
    assert!(
        (est_blue_corner_px - (-1.4)).abs() < 0.30,
        "Expected ~-1.4 px Blue corner shift, got {est_blue_corner_px:.3} px ({est:?})"
    );

    let cpu_warped = apply_auto_ca_cfa_f32_simd(&aberrated_cfa, width, height, cfa, est);
    let pipeline = shared_test_pipeline();
    let gpu_warped = pipeline
        .auto_ca_cfa_f32(&aberrated_cfa, (192, 144), cfa, est)
        .expect("GPU auto_ca_cfa_f32 on Mesa Lavapipe must succeed");

    let mut max_gpu_cpu_diff = 0.0_f32;
    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            let is_green = cfa
                .color_at(u32::try_from(y).unwrap_or(0), u32::try_from(x).unwrap_or(0))
                == CfaColor::Green;
            if is_green {
                assert_eq!(
                    cpu_warped[idx].to_bits(),
                    aberrated_cfa[idx].to_bits(),
                    "CPU auto_ca modified Green photosite at ({x}, {y})"
                );
                assert_eq!(
                    gpu_warped[idx].to_bits(),
                    aberrated_cfa[idx].to_bits(),
                    "GPU auto_ca modified Green photosite at ({x}, {y})"
                );
            }
            max_gpu_cpu_diff = max_gpu_cpu_diff.max((gpu_warped[idx] - cpu_warped[idx]).abs());
        }
    }
    assert!(
        max_gpu_cpu_diff <= 1.0e-4,
        "auto_ca.tmpl.wgsl vs wide::f32x8 max diff {max_gpu_cpu_diff:.6} exceeded 1e-4"
    );

    let raw_off_recipe = FilmRecipe {
        chromatic_aberration_amount: 0.0,
        lens_correction: filmic_engine::recipe::LensCorrectionMode::Off,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        sharpening: 0.0,
        ..FilmRecipe::default()
    };
    let raw_on_recipe = FilmRecipe {
        chromatic_aberration_amount: 1.0,
        ..raw_off_recipe.clone()
    };
    let rgb_before = demosaic_scene_linear_cfa_f32_for_recipe(
        &aberrated_cfa,
        192,
        144,
        cfa,
        &raw_off_recipe,
        None,
    )
    .expect("baseline RCD demosaic must succeed");
    let rgb_after = demosaic_scene_linear_cfa_f32_for_recipe(
        &aberrated_cfa,
        192,
        144,
        cfa,
        &raw_on_recipe,
        None,
    )
    .expect("auto-CA RCD demosaic must succeed");

    let fringe_before = mean_outer_rb_fringe_error(&rgb_before, width, height);
    let fringe_after = mean_outer_rb_fringe_error(&rgb_after, width, height);
    let reduction = 1.0 - (fringe_after / fringe_before);
    assert!(
        reduction >= 0.75,
        "Expected >= 75% R/B fringe reduction: before={fringe_before:.5}, after={fringe_after:.5}, reduction={:.1}%",
        reduction * 100.0
    );
}

#[test]
fn sanitized_ca_020_removes_over_85_percent_excess_fringe() {
    let (width, height) = (192_usize, 144_usize);
    let cfa = BayerCfa::Rggb;
    let (clean_cfa, aberrated_cfa) = synthesize_ca_bayer_cfa(width, height, cfa, 1.8, -1.4);
    let raw_off_recipe = FilmRecipe {
        chromatic_aberration_amount: 0.0,
        lens_correction: filmic_engine::recipe::LensCorrectionMode::Off,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        sharpening: 0.0,
        ..FilmRecipe::default()
    };
    let sanitized_max_ca = filmic_engine::recipe::sanitize_recipe(FilmRecipe {
        chromatic_aberration_amount: 0.20,
        ..raw_off_recipe.clone()
    });
    assert!(
        (sanitized_max_ca.chromatic_aberration_amount - 0.20).abs() <= 1.0e-6,
        "sanitize_recipe must preserve 0.20 maximum UI CA setting"
    );

    let clean_rgb =
        demosaic_scene_linear_cfa_f32_for_recipe(&clean_cfa, 192, 144, cfa, &raw_off_recipe, None)
            .expect("clean RCD demosaic must succeed");
    let rgb_before = demosaic_scene_linear_cfa_f32_for_recipe(
        &aberrated_cfa,
        192,
        144,
        cfa,
        &raw_off_recipe,
        None,
    )
    .expect("baseline RCD demosaic must succeed");
    let rgb_sanitized = demosaic_scene_linear_cfa_f32_for_recipe(
        &aberrated_cfa,
        192,
        144,
        cfa,
        &sanitized_max_ca,
        None,
    )
    .expect("sanitized 0.20 auto-CA RCD demosaic must succeed");

    let fringe_clean = mean_outer_rb_fringe_error(&clean_rgb, width, height);
    let fringe_before = mean_outer_rb_fringe_error(&rgb_before, width, height);
    let fringe_sanitized = mean_outer_rb_fringe_error(&rgb_sanitized, width, height);
    let excess_before = (fringe_before - fringe_clean).max(1.0e-6);
    let excess_after = (fringe_sanitized - fringe_clean).max(0.0);
    let excess_removal = 1.0 - (excess_after / excess_before);
    assert!(
        excess_removal >= 0.85,
        "Sanitized 0.20 CA dial must remove >= 85% of CA-induced fringe (got {:.1}%: clean={fringe_clean:.5}, before={fringe_before:.5}, after={fringe_sanitized:.5})",
        excess_removal * 100.0
    );
}

fn build_minimal_dng_with_opcode_lists(op2_blob: &[u8], op3_blob: &[u8]) -> Vec<u8> {
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42_u16.to_le_bytes());
    tiff.extend_from_slice(&8_u32.to_le_bytes());
    let entry_count: u16 = 2;
    tiff.extend_from_slice(&entry_count.to_le_bytes());

    let data_start = 8 + 2 + usize::from(entry_count) * 12 + 4;
    let op2_off = u32::try_from(data_start).unwrap_or(0);
    let op3_off = u32::try_from(data_start + op2_blob.len()).unwrap_or(0);

    // Entry 0: OpcodeList2 (0xC741), UNDEFINED (7)
    tiff.extend_from_slice(&0xC741_u16.to_le_bytes());
    tiff.extend_from_slice(&7_u16.to_le_bytes());
    tiff.extend_from_slice(&u32::try_from(op2_blob.len()).unwrap_or(0).to_le_bytes());
    tiff.extend_from_slice(&op2_off.to_le_bytes());

    // Entry 1: OpcodeList3 (0xC74E), UNDEFINED (7)
    tiff.extend_from_slice(&0xC74E_u16.to_le_bytes());
    tiff.extend_from_slice(&7_u16.to_le_bytes());
    tiff.extend_from_slice(&u32::try_from(op3_blob.len()).unwrap_or(0).to_le_bytes());
    tiff.extend_from_slice(&op3_off.to_le_bytes());

    tiff.extend_from_slice(&0_u32.to_le_bytes());
    tiff.extend_from_slice(op2_blob);
    tiff.extend_from_slice(op3_blob);
    tiff
}

#[test]
#[expect(
    clippy::cast_precision_loss,
    reason = "test dimensions fit losslessly in f32"
)]
fn dng_fix_vignette_radial_and_warp_rectilinear_round_trip_flatten_and_unwarp() {
    assert_eq!(OpcodeId::WarpRectilinear.code(), 1);
    assert_eq!(OpcodeId::FixVignetteRadial.code(), 3);

    let fix_vig = DngFixVignetteRadialOpcode {
        coeffs: [0.6, 0.0, 0.0, 0.0, 0.0],
        optical_center: (0.5, 0.5),
    };
    let warp_rect =
        DngWarpRectilinearOpcode::single_plane([1.0, -0.18, 0.0, 0.0, 0.0, 0.0], (0.5, 0.5));
    let op2_stream = encode_dng_opcode_list_stream(&[fix_vig.encode_opcode_bytes(0)]);
    let op3_stream = encode_dng_opcode_list_stream(&[warp_rect.encode_opcode_bytes(0)]);

    let parsed_2 = parse_dng_opcode_slice(&op2_stream);
    let parsed_3 = parse_dng_opcode_slice(&op3_stream);
    assert_eq!(parsed_2.fix_vignette_radial, vec![fix_vig]);
    assert_eq!(parsed_3.warp_rectilinear, vec![warp_rect.clone()]);

    let dng_bytes = build_minimal_dng_with_opcode_lists(&op2_stream, &op3_stream);
    let meta = extract_dng_tiff_metadata(&dng_bytes);
    assert_eq!(meta.opcodes.vignette_radial_2, vec![fix_vig]);
    assert_eq!(meta.opcodes.warp_rectilinear_3, vec![warp_rect.clone()]);

    // 1. Verify FixVignetteRadial flattens a vignetted 128x96 linear frame to < 1% corner falloff.
    let (img_w, img_h) = (128_usize, 96_usize);
    let (xc, yc) = (0.5 * (img_w as f32), 0.5 * (img_h as f32));
    let max_rad = xc.hypot(yc);
    let target_level = 0.50_f32;
    let mut vignetted_cfa = vec![0.0_f32; img_w * img_h];
    let mut vignetted_rgb = vec![[0.0_f32; RGB_CHANNELS]; img_w * img_h];
    for row in 0..img_h {
        for col in 0..img_w {
            let dx = ((col as f32) + 0.5 - xc) / max_rad;
            let dy = ((row as f32) + 0.5 - yc) / max_rad;
            let atten = 1.0 / (1.0 + 0.6 * (dx * dx + dy * dy));
            vignetted_cfa[row * img_w + col] = target_level * atten;
            vignetted_rgb[row * img_w + col] = [target_level * atten; RGB_CHANNELS];
        }
    }
    apply_fix_vignette_radial_cfa_f32_simd(&[fix_vig], img_w, img_h, &mut vignetted_cfa);
    apply_fix_vignette_radial_rgb_f32_simd(&[fix_vig], img_w, img_h, &mut vignetted_rgb);
    for corner_idx in [0, img_w - 1, (img_h - 1) * img_w, img_h * img_w - 1] {
        let rel_err_cfa = ((vignetted_cfa[corner_idx] - target_level) / target_level).abs();
        let rel_err_rgb = ((vignetted_rgb[corner_idx][1] - target_level) / target_level).abs();
        assert!(
            rel_err_cfa < 0.01 && rel_err_rgb < 0.01,
            "Corner falloff after FixVignetteRadial exceeded 1%: cfa={rel_err_cfa:.5}, rgb={rel_err_rgb:.5}"
        );
    }

    // 2. Verify WarpRectilinear (kr1 = -0.18) un-warps barrel distortion accurately.
    let eval_rectilinear_grid = |rx: f32, ry: f32| -> [f32; RGB_CHANNELS] {
        let gx = ((rx * 9.0).sin() * 2.5).tanh();
        let gy = ((ry * 9.0).sin() * 2.5).tanh();
        let val = 0.5 + 0.22 * (gx + gy);
        [val, val * 0.9, 1.0 - val * 0.5]
    };
    let mut ground_truth = vec![[0.0_f32; RGB_CHANNELS]; img_w * img_h];
    let mut barrel_distorted = vec![[0.0_f32; RGB_CHANNELS]; img_w * img_h];
    for row in 0..img_h {
        for col in 0..img_w {
            let dx = ((col as f32) + 0.5 - xc) / max_rad;
            let dy = ((row as f32) + 0.5 - yc) / max_rad;
            ground_truth[row * img_w + col] = eval_rectilinear_grid(dx, dy);
            let r_cap = dx.hypot(dy);
            let mut r_rect = r_cap;
            for _ in 0..8 {
                r_rect = r_cap / (1.0 - 0.18 * r_rect * r_rect).max(0.2);
            }
            let scale = if r_cap > 1.0e-6 { r_rect / r_cap } else { 1.0 };
            barrel_distorted[row * img_w + col] = eval_rectilinear_grid(dx * scale, dy * scale);
        }
    }

    let mut unwarped = barrel_distorted.clone();
    apply_warp_rectilinear_rgb_f32_simd(&[warp_rect], img_w, img_h, &mut unwarped);

    let interior_mse = |img: &[[f32; RGB_CHANNELS]]| -> f32 {
        let mut sum = 0.0_f32;
        let mut cnt = 0_u32;
        for row in 10..(img_h - 10) {
            for col in 10..(img_w - 10) {
                let lhs = img[row * img_w + col];
                let rhs = ground_truth[row * img_w + col];
                sum += (lhs[0] - rhs[0]).powi(2)
                    + (lhs[1] - rhs[1]).powi(2)
                    + (lhs[2] - rhs[2]).powi(2);
                cnt += 3;
            }
        }
        (sum / (cnt as f32)).sqrt()
    };
    let rmse_before = interior_mse(&barrel_distorted);
    let rmse_after = interior_mse(&unwarped);
    assert!(
        rmse_after < rmse_before * 0.15,
        "WarpRectilinear must reduce barrel RMSE by >85%: before={rmse_before:.5}, after={rmse_after:.5}"
    );
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded image coordinates fit losslessly in f32 and clamp cleanly to usize indices"
)]
fn sample_bilinear_f32_plane(
    plane: &[[f32; RGB_CHANNELS]],
    width: usize,
    height: usize,
    u: f32,
    v: f32,
) -> [f32; RGB_CHANNELS] {
    let max_x = width.saturating_sub(1) as f32;
    let max_y = height.saturating_sub(1) as f32;
    let px = (u * (width as f32) - 0.5).clamp(0.0, max_x);
    let py = (v * (height as f32) - 0.5).clamp(0.0, max_y);
    let x0 = px.floor() as usize;
    let y0 = py.floor() as usize;
    let x1 = (x0 + 1).min(width - 1);
    let y1 = (y0 + 1).min(height - 1);
    let fx = px - px.floor();
    let fy = py - py.floor();
    let c00 = plane[y0 * width + x0];
    let c10 = plane[y0 * width + x1];
    let c01 = plane[y1 * width + x0];
    let c11 = plane[y1 * width + x1];
    std::array::from_fn(|c| {
        let top = c00[c] + (c10[c] - c00[c]) * fx;
        let bottom = c01[c] + (c11[c] - c01[c]) * fx;
        top + (bottom - top) * fy
    })
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test coordinates and [0..255] quantized bytes fit losslessly"
)]
fn synthesize_tilted_grating_u8_and_check_mtf(
    img_w: usize,
    img_h: usize,
    h_inv: &[[f32; 3]; 3],
    h_fwd: &[[f32; 3]; 3],
) -> Vec<u8> {
    let wf = img_w as f32;
    let hf = img_h as f32;
    let mut tilted_plane = vec![[0.0_f32; RGB_CHANNELS]; img_w * img_h];
    for row in 0..img_h {
        let v_coord = (row as f32 + 0.5) / hf;
        for col in 0..img_w {
            let u_coord = (col as f32 + 0.5) / wf;
            let [ur, vr] = apply_homography_uv([u_coord, v_coord], h_fwd);
            let wave = 0.5
                + 0.42
                    * (ur * wf * (std::f32::consts::TAU / 3.6)).cos()
                    * (vr * hf * (std::f32::consts::TAU / 3.6)).cos();
            tilted_plane[row * img_w + col] = [wave, wave, wave];
        }
    }

    let lanczos_out = resample_homography_lanczos3_rgb_f32_simd(&tilted_plane, img_w, img_h, h_inv);
    let mitchell_out =
        resample_homography_mitchell_rgb_f32_simd(&tilted_plane, img_w, img_h, h_inv);
    let tilted_u8: Vec<u8> = tilted_plane
        .iter()
        .flat_map(|p| p.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8))
        .collect();
    let mut bilinear_out = vec![[0.0_f32; RGB_CHANNELS]; img_w * img_h];
    for row in 0..img_h {
        let v_coord = (row as f32 + 0.5) / hf;
        for col in 0..img_w {
            let u_coord = (col as f32 + 0.5) / wf;
            let [us, vs] = apply_homography_uv([u_coord, v_coord], h_inv);
            bilinear_out[row * img_w + col] =
                sample_bilinear_f32_plane(&tilted_plane, img_w, img_h, us, vs);
        }
    }

    let center_rms_contrast = |plane: &[[f32; RGB_CHANNELS]]| -> f32 {
        let mut vals = Vec::new();
        for row in 30..(img_h - 30) {
            for col in 30..(img_w - 30) {
                vals.push(plane[row * img_w + col][0]);
            }
        }
        let mean = vals.iter().sum::<f32>() / (vals.len() as f32);
        let var = vals.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / (vals.len() as f32);
        var.sqrt()
    };
    let rms_lanczos = center_rms_contrast(&lanczos_out);
    let rms_mitchell = center_rms_contrast(&mitchell_out);
    let rms_bilinear = center_rms_contrast(&bilinear_out);
    assert!(
        rms_lanczos > rms_bilinear * 1.18 && rms_mitchell > rms_bilinear * 1.05,
        "Lanczos3 ({rms_lanczos:.4}) & Mitchell ({rms_mitchell:.4}) must preserve higher MTF contrast than bilinear ({rms_bilinear:.4})"
    );
    tilted_u8
}

#[test]
fn keystone_homography_lanczos3_mtf_gpu_cpu_parity_and_zero_seam_roi_tiling() {
    let aspect = 160.0_f32 / 120.0_f32;
    let id_h = build_inverse_keystone_homography(HorizonKeystoneConfig::IDENTITY, aspect, true);
    assert!(is_identity_homography(&id_h));

    let cfg = HorizonKeystoneConfig {
        roll_deg: 4.5,
        pitch_keystone: 0.14,
        yaw_keystone: -0.08,
    };
    let h_inv = build_inverse_keystone_homography(cfg, aspect, true);
    assert!(!is_identity_homography(&h_inv));
    let h_fwd = invert_homography_3x3(&h_inv).expect("Keystone homography must be invertible");
    for &pt in &[[0.0_f32, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
        let [us, vs] = apply_homography_uv(pt, &h_inv);
        assert!(
            (0.0..=1.0).contains(&us) && (0.0..=1.0).contains(&vs),
            "auto_crop corner {pt:?} mapped out-of-frame to ({us}, {vs})"
        );
        let [ur, vr] = apply_homography_uv([us, vs], &h_fwd);
        assert!((ur - pt[0]).abs() < 1.0e-5 && (vr - pt[1]).abs() < 1.0e-5);
    }

    let tilted_u8 = synthesize_tilted_grating_u8_and_check_mtf(160, 120, &h_inv, &h_fwd);
    let recipe = neutral_rgb_recipe();
    let uniforms =
        FilmSimUniforms::from_recipe(&recipe, (160, 120), None).with_horizon_keystone(cfg);
    let pipeline = shared_test_pipeline();

    let gpu_full = pipeline
        .process_rgb_with_uniforms(&tilted_u8, 160, 120, &recipe, None, uniforms)
        .expect("GPU untiled keystone render must succeed");
    let cpu_full =
        cpu_grade_rgb_with_uniforms_reference(&tilted_u8, 160, 120, &recipe, None, &uniforms);
    assert!(
        max_u8_diff(&gpu_full, &cpu_full) <= 1,
        "GPU vs CPU keystone Lanczos3 max diff {} LSB exceeded 1 LSB",
        max_u8_diff(&gpu_full, &cpu_full)
    );

    let tight_tile_budget_bytes: u64 = 48 * 1024;
    let gpu_tiled = pipeline
        .process_rgb_tiled_with_uniforms(
            &tilted_u8,
            (160, 120),
            &recipe,
            None,
            uniforms,
            tight_tile_budget_bytes,
        )
        .expect("GPU multi-tile keystone render must succeed");
    let cpu_tiled = cpu_grade_rgb_tiled_with_uniforms_reference(
        &tilted_u8,
        (160, 120),
        &recipe,
        None,
        &uniforms,
        tight_tile_budget_bytes,
    );
    assert!(max_u8_diff(&gpu_tiled, &gpu_full) <= 1);
    assert!(max_u8_diff(&cpu_tiled, &cpu_full) <= 1);
}

fn assert_live_cauchy_dispersion_zero_texel_drift_and_parity(pipeline: &FilmicComputePipeline) {
    const DISP_W: u32 = 32;
    const DISP_H: u32 = 24;
    const MIN_NONZERO_PACKED_DISPERSION: f32 = 1.0 / 255.0;
    const STRONG_DISPERSION: f32 = 0.85;

    let (disp_w, disp_h) = (DISP_W as usize, DISP_H as usize);
    let mut sharp_bars = vec![0_u8; disp_w * disp_h * 3];
    for row in 0..disp_h {
        for col in 0..disp_w {
            let val = if (col + row) % 2 == 0 { 240_u8 } else { 20_u8 };
            let idx = (row * disp_w + col) * 3;
            sharp_bars[idx..idx + 3].fill(val);
        }
    }

    let zero_disp_recipe = FilmRecipe {
        spectral_dispersion_amount: 0.0,
        ..neutral_rgb_recipe()
    };
    let cpu_zero = cpu_grade_rgb_reference(&sharp_bars, DISP_W, DISP_H, &zero_disp_recipe, None);
    let gpu_zero = pipeline
        .process_rgb(&sharp_bars, DISP_W, DISP_H, &zero_disp_recipe, None)
        .expect("GPU zero-dispersion render must succeed");
    assert!(
        max_u8_diff(&cpu_zero, &sharp_bars) <= 1 && max_u8_diff(&gpu_zero, &sharp_bars) <= 1,
        "Zero-dispersion neutral render must stay within 1 LSB TPDF dither of input"
    );
    assert!(max_u8_diff(&gpu_zero, &cpu_zero) <= 1);

    // Minimum non-zero u8-packed dispersion enters the live 5-band Cauchy sampler on both GPU and
    // CPU; any 0.5-texel sampling offset would corrupt the 1px checkerboard by > 100 LSB.
    let tiny_disp_recipe = FilmRecipe {
        spectral_dispersion_amount: MIN_NONZERO_PACKED_DISPERSION,
        ..neutral_rgb_recipe()
    };
    let cpu_tiny = cpu_grade_rgb_reference(&sharp_bars, DISP_W, DISP_H, &tiny_disp_recipe, None);
    let gpu_tiny = pipeline
        .process_rgb(&sharp_bars, DISP_W, DISP_H, &tiny_disp_recipe, None)
        .expect("GPU minimal-dispersion render must succeed");
    assert!(
        max_u8_diff(&cpu_tiny, &cpu_zero) <= 1,
        "CPU live Cauchy dispersion must have zero half-texel shift (got {} LSB)",
        max_u8_diff(&cpu_tiny, &cpu_zero)
    );
    assert!(
        max_u8_diff(&gpu_tiny, &gpu_zero) <= 1,
        "GPU live Cauchy dispersion must have zero half-texel shift (got {} LSB)",
        max_u8_diff(&gpu_tiny, &gpu_zero)
    );
    let center_idx = ((disp_h / 2) * disp_w + (disp_w / 2)) * RGB_CHANNELS;
    assert_eq!(
        &cpu_tiny[center_idx..center_idx + RGB_CHANNELS],
        &cpu_zero[center_idx..center_idx + RGB_CHANNELS],
        "Center texel with minimal dispersion must match zero-dispersion exactly"
    );
    assert_eq!(
        &gpu_tiny[center_idx..center_idx + RGB_CHANNELS],
        &gpu_zero[center_idx..center_idx + RGB_CHANNELS],
        "GPU center texel with minimal dispersion must match zero-dispersion exactly"
    );

    // Strong dispersion must introduce real outer-field R/B spectral fringing with <= 1 LSB parity.
    let strong_disp_recipe = FilmRecipe {
        spectral_dispersion_amount: STRONG_DISPERSION,
        ..neutral_rgb_recipe()
    };
    let cpu_strong =
        cpu_grade_rgb_reference(&sharp_bars, DISP_W, DISP_H, &strong_disp_recipe, None);
    let gpu_strong = pipeline
        .process_rgb(&sharp_bars, DISP_W, DISP_H, &strong_disp_recipe, None)
        .expect("GPU strong-dispersion render must succeed");
    assert!(
        max_u8_diff(&gpu_strong, &cpu_strong) <= 1,
        "GPU vs CPU strong Cauchy dispersion parity exceeded 1 LSB: got {}",
        max_u8_diff(&gpu_strong, &cpu_strong)
    );
    let max_rb_fringe = cpu_strong
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .map(|px| px[0].abs_diff(px[2]))
        .max()
        .unwrap_or(0);
    assert!(
        max_rb_fringe >= 12,
        "Strong Cauchy dispersion must generate measurable R/B chroma fringing, got {max_rb_fringe} LSB"
    );
}

#[test]
fn aspect_half_diagonal_vignette_and_zero_texel_dispersion_invariants() {
    for aspect in [1.0_f32, 1.5, 16.0 / 9.0, 2.39] {
        assert!(aspect_normalized_half_diag_radius([0.5, 0.5], aspect).abs() < 1.0e-6);
        for corner in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
            let rad = aspect_normalized_half_diag_radius(corner, aspect);
            let rad_sq = aspect_normalized_half_diag_r2(corner, aspect);
            assert!(
                (rad - 1.0).abs() < 1.0e-5 && (rad_sq - 1.0).abs() < 1.0e-5,
                "Aspect {aspect} corner {corner:?} must have exact r == 1.0 (got r={rad}, r2={rad_sq})"
            );
        }
    }

    let (wide_w, wide_h) = (320_u32, 180_u32);
    let uniform_mid = vec![200_u8; (wide_w * wide_h * 3) as usize];
    let vig_recipe = FilmRecipe {
        vignette_amount: 0.75,
        lens_shading_r: -0.35,
        lens_shading_g: -0.35,
        lens_shading_b: -0.35,
        ..neutral_rgb_recipe()
    };
    let pipeline = shared_test_pipeline();
    let gpu_vig = pipeline
        .process_rgb(&uniform_mid, wide_w, wide_h, &vig_recipe, None)
        .expect("GPU 16:9 vignette+shading must succeed");
    let cpu_vig = cpu_grade_rgb_reference(&uniform_mid, wide_w, wide_h, &vig_recipe, None);
    assert!(max_u8_diff(&gpu_vig, &cpu_vig) <= 1);

    let px_at = |buf: &[u8], x: u32, y: u32| buf[((y * wide_w + x) * 3) as usize];
    let gpu_x = px_at(&gpu_vig, 160 + 86, 90);
    let gpu_y = px_at(&gpu_vig, 160, 90 + 86);
    let gpu_corner = px_at(&gpu_vig, 0, 0);
    assert!(
        gpu_x.abs_diff(gpu_y) <= 1 && gpu_x < 192 && gpu_corner < 60,
        "16:9 vignette+shading must be circular in pixel space: X(+86px)={gpu_x} vs Y(+86px)={gpu_y}, corner={gpu_corner}"
    );

    assert_live_cauchy_dispersion_zero_texel_drift_and_parity(&pipeline);
}

#[test]
fn unified_op_video_grade_rgb_sigmoid_zone_curve_and_black_anchor() {
    let pipeline = shared_test_pipeline();
    let (vid_w, vid_h) = (64_u32, 36_u32);
    let mut ramp = vec![0_u8; (vid_w * vid_h * 3) as usize];
    for row in 0..vid_h {
        for col in 0..vid_w {
            let code = if col == 0 {
                0_u8
            } else {
                u8::try_from((col * 255) / (vid_w - 1)).unwrap_or(255)
            };
            let idx = ((row * vid_w + col) * 3) as usize;
            ramp[idx] = code;
            ramp[idx + 1] = (code / 2).saturating_add(15) * u8::from(col > 0);
            ramp[idx + 2] = (code / 3) * u8::from(col > 0);
        }
    }
    let video_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        tonemap_mode: filmic_engine::recipe::TonemapMode::Sigmoid,
        shadow_lift: 0.20,
        contrast: 1.08,
        hd_gamma: 1.30,
        hd_toe: 0.20,
        hd_shoulder: 0.15,
        curves_midpoint: 0.50,
        vignette_amount: 0.0,
        grain_amount: 0.0,
        ..neutral_rgb_recipe()
    };
    assert_eq!(
        VideoGradeTonemapMode::from_recipe(&video_recipe),
        VideoGradeTonemapMode::Sigmoid
    );
    let mut video_graded = ramp.clone();
    assert!(grade_rgb_frame_with_recipe_in_place(
        &mut video_graded,
        vid_w,
        vid_h,
        false,
        false,
        &video_recipe,
        77,
    ));

    assert_eq!(
        &video_graded[0..3],
        &[0, 0, 0],
        "Black-anchored shadow_lift in grade_rgb_frame_with_recipe_in_place must keep [0, 0, 0] anchored at black"
    );
    let mut peak = 0_u8;
    for col in 1..vid_w {
        let curr = video_graded[((18 * vid_w + col) * 3) as usize];
        // Allow up to 2 LSB spatial R2-TPDF dither variance between neighboring columns.
        assert!(
            curr.saturating_add(2) >= peak,
            "Video Sigmoid + smooth Zone Curve broke monotonicity at x={col}: peak={peak} -> {curr}"
        );
        peak = peak.max(curr);
    }
    let mut direct_gpu = ramp;
    pipeline
        .process_rgb_video_in_place(&mut direct_gpu, vid_w, vid_h, &video_recipe, None)
        .expect("process_rgb_video_in_place must succeed");
    assert_eq!(&direct_gpu[0..3], &[0, 0, 0]);
}
