//! Pro Film Simulation Tone, Color Science, Grain, Spatial Scale & DNG Calibration verification
//! suite (Track S47.1a, split from `film_iq_science_test.rs`).
//!
//! Covers:
//! 2. Troy Sobotka `AgX` Inset/Outset highlight hue stability (<= 4.5 deg)
//! 3. Perceptual OKLCH 8-band selective color `C^1` continuity (max 1 deg step dE <= 1.2) & `C^1` channel curves
//! 4. Spherical Beer-Lambert Color Chrome subtractive luminance & `OKLab` split-tone black/white anchors
//! 5. 3-layer RGB dye-cloud grain Selwyn density peak (L ~ 0.38), correlation, & resolution invariance
//! 6. Resolution-invariant halation (R > G > B) & clarity across 640p / 1080p / 2048p
//! 7. DNG `CalibrationIlluminant1` / `CalibrationIlluminant2` tag-order invariance & `NoiseProfile` / `ISOSpeedRatings`

use filmic_engine::{
    api::develop_dng_bytes,
    constants::{LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS},
    cpu_reference::{
        cpu_grade_rgb_floats, cpu_grade_rgb_reference, grain_tonal_weight_reference,
        oklch_science::gamut_safe_oklab_to_srgb_cpu,
    },
    pipeline::dng_opcode::resolve_dng_noise_model,
    presets::{FilmStockId, evaluate_channel_curve_scalar, preset_for_stock},
    recipe::FilmRecipe,
};

const MAX_AGX_HIGHLIGHT_HUE_DRIFT_DEG: f32 = 4.5;
const MAX_OKLCH_ONE_DEG_DELTA_E: f32 = 1.2;
const SELWYN_PEAK_MIN: f32 = 0.34;
const SELWYN_PEAK_MAX: f32 = 0.42;
const MAX_SPATIAL_SCALE_PROFILE_DIFF: f32 = 0.04;

fn srgb_to_linear_ch(c: f32) -> f32 {
    let val = c.clamp(0.0, 1.0);
    if val <= 0.04045 {
        val / 12.92
    } else {
        ((val + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb_to_cielab(rgb: [f32; 3]) -> [f32; 3] {
    let red_lin = srgb_to_linear_ch(rgb[0]);
    let green_lin = srgb_to_linear_ch(rgb[1]);
    let blue_lin = srgb_to_linear_ch(rgb[2]);
    let xyz_x =
        (0.412_456_4 * red_lin + 0.357_576_1 * green_lin + 0.180_437_5 * blue_lin) / 0.950_47;
    let xyz_y = 0.212_672_9 * red_lin + 0.715_152_2 * green_lin + 0.072_175 * blue_lin;
    let xyz_z = (0.019_333_9 * red_lin + 0.119_192 * green_lin + 0.950_304_1 * blue_lin) / 1.088_83;
    let lab_root = |t: f32| {
        if t > 216.0 / 24_389.0 {
            t.cbrt()
        } else {
            (24_389.0 / 27.0 * t + 16.0) / 116.0
        }
    };
    let (fx, fy, fz) = (lab_root(xyz_x), lab_root(xyz_y), lab_root(xyz_z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn srgb_to_oklab_ref(rgb: [f32; 3]) -> [f32; 3] {
    let red_lin = srgb_to_linear_ch(rgb[0]);
    let green_lin = srgb_to_linear_ch(rgb[1]);
    let blue_lin = srgb_to_linear_ch(rgb[2]);
    let cone_l = (0.412_221_47 * red_lin + 0.536_332_55 * green_lin + 0.051_445_995 * blue_lin)
        .max(0.0)
        .cbrt();
    let cone_m = (0.211_903_5 * red_lin + 0.680_699_5 * green_lin + 0.107_396_96 * blue_lin)
        .max(0.0)
        .cbrt();
    let cone_s = (0.088_302_46 * red_lin + 0.281_718_85 * green_lin + 0.629_978_7 * blue_lin)
        .max(0.0)
        .cbrt();
    [
        0.210_454_26 * cone_l + 0.793_617_8 * cone_m - 0.004_072_047 * cone_s,
        1.977_998_5 * cone_l - 2.428_592_2 * cone_m + 0.450_593_7 * cone_s,
        0.025_904_037 * cone_l + 0.782_771_77 * cone_m - 0.808_675_77 * cone_s,
    ]
}

fn delta_e76(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn hue_angle_diff_deg(lab_a: [f32; 3], lab_b: [f32; 3]) -> f32 {
    let ha = lab_a[2].atan2(lab_a[1]).to_degrees();
    let hb = lab_b[2].atan2(lab_b[1]).to_degrees();
    let diff = (hb - ha + 180.0).rem_euclid(360.0) - 180.0;
    diff.abs()
}

fn pcg_gaussian(idx: u32, salt: u32) -> f32 {
    let hash = |mut v: u32| -> f32 {
        v = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        let word = ((v >> ((v >> 28).wrapping_add(4))) ^ v).wrapping_mul(277_803_737);
        let out = (word >> 22) ^ word;
        let hi_u16 = u16::try_from(out >> 16).unwrap_or(0);
        (f32::from(hi_u16) + 0.5) / 65536.0
    };
    let u1 = hash(idx ^ salt).max(1e-6);
    let u2 = hash(idx.wrapping_mul(1_664_525) ^ salt.wrapping_add(0x9E37_79B9));
    (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
}

// SAFETY-OF-CAST: Clamped [0.0, 65535.0] rounded f32 fits in u16.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 fits in u16"
)]
fn quantize_unit_u16(val: f32) -> u16 {
    (val.clamp(0.0, 1.0) * 65535.0).round() as u16
}

#[test]
fn test_2_agx_inset_outset_highlight_hue_stability() {
    let primaries = [
        ("sunset_orange", [0.24_f32, 0.085, 0.015]),
        ("crimson_red", [0.24_f32, 0.035, 0.040]),
        ("cobalt_blue", [0.025_f32, 0.075, 0.24]),
    ];
    for (label, base_lin) in primaries {
        let mid_recipe = FilmRecipe {
            exposure_compensation: 0.0,
            grain_amount: 0.0,
            vignette_amount: 0.0,
            ..FilmRecipe::default().for_raw_input()
        };
        let hi_recipe = FilmRecipe {
            exposure_compensation: 3.5,
            ..mid_recipe.clone()
        };
        let mid_rgb = cpu_grade_rgb_floats(&[base_lin], &mid_recipe, None)[0];
        let hi_rgb = cpu_grade_rgb_floats(&[base_lin], &hi_recipe, None)[0];
        let mid_lab = srgb_to_oklab_ref(mid_rgb);
        let hi_lab = srgb_to_oklab_ref(hi_rgb);
        let drift_deg = hue_angle_diff_deg(mid_lab, hi_lab);
        assert!(
            drift_deg <= MAX_AGX_HIGHLIGHT_HUE_DRIFT_DEG,
            "AgX +3.5 EV highlight hue twisted on {label}: {drift_deg:.2} deg > {MAX_AGX_HIGHLIGHT_HUE_DRIFT_DEG} deg (mid={mid_rgb:?}, hi={hi_rgb:?})"
        );
    }
}

#[test]
fn test_3_oklch_8_band_selective_color_c1_continuity_and_channel_curve_c1() {
    let recipe = FilmRecipe {
        hsl_sat_reds: 0.28,
        hsl_sat_oranges: -0.22,
        hsl_sat_yellows: 0.32,
        hsl_sat_greens: -0.32,
        hsl_sat_cyans: 0.28,
        hsl_sat_blues: -0.28,
        hsl_sat_purples: 0.30,
        hsl_sat_magentas: -0.30,
        hsl_lum_yellows: 0.14,
        hsl_lum_greens: -0.16,
        hsl_lum_cyans: 0.14,
        hsl_lum_blues: -0.16,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default().for_rgb_input()
    };

    let ring_samples: Vec<[f32; 3]> = (0..360_u16)
        .map(|deg| {
            let rad = f32::from(deg).to_radians();
            let lab = [0.64_f32, 0.085 * rad.cos(), 0.085 * rad.sin()];
            gamut_safe_oklab_to_srgb_cpu(lab)
        })
        .collect();

    let graded = cpu_grade_rgb_floats(&ring_samples, &recipe, None);
    let labs: Vec<[f32; 3]> = graded.iter().copied().map(srgb_to_cielab).collect();
    let mut max_step_de = 0.0_f32;
    let mut worst_deg = 0_usize;
    for deg in 0..360_usize {
        let next = (deg + 1) % 360;
        let de = delta_e76(labs[deg], labs[next]);
        if de > max_step_de {
            max_step_de = de;
            worst_deg = deg;
        }
    }
    assert!(
        max_step_de <= MAX_OKLCH_ONE_DEG_DELTA_E,
        "OKLCH 8-band selective color has cliff at {worst_deg} deg: 1-deg dE = {max_step_de:.3} > {MAX_OKLCH_ONE_DEG_DELTA_E}"
    );

    let eps = 1e-3_f32;
    for &(toe, shoulder) in &[
        (-0.6_f32, 0.5_f32),
        (0.6, -0.5),
        (-0.75, -0.75),
        (0.75, 0.75),
    ] {
        let f_mid = evaluate_channel_curve_scalar(0.5, toe, shoulder);
        let f_lo = evaluate_channel_curve_scalar(0.5 - eps, toe, shoulder);
        let f_hi = evaluate_channel_curve_scalar(0.5 + eps, toe, shoulder);
        assert!(
            (f_mid - 0.5).abs() <= 1e-5,
            "channel curve must pass through 0.5 for toe={toe}, shoulder={shoulder}, got {f_mid}"
        );
        let slope_left = (f_mid - f_lo) / eps;
        let slope_right = (f_hi - f_mid) / eps;
        assert!(
            (slope_left - slope_right).abs() <= 0.02,
            "channel curve C^1 kink at 0.5 for toe={toe}, shoulder={shoulder}: left={slope_left:.4}, right={slope_right:.4}"
        );
    }
}

#[test]
fn test_4_color_chrome_subtractive_luminance_and_oklab_split_tone_anchors() {
    let saturated_cobalt = [0.08_f32, 0.28, 0.92];
    let vivid = preset_for_stock(FilmStockId::Vivid400)
        .recipe
        .for_rgb_input();
    let vivid_out =
        cpu_grade_rgb_floats(&[saturated_cobalt], &vivid, Some(FilmStockId::Vivid400))[0];
    let in_luma =
        LUMA_R * saturated_cobalt[0] + LUMA_G * saturated_cobalt[1] + LUMA_B * saturated_cobalt[2];
    let out_luma = LUMA_R * vivid_out[0] + LUMA_G * vivid_out[1] + LUMA_B * vivid_out[2];
    assert!(
        out_luma < in_luma,
        "Vivid400 subtractive CMY dye density must deepen cobalt luma: out={out_luma:.4} >= in={in_luma:.4}"
    );

    let split_recipe = FilmRecipe {
        split_shadow_hue: 210.0,
        split_shadow_saturation: 0.60,
        split_highlight_hue: 38.0,
        split_highlight_saturation: 0.60,
        split_balance: 0.0,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default().for_rgb_input()
    };
    let probes = [
        [0.0_f32, 0.0, 0.0],
        [0.22, 0.22, 0.22],
        [0.76, 0.76, 0.76],
        [1.0, 1.0, 1.0],
    ];
    let graded = cpu_grade_rgb_floats(&probes, &split_recipe, None);

    let black_max = graded[0].into_iter().fold(0.0_f32, f32::max);
    assert!(
        black_max <= 0.002,
        "Split-toning must anchor pure black [0,0,0], got {:?}",
        graded[0]
    );

    let white_min = graded[3].into_iter().fold(1.0_f32, f32::min);
    assert!(
        white_min >= 0.995,
        "Split-toning must anchor pure white [1,1,1] (L -> 1 => tint -> 0), got {:?}",
        graded[3]
    );

    for &idx in &[1_usize, 2_usize] {
        let l_in = srgb_to_oklab_ref(probes[idx])[0];
        let l_out = srgb_to_oklab_ref(graded[idx])[0];
        let c_out = srgb_to_oklab_ref(graded[idx])[1].hypot(srgb_to_oklab_ref(graded[idx])[2]);
        assert!(
            (l_out - l_in).abs() <= 0.006,
            "OKLab split-toning must preserve perceptual lightness L (dL == 0): in={l_in:.4}, out={l_out:.4}"
        );
        assert!(
            c_out >= 0.015,
            "OKLab split-toning must impart visible shadow/highlight tint at probe {idx}, got C={c_out:.4}"
        );
    }
}

#[test]
fn test_5_three_layer_grain_selwyn_density_peak_correlation_and_resolution_invariance() {
    let mut best_l = 0.0_f32;
    let mut best_w = -1.0_f32;
    for i in 0..=1000_u16 {
        let l = f32::from(i) / 1000.0;
        let w = grain_tonal_weight_reference(l);
        if w > best_w {
            best_w = w;
            best_l = l;
        }
    }
    assert!(
        (SELWYN_PEAK_MIN..=SELWYN_PEAK_MAX).contains(&best_l),
        "Selwyn grain density envelope must peak near L ~ 0.38, got peak at L = {best_l:.3}"
    );
    assert!(
        grain_tonal_weight_reference(0.25) > grain_tonal_weight_reference(0.75),
        "Selwyn envelope must be heavier in lower-midtones (0.25) than bright highlights (0.75)"
    );

    let measure_rg_corr = |corr_param: f32| -> f32 {
        const GW: u16 = 96;
        const GH: u16 = 64;
        let px_count = usize::from(GW) * usize::from(GH);
        let flat = vec![110_u8; px_count * 3];
        let rec = FilmRecipe {
            grain_amount: 0.55,
            grain_roughness: 0.40,
            grain_color_correlation: corr_param,
            time: 2.75,
            ..FilmRecipe::default().for_rgb_input()
        };
        let out = cpu_grade_rgb_reference(&flat, u32::from(GW), u32::from(GH), &rec, None);
        let mut red_deltas = Vec::with_capacity(px_count);
        let mut green_deltas = Vec::with_capacity(px_count);
        for px in out.as_chunks::<RGB_CHANNELS>().0 {
            red_deltas.push(f32::from(px[0]) - 110.0);
            green_deltas.push(f32::from(px[1]) - 110.0);
        }
        let sample_n = f32::from(GW * GH);
        let mr = red_deltas.iter().sum::<f32>() / sample_n;
        let mg = green_deltas.iter().sum::<f32>() / sample_n;
        let mut cov = 0.0_f32;
        let mut vr = 0.0_f32;
        let mut vg = 0.0_f32;
        for (&r, &g) in red_deltas.iter().zip(&green_deltas) {
            cov += (r - mr) * (g - mg);
            vr += (r - mr) * (r - mr);
            vg += (g - mg) * (g - mg);
        }
        cov / (vr * vg).sqrt().max(1e-6)
    };
    let corr_color = measure_rg_corr(0.45);
    let corr_mono = measure_rg_corr(1.0);
    assert!(
        (0.05..=0.65).contains(&corr_color),
        "3-layer color dye-cloud grain (rho=0.45) must exhibit partial R/G correlation in [0.05, 0.65], got {corr_color:.3}"
    );
    assert!(
        corr_mono >= 0.995,
        "Monochrome grain (rho=1.0) must be fully correlated >= 0.995, got {corr_mono:.4}"
    );

    let grain_std_at_width = |w: u16| -> f32 {
        let h = 16_u16;
        let count_u16 = w * h;
        let flat = vec![105_u8; usize::from(count_u16) * 3];
        let rec = FilmRecipe {
            grain_amount: 0.45,
            grain_roughness: 0.35,
            grain_color_correlation: 1.0,
            time: 1.125,
            ..FilmRecipe::default().for_rgb_input()
        };
        let out = cpu_grade_rgb_reference(&flat, u32::from(w), u32::from(h), &rec, None);
        let diffs: Vec<f32> = out
            .as_chunks::<RGB_CHANNELS>()
            .0
            .iter()
            .map(|px| (f32::from(px[1]) - 105.0) / 255.0)
            .collect();
        let count_f = f32::from(count_u16);
        let mean = diffs.iter().sum::<f32>() / count_f;
        let var = diffs.iter().map(|d| (d - mean).powi(2)).sum::<f32>() / count_f;
        var.sqrt()
    };
    let std_640 = grain_std_at_width(640);
    let std_1080 = grain_std_at_width(1080);
    let std_1082 = grain_std_at_width(1082);
    let std_2048 = grain_std_at_width(2048);
    assert!(
        (std_1080 - std_1082).abs() / std_1080.max(1e-4) <= 0.08,
        "Grain must have zero 1080px branch discontinuity: std_1080={std_1080:.4}, std_1082={std_1082:.4}"
    );
    assert!(
        (std_640 - std_2048).abs() / std_1080.max(1e-4) <= 0.22,
        "Grain RMS must stay consistent across 640p..2048p: std_640={std_640:.4}, std_1080={std_1080:.4}, std_2048={std_2048:.4}"
    );
}

#[test]
fn test_6_resolution_invariant_halation_and_clarity_across_640p_1080p_2048p() {
    let eval_profile = |w: u16| -> ([f32; 3], f32) {
        let h = 24_u16;
        let w_u32 = u32::from(w);
        let h_u32 = u32::from(h);
        let mut rgb = vec![0_u8; usize::from(w) * usize::from(h) * 3];
        for y in 0..h {
            for x in 0..w {
                let u = (f32::from(x) + 0.5) / f32::from(w);
                let val = if (0.48..=0.52).contains(&u) {
                    250_u8
                } else if u < 0.25 {
                    90_u8
                } else if u < 0.40 {
                    150_u8
                } else {
                    26_u8
                };
                let off = (usize::from(y) * usize::from(w) + usize::from(x)) * 3;
                rgb[off] = val;
                rgb[off + 1] = val;
                rgb[off + 2] = val;
            }
        }
        let rec = FilmRecipe {
            halation_amount: 0.45,
            clarity: 0.55,
            grain_amount: 0.0,
            vignette_amount: 0.0,
            ..FilmRecipe::default().for_rgb_input()
        };
        let graded =
            cpu_grade_rgb_reference(&rgb, w_u32, h_u32, &rec, Some(FilmStockId::Tungsten800T));
        let mid_y = h_u32 / 2;
        // u = 0.52 + 2.2 / 1080.0 = 5638 / 10800
        let probe_x = ((w_u32 * 5638) / 10_800).min(w_u32 - 1);
        let h_off = ((mid_y * w_u32 + probe_x) as usize) * 3;
        let hal_rgb = [
            f32::from(graded[h_off]) / 255.0,
            f32::from(graded[h_off + 1]) / 255.0,
            f32::from(graded[h_off + 2]) / 255.0,
        ];

        // u = 0.25 + 1.0 / 1080.0 = 271 / 1080
        let cl_x = ((w_u32 * 271) / 1080).min(w_u32 - 1);
        let c_off = ((mid_y * w_u32 + cl_x) as usize) * 3;
        let cl_luma = f32::from(graded[c_off]) / 255.0;
        (hal_rgb, cl_luma)
    };

    let (hal_640, cl_640) = eval_profile(640);
    let (hal_1080, cl_1080) = eval_profile(1080);
    let (hal_2048, cl_2048) = eval_profile(2048);

    assert!(
        hal_1080[0] > hal_1080[1] && hal_1080[1] > hal_1080[2] && hal_1080[0] > 0.13,
        "Halation must produce red-dominant R > G > B backing glow, got {hal_1080:?}"
    );
    assert!(
        (hal_640[0] - hal_2048[0]).abs() <= MAX_SPATIAL_SCALE_PROFILE_DIFF
            && (hal_1080[0] - hal_2048[0]).abs() <= MAX_SPATIAL_SCALE_PROFILE_DIFF,
        "Halation glow must be resolution-invariant across 640p/1080p/2048p: 640={hal_640:?}, 1080={hal_1080:?}, 2048={hal_2048:?}"
    );
    assert!(
        (cl_640 - cl_2048).abs() <= MAX_SPATIAL_SCALE_PROFILE_DIFF,
        "Clarity overshoot must be resolution-invariant across 640p/1080p/2048p: 640={cl_640:.4}, 1080={cl_1080:.4}, 2048={cl_2048:.4}"
    );
}

fn synthesize_dng_raw_strip_bytes(w: u32, h: u32, noisy_mosaic: bool) -> Vec<u8> {
    let mut raw_pixels = Vec::with_capacity((w * h * 2) as usize);
    for y in 0..h {
        for x in 0..w {
            let base: f32 = match (y & 1, x & 1) {
                (0, 0) => 18_500.0,
                (0, 1) | (1, 0) => 24_000.0,
                _ => 19_200.0,
            };
            let jitter = if noisy_mosaic {
                pcg_gaussian(y * w + x, 0xD650_C761).clamp(-2.5, 2.5) * 2_600.0
            } else {
                0.0
            };
            let sample = quantize_unit_u16((base + jitter) / 65535.0);
            raw_pixels.extend_from_slice(&sample.to_le_bytes());
        }
    }
    raw_pixels
}

fn build_calibrated_test_dng(
    swap_illuminant_order: bool,
    noisy_mosaic: bool,
    iso_rating: u32,
    noise_profile: Option<(f64, f64)>,
) -> Vec<u8> {
    const W: u32 = 32;
    const H: u32 = 32;
    let entry_count: u16 = if noise_profile.is_some() { 23 } else { 22 };
    let cm_std_a: [i32; 9] = [
        11_200, -3_800, -900, -2_100, 10_900, 1_400, -400, 1_800, 5_600,
    ];
    let cm_d65: [i32; 9] = [
        7_800, -1_900, -600, -3_400, 11_800, 1_700, -900, 2_400, 7_900,
    ];
    let (illum_1, mat_1, illum_2, mat_2) = if swap_illuminant_order {
        (21_u16, cm_d65, 17_u16, cm_std_a)
    } else {
        (17_u16, cm_std_a, 21_u16, cm_d65)
    };

    let payload_base = 8 + 2 + usize::from(entry_count) * 12 + 4;
    let mut payload = Vec::new();
    let push_payload = |payload: &mut Vec<u8>, data: &[u8]| -> u32 {
        while !payload.len().is_multiple_of(4) {
            payload.push(0);
        }
        let off = payload_base + payload.len();
        payload.extend_from_slice(data);
        u32::try_from(off).expect("offset fits u32")
    };
    let push_srational_slice = |payload: &mut Vec<u8>, nums: &[i32], denom: i32| -> u32 {
        let mut bytes = Vec::with_capacity(nums.len() * 8);
        for &n in nums {
            bytes.extend_from_slice(&n.to_le_bytes());
            bytes.extend_from_slice(&denom.to_le_bytes());
        }
        push_payload(payload, &bytes)
    };

    let raw_pixels = synthesize_dng_raw_strip_bytes(W, H, noisy_mosaic);
    let strip_byte_count = u32::try_from(raw_pixels.len()).expect("strip len");
    let strip_offset = push_payload(&mut payload, &raw_pixels);
    let cm1_off = push_srational_slice(&mut payload, &mat_1, 10_000);
    let cm2_off = push_srational_slice(&mut payload, &mat_2, 10_000);

    let mut asn_bytes = Vec::new();
    for &(n, d) in &[(5800_u32, 10_000_u32), (10_000, 10_000), (6200, 10_000)] {
        asn_bytes.extend_from_slice(&n.to_le_bytes());
        asn_bytes.extend_from_slice(&d.to_le_bytes());
    }
    let asn_off = push_payload(&mut payload, &asn_bytes);
    let np_off = noise_profile.map(|(np_a, np_b)| {
        let mut np_bytes = Vec::with_capacity(16);
        np_bytes.extend_from_slice(&np_a.to_le_bytes());
        np_bytes.extend_from_slice(&np_b.to_le_bytes());
        push_payload(&mut payload, &np_bytes)
    });
    let make_off = push_payload(&mut payload, b"FilmicTest\0");
    let model_off = push_payload(&mut payload, b"FilmicCam\0");

    let mut entries = vec![
        (0x00FE_u16, 4_u16, 1_u32, 0_u32),
        (0x0100, 4, 1, W),
        (0x0101, 4, 1, H),
        (0x0102, 3, 1, 16),
        (0x0103, 3, 1, 1),
        (0x0106, 3, 1, 32803),
        (0x010F, 2, 11, make_off),
        (0x0110, 2, 10, model_off),
        (0x0111, 4, 1, strip_offset),
        (0x0115, 3, 1, 1),
        (0x0116, 4, 1, H),
        (0x0117, 4, 1, strip_byte_count),
        (0x828D, 3, 2, 0x0002_0002),
        (0x828E, 1, 4, 0x0201_0100),
        (0x8827, 3, 1, iso_rating),
        (0xC612, 1, 4, 0x0000_0401),
        (0xC61D, 4, 1, 65535),
        (0xC621, 10, 9, cm1_off),
        (0xC622, 10, 9, cm2_off),
        (0xC628, 5, 3, asn_off),
        (0xC65A, 3, 1, u32::from(illum_1)),
        (0xC65B, 3, 1, u32::from(illum_2)),
    ];
    if let Some(off) = np_off {
        entries.push((0xC761, 12, 2, off));
    }
    entries.sort_by_key(|e| e.0);
    assert_eq!(entries.len(), usize::from(entry_count));

    let mut buf = Vec::with_capacity(payload_base + payload.len());
    buf.extend_from_slice(b"II*\0");
    buf.extend_from_slice(&8_u32.to_le_bytes());
    buf.extend_from_slice(&entry_count.to_le_bytes());
    for (tag, ty, count, val) in entries {
        buf.extend_from_slice(&tag.to_le_bytes());
        buf.extend_from_slice(&ty.to_le_bytes());
        buf.extend_from_slice(&count.to_le_bytes());
        buf.extend_from_slice(&val.to_le_bytes());
    }
    buf.extend_from_slice(&0_u32.to_le_bytes());
    buf.extend_from_slice(&payload);
    buf
}

fn build_dual_illuminant_test_dng(swap_illuminant_order: bool) -> Vec<u8> {
    build_calibrated_test_dng(swap_illuminant_order, false, 1600, Some((2.88e-3, 6.4e-4)))
}

fn develop_dng_interior_luma_rms(dng_bytes: Vec<u8>, recipe: &FilmRecipe) -> f32 {
    let developed = develop_dng_bytes(dng_bytes, recipe.clone(), None, 95).expect("develop DNG");
    let rgb = image::load_from_memory(&developed.preview_bmp_bytes)
        .expect("decode developed preview")
        .to_rgb8();
    let (w, h) = rgb.dimensions();
    let mut lumas = Vec::new();
    for y in 4..h.saturating_sub(4) {
        for x in 4..w.saturating_sub(4) {
            let px = rgb.get_pixel(x, y).0;
            let luma =
                (LUMA_R * f32::from(px[0]) + LUMA_G * f32::from(px[1]) + LUMA_B * f32::from(px[2]))
                    / 255.0;
            lumas.push(luma);
        }
    }
    let count = f32::from(u16::try_from(lumas.len()).expect("interior count fits u16")).max(1.0);
    let mean = lumas.iter().sum::<f32>() / count;
    let var = lumas.iter().map(|&y| (y - mean).powi(2)).sum::<f32>() / count;
    var.sqrt()
}

#[test]
fn test_7_dng_calibration_illuminant_order_invariance_and_noise_profile() {
    let dng_std_first = build_dual_illuminant_test_dng(false);
    let dng_d65_first = build_dual_illuminant_test_dng(true);

    let parsed_model = resolve_dng_noise_model(&dng_std_first, 100);
    assert_eq!(parsed_model.iso, 1600);
    assert!((parsed_model.noise_a - 2.88e-3).abs() <= 1e-6);
    assert!((parsed_model.noise_b - 6.4e-4).abs() <= 1e-6);

    let recipe = FilmRecipe {
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default()
    };
    let dev_a = develop_dng_bytes(dng_std_first, recipe.clone(), None, 95)
        .expect("develop StdA-first dual-illuminant DNG");
    let dev_b = develop_dng_bytes(dng_d65_first, recipe, None, 95)
        .expect("develop D65-first dual-illuminant DNG");
    let img_a = image::load_from_memory(&dev_a.preview_bmp_bytes)
        .expect("decode preview A")
        .to_rgb8();
    let img_b = image::load_from_memory(&dev_b.preview_bmp_bytes)
        .expect("decode preview B")
        .to_rgb8();
    let max_diff = img_a
        .as_raw()
        .iter()
        .zip(img_b.as_raw().iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        max_diff <= 1,
        "Swapping CalibrationIlluminant1/2 + ColorMatrix1/2 changed developed colors by {max_diff} LSB (expected <= 1 LSB)"
    );

    let denoise_recipe = FilmRecipe {
        denoise_luma: 0.55,
        denoise_chroma: 0.65,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default()
    };
    let rms_low_np = develop_dng_interior_luma_rms(
        build_calibrated_test_dng(false, true, 400, Some((1.0e-6, 1.0e-8))),
        &denoise_recipe,
    );
    let rms_high_np = develop_dng_interior_luma_rms(
        build_calibrated_test_dng(false, true, 400, Some((4.5e-2, 8.0e-3))),
        &denoise_recipe,
    );
    assert!(
        rms_high_np < rms_low_np * 0.80,
        "High DNG NoiseProfile (0xC761) must produce stronger noise reduction than low NoiseProfile: rms_high_np={rms_high_np:.5} vs rms_low_np={rms_low_np:.5}"
    );

    let dng_iso_100 = build_calibrated_test_dng(false, true, 100, None);
    let dng_iso_6400 = build_calibrated_test_dng(false, true, 6400, None);
    assert_eq!(resolve_dng_noise_model(&dng_iso_100, 400).iso, 100);
    assert_eq!(resolve_dng_noise_model(&dng_iso_6400, 400).iso, 6400);
    let rms_iso_100 = develop_dng_interior_luma_rms(dng_iso_100, &denoise_recipe);
    let rms_iso_6400 = develop_dng_interior_luma_rms(dng_iso_6400, &denoise_recipe);
    assert!(
        rms_iso_6400 < rms_iso_100 * 0.88,
        "Higher DNG ISOSpeedRatings (0x8827) must produce stronger noise reduction when NoiseProfile is absent: rms_iso_6400={rms_iso_6400:.5} vs rms_iso_100={rms_iso_100:.5}"
    );
}
