//! Comprehensive behavioral, physical-conservation, SIMD-parity, and error-boundary tests for
//! S79.4/S79.5 `lens-optics` kernels:
//! 1. Flux-conserving, flat-field-neutral 2-scale physical optical diffusion (`finishing_simd`).
//! 2. Dark-Channel Patch-Min + He–Sun–Tang `O(N)` guided-filter dehaze (`dehaze_guided`).
//! 3. Oriented Beer–Lambert graduated ND & colored glass filter (`grad_nd`).

use lens_optics::{
    AIRLIGHT_MIN_CHANNEL, DIFFUSION_CORE_MAX_PX, DIFFUSION_CORE_MIN_PX, DIFFUSION_CORE_TAP_AXIAL,
    DIFFUSION_CORE_TAP_CENTER, DIFFUSION_CORE_TAP_CORNER, DIFFUSION_CORE_WEIGHT_RGB,
    DIFFUSION_DEFAULT_GAUGE_MM, DIFFUSION_WIDE_WEIGHT_RGB, GraduatedNdConfig, GuidedDehazeConfig,
    GuidedDehazeScratch, LensOpticsError, MAX_GRAD_ND_STOPS, MIN_ALLOWED_TRANSMISSION,
    MIN_GUIDED_FILTER_EPS, apply_axial_defringe_12tap_simd, apply_diffusion_and_dehaze_row_simd,
    apply_graduated_nd_pixel, apply_graduated_nd_plane_simd, apply_guided_dehaze_plane_simd,
    apply_guided_dehaze_plane_with_scratch, apply_guided_fog_pixel,
    apply_moire_suppression_3x3_simd, apply_optical_dehaze_pixel, apply_optical_diffusion_pixel,
    apply_physical_diffusion_and_dehaze_pixel, apply_physical_diffusion_and_dehaze_row_simd,
    compute_diffusion_core_radius_px, compute_guided_dehaze_transmission,
    estimate_guided_dehaze_airlight, evaluate_graduated_nd_transmittance,
    evaluate_graduated_nd_weight, pack_seed_flags_and_dehaze, recover_guided_dehaze_pixel,
    unpack_dehaze_hi,
};

const FLAT_FIELD_DRIFT_TOL: f32 = 1.0e-5;
const NEUTRAL_CHROMA_TOL: f32 = 0.01;
const FLUX_CONSERVATION_TOL: f64 = 1.0e-3;
const STOP_EXACT_TOL: f32 = 1.0e-6;
const SIMD_PARITY_TOL: f32 = 1.0e-5;
const AIRLIGHT_EST_TOL: f32 = 2.0e-3;

// CIE D65 whitepoint and sRGB->XYZ linear matrix for CIELAB C* chroma verification.
const D65_XN: f64 = 0.950_47;
const D65_YN: f64 = 1.000_00;
const D65_ZN: f64 = 1.088_83;
const LAB_DELTA: f64 = 6.0 / 29.0;
const LAB_DELTA_CUBED: f64 = LAB_DELTA * LAB_DELTA * LAB_DELTA;
const LAB_LINEAR_SCALE: f64 = 1.0 / (3.0 * LAB_DELTA * LAB_DELTA);
const LAB_LINEAR_OFFSET: f64 = 4.0 / 29.0;
const LAB_A_SCALE: f64 = 500.0;
const LAB_B_SCALE: f64 = 200.0;

const SRGB_TO_XYZ_R: [f64; 3] = [0.412_456_4, 0.357_576_1, 0.180_437_5];
const SRGB_TO_XYZ_G: [f64; 3] = [0.212_672_9, 0.715_152_2, 0.072_175_0];
const SRGB_TO_XYZ_B: [f64; 3] = [0.019_333_9, 0.119_192_0, 0.950_304_1];

fn lab_f(t: f64) -> f64 {
    if t > LAB_DELTA_CUBED {
        t.cbrt()
    } else {
        t * LAB_LINEAR_SCALE + LAB_LINEAR_OFFSET
    }
}

fn cielab_chroma_from_linear_srgb(rgb: [f32; 3]) -> f32 {
    let red = f64::from(rgb[0].max(0.0));
    let green = f64::from(rgb[1].max(0.0));
    let blue = f64::from(rgb[2].max(0.0));
    let tristim_x = SRGB_TO_XYZ_R[0] * red + SRGB_TO_XYZ_R[1] * green + SRGB_TO_XYZ_R[2] * blue;
    let tristim_y = SRGB_TO_XYZ_G[0] * red + SRGB_TO_XYZ_G[1] * green + SRGB_TO_XYZ_G[2] * blue;
    let tristim_z = SRGB_TO_XYZ_B[0] * red + SRGB_TO_XYZ_B[1] * green + SRGB_TO_XYZ_B[2] * blue;
    let fx = lab_f(tristim_x / D65_XN);
    let fy = lab_f(tristim_y / D65_YN);
    let fz = lab_f(tristim_z / D65_ZN);
    let a_star = LAB_A_SCALE * (fx - fy);
    let b_star = LAB_B_SCALE * (fy - fz);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded CIELAB chroma fits cleanly in f32"
    )]
    {
        a_star.hypot(b_star) as f32
    }
}

fn toroidal_core_3x3(plane: &[[f32; 3]], width: usize, height: usize) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0_f32; 3]; width * height];
    for y in 0..height {
        let ym = (y + height - 1) % height;
        let yp = (y + 1) % height;
        for x in 0..width {
            let xm = (x + width - 1) % width;
            let xp = (x + 1) % width;
            let c = plane[y * width + x];
            let axial = [
                plane[ym * width + x],
                plane[yp * width + x],
                plane[y * width + xm],
                plane[y * width + xp],
            ];
            let corners = [
                plane[ym * width + xm],
                plane[ym * width + xp],
                plane[yp * width + xm],
                plane[yp * width + xp],
            ];
            out[y * width + x] = std::array::from_fn(|ch| {
                DIFFUSION_CORE_TAP_CENTER * c[ch]
                    + DIFFUSION_CORE_TAP_AXIAL
                        * (axial[0][ch] + axial[1][ch] + axial[2][ch] + axial[3][ch])
                    + DIFFUSION_CORE_TAP_CORNER
                        * (corners[0][ch] + corners[1][ch] + corners[2][ch] + corners[3][ch])
            });
        }
    }
    out
}

fn toroidal_box_blur(
    plane: &[[f32; 3]],
    width: usize,
    height: usize,
    radius: usize,
) -> Vec<[f32; 3]> {
    let side = 2 * radius + 1;
    let inv_area = 1.0 / f64::from(u32::try_from(side * side).unwrap());
    let mut out = vec![[0.0_f32; 3]; width * height];
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0.0_f64; 3];
            for dy in 0..side {
                let yy = (y + height + dy - radius) % height;
                for dx in 0..side {
                    let xx = (x + width + dx - radius) % width;
                    let px = plane[yy * width + xx];
                    sum[0] += f64::from(px[0]);
                    sum[1] += f64::from(px[1]);
                    sum[2] += f64::from(px[2]);
                }
            }
            out[y * width + x] = std::array::from_fn(|ch| {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "bounded toroidal box average fits cleanly in f32"
                )]
                {
                    (sum[ch] * inv_area) as f32
                }
            });
        }
    }
    out
}

#[test]
fn physical_diffusion_flat_field_neutrality_and_zero_tint() {
    const FLAT_ROW_LEN: usize = 23;
    // Verify dyadic channel weights sum to exact [1.0, 1.0, 1.0].
    for ch in 0..3 {
        assert_eq!(
            (DIFFUSION_CORE_WEIGHT_RGB[ch] + DIFFUSION_WIDE_WEIGHT_RGB[ch]).to_bits(),
            1.0_f32.to_bits()
        );
    }

    let neutral_levels = [0.02_f32, 0.18, 0.50, 0.85, 1.0, 2.5];
    let colored_patches = [
        [0.82_f32, 0.24, 0.11],
        [0.12, 0.74, 0.31],
        [0.18, 0.32, 0.88],
    ];
    let amounts = [0.0_f32, 0.45, 1.0];

    for &amount in &amounts {
        for &level in &neutral_levels {
            let patch = [level, level, level];
            for is_raw_linear in [true, false] {
                if !is_raw_linear && level > 1.0 {
                    continue;
                }
                let mut row_2scale = vec![patch; FLAT_ROW_LEN];
                let blur = vec![patch; FLAT_ROW_LEN];
                apply_physical_diffusion_and_dehaze_row_simd(
                    &mut row_2scale,
                    &blur,
                    &blur,
                    amount,
                    0.0,
                    is_raw_linear,
                );
                let mut row_single = vec![patch; FLAT_ROW_LEN];
                apply_diffusion_and_dehaze_row_simd(
                    &mut row_single,
                    &blur,
                    amount,
                    0.0,
                    is_raw_linear,
                );
                let px_single = apply_optical_diffusion_pixel(patch, patch, amount, is_raw_linear);
                let px_2scale = apply_physical_diffusion_and_dehaze_pixel(
                    patch,
                    patch,
                    patch,
                    amount,
                    0.0,
                    is_raw_linear,
                );

                for out in [
                    row_2scale[0],
                    row_2scale[FLAT_ROW_LEN - 1],
                    row_single[0],
                    px_single,
                    px_2scale,
                ] {
                    for ch in 0..3 {
                        assert!(
                            (out[ch] - patch[ch]).abs() < FLAT_FIELD_DRIFT_TOL,
                            "flat-field drift exceeded at level={level} amt={amount} lin={is_raw_linear}: got={} exp={}",
                            out[ch],
                            patch[ch]
                        );
                    }
                    if is_raw_linear {
                        let chroma = cielab_chroma_from_linear_srgb(out);
                        assert!(
                            chroma < NEUTRAL_CHROMA_TOL,
                            "neutral flat-field chroma drift C*={chroma} at level={level} amt={amount}"
                        );
                    }
                }
            }
        }

        for &patch in &colored_patches {
            let mut row = vec![patch; FLAT_ROW_LEN];
            let blur = vec![patch; FLAT_ROW_LEN];
            apply_physical_diffusion_and_dehaze_row_simd(&mut row, &blur, &blur, amount, 0.0, true);
            for out in row {
                for ch in 0..3 {
                    assert!(
                        (out[ch] - patch[ch]).abs() < FLAT_FIELD_DRIFT_TOL,
                        "colored flat-field drift at amt={amount} ch={ch}: got={} exp={}",
                        out[ch],
                        patch[ch]
                    );
                }
            }
        }
    }
}

#[test]
fn physical_diffusion_conserves_total_radiant_flux_and_splits_core_wide_chroma() {
    const W: usize = 48;
    const H: usize = 48;
    const CENTER: usize = 24;
    const WIDE_RADIUS: usize = 4;
    const BG_LEVEL: f32 = 0.04;
    const PEAK_LEVEL: f32 = 6.0;
    const SUPER8_MM: f32 = 5.79;
    const LARGE_4X5_MM: f32 = 127.0;

    let mut image = vec![[BG_LEVEL; 3]; W * H];
    image[CENTER * W + CENTER] = [PEAK_LEVEL; 3];

    let core = toroidal_core_3x3(&image, W, H);
    let wide = toroidal_box_blur(&image, W, H, WIDE_RADIUS);
    let mut diffused = image.clone();
    apply_physical_diffusion_and_dehaze_row_simd(&mut diffused, &core, &wide, 1.0, 0.0, true);

    let sum_in: [f64; 3] = image.iter().fold([0.0; 3], |acc, p| {
        [
            acc[0] + f64::from(p[0]),
            acc[1] + f64::from(p[1]),
            acc[2] + f64::from(p[2]),
        ]
    });
    let sum_out: [f64; 3] = diffused.iter().fold([0.0; 3], |acc, p| {
        [
            acc[0] + f64::from(p[0]),
            acc[1] + f64::from(p[1]),
            acc[2] + f64::from(p[2]),
        ]
    });
    for ch in 0..3 {
        let rel_err = (sum_out[ch] - sum_in[ch]).abs() / sum_in[ch];
        assert!(
            rel_err < FLUX_CONSERVATION_TOL,
            "radiant flux not conserved on ch={ch}: in={} out={} rel_err={rel_err}",
            sum_in[ch],
            sum_out[ch]
        );
    }

    // Energy diffuses outward from the impulse peak while conserving total flux.
    let center_out = diffused[CENTER * W + CENTER];
    assert!(center_out[0] < PEAK_LEVEL * 0.90);
    // Immediate 1px neighbor has strong cool inner-core contribution (`core > wide` -> B > R).
    let inner_ring = diffused[CENTER * W + CENTER + 1];
    assert!(inner_ring[0] > BG_LEVEL);
    assert!(
        inner_ring[2] > inner_ring[0],
        "expected cool inner core (B > R), got {inner_ring:?}"
    );
    // Outer 3px halo ring has wide-bloom contribution only (`wide > core` -> R > B).
    let outer_ring = diffused[CENTER * W + CENTER + 3];
    assert!(outer_ring[0] > BG_LEVEL);
    assert!(
        outer_ring[0] > outer_ring[2],
        "expected warm outer bloom rim (R > B), got {outer_ring:?}"
    );

    // Core radius scales inversely with physical film gauge and clamps cleanly.
    let r_super8 = compute_diffusion_core_radius_px(1.0, SUPER8_MM);
    let r_35mm = compute_diffusion_core_radius_px(1.0, DIFFUSION_DEFAULT_GAUGE_MM);
    let r_4x5 = compute_diffusion_core_radius_px(1.0, LARGE_4X5_MM);
    assert!((r_super8 - DIFFUSION_CORE_MAX_PX).abs() < FLAT_FIELD_DRIFT_TOL);
    assert!(r_35mm > r_4x5 && r_4x5 >= DIFFUSION_CORE_MIN_PX);
    assert!(compute_diffusion_core_radius_px(f32::NAN, f32::NAN).is_finite());
}

#[test]
fn physical_diffusion_sanitizes_non_finite_pixels_in_simd_and_scalar() {
    let mut row = [
        [f32::NAN, 0.5, 0.2],
        [f32::INFINITY, f32::NEG_INFINITY, 0.4],
        [-0.5, 0.3, 1.8],
        [0.4, 0.5, 0.6],
        [0.7, 0.2, 0.1],
        [0.1, 0.9, 0.3],
        [0.8, 0.8, 0.8],
        [0.2, 0.3, 0.4],
        [f32::NAN, f32::INFINITY, -1.0],
    ];
    let core = [[0.3_f32, 0.3, 0.3]; 9];
    let wide = [[0.2_f32, 0.2, 0.2]; 9];
    let orig = row;
    apply_physical_diffusion_and_dehaze_row_simd(&mut row, &core, &wide, 0.7, 0.5, true);
    for (idx, px) in row.iter().enumerate() {
        let exp = apply_physical_diffusion_and_dehaze_pixel(
            orig[idx], core[idx], wide[idx], 0.7, 0.5, true,
        );
        for ch in 0..3 {
            assert!(px[ch].is_finite() && px[ch] >= 0.0);
            assert!(
                (px[ch] - exp[ch]).abs() < SIMD_PARITY_TOL,
                "non-finite parity mismatch idx={idx} ch={ch}: got={} exp={}",
                px[ch],
                exp[ch]
            );
        }
    }
}

#[test]
fn guided_dehaze_airlight_estimation_and_koschmieder_haze_inversion() {
    const W: usize = 48;
    const H: usize = 36;
    const SKY_ROWS: usize = 6;
    const PATCH_R: usize = 3;
    const GUIDED_R: usize = 8;
    const GUIDED_EPS: f32 = 1.0e-4;
    const TRUE_AIRLIGHT: [f32; 3] = [0.76, 0.84, 0.93];
    const TRUE_TRANS: f32 = 0.45;
    const DEHAZE_STRENGTH: f32 = 0.95;

    let mut clean = vec![[0.0_f32; 3]; W * H];
    let mut hazy = vec![[0.0_f32; 3]; W * H];
    for y in 0..H {
        for x in 0..W {
            let idx = y * W + x;
            if y < SKY_ROWS {
                clean[idx] = TRUE_AIRLIGHT;
                hazy[idx] = TRUE_AIRLIGHT;
            } else {
                // Vivid dark-channel foreground blocks (each block has one near-zero channel).
                let j = match ((x / 8) + (y / 8)) % 3 {
                    0 => [0.62_f32, 0.14, 0.02],
                    1 => [0.02_f32, 0.56, 0.12],
                    _ => [0.08_f32, 0.02, 0.52],
                };
                clean[idx] = j;
                hazy[idx] = std::array::from_fn(|ch| {
                    j[ch] * TRUE_TRANS + TRUE_AIRLIGHT[ch] * (1.0 - TRUE_TRANS)
                });
            }
        }
    }

    let est_air = estimate_guided_dehaze_airlight(&hazy, W, H, PATCH_R)
        .expect("airlight estimation succeeds");
    for ch in 0..3 {
        assert!(
            (est_air[ch] - TRUE_AIRLIGHT[ch]).abs() < AIRLIGHT_EST_TOL,
            "airlight estimate ch={ch}: got={} exp={}",
            est_air[ch],
            TRUE_AIRLIGHT[ch]
        );
    }

    let cfg = GuidedDehazeConfig {
        strength: DEHAZE_STRENGTH,
        patch_radius: PATCH_R,
        guided_radius: GUIDED_R,
        guided_eps: GUIDED_EPS,
        min_transmission: 0.10,
        airlight_override: None,
        sky_guard_start: 0.80,
        sky_guard_end: 0.98,
    };
    let mut recovered = hazy.clone();
    let report =
        apply_guided_dehaze_plane_simd(&mut recovered, W, H, &cfg).expect("guided dehaze succeeds");
    assert!(report.min_refined_transmission >= cfg.min_transmission);
    assert!(report.mean_refined_transmission <= 1.0);

    // Measure foreground recovery error vs hazy input.
    let mut hazy_err = 0.0_f64;
    let mut rec_err = 0.0_f64;
    let mut count = 0_usize;
    for y in (SKY_ROWS + 4)..(H - 2) {
        for x in 2..(W - 2) {
            let idx = y * W + x;
            for ch in 0..3 {
                hazy_err += f64::from((hazy[idx][ch] - clean[idx][ch]).abs());
                rec_err += f64::from((recovered[idx][ch] - clean[idx][ch]).abs());
            }
            count += 3;
        }
    }
    let hazy_mae = hazy_err / f64::from(u32::try_from(count).unwrap());
    let rec_mae = rec_err / f64::from(u32::try_from(count).unwrap());
    assert!(
        rec_mae < hazy_mae * 0.35,
        "expected >65% MAE reduction from Koschmieder inversion: hazy_mae={hazy_mae} rec_mae={rec_mae}"
    );

    // All-black and non-finite inputs clamp airlight safely away from zero.
    let black = vec![[0.0_f32; 3]; 16];
    let air_black = estimate_guided_dehaze_airlight(&black, 4, 4, 2).expect("black airlight");
    let non_finite = vec![[f32::NAN, f32::INFINITY, f32::NEG_INFINITY]; 16];
    let air_nf =
        estimate_guided_dehaze_airlight(&non_finite, 4, 4, 2).expect("non-finite airlight");
    for ch in 0..3 {
        assert!(air_black[ch].is_finite() && air_black[ch] >= AIRLIGHT_MIN_CHANNEL);
        assert!(air_nf[ch].is_finite() && air_nf[ch] >= AIRLIGHT_MIN_CHANNEL);
    }
}

#[test]
fn guided_dehaze_edge_preserving_transmission_eliminates_patch_halo() {
    const W: usize = 96;
    const H: usize = 32;
    const EDGE_X: usize = 48;
    const PATCH_R: usize = 6;
    const GUIDED_R: usize = 24;
    const GUIDED_EPS: f32 = 1.0e-4;
    const AIRLIGHT: [f32; 3] = [0.85, 0.88, 0.92];
    const FG_CLEAN: [f32; 3] = [0.05, 0.06, 0.04];
    const FG_TRANS: f32 = 0.40;
    const STRENGTH: f32 = 0.90;
    const MIN_EDGE_JUMP: f32 = 0.20;
    const MAX_HALO_RATIO: f32 = 0.35;

    let mut image = vec![[0.0_f32; 3]; W * H];
    for y in 0..H {
        for x in 0..W {
            image[y * W + x] = if x < EDGE_X {
                std::array::from_fn(|ch| FG_CLEAN[ch] * FG_TRANS + AIRLIGHT[ch] * (1.0 - FG_TRANS))
            } else {
                AIRLIGHT
            };
        }
    }

    let unrefined_cfg = GuidedDehazeConfig {
        strength: STRENGTH,
        patch_radius: PATCH_R,
        guided_radius: 0,
        guided_eps: GUIDED_EPS,
        min_transmission: 0.10,
        airlight_override: Some(AIRLIGHT),
        sky_guard_start: 1.0,
        sky_guard_end: 1.0,
    };
    let refined_cfg = GuidedDehazeConfig {
        guided_radius: GUIDED_R,
        ..unrefined_cfg
    };

    let (_, t_raw) = compute_guided_dehaze_transmission(&image, W, H, &unrefined_cfg)
        .expect("unrefined transmission");
    let (_, t_refined) = compute_guided_dehaze_transmission(&image, W, H, &refined_cfg)
        .expect("refined transmission");

    let mid_row = (H / 2) * W;
    // Unrefined patch-min bleeds foreground minimum `PATCH_R` pixels into the sky, so the
    // 1-pixel jump right at `EDGE_X - 1 -> EDGE_X` is completely smeared out (~0).
    let raw_edge_jump = (t_raw[mid_row + EDGE_X - 1] - t_raw[mid_row + EDGE_X]).abs();
    let refined_edge_jump = (t_refined[mid_row + EDGE_X - 1] - t_refined[mid_row + EDGE_X]).abs();
    assert!(
        raw_edge_jump < 1.0e-5,
        "sanity check: raw patch-min must smear across edge, got jump={raw_edge_jump}"
    );
    assert!(
        refined_edge_jump > MIN_EDGE_JUMP,
        "guided filter must snap transmission tightly across 1px step edge: refined_jump={refined_edge_jump}"
    );

    // Compare sky-side border band halo error against far sky (`W - 2`).
    let far_sky_raw = t_raw[mid_row + W - 2];
    let far_sky_ref = t_refined[mid_row + W - 2];
    let raw_halo_err: f32 = (EDGE_X..EDGE_X + PATCH_R)
        .map(|x| (t_raw[mid_row + x] - far_sky_raw).abs())
        .sum();
    let ref_halo_err: f32 = (EDGE_X..EDGE_X + PATCH_R)
        .map(|x| (t_refined[mid_row + x] - far_sky_ref).abs())
        .sum();
    assert!(
        ref_halo_err < raw_halo_err * MAX_HALO_RATIO,
        "guided filter failed to suppress sky border halo: raw_err={raw_halo_err} ref_err={ref_halo_err}"
    );
}

#[test]
fn guided_dehaze_sky_guard_fog_and_zero_ulp_noop() {
    const W: usize = 19;
    const H: usize = 13;
    const AIRLIGHT: [f32; 3] = [0.88, 0.90, 0.94];

    // 1. Sky guard keeps transmission higher on bright sky than unguarded dehaze.
    let sky_plane = vec![AIRLIGHT; W * H];
    let guarded_cfg = GuidedDehazeConfig {
        strength: 0.90,
        patch_radius: 2,
        guided_radius: 4,
        guided_eps: 1.0e-3,
        min_transmission: 0.10,
        airlight_override: Some(AIRLIGHT),
        sky_guard_start: 0.72,
        sky_guard_end: 0.96,
    };
    let unguarded_cfg = GuidedDehazeConfig {
        sky_guard_start: 1.0,
        sky_guard_end: 1.0,
        ..guarded_cfg
    };
    let (_, t_guarded) = compute_guided_dehaze_transmission(&sky_plane, W, H, &guarded_cfg)
        .expect("guarded sky trans");
    let (_, t_unguarded) = compute_guided_dehaze_transmission(&sky_plane, W, H, &unguarded_cfg)
        .expect("unguarded sky trans");
    assert!(
        t_guarded[0] > t_unguarded[0] + 0.25,
        "sky guard must lift sky transmission: guarded={} unguarded={}",
        t_guarded[0],
        t_unguarded[0]
    );

    // 2. Exact 0-ULP no-op when strength == 0.0 (even with odd values / HDR).
    let odd_plane: Vec<[f32; 3]> = (0..W * H)
        .map(|i| {
            let v = f32::from(u16::try_from(i).unwrap()) * 0.007_13;
            [v, v * 0.5 + 1.23e-6, v * 1.4]
        })
        .collect();
    let mut noop_plane = odd_plane.clone();
    let noop_report = apply_guided_dehaze_plane_simd(
        &mut noop_plane,
        W,
        H,
        &GuidedDehazeConfig::with_strength(0.0),
    )
    .expect("strength=0 no-op");
    assert_eq!(
        noop_report.min_refined_transmission.to_bits(),
        1.0_f32.to_bits()
    );
    assert_eq!(
        noop_report.mean_refined_transmission.to_bits(),
        1.0_f32.to_bits()
    );
    for (got, exp) in noop_plane.iter().zip(odd_plane.iter()) {
        for ch in 0..3 {
            assert_eq!(got[ch].to_bits(), exp[ch].to_bits());
        }
    }

    // 3. Negative strength fog mode lifts shadows, preserves HDR > airlight, matches scalar.
    let mut fog_plane: Vec<[f32; 3]> = (0..W * H)
        .map(|i| {
            if i == 0 {
                [1.8, 1.5, 1.4]
            } else {
                let s = f32::from(u16::try_from(i % 20).unwrap()) * 0.025;
                [s, s * 0.9, s * 0.8]
            }
        })
        .collect();
    let fog_orig = fog_plane.clone();
    let fog_cfg = GuidedDehazeConfig {
        strength: -0.60,
        airlight_override: Some(AIRLIGHT),
        ..GuidedDehazeConfig::default()
    };
    apply_guided_dehaze_plane_simd(&mut fog_plane, W, H, &fog_cfg).expect("fog mode");
    assert_eq!(fog_plane[0], fog_orig[0]);
    assert!(fog_plane[1][0] > fog_orig[1][0]);
    for (idx, &got) in fog_plane.iter().enumerate() {
        let (exp, _) =
            apply_guided_fog_pixel(fog_orig[idx], AIRLIGHT, 0.60, fog_cfg.min_transmission);
        for ch in 0..3 {
            assert!((got[ch] - exp[ch]).abs() < SIMD_PARITY_TOL);
        }
    }
}

#[test]
fn guided_dehaze_scratch_reuse_non_finite_and_error_bounds() {
    const W: usize = 19;
    const H: usize = 13;
    let odd_plane: Vec<[f32; 3]> = (0..W * H)
        .map(|i| {
            let v = f32::from(u16::try_from(i).unwrap()) * 0.007_13;
            [v, v * 0.5 + 1.23e-6, v * 1.4]
        })
        .collect();

    // 1. Scratch reuse across resized planes matches fresh call bit-for-bit + SIMD vs scalar recovery.
    let mut scratch = GuidedDehazeScratch::new();
    let active_cfg = GuidedDehazeConfig {
        strength: 0.70,
        patch_radius: 2,
        guided_radius: 4,
        ..GuidedDehazeConfig::default()
    };
    let mut big_plane = vec![[0.25_f32, 0.30, 0.35]; 33 * 19];
    apply_guided_dehaze_plane_with_scratch(&mut big_plane, 33, 19, &active_cfg, &mut scratch)
        .expect("warmup scratch");
    let mut reused = odd_plane.clone();
    let mut fresh = odd_plane.clone();
    let r_reused =
        apply_guided_dehaze_plane_with_scratch(&mut reused, W, H, &active_cfg, &mut scratch)
            .expect("reused scratch");
    let r_fresh = apply_guided_dehaze_plane_simd(&mut fresh, W, H, &active_cfg).expect("fresh");
    assert_eq!(r_reused, r_fresh);
    assert_eq!(reused, fresh);

    let (air_t, trans_t) =
        compute_guided_dehaze_transmission(&odd_plane, W, H, &active_cfg).expect("trans map");
    for (idx, &got) in fresh.iter().enumerate() {
        let exp = recover_guided_dehaze_pixel(
            odd_plane[idx],
            air_t,
            trans_t[idx],
            active_cfg.min_transmission,
        );
        for ch in 0..3 {
            assert!((got[ch] - exp[ch]).abs() < SIMD_PARITY_TOL);
        }
    }

    // 2. Non-finite pixels never panic and yield finite non-negative outputs.
    let mut bad_px = vec![[f32::NAN, f32::INFINITY, f32::NEG_INFINITY]; 15];
    apply_guided_dehaze_plane_simd(&mut bad_px, 5, 3, &active_cfg).expect("sanitized non-finite");
    for px in bad_px {
        for &val in &px {
            assert!(val.is_finite() && val >= 0.0);
        }
    }

    // 3. Invalid dims & params return typed LensOpticsError.
    let mut small = vec![[0.5_f32; 3]; 4];
    assert!(matches!(
        apply_guided_dehaze_plane_simd(&mut small, 0, 4, &active_cfg),
        Err(LensOpticsError::InvalidDimensions(_))
    ));
    assert!(matches!(
        apply_guided_dehaze_plane_simd(&mut small, 3, 2, &active_cfg),
        Err(LensOpticsError::InvalidDimensions(_))
    ));
    let invalid_configs = [
        GuidedDehazeConfig::with_strength(f32::NAN),
        GuidedDehazeConfig::with_strength(1.5),
        GuidedDehazeConfig {
            guided_eps: 0.0,
            ..active_cfg
        },
        GuidedDehazeConfig {
            min_transmission: 0.0,
            ..active_cfg
        },
        GuidedDehazeConfig {
            airlight_override: Some([0.0, 0.5, 0.5]),
            ..active_cfg
        },
        GuidedDehazeConfig {
            sky_guard_start: 0.9,
            sky_guard_end: 0.5,
            ..active_cfg
        },
    ];
    for bad_cfg in invalid_configs {
        assert!(matches!(
            apply_guided_dehaze_plane_simd(&mut small, 2, 2, &bad_cfg),
            Err(LensOpticsError::InvalidParameter(_))
        ));
    }
}

#[test]
fn grad_nd_beer_lambert_exact_stop_attenuation_neutrality_and_angles() {
    const BASE_LUMA: f32 = 0.80;
    const SOFTNESS: f32 = 0.20;
    const CENTER_Y: f32 = 0.50;
    const WARM_TINT: [f32; 3] = [1.0, 0.5, 0.0];
    const COOL_TINT: [f32; 3] = [0.0, 0.4, 1.0];
    const CLEAR_TINT: [f32; 3] = [1.0, 1.0, 1.0];

    // 1. Exact -N stop attenuation across 1, 2, 3 stops on neutral ND glass.
    for stops in [1.0_f32, 2.0, 3.0] {
        let cfg = GraduatedNdConfig::neutral(stops, CENTER_Y, 0.0, SOFTNESS);
        let expected_sky_gain = (-stops).exp2();
        let expected_horizon_gain = (-0.5 * stops).exp2();

        let sky = apply_graduated_nd_pixel([BASE_LUMA; 3], 0.5, 0.10, &cfg);
        let horizon = apply_graduated_nd_pixel([BASE_LUMA; 3], 0.5, 0.50, &cfg);
        let ground = apply_graduated_nd_pixel([BASE_LUMA; 3], 0.5, 0.90, &cfg);

        for ch in 0..3 {
            assert!(
                (sky[ch] - BASE_LUMA * expected_sky_gain).abs() < STOP_EXACT_TOL,
                "sky -{stops} EV mismatch ch={ch}: got={} exp={}",
                sky[ch],
                BASE_LUMA * expected_sky_gain
            );
            assert!(
                (horizon[ch] - BASE_LUMA * expected_horizon_gain).abs() < STOP_EXACT_TOL,
                "horizon -{stops} EV mismatch ch={ch}: got={} exp={}",
                horizon[ch],
                BASE_LUMA * expected_horizon_gain
            );
            assert_eq!(ground[ch].to_bits(), BASE_LUMA.to_bits());
        }
        assert!(cielab_chroma_from_linear_srgb(sky) < NEUTRAL_CHROMA_TOL);
        assert!(cielab_chroma_from_linear_srgb(horizon) < NEUTRAL_CHROMA_TOL);
    }

    // 2. Oriented angles along rotated unit normal (sin(theta), cos(theta)).
    let right_nd = GraduatedNdConfig::neutral(2.0, 0.5, 90.0, 0.2);
    assert!((evaluate_graduated_nd_weight(0.9, 0.5, &right_nd) - 1.0).abs() < STOP_EXACT_TOL);
    assert!(evaluate_graduated_nd_weight(0.1, 0.5, &right_nd).abs() < STOP_EXACT_TOL);

    let bottom_nd = GraduatedNdConfig::neutral(2.0, 0.5, 180.0, 0.2);
    assert!((evaluate_graduated_nd_weight(0.5, 0.9, &bottom_nd) - 1.0).abs() < STOP_EXACT_TOL);
    assert!(evaluate_graduated_nd_weight(0.5, 0.1, &bottom_nd).abs() < STOP_EXACT_TOL);

    let left_nd = GraduatedNdConfig::neutral(2.0, 0.5, -90.0, 0.2);
    assert!((evaluate_graduated_nd_weight(0.1, 0.5, &left_nd) - 1.0).abs() < STOP_EXACT_TOL);
    assert!(evaluate_graduated_nd_weight(0.9, 0.5, &left_nd).abs() < STOP_EXACT_TOL);

    let diag_nd = GraduatedNdConfig::neutral(2.0, 0.5, 45.0, 0.2);
    assert!((evaluate_graduated_nd_weight(0.95, 0.05, &diag_nd) - 1.0).abs() < STOP_EXACT_TOL);
    assert!(evaluate_graduated_nd_weight(0.05, 0.95, &diag_nd).abs() < STOP_EXACT_TOL);
    assert!((evaluate_graduated_nd_weight(0.25, 0.25, &diag_nd) - 0.5).abs() < STOP_EXACT_TOL);
    assert!((evaluate_graduated_nd_weight(0.75, 0.75, &diag_nd) - 0.5).abs() < STOP_EXACT_TOL);

    // 3. Colored Beer-Lambert absorption `exp2(-(1 - tint_rgb) * stops * w)`.
    let warm_cfg = GraduatedNdConfig::colored(2.0, 0.5, 0.0, 0.2, WARM_TINT);
    let warm_t = evaluate_graduated_nd_transmittance(0.5, 0.05, &warm_cfg);
    assert!((warm_t[0] - 1.0).abs() < STOP_EXACT_TOL);
    assert!((warm_t[1] - (-1.0_f32).exp2()).abs() < STOP_EXACT_TOL);
    assert!((warm_t[2] - (-2.0_f32).exp2()).abs() < STOP_EXACT_TOL);

    let cool_cfg = GraduatedNdConfig::colored(2.0, 0.5, 0.0, 0.2, COOL_TINT);
    let cool_t = evaluate_graduated_nd_transmittance(0.5, 0.05, &cool_cfg);
    assert!(cool_t[2] > cool_t[1] && cool_t[1] > cool_t[0]);

    let clear_cfg = GraduatedNdConfig::colored(4.0, 0.5, 0.0, 0.2, CLEAR_TINT);
    let clear_t = evaluate_graduated_nd_transmittance(0.5, 0.05, &clear_cfg);
    for &val in &clear_t {
        assert!((val - 1.0).abs() < STOP_EXACT_TOL);
    }
}

#[test]
fn grad_nd_zero_ulp_identity_hard_edge_non_finite_and_errors() {
    const W: usize = 17;
    const H: usize = 11;

    let sample: Vec<[f32; 3]> = (0..W * H)
        .map(|i| {
            let v = f32::from(u16::try_from(i).unwrap()) * 0.011_3;
            [v, v * 0.7 + 1.0e-7, v * 1.3]
        })
        .collect();

    // Exact 0-ULP identity for both `stops == 0.0` and `enabled == false`.
    let zero_stops = GraduatedNdConfig::neutral(0.0, 0.4, 33.0, 0.3);
    let disabled = GraduatedNdConfig {
        enabled: false,
        ..GraduatedNdConfig::colored(3.0, 0.4, 33.0, 0.3, [1.0, 0.5, 0.0])
    };
    for cfg in [zero_stops, disabled] {
        let mut plane = sample.clone();
        apply_graduated_nd_plane_simd(&mut plane, W, H, &cfg).expect("identity plane");
        for (got, exp) in plane.iter().zip(sample.iter()) {
            let px = apply_graduated_nd_pixel(*exp, 0.2, 0.1, &cfg);
            for ch in 0..3 {
                assert_eq!(got[ch].to_bits(), exp[ch].to_bits());
                assert_eq!(px[ch].to_bits(), exp[ch].to_bits());
            }
        }
    }

    // Hard step edge (`softness == 0.0`) splits cleanly across `anchor_y = 0.5`.
    let hard = GraduatedNdConfig::neutral(2.0, 0.5, 0.0, 0.0).with_anchor(0.5, 0.5);
    let mut hard_plane = vec![[1.0_f32; 3]; 10 * 4];
    apply_graduated_nd_plane_simd(&mut hard_plane, 10, 4, &hard).expect("hard edge");
    assert!((hard_plane[0][0] - 0.25).abs() < STOP_EXACT_TOL);
    assert!((hard_plane[3 * 10][0] - 1.0).abs() < STOP_EXACT_TOL);

    // Non-finite pixel sanitization on active plane.
    let mut bad_px = vec![[f32::NAN, f32::INFINITY, f32::NEG_INFINITY]; 9];
    apply_graduated_nd_plane_simd(&mut bad_px, 9, 1, &hard).expect("sanitized grad_nd");
    for px in bad_px {
        assert_eq!(px, [0.0, 0.0, 0.0]);
    }

    // Typed error rejection for invalid dimensions and parameters.
    let mut buf = vec![[0.5_f32; 3]; 4];
    assert!(matches!(
        apply_graduated_nd_plane_simd(&mut buf, 0, 4, &hard),
        Err(LensOpticsError::InvalidDimensions(_))
    ));
    assert!(matches!(
        apply_graduated_nd_plane_simd(&mut buf, 2, 3, &hard),
        Err(LensOpticsError::InvalidDimensions(_))
    ));
    let invalid_configs = [
        GraduatedNdConfig::neutral(f32::NAN, 0.5, 0.0, 0.2),
        GraduatedNdConfig::neutral(MAX_GRAD_ND_STOPS + 1.0, 0.5, 0.0, 0.2),
        GraduatedNdConfig::neutral(-(MAX_GRAD_ND_STOPS + 0.5), 0.5, 0.0, 0.2),
        GraduatedNdConfig::neutral(1.0, 1.5, 0.0, 0.2),
        GraduatedNdConfig::neutral(1.0, 0.5, f32::INFINITY, 0.2),
        GraduatedNdConfig::neutral(1.0, 0.5, 0.0, -0.1),
        GraduatedNdConfig::colored(1.0, 0.5, 0.0, 0.2, [1.2, 0.0, 0.0]),
    ];
    for bad_cfg in invalid_configs {
        assert!(matches!(
            apply_graduated_nd_plane_simd(&mut buf, 2, 2, &bad_cfg),
            Err(LensOpticsError::InvalidParameter(_))
        ));
    }
}

#[test]
fn guided_dehaze_sanitizes_adversarial_pixel_params_and_subnormal_eps() {
    const SUBNORMAL_EPS: f32 = f32::from_bits(1);
    const BELOW_MIN_EPS: f32 = MIN_GUIDED_FILTER_EPS * 0.5;
    const ADVERSARIAL_MIN_TS: [f32; 5] = [1.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.25];
    const ADVERSARIAL_STRENGTHS: [f32; 4] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -2.0];
    const ADVERSARIAL_AIRLIGHT: [f32; 3] = [f32::NAN, f32::INFINITY, -5.0];

    // 1. Neither `apply_guided_fog_pixel` nor `recover_guided_dehaze_pixel` panics or emits NaN/Inf.
    for &bad_min_t in &ADVERSARIAL_MIN_TS {
        for &bad_s in &ADVERSARIAL_STRENGTHS {
            let (fog_px, fog_t) =
                apply_guided_fog_pixel([0.2, 0.4, 0.6], ADVERSARIAL_AIRLIGHT, bad_s, bad_min_t);
            assert!(
                fog_t.is_finite() && (MIN_ALLOWED_TRANSMISSION..=1.0).contains(&fog_t),
                "fog_t out of bounds for min_t={bad_min_t} s={bad_s}: {fog_t}"
            );
            for &ch_val in &fog_px {
                assert!(ch_val.is_finite() && ch_val >= 0.0);
            }

            let rec_px = recover_guided_dehaze_pixel(
                [0.2, 0.4, 0.6],
                ADVERSARIAL_AIRLIGHT,
                bad_s,
                bad_min_t,
            );
            for &ch_val in &rec_px {
                assert!(ch_val.is_finite() && ch_val >= 0.0);
            }
        }
    }

    // 2. Subnormal and below-floor `guided_eps` are rejected by validation.
    let mut plane = vec![[0.25_f32, 0.30, 0.35]; 19 * 13];
    for bad_eps in [
        SUBNORMAL_EPS,
        BELOW_MIN_EPS,
        0.0,
        -1.0e-3,
        f32::NAN,
        f32::INFINITY,
    ] {
        let cfg = GuidedDehazeConfig {
            strength: 0.75,
            patch_radius: 2,
            guided_radius: 4,
            guided_eps: bad_eps,
            ..GuidedDehazeConfig::default()
        };
        assert!(matches!(
            apply_guided_dehaze_plane_simd(&mut plane, 19, 13, &cfg),
            Err(LensOpticsError::InvalidParameter(_))
        ));
    }

    // 3. Exact `MIN_GUIDED_FILTER_EPS` floor succeeds with finite transmission and pixels across odd dims.
    let floor_cfg = GuidedDehazeConfig {
        strength: 0.75,
        patch_radius: 2,
        guided_radius: 4,
        guided_eps: MIN_GUIDED_FILTER_EPS,
        ..GuidedDehazeConfig::default()
    };
    let report = apply_guided_dehaze_plane_simd(&mut plane, 19, 13, &floor_cfg)
        .expect("MIN_GUIDED_FILTER_EPS succeeds");
    assert!(report.min_refined_transmission.is_finite());
    assert!(report.mean_refined_transmission.is_finite());
    for px in plane {
        for &ch_val in &px {
            assert!(ch_val.is_finite() && ch_val >= 0.0);
        }
    }
}

#[test]
fn grad_nd_hard_edge_matches_scalar_all_widths_and_handles_boost_and_non_finite_angle() {
    const MAX_TEST_WIDTH: usize = 100;
    const HARD_STOPS: f32 = 2.0;
    const BASE_PIXEL: [f32; 3] = [0.64, 0.48, 0.32];

    // 1. Hard step at angle=90 deg, anchor_x=0.5 matches scalar pixel across EVERY width 1..=100
    //    (specifically exercising w = 41, 47, 55, 61, 83 where `*(1/w)` vs `/w` diverges).
    let hard_vert = GraduatedNdConfig::neutral(HARD_STOPS, 0.5, 90.0, 0.0);
    for width in 1..=MAX_TEST_WIDTH {
        let mut plane = vec![BASE_PIXEL; width];
        apply_graduated_nd_plane_simd(&mut plane, width, 1, &hard_vert)
            .expect("hard-edge grad_nd plane");
        let width_f = f32::from(u16::try_from(width).unwrap());
        for (col_x, &got) in plane.iter().enumerate() {
            let norm_u = (f32::from(u16::try_from(col_x).unwrap()) + 0.5) / width_f;
            let expected = apply_graduated_nd_pixel(BASE_PIXEL, norm_u, 0.5, &hard_vert);
            for ch in 0..3 {
                assert!(
                    (got[ch] - expected[ch]).abs() < STOP_EXACT_TOL,
                    "hard-edge SIMD/scalar mismatch at width={width} col_x={col_x} ch={ch}: got={} exp={}",
                    got[ch],
                    expected[ch]
                );
            }
        }
    }

    // 2. Negative `stops` applies positive exposure boost (`exp2(+|stops| * w)`).
    let boost_cfg = GraduatedNdConfig::neutral(-2.0, 0.5, 0.0, 0.2);
    let mut boost_plane = vec![[0.25_f32; 3]; 8 * 4];
    apply_graduated_nd_plane_simd(&mut boost_plane, 8, 4, &boost_cfg)
        .expect("negative stops boost");
    assert!((boost_plane[0][0] - 1.0).abs() < STOP_EXACT_TOL);
    assert!((boost_plane[3 * 8][0] - 0.25).abs() < STOP_EXACT_TOL);

    // 3. Infallible scalar helpers sanitize non-finite `angle_deg` to `0.0` (zero NaN output).
    let ref_zero = GraduatedNdConfig::neutral(HARD_STOPS, 0.5, 0.0, 0.2);
    let exp_px = apply_graduated_nd_pixel(BASE_PIXEL, 0.3, 0.1, &ref_zero);
    for bad_angle in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let bad_cfg = GraduatedNdConfig::neutral(HARD_STOPS, 0.5, bad_angle, 0.2);
        let weight = evaluate_graduated_nd_weight(0.3, 0.1, &bad_cfg);
        let trans = evaluate_graduated_nd_transmittance(0.3, 0.1, &bad_cfg);
        let got_px = apply_graduated_nd_pixel(BASE_PIXEL, 0.3, 0.1, &bad_cfg);
        assert!(weight.is_finite());
        for ch in 0..3 {
            assert!(trans[ch].is_finite());
            assert_eq!(got_px[ch].to_bits(), exp_px[ch].to_bits());
        }
    }
}

#[test]
fn optical_finishing_non_finite_amounts_are_exact_zero_ulp_identity() {
    const PIXEL: [f32; 3] = [0.24, 0.42, 0.61];
    const BLUR: [f32; 3] = [0.30, 0.45, 0.55];
    const MOIRE_CENTER: [f32; 3] = [0.65, 0.45, 0.25];
    const MOIRE_NEIGHBORS: [[f32; 3]; 8] = [[0.25, 0.45, 0.65]; 8];
    const DEFRINGE_CENTER: [f32; 3] = [0.55, 0.15, 0.56];
    const BAD_AMOUNTS: [f32; 3] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];

    let mut defringe_ring = [[0.15_f32, 0.15, 0.15]; 12];
    defringe_ring[0] = [0.97, 0.97, 0.97];
    // Confirm active trigger gates (`alias_gate > 0`, `fringe_gate > 0`) fire at `amount = 1.0`.
    assert_ne!(
        apply_moire_suppression_3x3_simd(MOIRE_CENTER, &MOIRE_NEIGHBORS, 1.0),
        MOIRE_CENTER
    );
    assert_ne!(
        apply_axial_defringe_12tap_simd(DEFRINGE_CENTER, &defringe_ring, 1.0),
        DEFRINGE_CENTER
    );

    for &bad_amt in &BAD_AMOUNTS {
        let packed = pack_seed_flags_and_dehaze(true, true, bad_amt);
        assert_eq!(packed & 0b11, 0b11);
        assert_eq!(
            unpack_dehaze_hi(packed).to_bits(),
            0.0_f32.to_bits(),
            "pack_seed_flags_and_dehaze({bad_amt}) must pack 0.0 identity"
        );
        let moire_out = apply_moire_suppression_3x3_simd(MOIRE_CENTER, &MOIRE_NEIGHBORS, bad_amt);
        let defringe_out =
            apply_axial_defringe_12tap_simd(DEFRINGE_CENTER, &defringe_ring, bad_amt);
        for ch in 0..3 {
            assert_eq!(moire_out[ch].to_bits(), MOIRE_CENTER[ch].to_bits());
            assert_eq!(defringe_out[ch].to_bits(), DEFRINGE_CENTER[ch].to_bits());
        }
    }

    for is_raw_linear in [false, true] {
        for &bad_amt in &BAD_AMOUNTS {
            let dehazed = apply_optical_dehaze_pixel(PIXEL, BLUR, bad_amt, is_raw_linear);
            let diffused = apply_optical_diffusion_pixel(PIXEL, BLUR, bad_amt, is_raw_linear);
            let both_px = apply_physical_diffusion_and_dehaze_pixel(
                PIXEL,
                BLUR,
                BLUR,
                bad_amt,
                bad_amt,
                is_raw_linear,
            );
            let mut single_row = [PIXEL; 9];
            let blur_row = [BLUR; 9];
            apply_diffusion_and_dehaze_row_simd(
                &mut single_row,
                &blur_row,
                bad_amt,
                bad_amt,
                is_raw_linear,
            );
            let mut phys_row = [PIXEL; 9];
            apply_physical_diffusion_and_dehaze_row_simd(
                &mut phys_row,
                &blur_row,
                &blur_row,
                bad_amt,
                bad_amt,
                is_raw_linear,
            );
            for out in [
                dehazed,
                diffused,
                both_px,
                single_row[0],
                single_row[8],
                phys_row[0],
                phys_row[8],
            ] {
                for ch in 0..3 {
                    assert_eq!(
                        out[ch].to_bits(),
                        PIXEL[ch].to_bits(),
                        "non-finite amount {bad_amt} (linear={is_raw_linear}) mutated channel {ch}"
                    );
                }
            }
        }
    }
}
