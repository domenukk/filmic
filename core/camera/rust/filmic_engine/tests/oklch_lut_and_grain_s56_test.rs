//! Track S56.2 (`G-11` & `G-12b`) comprehensive algorithmic & GPU/SIMD parity suite:
//! 1. Helmholtz-Kohlrausch `OKLCH` brightness-chroma compensation, pure D65 white `1.0` (`255`)
//!    recovery (zero `0.986` ceiling), `OutputColorSpace::DisplayP3` wide-gamut preservation, and
//!    8-band `hsl_hue_shifts` with neutral chroma taper & `3x3` chroma guide.
//! 2. Dynamic `17^3..=65^3` (`17^3`, `64^3`) multi-space (`PostDisplay`, `SceneLinearRec2020`,
//!    `AcesCctAp1`, `AppleLogBt2020`) 3D LUTs with `C^1` Fritsch-Carlson Monotone PCHIP Hermite.
//! 3. 0-ULP integer-hashed (`PCG32`) 4-sample Irwin-Hall per-layer CMY Selwyn dye-density grain
//!    scaled by `FilmFormatGauge` (`Super8..Large4x5`).
//! 4. Kodak DIR coupler interlayer edge inhibition (`delta == 0` on flat patches, boost at color
//!    boundaries) and `Negadoctor` Beer-Lambert Cineon orange-mask negative-scan inversion.

use std::fmt::Write as _;

use filmic_engine::{
    FilmRecipe,
    color_science::{
        CubeLut3D, LUT_TEXEL_COMPONENTS, LutColorSpace, LutInterpolationMode, NegativeScanConfig,
        OutputColorSpace, apple_log_decode, apple_log_encode, apply_dir_coupler_plane_cpu,
        apply_lut_pchip_plane_in_place_simd, apply_negative_scan_inversion_block_simd,
        apply_negative_scan_inversion_scalar_rgb, iec_61966_2_1_eotf, iec_61966_2_1_oetf,
        infer_lut_dim_from_rgba_floats, linear_display_p3_to_rec2020, linear_rec2020_to_srgb,
        sample_packed_lut_pchip, sample_packed_lut_tetrahedral,
    },
    constants::RGB_CHANNELS,
    cpu_reference::{
        cpu_grade_display_rec2020_plane_owned_with_noise_reference,
        cpu_grade_float_plane_with_uniforms_reference, cpu_grade_rgb_reference,
        cpu_grade_rgb_with_uniforms_reference,
        grain_emulsion::{
            CpuGrainParams, GrainRowCache, apply_cpu_film_grain_pixel_cached,
            irwin_hall_normal_simd, irwin_hall_normal_u32, pcg_hash_u32, pcg_hash_u32_simd,
        },
        oklch_science::{
            apply_oklch_selective_color_block_simd, apply_oklch_selective_color_full_cpu,
            gamut_safe_oklab_to_output_rgb, gamut_safe_oklab_to_srgb_cpu, oklch_hk_brightness_cpu,
            oklch_hk_compensate_lightness_cpu, oklch_hk_compensate_lightness_simd,
            output_rgb_to_oklab_cpu, smooth_oklab_chroma_3x3_cpu, srgb_to_oklab_cpu,
        },
    },
    gpu_compute_kernels::FilmSimUniforms,
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::grading::shared_compute_device,
    presets::{FilmFormatGauge, FilmStockId, preset_for_stock, resolve_active_lut},
};
use wide::{f32x8, u32x8};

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

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] rounded f32 fits in u8"
)]
fn unit_f32_to_u8(val: f32) -> u8 {
    (val.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn max_u8_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

fn oklab_hue_deg(lab: [f32; 3]) -> f32 {
    lab[2].atan2(lab[1]).to_degrees().rem_euclid(360.0)
}

fn signed_angle_diff_deg(from_deg: f32, to_deg: f32) -> f32 {
    (to_deg - from_deg + 180.0).rem_euclid(360.0) - 180.0
}

#[expect(
    clippy::cast_precision_loss,
    reason = "LUT lattice indices (<= 65) fit losslessly in f32"
)]
fn build_nonlinear_lut_rgba(dim: usize) -> Vec<f32> {
    let denom = (dim.saturating_sub(1)).max(1) as f32;
    let mut out = Vec::with_capacity(dim * dim * dim * LUT_TEXEL_COMPONENTS);
    for bz in 0..dim {
        let b = (bz as f32) / denom;
        for gy in 0..dim {
            let g = (gy as f32) / denom;
            for rx in 0..dim {
                let r = (rx as f32) / denom;
                let curve = |x: f32, p: f32| {
                    let xp = x.powf(p);
                    (xp / (xp + (1.0 - x).powf(p))).clamp(0.0, 1.0)
                };
                let mr = (0.90 * curve(r, 1.45) + 0.10 * g).clamp(0.0, 1.0);
                let mg = (0.92 * curve(g, 1.20) + 0.08 * b).clamp(0.0, 1.0);
                let mb = (0.86 * curve(b, 0.85) + 0.14 * (1.0 - r) * b).clamp(0.0, 1.0);
                out.extend_from_slice(&[mr, mg, mb, 1.0]);
            }
        }
    }
    out
}

fn assert_hk_white_and_display_p3_preservation() {
    let lab_white = srgb_to_oklab_cpu([1.0, 1.0, 1.0]);
    let srgb_white = gamut_safe_oklab_to_srgb_cpu(lab_white);
    let p3_white = gamut_safe_oklab_to_output_rgb([1.0, 0.0, 0.0], OutputColorSpace::DisplayP3);
    for ch in 0..RGB_CHANNELS {
        assert!(
            srgb_white[ch] >= 0.9999 && p3_white[ch] >= 0.9999,
            "D65 white must map to >= 0.9999 (zero 0.986 ceiling), got srgb={srgb_white:?}, p3={p3_white:?}"
        );
    }
    let white_patch = vec![255_u8; 32 * 32 * RGB_CHANNELS];
    let cpu_white = cpu_grade_rgb_reference(&white_patch, 32, 32, &neutral_rgb_recipe(), None);
    assert!(cpu_white.iter().all(|&v| v == 255));

    assert_eq!(
        oklch_hk_compensate_lightness_cpu(0.62, 0.0, 0.0).to_bits(),
        0.62_f32.to_bits(),
    );
    for probe in [
        [0.08_f32, 0.16, 0.92],
        [0.92, 0.10, 0.14],
        [0.88, 0.10, 0.82],
    ] {
        let lab = srgb_to_oklab_cpu(probe);
        let c0 = lab[1].hypot(lab[2]);
        let b_ref = oklch_hk_brightness_cpu(lab[0], c0);
        let mut prev_l = lab[0];
        for scale in [1.20_f32, 1.45, 1.75, 2.15] {
            let c1 = c0 * scale;
            let l1 = oklch_hk_compensate_lightness_cpu(lab[0], c0, c1);
            assert!(l1 < prev_l, "H-K boost must lower L: {l1} >= {prev_l}");
            assert!((oklch_hk_brightness_cpu(l1, c1) - b_ref).abs() <= 1.0e-5);
            prev_l = l1;
        }
    }
    let l_lanes = f32x8::from([0.50, 0.65, 0.72, 0.40, 0.80, 0.55, 0.30, 0.90]);
    let before_lanes = f32x8::from([0.0, 0.08, 0.14, 0.20, 0.05, 0.18, 0.24, 0.0]);
    let after_lanes = f32x8::from([0.0, 0.16, 0.22, 0.30, 0.02, 0.28, 0.35, 0.0]);
    let simd_hk = oklch_hk_compensate_lightness_simd(l_lanes, before_lanes, after_lanes).to_array();
    for (idx, &got) in simd_hk.iter().enumerate() {
        let sc = oklch_hk_compensate_lightness_cpu(
            l_lanes.to_array()[idx],
            before_lanes.to_array()[idx],
            after_lanes.to_array()[idx],
        );
        assert!((got - sc).abs() <= 1.0e-6);
    }

    let lab_p3_red = output_rgb_to_oklab_cpu([1.0, 0.0, 0.0], OutputColorSpace::DisplayP3);
    let mapped_p3 = gamut_safe_oklab_to_output_rgb(lab_p3_red, OutputColorSpace::DisplayP3);
    let mapped_srgb = gamut_safe_oklab_to_output_rgb(lab_p3_red, OutputColorSpace::Srgb);
    let p3_lab_rt = output_rgb_to_oklab_cpu(mapped_p3, OutputColorSpace::DisplayP3);
    let srgb_lab_rt = output_rgb_to_oklab_cpu(mapped_srgb, OutputColorSpace::Srgb);
    assert!(p3_lab_rt[1].hypot(p3_lab_rt[2]) > srgb_lab_rt[1].hypot(srgb_lab_rt[2]) + 0.025);
}

fn assert_8band_hue_shifts_cpu_and_simd() -> ([[f32; 3]; 8], [f32; 8], [f32; 8], [f32; 8]) {
    let mut hue_shifts = [0.0_f32; 8];
    hue_shifts[0] = -24.0;
    hue_shifts[5] = 28.0;
    let eval_hue_only = |px: [f32; 3]| {
        apply_oklch_selective_color_full_cpu(
            px,
            true,
            &[0.0; 8],
            &[0.0; 8],
            &hue_shifts,
            false,
            OutputColorSpace::Srgb,
        )
    };
    let (blue_in, green_in, grey_in) = ([0.12_f32, 0.26, 0.90], [0.18, 0.78, 0.24], [0.42; 3]);
    let (blue_out, green_out, grey_out) = (
        eval_hue_only(blue_in),
        eval_hue_only(green_in),
        eval_hue_only(grey_in),
    );
    let blue_rot = signed_angle_diff_deg(
        oklab_hue_deg(srgb_to_oklab_cpu(blue_in)),
        oklab_hue_deg(srgb_to_oklab_cpu(blue_out)),
    );
    let green_rot = signed_angle_diff_deg(
        oklab_hue_deg(srgb_to_oklab_cpu(green_in)),
        oklab_hue_deg(srgb_to_oklab_cpu(green_out)),
    );
    assert!((16.0..=30.0).contains(&blue_rot), "blue_rot={blue_rot:.2}");
    assert!(green_rot.abs() <= 0.5, "green_rot={green_rot:.3}");
    assert_eq!(grey_out.map(f32::to_bits), grey_in.map(f32::to_bits));

    let mut noisy_shadow_lab = [[0.18_f32, 0.0, 0.0]; 9];
    noisy_shadow_lab[4] = [0.18, 0.018, -0.015];
    let raw_speck_c = noisy_shadow_lab[4][1].hypot(noisy_shadow_lab[4][2]);
    smooth_oklab_chroma_3x3_cpu(&mut noisy_shadow_lab, 3, 3);
    assert!(noisy_shadow_lab[4][1].hypot(noisy_shadow_lab[4][2]) < raw_speck_c * 0.35);

    let block_in = [
        blue_in,
        green_in,
        grey_in,
        [0.88, 0.16, 0.18],
        [0.85, 0.62, 0.15],
        [0.15, 0.72, 0.78],
        [0.72, 0.18, 0.78],
        [1.0, 1.0, 1.0],
    ];
    let sat_b = [0.25, 0.0, -0.20, 0.15, 0.0, 0.30, -0.15, 0.10];
    let lum_b = [0.05, 0.0, 0.08, -0.06, 0.0, -0.08, 0.04, 0.0];
    let simd_out = apply_oklch_selective_color_block_simd(
        &block_in,
        &sat_b,
        &lum_b,
        &hue_shifts,
        OutputColorSpace::Srgb,
    );
    for (idx, (&simd_px, &src_px)) in simd_out.iter().zip(&block_in).enumerate() {
        let sc = apply_oklch_selective_color_full_cpu(
            src_px,
            true,
            &sat_b,
            &lum_b,
            &hue_shifts,
            false,
            OutputColorSpace::Srgb,
        );
        for ch in 0..RGB_CHANNELS {
            assert!((simd_px[ch] - sc[ch]).abs() <= 2.0e-5, "lane {idx} ch {ch}");
        }
    }
    (block_in, sat_b, lum_b, hue_shifts)
}

fn assert_8band_hue_shifts_gpu_parity(
    block_in: &[[f32; 3]; 8],
    sat_b: &[f32; 8],
    lum_b: &[f32; 8],
    hue_shifts: [f32; 8],
) {
    let Some((device, backend)) = shared_compute_device() else {
        return;
    };
    let pipe = FilmicComputePipeline::new(device).expect("GPU pipeline");
    let (w, h) = (32_u32, 32_u32);
    let rgb_chart: Vec<u8> = (0..(w * h) as usize)
        .flat_map(|i| block_in[i % block_in.len()].map(unit_f32_to_u8))
        .collect();
    let hsl_rec = FilmRecipe {
        hsl_sat_reds: sat_b[0],
        hsl_sat_yellows: sat_b[2],
        hsl_sat_greens: sat_b[3],
        hsl_sat_blues: sat_b[5],
        hsl_sat_purples: sat_b[6],
        hsl_sat_magentas: sat_b[7],
        hsl_lum_reds: lum_b[0],
        hsl_lum_yellows: lum_b[2],
        hsl_lum_greens: lum_b[3],
        hsl_lum_blues: lum_b[5],
        hsl_lum_purples: lum_b[6],
        ..neutral_rgb_recipe()
    };
    let uniforms =
        FilmSimUniforms::from_recipe(&hsl_rec, (w, h), None).with_hsl_hue_shifts(hue_shifts);
    let gpu = pipe
        .process_rgb_with_uniforms(&rgb_chart, w, h, &hsl_rec, None, uniforms)
        .expect("GPU 8-band hue shift");
    let cpu = cpu_grade_rgb_with_uniforms_reference(&rgb_chart, w, h, &hsl_rec, None, &uniforms);
    assert!(
        max_u8_diff(&gpu, &cpu) <= 1,
        "{backend} OKLCH parity > 1 LSB"
    );

    let disp_plane = vec![
        linear_display_p3_to_rec2020([1.0, 0.0, 0.0]).map(iec_61966_2_1_oetf);
        (w * h) as usize
    ];
    let p3_rec = FilmRecipe {
        color_space: OutputColorSpace::DisplayP3,
        saturation: 1.16,
        ..neutral_rgb_recipe()
    };
    let gpu_p3 = pipe
        .process_display_rec2020_plane_with_noise(&disp_plane, w, h, &p3_rec, None, None)
        .expect("GPU P3 saturation");
    let cpu_p3 = cpu_grade_display_rec2020_plane_owned_with_noise_reference(
        disp_plane, w, h, &p3_rec, None, None,
    );
    assert!(
        max_u8_diff(&gpu_p3, &cpu_p3) <= 1,
        "{backend} P3 parity > 1 LSB"
    );
    let lin_p3_out =
        [gpu_p3[0], gpu_p3[1], gpu_p3[2]].map(|b| iec_61966_2_1_eotf(f32::from(b) / 255.0));
    let srgb_equiv = linear_rec2020_to_srgb(linear_display_p3_to_rec2020(lin_p3_out));
    assert!(srgb_equiv[1] < -0.02, "sRGB G={:.4}", srgb_equiv[1]);
}

#[test]
fn test_s56_2_hk_oklch_white_ceiling_display_p3_and_8band_hue_shifts() {
    assert_hk_white_and_display_p3_preservation();
    let (block_in, sat_b, lum_b, hue_shifts) = assert_8band_hue_shifts_cpu_and_simd();
    assert_8band_hue_shifts_gpu_parity(&block_in, &sat_b, &lum_b, hue_shifts);
}

fn assert_pchip_c1_smoothness_and_monotonicity(lut_17: &[f32]) {
    const STEPS: usize = 512;
    let mut tet_r = Vec::with_capacity(STEPS);
    let mut pchip_r = Vec::with_capacity(STEPS);
    let mut ramp_pts = Vec::with_capacity(STEPS);
    for i in 0..STEPS {
        #[expect(clippy::cast_precision_loss, reason = "512 steps fit in f32")]
        let u = (i as f32) / ((STEPS - 1) as f32);
        let pt = [u, u.powf(1.35), (1.0 - 0.82 * u).clamp(0.0, 1.0)];
        ramp_pts.push(pt);
        tet_r.push(sample_packed_lut_tetrahedral(lut_17, 17, pt)[0]);
        pchip_r.push(sample_packed_lut_pchip(lut_17, 17, pt)[0]);
    }
    let max_d2 = |vals: &[f32]| -> f32 {
        vals.windows(3)
            .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
            .fold(0.0_f32, f32::max)
    };
    let d2_tet = max_d2(&tet_r);
    let d2_pchip = max_d2(&pchip_r);
    assert!(
        d2_pchip < d2_tet * 0.45,
        "MonotonePchip must eliminate C^0 creases: pchip={d2_pchip:.6} vs tet={d2_tet:.6}"
    );

    let mut simd_plane = ramp_pts.clone();
    apply_lut_pchip_plane_in_place_simd(&mut simd_plane, lut_17, 17);
    for (&simd_px, &pt) in simd_plane.iter().zip(&ramp_pts) {
        let sc_px = sample_packed_lut_pchip(lut_17, 17, pt);
        for ch in 0..RGB_CHANNELS {
            assert!((simd_px[ch] - sc_px[ch]).abs() <= 1.0e-6);
        }
    }

    let mut step_lut = Vec::with_capacity(17 * 17 * 17 * LUT_TEXEL_COMPONENTS);
    for bz in 0..17 {
        for gy in 0..17 {
            for rx in 0..17 {
                let v = if rx + gy + bz >= 24 {
                    0.80_f32
                } else {
                    0.20_f32
                };
                step_lut.extend_from_slice(&[v, v, v, 1.0]);
            }
        }
    }
    let mut prev_step = 0.20_f32;
    for i in 0..=200_u16 {
        let u = f32::from(i) / 200.0;
        let s = sample_packed_lut_pchip(&step_lut, 17, [u, u, u])[0];
        assert!(
            (0.20 - 1.0e-6..=0.80 + 1.0e-6).contains(&s),
            "overshoot {s}"
        );
        assert!(s + 1.0e-6 >= prev_step, "non-monotonic {s} < {prev_step}");
        prev_step = s;
    }
}

#[test]
fn test_s56_2_dynamic_17_64_multispace_pchip_3d_luts() {
    for v in [0.0_f32, 0.005, 0.018, 0.18, 0.50, 1.0] {
        assert!((apple_log_decode(apple_log_encode(v)) - v).abs() <= 2.0e-5);
    }
    let mut cube_txt =
        String::from("# FILMIC_LUT_SPACE: AcesCctAp1\nTITLE \"S56 Test\"\nLUT_3D_SIZE 2\n");
    for z in 0..2 {
        for y in 0..2 {
            for x in 0..2 {
                writeln!(cube_txt, "{x}.0 {y}.0 {z}.0").expect("append cube line");
            }
        }
    }
    let parsed = CubeLut3D::parse(&cube_txt).expect("parse .cube with FILMIC_LUT_SPACE");
    assert_eq!(parsed.color_space, LutColorSpace::AcesCctAp1);

    let lut_17 = build_nonlinear_lut_rgba(17);
    let lut_64 = build_nonlinear_lut_rgba(64);
    assert_eq!(infer_lut_dim_from_rgba_floats(&lut_17), Some(17));
    assert_eq!(infer_lut_dim_from_rgba_floats(&lut_64), Some(64));
    assert_pchip_c1_smoothness_and_monotonicity(&lut_17);

    let Some((device, backend)) = shared_compute_device() else {
        return;
    };
    let pipe = FilmicComputePipeline::new(device).expect("GPU pipeline");
    let (w, h) = (32_u32, 16_u32);
    let mut src_rgb = Vec::with_capacity((w * h) as usize * RGB_CHANNELS);
    for y in 0..h {
        for x in 0..w {
            #[expect(clippy::cast_possible_truncation, reason = "clamped u8 test ramp")]
            let px = [
                ((x * 255) / (w - 1)) as u8,
                ((y * 255) / (h - 1)) as u8,
                (((x + y) * 255) / (w + h - 2)) as u8,
            ];
            src_rgb.extend_from_slice(&px);
        }
    }
    let rec = neutral_rgb_recipe();
    for (dim, lut_buf) in [(17_u32, &lut_17), (64_u32, &lut_64)] {
        let mut space_outputs = Vec::new();
        for space in [
            LutColorSpace::PostDisplay,
            LutColorSpace::SceneLinearRec2020,
            LutColorSpace::AcesCctAp1,
            LutColorSpace::AppleLogBt2020,
        ] {
            for interp in [
                LutInterpolationMode::Tetrahedral,
                LutInterpolationMode::MonotonePchip,
            ] {
                let uniforms = FilmSimUniforms::from_recipe(&rec, (w, h), None)
                    .with_lut_config(dim, space, interp);
                let gpu = pipe
                    .process_rgb_with_uniforms(&src_rgb, w, h, &rec, Some(lut_buf), uniforms)
                    .expect("GPU dynamic multi-space LUT");
                let cpu = cpu_grade_rgb_with_uniforms_reference(
                    &src_rgb,
                    w,
                    h,
                    &rec,
                    Some(lut_buf),
                    &uniforms,
                );
                assert!(
                    max_u8_diff(&gpu, &cpu) <= 1,
                    "{backend} dim={dim}^3 space={space:?} interp={interp:?} parity > 1 LSB"
                );
                if interp == LutInterpolationMode::MonotonePchip {
                    space_outputs.push((space, gpu));
                }
            }
        }
        for i in 0..space_outputs.len() {
            for j in (i + 1)..space_outputs.len() {
                assert!(
                    max_u8_diff(&space_outputs[i].1, &space_outputs[j].1) >= 4,
                    "LutColorSpace {:?} vs {:?} indistinguishable",
                    space_outputs[i].0,
                    space_outputs[j].0
                );
            }
        }
    }
}

fn assert_pcg_irwin_hall_hash_and_distribution() {
    const SAMPLE_SIDE: i32 = 128;
    for base in [0_u32, 1337, 0xDEAD_BEEF, 0xFFFF_FF00] {
        let lanes: [u32; 8] =
            std::array::from_fn(|i| base.wrapping_add(u32::try_from(i).unwrap_or(0) * 7919));
        let simd_h = pcg_hash_u32_simd(u32x8::from(lanes)).to_array();
        for (&got, &lane_in) in simd_h.iter().zip(&lanes) {
            assert_eq!(got, pcg_hash_u32(lane_in));
        }
    }
    let (mut sum, mut sum_sq) = (0.0_f64, 0.0_f64);
    for y in 0..SAMPLE_SIDE {
        for x_base in (0..SAMPLE_SIDE).step_by(8) {
            let cx: [i32; 8] = std::array::from_fn(|i| x_base + i32::try_from(i).unwrap_or(0));
            let cy = [y; 8];
            let simd_n = irwin_hall_normal_simd(cx, cy, 2750).to_array();
            for (&got, (&px_x, &px_y)) in simd_n.iter().zip(cx.iter().zip(&cy)) {
                let sc_n = irwin_hall_normal_u32(px_x, px_y, 2750);
                assert!((got - sc_n).abs() <= 1.0e-6);
                let v = f64::from(sc_n);
                sum += v;
                sum_sq += v * v;
            }
        }
    }
    let n_total = f64::from(SAMPLE_SIDE * SAMPLE_SIDE);
    let mean = sum / n_total;
    let var = sum_sq / n_total - mean * mean;
    assert!(mean.abs() < 0.02, "mean={mean:.4}");
    assert!((var - 1.0).abs() < 0.04, "var={var:.4}");
}

fn lag1_corr_for_gauge(gauge: FilmFormatGauge) -> f32 {
    const GW: usize = 128;
    const GH: usize = 48;
    let mut cache = GrainRowCache::default();
    let mut params = CpuGrainParams::from_coord_scale(1.0, 0.50, 0.45, 1.0, 2.0)
        .with_format_gauge(gauge)
        .with_seed_u32(2000);
    params.max_dim = 512.0;
    let mut vals = vec![0.0_f32; GW * GH];
    for y in 0..GH {
        for x in 0..GW {
            vals[y * GW + x] =
                apply_cpu_film_grain_pixel_cached([0.38; 3], (x, y), params, &mut cache)[1] - 0.38;
        }
    }
    let (mut num, mut den_a, mut den_b) = (0.0_f64, 0.0_f64, 0.0_f64);
    for y in 0..GH {
        for x in 0..(GW - 1) {
            let (a, b) = (f64::from(vals[y * GW + x]), f64::from(vals[y * GW + x + 1]));
            num += a * b;
            den_a += a * a;
            den_b += b * b;
        }
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "correlation in [-1, 1] fits in f32"
    )]
    let corr = (num / (den_a * den_b).sqrt().max(1.0e-12)) as f32;
    corr
}

#[test]
fn test_s56_2_zero_ulp_pcg_irwin_hall_per_layer_cmy_grain_and_format_gauges() {
    assert_pcg_irwin_hall_hash_and_distribution();

    let channel_variances = |patch: [f32; 3]| -> [f32; 3] {
        let mut cache = GrainRowCache::default();
        let params =
            CpuGrainParams::from_coord_scale(1.0, 0.55, 0.35, 0.0, 1.25).with_seed_u32(1250);
        let (mut sums, mut sqs) = ([0.0_f64; 3], [0.0_f64; 3]);
        for y in 0..64_usize {
            for x in 0..64_usize {
                let out = apply_cpu_film_grain_pixel_cached(patch, (x, y), params, &mut cache);
                for ch in 0..3 {
                    let d = f64::from(out[ch] - patch[ch]);
                    sums[ch] += d;
                    sqs[ch] += d * d;
                }
            }
        }
        let inv_n = 1.0 / 4096.0_f64;
        std::array::from_fn(|ch| {
            let m = sums[ch] * inv_n;
            #[expect(clippy::cast_possible_truncation, reason = "variance fits in f32")]
            let v = (sqs[ch] * inv_n - m * m).max(0.0) as f32;
            v
        })
    };
    let var_red_patch = channel_variances([0.38, 0.015, 0.015]);
    let var_blue_patch = channel_variances([0.015, 0.015, 0.38]);
    assert!(
        var_red_patch[0] > var_red_patch[2] * 12.0,
        "Red: {var_red_patch:?}"
    );
    assert!(
        var_blue_patch[2] > var_blue_patch[0] * 12.0,
        "Blue: {var_blue_patch:?}"
    );

    let super8_corr = lag1_corr_for_gauge(FilmFormatGauge::Super8);
    let full35_corr = lag1_corr_for_gauge(FilmFormatGauge::FullFrame35mm);
    let large4x5_corr = lag1_corr_for_gauge(FilmFormatGauge::Large4x5);
    assert!(
        super8_corr > full35_corr
            && full35_corr > large4x5_corr
            && super8_corr > large4x5_corr + 0.25,
        "s8={super8_corr:.3}, 35mm={full35_corr:.3}, 4x5={large4x5_corr:.3}"
    );

    if let Some((device, backend)) = shared_compute_device() {
        let pipe = FilmicComputePipeline::new(device).expect("GPU pipeline");
        let (w, h) = (32_u32, 32_u32);
        let grain_rec = FilmRecipe {
            grain_amount: 0.50,
            grain_roughness: 0.40,
            grain_color_correlation: 0.25,
            time: 1.375,
            ..neutral_rgb_recipe()
        };
        let red_patch = [97_u8, 6, 6].repeat((w * h) as usize);
        for gauge in [
            FilmFormatGauge::Super8,
            FilmFormatGauge::FullFrame35mm,
            FilmFormatGauge::Large4x5,
        ] {
            let uniforms = FilmSimUniforms::from_recipe(&grain_rec, (w, h), None)
                .with_film_format_gauge(gauge);
            let gpu = pipe
                .process_rgb_with_uniforms(&red_patch, w, h, &grain_rec, None, uniforms)
                .expect("GPU grain");
            let cpu = cpu_grade_rgb_with_uniforms_reference(
                &red_patch, w, h, &grain_rec, None, &uniforms,
            );
            assert!(
                max_u8_diff(&gpu, &cpu) <= 1,
                "{backend} {gauge:?} parity > 1 LSB"
            );
        }
    }
}

#[test]
fn test_s56_2_dir_coupler_edge_inhibition_and_negadoctor_inversion() {
    let (w, h) = (32_usize, 16_usize);
    let flat_patch = vec![[0.45_f32, 0.22, 0.15]; w * h];
    let dir_flat = apply_dir_coupler_plane_cpu(&flat_patch, w, h, 1.0);
    for (a, b) in flat_patch.iter().zip(&dir_flat) {
        assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits));
    }

    let mut rg_edge = vec![[0.0_f32; 3]; w * h];
    let mut neutral_edge = vec![[0.0_f32; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            rg_edge[y * w + x] = if x < w / 2 {
                [0.72, 0.12, 0.12]
            } else {
                [0.12, 0.72, 0.12]
            };
            let g = if x < w / 2 { 0.20 } else { 0.68 };
            neutral_edge[y * w + x] = [g, g, g];
        }
    }
    let dir_edge_out = apply_dir_coupler_plane_cpu(&rg_edge, w, h, 0.85);
    let (left_before, left_after) = (
        rg_edge[8 * w + (w / 2 - 1)],
        dir_edge_out[8 * w + (w / 2 - 1)],
    );
    let (right_before, right_after) = (rg_edge[8 * w + (w / 2)], dir_edge_out[8 * w + (w / 2)]);
    assert!((left_after[0] - left_after[1]) > (left_before[0] - left_before[1]) + 0.08);
    assert!((right_after[1] - right_after[0]) > (right_before[1] - right_before[0]) + 0.08);
    for px in apply_dir_coupler_plane_cpu(&neutral_edge, w, h, 0.85) {
        assert!((px[0] - px[1]).abs() <= 1.0e-6 && (px[1] - px[2]).abs() <= 1.0e-6);
    }

    let dmin = [0.85_f32, 0.48, 0.28];
    let neg_cfg = NegativeScanConfig::orange_mask_c41(dmin);
    let neg_samples: Vec<[f32; 3]> = [0.0_f32, 0.30, 0.65, 1.08]
        .into_iter()
        .map(|d| dmin.map(|base| base * 10.0_f32.powf(-d)))
        .collect();
    let pos_samples: Vec<[f32; 3]> = neg_samples
        .iter()
        .map(|&s| apply_negative_scan_inversion_scalar_rgb(s, &neg_cfg))
        .collect();
    for pair in pos_samples.windows(2) {
        assert!(pair[1][1] > pair[0][1] + 0.02);
    }
    for pos in &pos_samples {
        assert!((pos[0] - pos[1]).abs() <= 1.0e-5 && (pos[1] - pos[2]).abs() <= 1.0e-5);
    }
    assert!(pos_samples[0][0] <= 0.01 && pos_samples[3][0] >= 0.85);

    let simd_in = [0, 1, 2]
        .map(|ch| f32x8::from(std::array::from_fn::<f32, 8, _>(|i| neg_samples[i % 4][ch])));
    let simd_pos = apply_negative_scan_inversion_block_simd(simd_in, &neg_cfg).map(f32x8::to_array);
    for (ch, lane_vals) in simd_pos.iter().enumerate() {
        for (idx, &got) in lane_vals.iter().enumerate() {
            assert!((got - pos_samples[idx % 4][ch]).abs() <= 1.0e-6);
        }
    }

    if let Some((device, backend)) = shared_compute_device() {
        let pipe = FilmicComputePipeline::new(device).expect("GPU pipeline");
        let gw = u32::try_from(w).expect("width fits u32");
        let gh = u32::try_from(h).expect("height fits u32");
        let raw_rec = FilmRecipe {
            is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
            ..neutral_rgb_recipe()
        };
        let dir_u = FilmSimUniforms::from_recipe(&raw_rec, (gw, gh), None).with_dir_coupler(0.85);
        let gpu_dir = pipe
            .process_float_plane_with_uniforms(&rg_edge, gw, gh, &raw_rec, None, dir_u)
            .expect("GPU DIR coupler");
        let cpu_dir =
            cpu_grade_float_plane_with_uniforms_reference(&rg_edge, gw, gh, &raw_rec, None, &dir_u);
        assert!(
            max_u8_diff(&gpu_dir, &cpu_dir) <= 1,
            "{backend} DIR parity > 1 LSB"
        );

        let neg_plane: Vec<[f32; 3]> = (0..h)
            .flat_map(|_| (0..w).map(|x| neg_samples[(x * 4) / w]))
            .collect();
        let neg_u =
            FilmSimUniforms::from_recipe(&raw_rec, (gw, gh), None).with_negative_scan(neg_cfg);
        let gpu_neg = pipe
            .process_float_plane_with_uniforms(&neg_plane, gw, gh, &raw_rec, None, neg_u)
            .expect("GPU Negadoctor");
        let cpu_neg = cpu_grade_float_plane_with_uniforms_reference(
            &neg_plane, gw, gh, &raw_rec, None, &neg_u,
        );
        assert!(
            max_u8_diff(&gpu_neg, &cpu_neg) <= 1,
            "{backend} Negadoctor parity > 1 LSB"
        );
        for px in gpu_neg.as_chunks::<RGB_CHANNELS>().0 {
            assert!(
                px[0].abs_diff(px[2]) <= 1,
                "GPU Negadoctor orange cast left: {px:?}"
            );
        }
    }
}

fn assert_oklab_radial_gamut_continuity() {
    const RADIAL_STEPS: u32 = 4_000;
    const MAX_CHROMA: f32 = 0.40;
    const MAX_ADJACENT_FLOAT_STEP: f32 = 0.006;

    for output_space in [OutputColorSpace::Srgb, OutputColorSpace::DisplayP3] {
        for lightness in [0.35_f32, 0.65, 0.90] {
            for hue_deg in [0.0_f32, 24.0, 56.0, 96.0, 142.0, 170.0, 195.0, 255.0, 302.0] {
                let rad = hue_deg.to_radians();
                let (cos_h, sin_h) = (rad.cos(), rad.sin());
                let mut prev = gamut_safe_oklab_to_output_rgb([lightness, 0.0, 0.0], output_space);
                for step in 1..=RADIAL_STEPS {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "4_000 radial chroma steps fit exact f32 mantissa"
                    )]
                    let chroma = (step as f32) * (MAX_CHROMA / (RADIAL_STEPS as f32));
                    let cur = gamut_safe_oklab_to_output_rgb(
                        [lightness, chroma * cos_h, chroma * sin_h],
                        output_space,
                    );
                    for ch in 0..RGB_CHANNELS {
                        let delta = (cur[ch] - prev[ch]).abs();
                        assert!(
                            delta <= MAX_ADJACENT_FLOAT_STEP,
                            "discontinuous gamut step in {output_space:?} at L={lightness}, hue={hue_deg}, c={chroma:.5}: prev={prev:?} -> cur={cur:?} (delta={delta:.5})"
                        );
                    }
                    prev = cur;
                }
            }
        }
    }
}

#[test]
fn oklab_gamut_ray_projection_is_continuous_and_eliminates_gradient_contour_steps() {
    assert_oklab_radial_gamut_continuity();

    let width = 512_u32;
    let height = 8_u32;
    let mut ramp_f32 = Vec::with_capacity((width * height) as usize);
    for _y in 0..height {
        for x in 0..width {
            #[expect(
                clippy::cast_precision_loss,
                reason = "512-pixel ramp index fits exact f32 mantissa"
            )]
            let t = (x as f32) / ((width - 1) as f32);
            ramp_f32.push([
                (30.0 + 110.0 * t) / 255.0,
                (210.0 + 45.0 * t) / 255.0,
                (155.0 + 45.0 * t) / 255.0,
            ]);
        }
    }

    let mut gd200 = preset_for_stock(FilmStockId::Golden200)
        .recipe
        .for_rgb_input();
    gd200.grain_amount = 0.0;
    gd200.vignette_amount = 0.0;
    gd200.smart_exposure = false;
    gd200.smart_awb = false;

    let lut = resolve_active_lut(Some(FilmStockId::Golden200)).map(|l| l.floats);
    let uniforms =
        FilmSimUniforms::from_recipe(&gd200, (width, height), Some(FilmStockId::Golden200));
    let cpu_graded = cpu_grade_float_plane_with_uniforms_reference(
        &ramp_f32,
        width,
        height,
        &gd200,
        lut.as_deref().map(Vec::as_slice),
        &uniforms,
    );
    let row_bytes = (width as usize) * RGB_CHANNELS;
    for pair in cpu_graded[..row_bytes]
        .as_chunks::<RGB_CHANNELS>()
        .0
        .windows(2)
    {
        let step_max = (0..RGB_CHANNELS)
            .map(|ch| pair[0][ch].abs_diff(pair[1][ch]))
            .max()
            .unwrap_or(0);
        assert!(
            step_max <= 3,
            "GD-200 CPU float-ramp contour jump {step_max} LSB between {:?} and {:?}",
            pair[0],
            pair[1]
        );
    }

    if let Some((device, backend)) = shared_compute_device() {
        let pipe = FilmicComputePipeline::new(device).expect("GPU pipeline");
        let gpu_graded = pipe
            .process_float_plane_with_uniforms(
                &ramp_f32,
                width,
                height,
                &gd200,
                lut.as_deref().map(Vec::as_slice),
                uniforms,
            )
            .expect("GPU GD-200 float ramp");
        let diff = max_u8_diff(&gpu_graded, &cpu_graded);
        assert!(
            diff <= 2,
            "{backend} GD-200 ramp GPU/CPU parity {diff} > 2 LSB"
        );
        for pair in gpu_graded[..row_bytes]
            .as_chunks::<RGB_CHANNELS>()
            .0
            .windows(2)
        {
            let step_max = (0..RGB_CHANNELS)
                .map(|ch| pair[0][ch].abs_diff(pair[1][ch]))
                .max()
                .unwrap_or(0);
            assert!(
                step_max <= 3,
                "{backend} GD-200 GPU float-ramp contour jump {step_max} LSB between {:?} and {:?}",
                pair[0],
                pair[1]
            );
        }
    }
}
