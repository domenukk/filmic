//! Unit tests for `O(N)` Guided Filter edge-aware local adjustment masks (`MagicSelect`,
//! `SkyAuto`, `SkinAuto`, `LinearGradient`, `RadialGradient`, `LumaRange`), 1-tap `Auto Level`
//! + 2-point horizon/plumb solver, and multiscale `Auto Dust` sensor spot detection.

use crate::{
    color_science::{
        ColorGuidedAffine, GuideGridDims, GuideVec3, GuidedAffine1D, SymmetricMat3,
        apply_local_layers_to_float_plane_gpu_or_false, apply_local_layers_to_float_plane_in_place,
        apply_local_layers_to_float_window_in_place, apply_local_layers_to_rgb8_in_place,
        compute_color_guided_filter_coeffs, compute_guided_filter_coeffs,
        detect_sensor_dust_spots_rgb8, estimate_auto_horizon_and_keystone_rgb8,
        render_local_mask_overlays_to_rgb8_in_place, solve_two_point_horizon_roll_deg,
    },
    optics::{HorizonKeystoneConfig, apply_homography_uv, build_inverse_keystone_homography},
    pipeline::{RgbBuffer, encode_jpeg},
    recipe::{FilmRecipe, LocalAdjustmentLayer, LocalMaskKind, MagicMaskSeed, SpotHealStroke},
};

const TEST_W: u32 = 96;
const TEST_H: u32 = 72;

fn usize_f32(val: usize) -> f32 {
    f32::from(u16::try_from(val).expect("test coordinate fits in u16"))
}

fn u32_f32(val: u32) -> f32 {
    f32::from(u16::try_from(val).expect("test dimension fits in u16"))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped non-negative test pixel coordinates and [0, 255] channels fit target ints"
)]
fn floor_usize(val: f32) -> usize {
    val.max(0.0).floor() as usize
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0, 255] test channel fits cleanly in u8"
)]
fn clamp_byte(val: f32) -> u8 {
    val.clamp(0.0, 255.0) as u8
}

fn warp_rgb8_horizon_keystone(
    rgb: &[u8],
    width: u32,
    height: u32,
    cfg: HorizonKeystoneConfig,
    auto_crop: bool,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let aspect = u32_f32(width) / u32_f32(height.max(1));
    let h_inv = build_inverse_keystone_homography(cfg, aspect, auto_crop);
    let mut out = vec![0_u8; w * h * 3];
    for y in 0..h {
        let v = (usize_f32(y) + 0.5) / usize_f32(h);
        for x in 0..w {
            let u = (usize_f32(x) + 0.5) / usize_f32(w);
            let [us, vs] = apply_homography_uv([u, v], &h_inv);
            let sx = (us * usize_f32(w) - 0.5).clamp(0.0, usize_f32(w - 1));
            let sy = (vs * usize_f32(h) - 0.5).clamp(0.0, usize_f32(h - 1));
            let x0 = floor_usize(sx);
            let y0 = floor_usize(sy);
            let x1 = (x0 + 1).min(w - 1);
            let y1 = (y0 + 1).min(h - 1);
            let fx = sx - usize_f32(x0);
            let fy = sy - usize_f32(y0);
            let dst = (y * w + x) * 3;
            for ch in 0..3 {
                let c00 = f32::from(rgb[(y0 * w + x0) * 3 + ch]);
                let c10 = f32::from(rgb[(y0 * w + x1) * 3 + ch]);
                let c01 = f32::from(rgb[(y1 * w + x0) * 3 + ch]);
                let c11 = f32::from(rgb[(y1 * w + x1) * 3 + ch]);
                let top = c00 + (c10 - c00) * fx;
                let bot = c01 + (c11 - c01) * fx;
                out[dst + ch] = clamp_byte((top + (bot - top) * fy).round());
            }
        }
    }
    out
}

#[test]
fn symmetric_mat3_spd_solver_and_wgsl_pod_layouts_are_exact() {
    assert_eq!(size_of::<GuidedAffine1D>(), 8);
    assert_eq!(size_of::<ColorGuidedAffine>(), 16);
    assert_eq!(size_of::<GuideGridDims>(), 8);
    assert_eq!(size_of::<GuideVec3>(), 12);
    assert_eq!(size_of::<SymmetricMat3>(), 24);

    let mat = SymmetricMat3 {
        m00: 4.2,
        m01: -0.6,
        m02: 0.3,
        m11: 2.5,
        m12: -0.4,
        m22: 1.8,
    };
    let rhs = GuideVec3::new(1.35, -0.75, 0.90);
    let sol = mat.solve_spd(rhs);
    let lhs_l = mat.m00 * sol.l + mat.m01 * sol.a_scaled + mat.m02 * sol.b_scaled;
    let lhs_a = mat.m01 * sol.l + mat.m11 * sol.a_scaled + mat.m12 * sol.b_scaled;
    let lhs_b = mat.m02 * sol.l + mat.m12 * sol.a_scaled + mat.m22 * sol.b_scaled;
    assert!((lhs_l - rhs.l).abs() < 1.0e-5);
    assert!((lhs_a - rhs.a_scaled).abs() < 1.0e-5);
    assert!((lhs_b - rhs.b_scaled).abs() < 1.0e-5);

    // Singular matrix returns finite zero vector without NaN/Inf.
    assert_eq!(
        SymmetricMat3::default().solve_spd(rhs),
        GuideVec3::default()
    );
}

#[test]
fn gpu_local_masks_match_cpu_reference_across_guided_color_linear_radial_and_luma() {
    let width = 64_u32;
    let height = 48_u32;
    let mut base_plane = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        let ny = u32_f32(y) / u32_f32(height - 1);
        for x in 0..width {
            let nx = u32_f32(x) / u32_f32(width - 1);
            if x < width / 2 {
                base_plane.push([0.15 + 0.35 * nx, 0.28 + 0.25 * ny, 0.72 - 0.12 * ny]);
            } else {
                base_plane.push([0.58 - 0.15 * ny, 0.42 + 0.18 * nx, 0.18 + 0.10 * ny]);
            }
        }
    }
    let layers = vec![
        LocalAdjustmentLayer {
            kind: LocalMaskKind::MagicSelect,
            seeds: vec![MagicMaskSeed {
                x: 0.22,
                y: 0.30,
                is_positive: true,
            }],
            exposure_ev: -0.65,
            temp_shift: 0.35,
            tint_shift: -0.15,
            dehaze: 0.40,
            clarity: 0.45,
            saturation: 0.22,
            ..LocalAdjustmentLayer::default()
        },
        LocalAdjustmentLayer {
            kind: LocalMaskKind::LinearGradient,
            start_x: 0.5,
            start_y: 0.0,
            end_x: 0.5,
            end_y: 0.85,
            feather: 0.5,
            highlights: -0.45,
            contrast: 0.30,
            ..LocalAdjustmentLayer::default()
        },
        LocalAdjustmentLayer {
            kind: LocalMaskKind::RadialGradient,
            center_x: 0.72,
            center_y: 0.55,
            radius_x: 0.30,
            radius_y: 0.35,
            feather: 0.4,
            invert: true,
            shadows: 0.35,
            ..LocalAdjustmentLayer::default()
        },
        LocalAdjustmentLayer {
            kind: LocalMaskKind::LumaRange,
            luma_min: 0.35,
            luma_max: 0.85,
            feather: 0.35,
            exposure_ev: 0.20,
            ..LocalAdjustmentLayer::default()
        },
    ];
    for is_rec2020 in [false, true] {
        let mut cpu_plane = base_plane.clone();
        let mut gpu_plane = base_plane.clone();
        apply_local_layers_to_float_plane_in_place(
            &mut cpu_plane,
            width,
            height,
            is_rec2020,
            &layers,
        );
        let ran_gpu = apply_local_layers_to_float_plane_gpu_or_false(
            &mut gpu_plane,
            width,
            height,
            is_rec2020,
            &layers,
        );
        assert!(
            ran_gpu,
            "local_masks_apply WGSL compute pipeline must run on Vulkan/Lavapipe"
        );
        let mut max_abs_diff = 0.0_f32;
        for (c, g) in cpu_plane.iter().zip(gpu_plane.iter()) {
            for ch in 0..3 {
                max_abs_diff = max_abs_diff.max((c[ch] - g[ch]).abs());
            }
        }
        assert!(
            max_abs_diff <= 1.5e-3,
            "GPU local_masks_apply diverged from CPU (is_rec2020={is_rec2020}): max_abs_diff={max_abs_diff:.6}"
        );
    }
}

#[test]
fn guided_filter_snaps_blurry_seed_to_sharp_step_edge() {
    let width = 48_usize;
    let height = 32_usize;
    let dims = GuideGridDims::from_usize(width, height);
    let mut guide = vec![0.0_f32; width * height];
    let mut coarse = vec![0.0_f32; width * height];
    for row in 0..height {
        for col in 0..width {
            // Sharp step edge at col == 24 in guide; coarse mask bleeds across cols 20..28.
            guide[row * width + col] = if col < 24 { 0.85 } else { 0.15 };
            coarse[row * width + col] = if col < 20 {
                1.0
            } else if col < 28 {
                1.0 - usize_f32(col - 20) / 8.0
            } else {
                0.0
            };
        }
    }
    let coeffs = compute_guided_filter_coeffs(&guide, &coarse, dims, 4, 1.0e-3);
    let left_edge = coeffs
        .sample_mask_and_base(22.0 / 47.0, 0.5, 0.85)
        .mask_alpha;
    let right_edge = coeffs
        .sample_mask_and_base(26.0 / 47.0, 0.5, 0.15)
        .mask_alpha;
    assert!(
        left_edge > 0.78 && right_edge < 0.22,
        "Guided filter must snap across sharp step edge without halo bleed: left={left_edge:.3}, right={right_edge:.3}"
    );
}

#[test]
fn color_guided_filter_snaps_equal_luminance_white_wall_against_blue_sky() {
    let width = 48_usize;
    let height = 32_usize;
    let dims = GuideGridDims::from_usize(width, height);
    let sky_guide = GuideVec3::new(0.72, -0.04, -0.24);
    let wall_guide = GuideVec3::new(0.72, 0.0, 0.0);
    let mut guide = vec![GuideVec3::default(); width * height];
    let mut coarse = vec![0.0_f32; width * height];
    for row in 0..height {
        for col in 0..width {
            // Identical lightness L = 0.72 across the border; blue sky on left, neutral white wall on right!
            guide[row * width + col] = if col < 24 { sky_guide } else { wall_guide };
            coarse[row * width + col] = if col < 20 {
                1.0
            } else if col < 28 {
                1.0 - usize_f32(col - 20) / 8.0
            } else {
                0.0
            };
        }
    }
    let coeffs = compute_color_guided_filter_coeffs(&guide, &coarse, dims, 4, 1.0e-4);
    assert_eq!(coeffs.as_gpu_affine_slice().len(), width * height);
    let sky_side = coeffs
        .sample_mask_and_base(23.0 / 47.0, 0.5, sky_guide)
        .mask_alpha;
    let wall_side = coeffs
        .sample_mask_and_base(24.0 / 47.0, 0.5, wall_guide)
        .mask_alpha;
    // Compare against 1-channel scalar luminance guided filter on the exact same equal-L border:
    let flat_luma = vec![0.72_f32; width * height];
    let scalar = compute_guided_filter_coeffs(&flat_luma, &coarse, dims, 4, 1.0e-4);
    let scalar_sep = (scalar
        .sample_mask_and_base(23.0 / 47.0, 0.5, 0.72)
        .mask_alpha
        - scalar
            .sample_mask_and_base(24.0 / 47.0, 0.5, 0.72)
            .mask_alpha)
        .abs();
    assert!(
        scalar_sep < 0.15 && sky_side > 0.78 && wall_side < 0.30 && (sky_side - wall_side) > 0.50,
        "3-channel OKLab guided filter must snap equal-luminance chromatic border (scalar_sep={scalar_sep:.3}, sky={sky_side:.3}, wall={wall_side:.3})"
    );
}

#[test]
fn magic_select_positive_and_negative_seeds_respect_color_and_edge_barriers() {
    let mut plane = vec![[0.0_f32; 3]; (TEST_W * TEST_H) as usize];
    for row in 0..TEST_H {
        for col in 0..TEST_W {
            let idx = (row * TEST_W + col) as usize;
            if col < 48 {
                // Left half: warm crimson wall, with a small bright patch in bottom-left to exclude.
                if row > 48 && col < 24 {
                    plane[idx] = [0.65, 0.62, 0.12];
                } else {
                    plane[idx] = [0.62, 0.12, 0.10];
                }
            } else {
                // Right half across sharp vertical barrier: cool teal wall.
                plane[idx] = [0.08, 0.42, 0.52];
            }
        }
    }
    let original = plane.clone();
    let layer = LocalAdjustmentLayer {
        kind: LocalMaskKind::MagicSelect,
        seeds: vec![
            MagicMaskSeed {
                x: 0.25,
                y: 0.25,
                is_positive: true,
            },
            MagicMaskSeed {
                x: 0.12,
                y: 0.82,
                is_positive: false,
            },
        ],
        selectivity: 0.65,
        feather: 0.25,
        exposure_ev: 1.0,
        ..LocalAdjustmentLayer::default()
    };

    apply_local_layers_to_float_plane_in_place(
        &mut plane,
        TEST_W,
        TEST_H,
        true,
        std::slice::from_ref(&layer),
    );

    let pos_idx = (18 * TEST_W + 24) as usize;
    let neg_idx = (58 * TEST_W + 10) as usize;
    let barrier_idx = (18 * TEST_W + 72) as usize;

    assert!(
        plane[pos_idx][0] > original[pos_idx][0] * 1.65,
        "Positive seed region should brighten ~+1 EV: before={}, after={}",
        original[pos_idx][0],
        plane[pos_idx][0]
    );
    assert!(
        (plane[neg_idx][0] - original[neg_idx][0]).abs() < 0.08,
        "Negative seed region must remain excluded: before={}, after={}",
        original[neg_idx][0],
        plane[neg_idx][0]
    );
    assert!(
        (plane[barrier_idx][2] - original[barrier_idx][2]).abs() < 0.03,
        "Teal side across edge barrier must stay untouched: before={}, after={}",
        original[barrier_idx][2],
        plane[barrier_idx][2]
    );
}

#[test]
fn sky_auto_recovers_scene_linear_hdr_sky_without_darkening_ground() {
    let mut plane = vec![[0.0_f32; 3]; (TEST_W * TEST_H) as usize];
    for row in 0..TEST_H {
        for col in 0..TEST_W {
            let idx = (row * TEST_W + col) as usize;
            if row < 34 {
                // Unclipped HDR sky (> 1.0 in Linear Rec.2020) above sharp horizon.
                plane[idx] = [1.35, 1.55, 2.10];
            } else {
                // Warm dark brick architecture below horizon.
                plane[idx] = [0.22, 0.15, 0.10];
            }
        }
    }
    let orig = plane.clone();
    let sky_layer = LocalAdjustmentLayer {
        kind: LocalMaskKind::SkyAuto,
        exposure_ev: -1.0,
        dehaze: 0.25,
        selectivity: 0.60,
        feather: 0.30,
        ..LocalAdjustmentLayer::default()
    };

    apply_local_layers_to_float_plane_in_place(
        &mut plane,
        TEST_W,
        TEST_H,
        true,
        std::slice::from_ref(&sky_layer),
    );

    let sky_idx = (10 * TEST_W + 48) as usize;
    let ground_idx = (56 * TEST_W + 48) as usize;
    assert!(
        plane[sky_idx][2] < orig[sky_idx][2] * 0.62,
        "HDR sky should recover ~1 stop prior to tonemapping: before={}, after={}",
        orig[sky_idx][2],
        plane[sky_idx][2]
    );
    assert!(
        (plane[ground_idx][0] - orig[ground_idx][0]).abs() < 0.02,
        "Ground below horizon edge must remain unaffected: before={}, after={}",
        orig[ground_idx][0],
        plane[ground_idx][0]
    );
}

#[test]
fn skin_auto_selects_warm_portrait_tones_and_ignores_foliage_and_sky() {
    let mut plane = vec![[0.0_f32; 3]; (TEST_W * TEST_H) as usize];
    for row in 0..TEST_H {
        for col in 0..TEST_W {
            let idx = (row * TEST_W + col) as usize;
            let dx = u32_f32(col) - 48.0;
            let dy = u32_f32(row) - 36.0;
            if dx * dx + dy * dy <= 16.0 * 16.0 {
                // Natural mid-warm skin tone in Linear Rec.2020.
                plane[idx] = [0.36, 0.23, 0.16];
            } else if row < 36 {
                // Sky blue background.
                plane[idx] = [0.12, 0.28, 0.62];
            } else {
                // Foliage green background.
                plane[idx] = [0.10, 0.34, 0.11];
            }
        }
    }
    let orig = plane.clone();
    let skin_layer = LocalAdjustmentLayer {
        kind: LocalMaskKind::SkinAuto,
        exposure_ev: 0.65,
        clarity: -0.25,
        selectivity: 0.55,
        ..LocalAdjustmentLayer::default()
    };

    apply_local_layers_to_float_plane_in_place(
        &mut plane,
        TEST_W,
        TEST_H,
        true,
        std::slice::from_ref(&skin_layer),
    );

    let center_skin = (36 * TEST_W + 48) as usize;
    let sky_bg = (8 * TEST_W + 12) as usize;
    let foliage_bg = (62 * TEST_W + 12) as usize;
    assert!(
        plane[center_skin][0] > orig[center_skin][0] * 1.35,
        "Portrait skin locus should lift cleanly"
    );
    assert!((plane[sky_bg][2] - orig[sky_bg][2]).abs() < 0.015);
    assert!((plane[foliage_bg][1] - orig[foliage_bg][1]).abs() < 0.015);
}

#[test]
fn linear_radial_luma_window_parity_and_export_overlay_stripping() {
    let mut full_plane = vec![[0.25_f32, 0.25, 0.25]; (TEST_W * TEST_H) as usize];
    let win_origin = (24_u32, 16_u32);
    let win_dims = (32_u32, 24_u32);
    let mut win_plane = vec![[0.25_f32, 0.25, 0.25]; (win_dims.0 * win_dims.1) as usize];

    let layers = vec![
        LocalAdjustmentLayer {
            kind: LocalMaskKind::LinearGradient,
            start_x: 0.5,
            start_y: 0.1,
            end_x: 0.5,
            end_y: 0.8,
            exposure_ev: -0.8,
            show_mask_overlay: true,
            ..LocalAdjustmentLayer::default()
        },
        LocalAdjustmentLayer {
            kind: LocalMaskKind::RadialGradient,
            center_x: 0.5,
            center_y: 0.5,
            radius_x: 0.30,
            radius_y: 0.25,
            invert: true,
            exposure_ev: -0.5,
            ..LocalAdjustmentLayer::default()
        },
        LocalAdjustmentLayer {
            kind: LocalMaskKind::LumaRange,
            luma_min: 0.2,
            luma_max: 0.8,
            temp_shift: 0.3,
            saturation: 0.2,
            ..LocalAdjustmentLayer::default()
        },
    ];

    apply_local_layers_to_float_plane_in_place(&mut full_plane, TEST_W, TEST_H, true, &layers);
    apply_local_layers_to_float_window_in_place(
        &mut win_plane,
        win_dims,
        win_origin,
        (TEST_W, TEST_H),
        true,
        &layers,
    );

    let full_sample = full_plane[((win_origin.1 + 10) * TEST_W + (win_origin.0 + 12)) as usize];
    let win_sample = win_plane[(10 * win_dims.0 + 12) as usize];
    for ch in 0..3 {
        assert!(
            (full_sample[ch] - win_sample[ch]).abs() < 1.0e-4,
            "Loupe float window must match full-frame geometric/luma mask 1:1"
        );
    }

    let mut rgb = vec![120_u8; (TEST_W * TEST_H * 3) as usize];
    apply_local_layers_to_rgb8_in_place(&mut rgb, TEST_W, TEST_H, &layers);
    let before_overlay = rgb[0];
    render_local_mask_overlays_to_rgb8_in_place(&mut rgb, TEST_W, TEST_H, &layers);
    assert!(
        rgb[0] > before_overlay + 30,
        "Active show_mask_overlay must tint masked region in ruby-amber preview"
    );

    let recipe = FilmRecipe {
        local_layers: layers,
        ..FilmRecipe::default()
    };
    assert!(recipe.has_active_local_mask_overlays());
    let export_safe = recipe.without_range_isolation_preview();
    assert!(
        !export_safe.has_active_local_mask_overlays(),
        "without_range_isolation_preview() must strip all show_mask_overlay flags before export"
    );
}

#[test]
fn closed_loop_auto_horizon_and_two_point_line_level_tilted_photo() {
    let width = 180_u32;
    let height = 120_u32;
    let aspect = u32_f32(width) / u32_f32(height);
    // Build a dead-level high-contrast sky/sea horizon with vertical architectural pilings.
    let mut level_rgb = vec![0_u8; (width * height * 3) as usize];
    for y in 0..height {
        for x in 0..width {
            let off = ((y * width + x) * 3) as usize;
            let is_pillar = (28..62).contains(&y) && (x == 54 || x == 55 || x == 126 || x == 127);
            if is_pillar {
                level_rgb[off..off + 3].copy_from_slice(&[45, 48, 52]);
            } else if y < 62 {
                level_rgb[off..off + 3].copy_from_slice(&[215, 226, 242]);
            } else {
                level_rgb[off..off + 3].copy_from_slice(&[38, 52, 68]);
            }
        }
    }

    // Artificially tilt the photo by -4.2° using the inverse homography (`roll_deg = -4.2` creates a +4.2° tilted image).
    let injected_tilt = HorizonKeystoneConfig {
        roll_deg: -4.2,
        pitch_keystone: 0.0,
        yaw_keystone: 0.0,
    };
    let tilted_rgb = warp_rgb8_horizon_keystone(&level_rgb, width, height, injected_tilt, true);

    let auto = estimate_auto_horizon_and_keystone_rgb8(&tilted_rgb, width, height)
        .expect("auto horizon should succeed");
    assert!(
        auto.confidence > 0.25,
        "Expected high horizon confidence, got {}",
        auto.confidence
    );
    assert!(
        (auto.horizon_roll_deg - 4.2).abs() < 0.45,
        "Auto Level should recover +4.2° corrective roll, got {}°",
        auto.horizon_roll_deg
    );

    // Closed-loop verification: apply suggested roll via warp_rgb8_horizon_keystone and re-estimate!
    let rectified = warp_rgb8_horizon_keystone(
        &tilted_rgb,
        width,
        height,
        HorizonKeystoneConfig {
            roll_deg: auto.horizon_roll_deg,
            pitch_keystone: 0.0,
            yaw_keystone: 0.0,
        },
        true,
    );
    let post = estimate_auto_horizon_and_keystone_rgb8(&rectified, width, height)
        .expect("post-rectification check");
    assert!(
        post.horizon_roll_deg.abs() < 0.35,
        "Rectified horizon must be level within 0.35°, got {}°",
        post.horizon_roll_deg
    );

    // Also verify 2-point horizontal & vertical reference line solver matches exact sign!
    let horiz_roll = solve_two_point_horizon_roll_deg(
        (0.20, 0.50 - 0.30 * aspect * 4.2_f32.to_radians().tan()),
        (0.80, 0.50 + 0.30 * aspect * 4.2_f32.to_radians().tan()),
        aspect,
    );
    assert!(
        (horiz_roll - 4.2).abs() < 0.05,
        "2-point horizon solver mismatch: {horiz_roll}"
    );
    let vert_roll = solve_two_point_horizon_roll_deg(
        (0.50 + 0.30 * 4.2_f32.to_radians().tan() / aspect, 0.20),
        (0.50 - 0.30 * 4.2_f32.to_radians().tan() / aspect, 0.80),
        aspect,
    );
    assert!(
        (vert_roll - 4.2).abs() < 0.05,
        "2-point vertical plumb solver mismatch: {vert_roll}"
    );
}

#[test]
fn auto_dust_detector_finds_sky_sensor_spots_and_ignores_textured_ground() {
    let width = 200_u32;
    let height = 150_u32;
    let mut rgb = vec![0_u8; (width * height * 3) as usize];
    let spot_a = (56_f32, 38_f32);
    let spot_b = (144_f32, 44_f32);

    for y in 0..height {
        for x in 0..width {
            let off = ((y * width + x) * 3) as usize;
            if y < 92 {
                // Smooth gradient sky with two dark circular sensor dust spots.
                let mut r = 185.0_f32;
                let mut g = 205.0_f32;
                let mut b = 232.0_f32;
                for &(sx, sy) in &[spot_a, spot_b] {
                    let dist2 = (u32_f32(x) - sx).powi(2) + (u32_f32(y) - sy).powi(2);
                    let atten = 1.0 - 0.28 * (-dist2 / 6.5).exp();
                    r *= atten;
                    g *= atten;
                    b *= atten;
                }
                rgb[off] = clamp_byte(r.round());
                rgb[off + 1] = clamp_byte(g.round());
                rgb[off + 2] = clamp_byte(b.round());
            } else {
                // High-contrast textured ground with dark pebbles that must NOT be flagged as dust.
                let checker = if ((x / 3) + (y / 3)) % 2 == 0 {
                    150_u8
                } else {
                    45_u8
                };
                rgb[off..off + 3].copy_from_slice(&[checker, checker, checker]);
            }
        }
    }

    let spots: Vec<SpotHealStroke> =
        detect_sensor_dust_spots_rgb8(&rgb, width, height, &[], 10).expect("dust detect");
    assert_eq!(
        spots.len(),
        2,
        "Expected exactly the 2 sky dust spots without ground false positives, got {spots:?}"
    );
    for &(sx, sy) in &[spot_a, spot_b] {
        let nx = sx / u32_f32(width);
        let ny = sy / u32_f32(height);
        assert!(
            spots
                .iter()
                .any(|s| (s.start_x - nx).hypot(s.start_y - ny) < 0.03),
            "Missing detected dust stroke near ({nx:.3}, {ny:.3}) in {spots:?}"
        );
    }
    for stroke in &spots {
        assert!(
            stroke.start_y < 0.62,
            "Textured ground must not be misclassified as sensor dust: {stroke:?}"
        );
        assert!(
            stroke.source_dx.hypot(stroke.source_dy) > stroke.radius,
            "Auto dust stroke must assign a displaced clean source offset: {stroke:?}"
        );
    }
}

#[test]
fn real_ricoh_gr_ii_dng_sky_mask_and_auto_level_end_to_end() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .and_then(std::path::Path::parent)
        .and_then(std::path::Path::parent)
        .expect("repo root");
    let dng_path = repo_root.join("captures/raw_corpus/ricoh_gr_ii.dng");
    if !dng_path.is_file() {
        return;
    }
    let dng_bytes = std::fs::read(&dng_path)
        .unwrap_or_else(|err| panic!("expected real DNG at {}: {err}", dng_path.display()));

    let proof_path = match std::env::var("FILMIC_MASK_PROOF_PATH") {
        Ok(p) if !p.is_empty() => Some(p),
        _ => None,
    };
    let region_mean = |pixels: &[u8], w: usize, y0: usize, y1: usize| -> f64 {
        let mut sum = 0.0_f64;
        let mut cnt = 0_u32;
        for y in y0..y1 {
            for x in (w / 4)..(3 * w / 4) {
                let off = (y * w + x) * 3;
                sum += 0.2126 * f64::from(pixels[off])
                    + 0.7152 * f64::from(pixels[off + 1])
                    + 0.0722 * f64::from(pixels[off + 2]);
                cnt += 1;
            }
        }
        sum / f64::from(cnt.max(1))
    };

    let base_recipe =
        crate::presets::preset_for_stock(crate::presets::FilmStockId::Golden200).recipe;
    let base_img = {
        let base_dev = crate::api::develop_dng_bytes(
            dng_bytes.clone(),
            base_recipe.clone(),
            Some(crate::presets::FilmStockId::Golden200),
            90,
        )
        .expect("base DNG develop");
        crate::capture::image_ops::decode_upright_rgb_from_encoded_bytes(
            &base_dev.preview_bmp_bytes,
        )
        .expect("decode base preview")
    };
    let (w, h) = (base_img.width as usize, base_img.height as usize);
    let sky_before = region_mean(&base_img.pixels, w, h / 16, h / 5);
    let lower_before = region_mean(&base_img.pixels, w, (3 * h) / 4, (9 * h) / 10);
    let retained_base = if proof_path.is_some() {
        Some(base_img)
    } else {
        drop(base_img);
        None
    };

    let mut sky_recipe = base_recipe;
    sky_recipe.local_layers = vec![LocalAdjustmentLayer {
        kind: LocalMaskKind::SkyAuto,
        exposure_ev: -1.15,
        dehaze: 0.35,
        temp_shift: -0.12,
        selectivity: 0.58,
        feather: 0.35,
        ..LocalAdjustmentLayer::default()
    }];
    let sky_img = {
        let sky_dev = crate::api::develop_dng_bytes(
            dng_bytes.clone(),
            sky_recipe.clone(),
            Some(crate::presets::FilmStockId::Golden200),
            90,
        )
        .expect("sky-masked DNG develop");
        crate::capture::image_ops::decode_upright_rgb_from_encoded_bytes(&sky_dev.preview_bmp_bytes)
            .expect("decode sky preview")
    };
    assert_eq!((sky_img.width as usize, sky_img.height as usize), (w, h));
    let sky_after = region_mean(&sky_img.pixels, w, h / 16, h / 5);
    let lower_after = region_mean(&sky_img.pixels, w, (3 * h) / 4, (9 * h) / 10);

    assert!(
        sky_after < sky_before - 12.0,
        "SkyAuto must recover sky exposure on real Ricoh GR II DNG: before={sky_before:.1}, after={sky_after:.1}"
    );
    assert!(
        (lower_after - lower_before).abs() < 4.5,
        "Lower foreground below horizon must remain unaffected: before={lower_before:.1}, after={lower_after:.1}"
    );

    if let (Some(out_path), Some(base_ref)) = (proof_path.as_deref(), retained_base.as_ref()) {
        write_ricoh_mask_proof_sheet(out_path, &dng_bytes, &sky_recipe, base_ref, &sky_img);
    }
}

fn write_ricoh_mask_proof_sheet(
    out_path: &str,
    dng_bytes: &[u8],
    sky_recipe: &FilmRecipe,
    base_img: &RgbBuffer,
    sky_img: &RgbBuffer,
) {
    let w = base_img.width as usize;
    let h = base_img.height as usize;
    let mut overlay_recipe = sky_recipe.clone();
    overlay_recipe.local_layers[0].show_mask_overlay = true;
    let overlay_dev = crate::api::develop_dng_bytes(
        dng_bytes.to_vec(),
        overlay_recipe,
        Some(crate::presets::FilmStockId::Golden200),
        90,
    )
    .expect("overlay DNG develop");
    let overlay_rgb = crate::capture::image_ops::decode_upright_rgb_from_encoded_bytes(
        &overlay_dev.preview_bmp_bytes,
    )
    .expect("decode overlay preview")
    .pixels;

    let facade_off = ((h * 34 / 100) * w + (w * 30 / 100)) * 3;
    let facade_tint = f32::from(overlay_rgb[facade_off]) - f32::from(sky_img.pixels[facade_off]);
    assert!(
        facade_tint < 14.0,
        "SkyAuto mask overlay must not bleed onto dark building facade: red delta={facade_tint:.1}"
    );
    let water_off = ((h * 72 / 100) * w + (w * 88 / 100)) * 3;
    let water_tint = f32::from(overlay_rgb[water_off]) - f32::from(sky_img.pixels[water_off]);
    assert!(
        water_tint < 14.0,
        "SkyAuto mask overlay must not bleed onto canal water: red delta={water_tint:.1}"
    );

    let tilted = warp_rgb8_horizon_keystone(
        &sky_img.pixels,
        sky_img.width,
        sky_img.height,
        HorizonKeystoneConfig {
            roll_deg: -3.8,
            pitch_keystone: 0.0,
            yaw_keystone: 0.0,
        },
        true,
    );
    let auto = estimate_auto_horizon_and_keystone_rgb8(&tilted, sky_img.width, sky_img.height)
        .expect("auto level real DNG");
    let leveled = warp_rgb8_horizon_keystone(
        &tilted,
        sky_img.width,
        sky_img.height,
        HorizonKeystoneConfig {
            roll_deg: auto.horizon_roll_deg,
            pitch_keystone: 0.0,
            yaw_keystone: 0.0,
        },
        true,
    );

    let gap = 8_usize;
    let sheet_w = w * 2 + gap;
    let sheet_h = h * 2 + gap;
    let mut sheet = vec![18_u8; sheet_w * sheet_h * 3];
    let mut blit = |src: &[u8], ox: usize, oy: usize| {
        for ry in 0..h {
            let s0 = ry * w * 3;
            let d0 = ((oy + ry) * sheet_w + ox) * 3;
            sheet[d0..d0 + w * 3].copy_from_slice(&src[s0..s0 + w * 3]);
        }
    };
    blit(&base_img.pixels, 0, 0);
    blit(&overlay_rgb, w + gap, 0);
    blit(&sky_img.pixels, 0, h + gap);
    blit(&leveled, w + gap, h + gap);
    let jpeg = encode_jpeg(
        &RgbBuffer {
            width: u32::try_from(sheet_w).expect("sheet width"),
            height: u32::try_from(sheet_h).expect("sheet height"),
            pixels: sheet,
        },
        92,
    )
    .expect("encode verification sheet");
    std::fs::write(out_path, jpeg).expect("write verification sheet");
}

fn build_perf_bench_scene(w: u32, h: u32) -> (Vec<[f32; 3]>, Vec<u8>) {
    let wu = w as usize;
    let hu = h as usize;
    let mut plane = vec![[0.0_f32; 3]; wu * hu];
    let mut rgb8 = vec![0_u8; wu * hu * 3];
    for y in 0..h {
        let fy = u32_f32(y) / u32_f32(h);
        for x in 0..w {
            let fx = u32_f32(x) / u32_f32(w);
            let is_sky = y < (h * 45) / 100;
            let red = if is_sky {
                0.25 + 0.1 * fx
            } else {
                0.18 + 0.3 * fx
            };
            let green = if is_sky {
                0.48 + 0.1 * fy
            } else {
                0.22 + 0.2 * fy
            };
            let blue = if is_sky { 0.85 } else { 0.14 + 0.1 * fx };
            let idx = (y as usize) * wu + (x as usize);
            plane[idx] = [red, green, blue];
            rgb8[idx * 3] = clamp_byte(red.sqrt() * 255.0);
            rgb8[idx * 3 + 1] = clamp_byte(green.sqrt() * 255.0);
            rgb8[idx * 3 + 2] = clamp_byte(blue.sqrt() * 255.0);
        }
    }
    (plane, rgb8)
}

#[test]
#[ignore = "manual release perf benchmark"]
fn perf_bench_interactive_color_and_geometry_kernels() {
    use std::time::Instant;

    use crate::{
        color_science::{
            apply_advanced_color_to_rgb8_in_place, apply_spot_heal_strokes_to_rgb8_in_place,
        },
        recipe::{ColorBalanceThreeWay, SpotHealMode, TargetedColorSlice},
    };

    let gw = 384_u32;
    let gh = 288_u32;
    let dims = GuideGridDims::new(gw, gh);
    let guide_vec: Vec<GuideVec3> = (0..gw * gh)
        .map(|i| {
            let x = u32_f32(i % gw) / u32_f32(gw);
            let y = u32_f32(i / gw) / u32_f32(gh);
            GuideVec3::new(0.2 + 0.6 * y, 0.12 * (x - 0.5), 0.14 * (0.5 - y))
        })
        .collect();
    let coarse: Vec<f32> = (0..gw * gh)
        .map(|i| if (i / gw) < gh / 2 { 0.9 } else { 0.1 })
        .collect();

    let t = Instant::now();
    let mut acc = 0.0_f32;
    for _ in 0..5 {
        let coeffs = compute_color_guided_filter_coeffs(&guide_vec, &coarse, dims, 8, 1e-3);
        acc += coeffs.affine[0].intercept;
    }
    let guided_ms = t.elapsed().as_secs_f64() * 1000.0 / 5.0;

    let w = 2000_u32;
    let h = 1500_u32;
    let (mut plane_cpu, rgb8) = build_perf_bench_scene(w, h);
    let sky_layer = LocalAdjustmentLayer {
        kind: LocalMaskKind::SkyAuto,
        exposure_ev: -0.75,
        clarity: 0.25,
        saturation: 0.15,
        ..LocalAdjustmentLayer::default()
    };
    let t = Instant::now();
    apply_local_layers_to_float_plane_in_place(&mut plane_cpu, w, h, true, &[sky_layer]);
    let sky_3mp_ms = t.elapsed().as_secs_f64() * 1000.0;
    acc += plane_cpu[0][0];

    let recipe = FilmRecipe {
        color_balance_three_way: ColorBalanceThreeWay {
            shadow_luma: -0.05,
            midtone_hue_deg: 42.0,
            midtone_saturation: 0.28,
            midtone_luma: 0.04,
            highlight_luma: -0.03,
        },
        color_slices: vec![TargetedColorSlice {
            target_hue_deg: 210.0,
            smoothness_deg: 32.0,
            hue_shift_deg: -8.0,
            ..TargetedColorSlice::default()
        }],
        ..FilmRecipe::default()
    };
    let mut adv_rgb = rgb8.clone();
    let t = Instant::now();
    for _ in 0..3 {
        apply_advanced_color_to_rgb8_in_place(&mut adv_rgb, &recipe);
    }
    let adv_3mp_ms = t.elapsed().as_secs_f64() * 1000.0 / 3.0;
    acc += f32::from(adv_rgb[0]);

    let t = Instant::now();
    let geom = estimate_auto_horizon_and_keystone_rgb8(&rgb8, w, h).expect("auto horizon");
    let horizon_3mp_ms = t.elapsed().as_secs_f64() * 1000.0;
    acc += geom.horizon_roll_deg;

    let t = Instant::now();
    let dust = detect_sensor_dust_spots_rgb8(&rgb8, w, h, &[], 16).expect("auto dust");
    let dust_3mp_ms = t.elapsed().as_secs_f64() * 1000.0;
    acc += usize_f32(dust.len());

    let heal_strokes = [
        SpotHealStroke {
            start_x: 0.25,
            start_y: 0.25,
            end_x: 0.35,
            end_y: 0.30,
            radius: 0.035,
            ..SpotHealStroke::default()
        },
        SpotHealStroke {
            start_x: 0.65,
            start_y: 0.30,
            end_x: 0.72,
            end_y: 0.36,
            radius: 0.03,
            mode: SpotHealMode::Clone,
            ..SpotHealStroke::default()
        },
    ];
    let mut heal_rgb = rgb8;
    let t = Instant::now();
    apply_spot_heal_strokes_to_rgb8_in_place(&mut heal_rgb, w, h, &heal_strokes);
    let spot_heal_3mp_ms = t.elapsed().as_secs_f64() * 1000.0;
    let (pcm_10k_ms, pcm_acc) = bench_pcm16_amplitude();
    acc += f32::from(heal_rgb[0]) + pcm_acc;
    println!(
        "PERF_BENCH guided_384x288={guided_ms:.2}ms sky_local_3mp={sky_3mp_ms:.2}ms adv_color_3mp={adv_3mp_ms:.2}ms horizon_3mp={horizon_3mp_ms:.2}ms dust_3mp={dust_3mp_ms:.2}ms spot_heal_3mp={spot_heal_3mp_ms:.2}ms pcm_10k={pcm_10k_ms:.2}ms sink={acc:.3}"
    );
}

fn bench_pcm16_amplitude() -> (f64, f32) {
    let pcm: Vec<u8> = (0..2048_u32)
        .map(|i| u8::try_from(i.wrapping_mul(173) & 0xFF).expect("byte"))
        .collect();
    let t = std::time::Instant::now();
    let mut acc = 0.0_f32;
    for _ in 0..10_000 {
        acc += yuv_log::compute_pcm16_amplitude_le(&pcm).rms_linear;
    }
    (t.elapsed().as_secs_f64() * 1000.0, acc)
}

#[test]
fn local_masks_rec2020_vs_rec709_luma_weights_match_cpu_and_gpu() {
    use crate::constants::{LUMA_R, REC2020_LUMA_R};

    const PATCH_W: u32 = 16;
    const PATCH_H: u32 = 16;
    const LUMA_TOL: f32 = 5.0e-4;
    let desat_layer = LocalAdjustmentLayer {
        kind: LocalMaskKind::LumaRange,
        luma_min: 0.0,
        luma_max: 1.0,
        saturation: -1.0,
        ..LocalAdjustmentLayer::default()
    };

    for (is_rec2020, expected_y) in [(false, LUMA_R), (true, REC2020_LUMA_R)] {
        let mut cpu_plane = vec![[1.0_f32, 0.0, 0.0]; (PATCH_W * PATCH_H) as usize];
        let mut gpu_plane = cpu_plane.clone();
        apply_local_layers_to_float_plane_in_place(
            &mut cpu_plane,
            PATCH_W,
            PATCH_H,
            is_rec2020,
            std::slice::from_ref(&desat_layer),
        );
        let ran_gpu = apply_local_layers_to_float_plane_gpu_or_false(
            &mut gpu_plane,
            PATCH_W,
            PATCH_H,
            is_rec2020,
            std::slice::from_ref(&desat_layer),
        );
        assert!(ran_gpu, "GPU local masks must execute on Lavapipe/Vulkan");
        for px in [&cpu_plane[0], &gpu_plane[0]] {
            for &ch in px {
                assert!(
                    (ch - expected_y).abs() <= LUMA_TOL,
                    "is_rec2020={is_rec2020}: desaturated pure red must equal working-space luma {expected_y}, got {ch}"
                );
            }
        }
    }
}

#[test]
fn local_masks_multilayer_gpu_barrier_and_concurrent_scratch_checkout_match_cpu() {
    const PATCH_W: u32 = 16;
    const PATCH_H: u32 = 16;
    const PARITY_TOL: f32 = 1.5e-3;
    let stacked_layers = vec![
        LocalAdjustmentLayer {
            kind: LocalMaskKind::LinearGradient,
            start_x: 0.0,
            start_y: 0.0,
            end_x: 1.0,
            end_y: 0.0,
            exposure_ev: 1.0,
            ..LocalAdjustmentLayer::default()
        },
        LocalAdjustmentLayer {
            kind: LocalMaskKind::LumaRange,
            luma_min: 0.45,
            luma_max: 0.95,
            saturation: -0.65,
            highlights: -0.35,
            ..LocalAdjustmentLayer::default()
        },
        LocalAdjustmentLayer {
            kind: LocalMaskKind::RadialGradient,
            center_x: 0.5,
            center_y: 0.5,
            radius_x: 0.45,
            radius_y: 0.45,
            contrast: 0.40,
            ..LocalAdjustmentLayer::default()
        },
    ];
    let base: Vec<[f32; 3]> = (0..(PATCH_W * PATCH_H))
        .map(|i| {
            let t = u32_f32(i % PATCH_W) / u32_f32(PATCH_W - 1);
            [0.25 + 0.55 * t, 0.12 + 0.30 * t, 0.10 + 0.40 * (1.0 - t)]
        })
        .collect();
    let mut cpu_ref = base.clone();
    apply_local_layers_to_float_plane_in_place(
        &mut cpu_ref,
        PATCH_W,
        PATCH_H,
        true,
        &stacked_layers,
    );
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let mut plane = base.clone();
                let layers_ref = &stacked_layers;
                scope.spawn(move || {
                    let ok = apply_local_layers_to_float_plane_gpu_or_false(
                        &mut plane, PATCH_W, PATCH_H, true, layers_ref,
                    );
                    (ok, plane)
                })
            })
            .collect();
        for handle in handles {
            let (ok, gpu_out) = handle.join().expect("concurrent GPU local masks thread");
            assert!(ok);
            for (c, g) in cpu_ref.iter().zip(gpu_out.iter()) {
                for ch in 0..3 {
                    assert!(
                        (c[ch] - g[ch]).abs() <= PARITY_TOL,
                        "multi-layer GPU/CPU mismatch: cpu={} gpu={}",
                        c[ch],
                        g[ch]
                    );
                }
            }
        }
    });
}
