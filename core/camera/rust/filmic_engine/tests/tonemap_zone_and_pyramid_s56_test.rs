//! Track S56.1 (`G-07a`, `G-10`, `G-12a`) comprehensive verification suite:
//! 1. Smooth $C^\infty$ rational Zone curve (`f'(m) == gamma`, zero cusp) & black-anchored `shadow_lift`.
//! 2. Parametric hyperbolic-power `AgX` (`tonemap_mode == 0`) with opponent negative-luma rescue &
//!    energy-conserving middle-channel hue-preserving `Sigmoid` (`tonemap_mode == 3`).
//! 3. Shared 5-octave Burt-Adelson multi-scale pyramid (`multiscale_pyramid.tmpl.wgsl` + `wide::f32x8`):
//!    - Isotropic 3-bounce scene-linear red-transmission halation (`<= 15%` diagonal/cardinal anisotropy,
//!      saturated `[4.0, 0.0, 0.0]` neon excitation `> 0.05` halo energy).
//!    - Chrominance-preserving (`<= 1e-3`) Wiener-noise-gated multiplicative Clarity/Texture.
//!    - Halo-free 9-band EIGF Tone Equalizer dynamic range compression on wide step edges.
//!    - Mesa Lavapipe GPU vs `wide::f32x8` SIMD CPU parity (`pack2x16float` `f16` pyramid bounds
//!      `<= 1.0e-3` on `64×48` / `<= 3.5e-3` on 6-octave `2048p` HDR bar, tiny 3-octave `<= 1.5e-4`,
//!      and end-to-end `<= 1 LSB` `u8`).

use std::f32::consts::PI;

use filmic_engine::{
    FilmRecipe, FilmStockId,
    color_science::{
        MultiscalePyramidConfig, apply_black_anchored_shadow_lift_scalar,
        apply_black_anchored_shadow_lift_simd, apply_hd_zone_curve_scalar,
        apply_multiscale_pyramid_cpu, eval_exhaustion_zone_curve_scalar,
        eval_exhaustion_zone_curve_simd,
    },
    constants::{LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS, TONEMAP_MODE_AGX, TONEMAP_MODE_SIGMOID},
    cpu_reference::{
        cpu_grade_display_rec2020_plane_owned_with_noise_reference, cpu_grade_rgb_reference,
        cpu_grade_scene_rec2020_plane_owned_with_noise_reference,
        rec2020_science::{agx_tonemap_rec2020_cpu, sigmoid_tonemap_rec2020_cpu},
    },
    gpu_compute_kernels::create_push_constants,
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::{dng_opcode::DngNoiseModel, grading::shared_compute_device},
    tone_curves::{
        agx_tonemap_scalar, agx_tonemap_simd, agx_tonemap_with_inset_rgb,
        apply_display_adjustments_scalar, rescue_opponent_negative_luma_rgb,
        sigmoid_tonemap_block_simd, sigmoid_tonemap_rgb, sigmoid_tonemap_scalar,
    },
};

const PRNG_MULT: u64 = 6_364_136_223_846_793_005;
const PRNG_INC: u64 = 1_442_695_040_888_963_407;

#[expect(
    clippy::cast_precision_loss,
    reason = "24-bit uniform u32 mantissa fits losslessly in f32"
)]
fn next_standard_normal(state: &mut u64) -> f32 {
    const INV_24BIT: f32 = 1.0 / 16_777_216.0;
    let mut sum = 0.0_f32;
    for _ in 0..12 {
        *state = state.wrapping_mul(PRNG_MULT).wrapping_add(PRNG_INC);
        let u24 = ((*state >> 40) as u32) & 0x00FF_FFFF;
        sum += (u24 as f32) * INV_24BIT;
    }
    sum - 6.0
}

fn hsv_hue_deg(rgb: [f32; 3]) -> f32 {
    let [r, g, b] = rgb;
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    if d <= 1.0e-7 {
        return 0.0;
    }
    let raw = if (mx - r).abs() <= 1.0e-7 {
        ((g - b) / d).rem_euclid(6.0)
    } else if (mx - g).abs() <= 1.0e-7 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    raw * 60.0
}

fn wrapped_hue_diff_deg(a: f32, b: f32) -> f32 {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "floored f32 coordinates fit in isize"
)]
fn sample_plane_bilinear_r(plane: &[[f32; 3]], w: usize, h: usize, fx: f32, fy: f32) -> f32 {
    let (bx, by) = (fx.floor(), fy.floor());
    let (ix, iy) = (bx as isize, by as isize);
    let (tx, ty) = (fx - bx, fy - by);
    let rd = |x: isize, y: isize| -> f32 {
        let cx = x
            .clamp(0, w.saturating_sub(1).cast_signed())
            .cast_unsigned();
        let cy = y
            .clamp(0, h.saturating_sub(1).cast_signed())
            .cast_unsigned();
        plane[cy * w + cx][0]
    };
    let top = rd(ix, iy) * (1.0 - tx) + rd(ix + 1, iy) * tx;
    let bot = rd(ix, iy + 1) * (1.0 - tx) + rd(ix + 1, iy + 1) * tx;
    top * (1.0 - ty) + bot * ty
}

fn max_u8_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

fn assert_hi_res_octave_shifted_pyramid_parity(
    pipe: &FilmicComputePipeline,
    backend: &str,
    rec: &FilmRecipe,
    nm: DngNoiseModel,
) {
    const HI_W: u32 = 2048;
    const HI_H: u32 = 16;
    const HI_RES_PEAK_LINEAR: f32 = 2.8;
    const MAX_HI_RES_F16_PYRAMID_DIFF: f32 = 3.5e-3;
    const MAX_HI_RES_F16_RELATIVE_DIFF: f32 = 1.25e-3;
    let hi_cfg = MultiscalePyramidConfig::from_recipe(
        rec,
        (HI_W, HI_H),
        Some(FilmStockId::Tungsten800T),
        Some(nm),
        true,
    );
    let mut hi_plane = vec![[0.08_f32, 0.06, 0.05]; (HI_W * HI_H) as usize];
    for row in 0..HI_H {
        for col in 980..1068_u32 {
            hi_plane[(row * HI_W + col) as usize] = [HI_RES_PEAK_LINEAR, 0.40, 0.10];
        }
    }
    let cpu_hi = apply_multiscale_pyramid_cpu(&hi_plane, HI_W, HI_H, &hi_cfg);
    let gpu_hi = pipe
        .apply_multiscale_pyramid_f32(&hi_plane, HI_W, HI_H, &hi_cfg)
        .expect("GPU hi-res octave-shifted pyramid");
    let hi_diff = cpu_hi
        .iter()
        .zip(gpu_hi.iter())
        .flat_map(|(a, b)| (0..3).map(move |c| (a[c] - b[c]).abs()))
        .fold(0.0_f32, f32::max);
    // Intermediate GPU pyramid octaves pack into core-WGSL `pack2x16float` (`f16`, 10-bit
    // mantissa, `2^-10 ≈ 9.77e-4`). Across 6 octave-shifted 2048p round-trips around the `2.8`
    // linear HDR bar, ~1 f16 mantissa ULP produces ~2.6e-3 absolute (`< 1e-3` relative, `<= 1 LSB` sRGB8).
    assert!(
        hi_diff <= MAX_HI_RES_F16_PYRAMID_DIFF
            && (hi_diff / HI_RES_PEAK_LINEAR) <= MAX_HI_RES_F16_RELATIVE_DIFF,
        "{backend} 2048p octave-shifted pyramid diff {hi_diff:.7} > {MAX_HI_RES_F16_PYRAMID_DIFF:.4e}"
    );
}

#[test]
fn test_s56_1_c_infinity_zone_curve_and_black_anchored_shadow_lift() {
    const FD_STEP: f32 = 1.0e-4;
    const MAX_REL_SLOPE_ERR: f32 = 0.02;

    for midpoint in [0.35_f32, 0.50, 0.65] {
        for gamma in [0.6_f32, 1.0, 1.8] {
            assert!(eval_exhaustion_zone_curve_scalar(0.0, midpoint, gamma, 0.0).abs() <= 1.0e-7);
            assert!(
                (eval_exhaustion_zone_curve_scalar(1.0, midpoint, gamma, 0.0) - 1.0).abs()
                    <= 1.0e-7
            );
            assert!(
                (eval_exhaustion_zone_curve_scalar(midpoint, midpoint, gamma, 0.0) - midpoint)
                    .abs()
                    <= 1.0e-6
            );

            let yp = apply_hd_zone_curve_scalar(midpoint + FD_STEP, gamma, 0.0, 0.0, midpoint);
            let ym = apply_hd_zone_curve_scalar(midpoint - FD_STEP, gamma, 0.0, 0.0, midpoint);
            let fd_slope = (yp - ym) / (2.0 * FD_STEP);
            let rel_err = (fd_slope - gamma).abs() / gamma;
            assert!(
                rel_err <= MAX_REL_SLOPE_ERR,
                "m={midpoint}, gamma={gamma}: finite-diff slope={fd_slope:.6} (rel_err={rel_err:.5})"
            );

            let mut prev = -1.0_f32;
            for step in 0..=1024_u16 {
                let x = f32::from(step) / 1024.0;
                let y = apply_hd_zone_curve_scalar(x, gamma, 0.0, 0.0, midpoint);
                assert!(
                    y.is_finite() && y >= prev,
                    "non-monotonic at x={x}: {y} < {prev}"
                );
                prev = y;
            }

            let lanes = [0.0_f32, 0.04, 0.15, 0.33, midpoint, 0.68, 0.88, 1.0];
            let simd =
                eval_exhaustion_zone_curve_simd(wide::f32x8::from(lanes), midpoint, gamma, 0.0)
                    .to_array();
            for (x, ys) in lanes.into_iter().zip(simd) {
                let yr = eval_exhaustion_zone_curve_scalar(x, midpoint, gamma, 0.0);
                assert!(
                    (ys - yr).abs() <= 1.0e-5,
                    "SIMD mismatch at x={x}: {ys} vs {yr}"
                );
            }
        }
    }

    let lift_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        smart_awb: false,
        smart_exposure: false,
        shadow_lift: 0.35,
        hd_gamma: 1.65,
        curves_midpoint: 0.50,
        ..FilmRecipe::default()
    };
    assert!(apply_display_adjustments_scalar(0.0, &lift_recipe).abs() <= 1.0e-7);
    let lifted_015 = apply_black_anchored_shadow_lift_scalar(0.15, 0.35);
    assert!(
        lifted_015 > 0.28,
        "shadow_lift=0.35 must cleanly lift 0.15 shadows, got {lifted_015}"
    );
    let simd_lift = apply_black_anchored_shadow_lift_simd(
        wide::f32x8::from([0.0, 0.02, 0.08, 0.15, 0.30, 0.50, 0.80, 1.0]),
        0.35,
    )
    .to_array();
    assert!(simd_lift[0].abs() <= 1.0e-7 && (simd_lift[7] - 1.0).abs() <= 1.0e-6);

    // End-to-end CPU + GPU verification that pure black [0, 0, 0] stays [0, 0, 0] under shadow_lift > 0.
    let ramp_rgb: Vec<u8> = (0..16_u8)
        .flat_map(|i| {
            let v = i.saturating_mul(16);
            [v, v, v]
        })
        .cycle()
        .take(16 * 16 * RGB_CHANNELS)
        .collect();
    let cpu_out = cpu_grade_rgb_reference(&ramp_rgb, 16, 16, &lift_recipe, None);
    assert_eq!(
        &cpu_out[0..3],
        &[0, 0, 0],
        "CPU pure black must remain [0, 0, 0]"
    );
    if let Some((dev, _)) = shared_compute_device() {
        let pipe = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline");
        let gpu_out = pipe
            .process_rgb(&ramp_rgb, 16, 16, &lift_recipe, None)
            .expect("GPU process_rgb");
        assert_eq!(
            &gpu_out[0..3],
            &[0, 0, 0],
            "GPU pure black must remain [0, 0, 0]"
        );
        assert!(
            max_u8_diff(&gpu_out, &cpu_out) <= 1,
            "GPU vs CPU Zone + shadow_lift parity exceeded 1 LSB: {}",
            max_u8_diff(&gpu_out, &cpu_out)
        );
    }
}

#[test]
fn test_s56_1_parametric_agx_opponent_rescue_and_hue_preserving_sigmoid() {
    let mut sanitized = FilmRecipe {
        tonemap_mode: filmic_engine::recipe::TonemapMode::Sigmoid,
        ..FilmRecipe::default()
    };
    sanitized.sanitize();
    assert_eq!(
        sanitized.tonemap_mode,
        filmic_engine::recipe::TonemapMode::Sigmoid
    );
    let pc = create_push_constants(64, 64, &sanitized, 0.0, false);
    assert_eq!(pc.tonemap_mode(), TONEMAP_MODE_SIGMOID);

    // 1. +6.0 EV highlight rolloff (strictly monotonic, 0 < out < 1) for AgX and Sigmoid.
    let mut prev_agx = -1.0_f32;
    let mut prev_sig = -1.0_f32;
    for step in -32..=26_i16 {
        let ev = f32::from(step) * 0.25;
        let lin = 0.18_f32 * 2.0_f32.powf(ev);
        let y_agx = agx_tonemap_scalar(lin);
        let y_sig = sigmoid_tonemap_scalar(lin);
        assert!(y_agx > 0.0 && y_agx < 1.0 && y_agx > prev_agx);
        assert!(y_sig > 0.0 && y_sig < 1.0 && y_sig > prev_sig);
        prev_agx = y_agx;
        prev_sig = y_sig;
    }
    let agx_6ev = agx_tonemap_scalar(64.0);
    let sig_6ev = sigmoid_tonemap_scalar(64.0);
    assert!(agx_6ev > 0.90 && agx_6ev < 1.0, "AgX(+6 EV)={agx_6ev}");
    assert!(sig_6ev > 0.95 && sig_6ev < 1.0, "Sigmoid(+6 EV)={sig_6ev}");

    let simd_in = [0.0_f32, 0.01, 0.05, 0.18, 0.5, 1.0, 11.52, 64.0];
    let simd_agx = agx_tonemap_simd(wide::f32x8::from(simd_in)).to_array();
    for (x, ys) in simd_in.into_iter().zip(simd_agx) {
        assert!((ys - agx_tonemap_scalar(x)).abs() <= 1.0e-5);
    }

    // 2. Opponent negative-luminance rescue on out-of-gamut [-0.25, 0.05, 1.8] narrowband blue LED.
    let blue_led = [-0.25_f32, 0.05, 1.80];
    let rescued = rescue_opponent_negative_luma_rgb(blue_led, [LUMA_R, LUMA_G, LUMA_B]);
    assert!(
        rescued[0] > 0.0 && rescued[2] > rescued[1] && rescued[1] > rescued[0],
        "Opponent rescue must produce strictly positive royal blue: {rescued:?}"
    );
    for mapped in [
        agx_tonemap_with_inset_rgb(blue_led, 0.85),
        agx_tonemap_rec2020_cpu(blue_led, 0.85),
        sigmoid_tonemap_rgb(blue_led),
        sigmoid_tonemap_rec2020_cpu(blue_led),
    ] {
        assert!(
            mapped
                .iter()
                .all(|v| v.is_finite() && *v > 0.0 && *v <= 1.0)
                && mapped[2] > mapped[1]
                && mapped[2] > 0.55,
            "Narrowband blue LED collapsed or twisted: {mapped:?}"
        );
    }

    // 3. Sigmoid middle-channel hue invariance across -4 EV .. +6 EV (<= 1.5 deg drift) + SIMD parity.
    let test_chromas = [
        [0.92_f32, 0.36, 0.08],
        [0.12, 0.46, 0.96],
        [0.86, 0.14, 0.56],
        [0.16, 0.88, 0.30],
    ];
    for base in test_chromas {
        let ref_hue = hsv_hue_deg(base);
        let evs = [-4.0_f32, -2.5, -1.0, 0.0, 1.0, 2.5, 4.0, 6.0];
        let block_in: [[f32; 3]; 8] =
            std::array::from_fn(|i| base.map(|c| c * 2.0_f32.powf(evs[i])));
        let simd_blk = sigmoid_tonemap_block_simd(&block_in, [LUMA_R, LUMA_G, LUMA_B]);
        for (px_in, simd_px) in block_in.into_iter().zip(simd_blk) {
            let scalar_px = sigmoid_tonemap_rgb(px_in);
            let drift = wrapped_hue_diff_deg(hsv_hue_deg(scalar_px), ref_hue);
            assert!(
                drift <= 1.5,
                "Sigmoid hue drift {drift:.4} deg > 1.5 deg on {px_in:?} -> {scalar_px:?}"
            );
            for ch in 0..3 {
                assert!((simd_px[ch] - scalar_px[ch]).abs() <= 1.0e-5);
            }
        }
    }
}

#[test]
fn test_s56_1_gpu_vs_cpu_tonemap_modes_parity_across_raw_and_rgb() {
    let Some((dev, backend)) = shared_compute_device() else {
        return;
    };
    let pipe = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline");
    let (w, h) = (16_u32, 16_u32);
    let scene_plane: Vec<[f32; 3]> = (0..(w * h))
        .map(|idx| {
            let fx = f32::from(u16::try_from(idx % w).unwrap_or(0)) / 15.0;
            let fy = f32::from(u16::try_from(idx / w).unwrap_or(0)) / 15.0;
            if idx == 0 {
                [-0.25, 0.05, 1.80]
            } else {
                let scale = 0.04 * 2.0_f32.powf(fx * 7.5);
                [
                    scale * (0.3 + 0.7 * fy),
                    scale * 0.55,
                    scale * (1.0 - 0.5 * fy),
                ]
            }
        })
        .collect();
    let rgb8_frame: Vec<u8> = (0..(w * h))
        .flat_map(|idx| {
            let red = u8::try_from((idx * 11) % 256).unwrap_or(0);
            let green = u8::try_from((idx * 23 + 40) % 256).unwrap_or(0);
            let blue = u8::try_from((idx * 37 + 90) % 256).unwrap_or(0);
            [red, green, blue]
        })
        .collect();

    for mode in [TONEMAP_MODE_AGX, TONEMAP_MODE_SIGMOID] {
        let raw_rec = FilmRecipe {
            tonemap_mode: filmic_engine::recipe::TonemapMode::from_code(mode),
            grain_amount: 0.0,
            smart_awb: false,
            smart_exposure: false,
            ..FilmRecipe::default()
        }
        .for_raw_input();
        let gpu_raw = pipe
            .process_scene_rec2020_plane_with_noise(&scene_plane, w, h, &raw_rec, None, None)
            .expect("GPU scene rec2020");
        let cpu_raw = cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
            scene_plane.clone(),
            w,
            h,
            &raw_rec,
            None,
            None,
        );
        let raw_diff = max_u8_diff(&gpu_raw, &cpu_raw);
        assert!(
            raw_diff <= 1,
            "{backend} is_raw=1 mode={mode} max diff {raw_diff} > 1 LSB"
        );

        let rgb_rec = FilmRecipe {
            tonemap_mode: filmic_engine::recipe::TonemapMode::from_code(mode),
            grain_amount: 0.0,
            smart_awb: false,
            smart_exposure: false,
            ..FilmRecipe::default()
        }
        .for_rgb_input();
        let gpu_rgb = pipe
            .process_rgb(&rgb8_frame, w, h, &rgb_rec, None)
            .expect("GPU process_rgb");
        let cpu_rgb = cpu_grade_rgb_reference(&rgb8_frame, w, h, &rgb_rec, None);
        let rgb_diff = max_u8_diff(&gpu_rgb, &cpu_rgb);
        assert!(
            rgb_diff <= 1,
            "{backend} is_raw=0 RGB8 mode={mode} max diff {rgb_diff} > 1 LSB"
        );

        let disp_plane: Vec<[f32; 3]> = rgb8_frame
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[r, g, b]| {
                [
                    f32::from(r) / 255.0,
                    f32::from(g) / 255.0,
                    f32::from(b) / 255.0,
                ]
            })
            .collect();
        let gpu_disp = pipe
            .process_display_rec2020_plane_with_noise(&disp_plane, w, h, &rgb_rec, None, None)
            .expect("GPU display rec2020");
        let cpu_disp = cpu_grade_display_rec2020_plane_owned_with_noise_reference(
            disp_plane, w, h, &rgb_rec, None, None,
        );
        assert!(
            max_u8_diff(&gpu_disp, &cpu_disp) <= 1,
            "{backend} DisplayRec2020 mode={mode} parity > 1 LSB"
        );
    }
}

#[test]
fn test_s56_1_halation_isotropy_and_saturated_neon_excitation() {
    const SIDE: u32 = 64;
    const SIDE_USIZE: usize = SIDE as usize;
    let hal_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        halation_amount: 0.85,
        ..FilmRecipe::default()
    };
    let cfg = MultiscalePyramidConfig::from_recipe(
        &hal_recipe,
        (SIDE, SIDE),
        Some(FilmStockId::Tungsten800T),
        None,
        true,
    );

    for (px, py) in [(32_u16, 32_u16), (33_u16, 33_u16)] {
        let (col_idx, row_idx) = (usize::from(px), usize::from(py));
        let mut plane = vec![[0.0_f32; 3]; SIDE_USIZE * SIDE_USIZE];
        plane[row_idx * SIDE_USIZE + col_idx] = [4.0, 0.0, 0.0];
        let out = apply_multiscale_pyramid_cpu(&plane, SIDE, SIDE, &cfg);

        let mut halo_sum_r = 0.0_f32;
        let mut halo_sum_g = 0.0_f32;
        let mut halo_sum_b = 0.0_f32;
        for (idx, &rgb) in out.iter().enumerate() {
            if idx != row_idx * SIDE_USIZE + col_idx {
                halo_sum_r += rgb[0];
                halo_sum_g += rgb[1];
                halo_sum_b += rgb[2];
            }
        }
        assert!(
            halo_sum_r > 0.05 && halo_sum_r > halo_sum_g && halo_sum_g > halo_sum_b,
            "Saturated red neon [4,0,0] must excite warm red-dominant halation > 0.05: R={halo_sum_r:.4}, G={halo_sum_g:.4}, B={halo_sum_b:.4}"
        );

        let (fx0, fy0) = (f32::from(px), f32::from(py));
        for radius in [2.0_f32, 3.0, 4.0, 5.0] {
            let card_angles = [0.0_f32, 0.5 * PI, PI, 1.5 * PI];
            let diag_angles = [0.25 * PI, 0.75 * PI, 1.25 * PI, 1.75 * PI];
            let card_e: f32 = card_angles
                .into_iter()
                .map(|a| {
                    sample_plane_bilinear_r(
                        &out,
                        SIDE_USIZE,
                        SIDE_USIZE,
                        fx0 + radius * a.cos(),
                        fy0 + radius * a.sin(),
                    )
                })
                .sum::<f32>()
                * 0.25;
            let diag_e: f32 = diag_angles
                .into_iter()
                .map(|a| {
                    sample_plane_bilinear_r(
                        &out,
                        SIDE_USIZE,
                        SIDE_USIZE,
                        fx0 + radius * a.cos(),
                        fy0 + radius * a.sin(),
                    )
                })
                .sum::<f32>()
                * 0.25;
            let anisotropy = (diag_e - card_e).abs() / card_e.max(1.0e-6);
            assert!(
                anisotropy <= 0.15,
                "impulse ({px},{py}) r={radius}: cardinal={card_e:.5}, diagonal={diag_e:.5}, anisotropy={:.2}% > 15%",
                anisotropy * 100.0
            );
        }
    }
}

#[test]
fn test_s56_1_multiplicative_clarity_chrominance_wiener_noise_and_eigf_halo_free() {
    const W_U32: u32 = 96;
    const H_U32: u32 = 64;
    const W: usize = W_U32 as usize;
    const H: usize = H_U32 as usize;

    // 1. Multiplicative Clarity preserves exact R:G:B chrominance ratios (<= 1e-3) without overshoot.
    let base_ratio = [0.40_f32, 0.20, 0.10];
    let colored_tex: Vec<[f32; 3]> = (0..(W * H))
        .map(|idx| {
            let x = f32::from(u16::try_from(idx % W).unwrap_or(0));
            let y = f32::from(u16::try_from(idx / W).unwrap_or(0));
            let wave = 1.0 + 0.25 * ((x * 0.45).sin() * (y * 0.45).cos());
            base_ratio.map(|c| c * wave)
        })
        .collect();
    let clarity_rec = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        clarity: 0.80,
        ..FilmRecipe::default()
    };
    let low_iso_cfg = MultiscalePyramidConfig::from_recipe(
        &clarity_rec,
        (W_U32, H_U32),
        None,
        Some(DngNoiseModel::from_iso(100)),
        true,
    );
    let clarity_out = apply_multiscale_pyramid_cpu(&colored_tex, W_U32, H_U32, &low_iso_cfg);
    for &px in &clarity_out {
        let rg = px[0] / px[1].max(1.0e-6);
        let gb = px[1] / px[2].max(1.0e-6);
        assert!(
            (rg - 2.0).abs() <= 1.0e-3 && (gb - 2.0).abs() <= 1.0e-3,
            "Multiplicative clarity shifted RGB chrominance ratios: {px:?}"
        );
    }

    // 2. DNG Poisson-Gaussian Wiener noise floor suppresses amplification on high-ISO noisy flat patch.
    let mut rng = 0x5601_2026_1119_u64;
    let noisy_flat: Vec<[f32; 3]> = (0..(W * H))
        .map(|_| {
            let n = 0.018 * next_standard_normal(&mut rng);
            [(0.12 + n).max(0.01); 3]
        })
        .collect();
    let high_iso_cfg = MultiscalePyramidConfig::from_recipe(
        &clarity_rec,
        (W_U32, H_U32),
        None,
        Some(DngNoiseModel::from_iso(12_800)),
        true,
    );
    let out_unescorted = apply_multiscale_pyramid_cpu(&noisy_flat, W_U32, H_U32, &low_iso_cfg);
    let out_wiener = apply_multiscale_pyramid_cpu(&noisy_flat, W_U32, H_U32, &high_iso_cfg);
    let delta_rms = |a: &[[f32; 3]], b: &[[f32; 3]]| -> f64 {
        let s: f64 = a
            .iter()
            .zip(b.iter())
            .map(|(p, q)| f64::from(p[1] - q[1]).powi(2))
            .sum();
        let len_u32 = u32::try_from(a.len()).unwrap_or(1);
        (s / f64::from(len_u32)).sqrt()
    };
    let amp_low_iso = delta_rms(&out_unescorted, &noisy_flat);
    let amp_high_iso = delta_rms(&out_wiener, &noisy_flat);
    assert!(
        amp_high_iso < amp_low_iso * 0.35,
        "Wiener gate must suppress ISO 12800 noise boost: iso12800={amp_high_iso:.6} vs iso100={amp_low_iso:.6}"
    );

    // 3. 9-Band EIGF Tone Equalizer compresses wide shadow/highlight step edge without halo reversal.
    let step_plane: Vec<[f32; 3]> = (0..(W * H))
        .map(|idx| {
            if (idx % W) < W / 2 {
                [0.02; 3]
            } else {
                [0.85; 3]
            }
        })
        .collect();
    let eigf_rec = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        local_tonemap_strength: 0.85,
        ..FilmRecipe::default()
    };
    let eigf_cfg =
        MultiscalePyramidConfig::from_recipe(&eigf_rec, (W_U32, H_U32), None, None, true);
    let eigf_out = apply_multiscale_pyramid_cpu(&step_plane, W_U32, H_U32, &eigf_cfg);
    let mid_row = &eigf_out[(H / 2) * W..(H / 2 + 1) * W];
    let shadow_far = mid_row[8][1];
    let highlight_far = mid_row[W - 8][1];
    let shadow_min = mid_row[..W / 2]
        .iter()
        .map(|p| p[1])
        .fold(f32::INFINITY, f32::min);
    let highlight_max = mid_row[W / 2..]
        .iter()
        .map(|p| p[1])
        .fold(0.0_f32, f32::max);
    assert!(shadow_far > 0.030 && highlight_far < 0.78);
    assert!(
        shadow_min >= shadow_far - 1.5e-3 && highlight_max <= highlight_far + 5.0e-3,
        "EIGF step edge exhibited halo reversal: shadow_far={shadow_far:.5} (min={shadow_min:.5}), highlight_far={highlight_far:.5} (max={highlight_max:.5})"
    );
}

#[test]
fn test_s56_1_multiscale_pyramid_gpu_vs_simd_cpu_parity() {
    const MAX_F16_PYRAMID_DIFF: f32 = 1.0e-3;
    let Some((dev, backend)) = shared_compute_device() else {
        return;
    };
    let pipe = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline");
    let (w, h) = (64_u32, 48_u32);
    let mut plane = vec![[0.0_f32; 3]; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let base = if x < w / 2 { 0.035_f32 } else { 0.65_f32 };
            let xf = f32::from(u16::try_from(x).unwrap_or(0));
            let yf = f32::from(u16::try_from(y).unwrap_or(0));
            let tex = 1.0 + 0.18 * ((xf * 0.5).sin() * (yf * 0.4).cos());
            plane[(y * w + x) as usize] = [base * tex * 1.15, base * tex, base * tex * 0.85];
        }
    }
    plane[(24 * w + 16) as usize] = [3.6, 0.15, 0.05];

    let rec = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        local_tonemap_strength: 0.75,
        clarity: 0.55,
        halation_amount: 0.65,
        tonemap_mode: filmic_engine::recipe::TonemapMode::Sigmoid,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let nm = DngNoiseModel::from_iso(800);
    let cfg = MultiscalePyramidConfig::from_recipe(
        &rec,
        (w, h),
        Some(FilmStockId::Tungsten800T),
        Some(nm),
        true,
    );

    let cpu_f32 = apply_multiscale_pyramid_cpu(&plane, w, h, &cfg);
    let gpu_f32 = pipe
        .apply_multiscale_pyramid_f32(&plane, w, h, &cfg)
        .expect("GPU apply_multiscale_pyramid_f32");
    let max_f32_diff = cpu_f32
        .iter()
        .zip(gpu_f32.iter())
        .flat_map(|(a, b)| (0..3).map(move |c| (a[c] - b[c]).abs()))
        .fold(0.0_f32, f32::max);
    // GPU pyramid stores intermediate octaves in core-WGSL `pack2x16float` (`f16`, 10-bit
    // mantissa, `2^-10 ≈ 9.77e-4`), yielding sub-1-f16-ULP (`<= 1.0e-3`, `<= 1 LSB` sRGB8)
    // linear parity even around the `3.6` HDR specular spike.
    assert!(
        max_f32_diff <= MAX_F16_PYRAMID_DIFF,
        "{backend} multiscale_pyramid f32 diff {max_f32_diff:.7} > {MAX_F16_PYRAMID_DIFF:.4e}"
    );

    // Also verify tiny (< 16 px) 3-octave fast path GPU vs CPU parity.
    let tiny_plane = vec![[0.25_f32, 0.18, 0.12]; 12 * 10];
    let cpu_tiny = apply_multiscale_pyramid_cpu(&tiny_plane, 12, 10, &cfg);
    let gpu_tiny = pipe
        .apply_multiscale_pyramid_f32(&tiny_plane, 12, 10, &cfg)
        .expect("GPU tiny pyramid");
    let tiny_diff = cpu_tiny
        .iter()
        .zip(gpu_tiny.iter())
        .flat_map(|(a, b)| (0..3).map(move |c| (a[c] - b[c]).abs()))
        .fold(0.0_f32, f32::max);
    assert!(
        tiny_diff <= 1.5e-4,
        "{backend} 3-octave tiny diff {tiny_diff:.7}"
    );

    // Also verify >1080p (spatial_scale > 1.0) octave-shifted 5-octave GPU vs SIMD CPU parity.
    assert_hi_res_octave_shifted_pyramid_parity(&pipe, backend, &rec, nm);

    // End-to-end scene-linear Rec.2020 grade parity (pyramid + Sigmoid + Yrg <= 1 LSB).
    let mut gpu_rec = rec.clone();
    gpu_rec.film_stock = Some(FilmStockId::Tungsten800T);
    let gpu_u8 = pipe
        .process_scene_rec2020_plane_with_noise(&plane, w, h, &gpu_rec, None, Some(nm))
        .expect("GPU full scene rec2020");
    let cpu_u8 = cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
        plane,
        w,
        h,
        &gpu_rec,
        Some(FilmStockId::Tungsten800T),
        Some(nm),
    );
    let e2e_diff = max_u8_diff(&gpu_u8, &cpu_u8);
    assert!(
        e2e_diff <= 1,
        "{backend} end-to-end pyramid + Sigmoid u8 diff {e2e_diff} > 1 LSB"
    );
}
