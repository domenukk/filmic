//! Inclusive skin-tone calibration & regression suite across the official 10-point Monk Skin Tone
//! scale (`MST 1`–`MST 10`), diverse physiological undertones (cool-rosy Fitzpatrick I, flushed
//! cheek, `ColorChecker` light/dark skin, Mediterranean olive, warm bronze), white-balance sign &
//! tint parity (`LegacySrgb` vs CIE `CAT16` `SceneLinearRec2020`), explicit user HSL hue override,
//! and GPU ↔ CPU parity across display-referred `sRGB` and unbounded `SceneLinearRec2020` RAW/Log.

use std::path::Path;

use filmic_engine::{
    color_science::{iec_61966_2_1_eotf, iec_61966_2_1_oetf, linear_srgb_to_rec2020},
    cpu_reference::{
        cpu_grade_rgb_reference, cpu_grade_scene_rec2020_plane_with_noise_reference,
        oklch_science::{oklch_skin_protection_weight_cpu, srgb_to_oklab_cpu},
    },
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::grading::grade_scene_rec2020_plane_into_or_fallback,
    presets::{FilmStockId, preset_for_stock, resolve_active_lut, resolve_active_lut_33},
    recipe::FilmRecipe,
};

const PATCH_SIDE: usize = 24;
const PATCH_BORDER: usize = 4;
const RGB_CHANNELS: usize = 3;
const BYTE_SCALE: f32 = 255.0;
const FULL_TURN_DEG: f32 = 360.0;
const HALF_TURN_DEG: f32 = 180.0;

const MIN_SKIN_MANIFOLD_WEIGHT: f32 = 0.85;
const MAX_NON_SKIN_MANIFOLD_WEIGHT: f32 = 0.01;
const MAX_MID_SKIN_CHROMA_GAIN_SRGB: f32 = 1.30;
const MAX_MID_SKIN_CHROMA_GAIN_RAW: f32 = 1.36;
const MIN_COLOR_SKIN_CHROMA_GAIN: f32 = 0.80;
const MIN_PASTEL_SKIN_CHROMA_GAIN: f32 = 0.72;
const MAX_DAYLIGHT_STOCK_MID_HUE_DRIFT_DEG: f32 = 7.0;
/// Maximum perceptual `OKLab` metric hue-difference chord `2 * sqrt(C_std * C_out) * |sin(Δh/2)|`
/// across all RAW `MST` & undertone patches (prevents orange & pink hue twists while remaining
/// well-conditioned on low-chroma porcelain/ivory highlights).
const MAX_RAW_SKIN_OKLAB_DELTA_H: f32 = 0.014;
const MAX_DEEP_SKIN_HUE_DRIFT_DEG: f32 = 12.0;
const MAX_SHADED_DEEP_SKIN_HUE_DRIFT_DEG: f32 = 12.0;
/// In scene-linear `AgX` RAW output, shaded `MST-09`/`MST-10` sits near `C ≈ 0.009–0.012`
/// where 1 LSB in 8-bit RGB quantization spans ~8–10° of `atan2` angle; pair a `16°` angle
/// ceiling with a tight perceptual `OKLab` hue-chord ceiling (`0.008`) to reject real color casts.
const MAX_RAW_SHADED_DEEP_SKIN_HUE_DRIFT_DEG: f32 = 16.0;
const MAX_RAW_SHADED_DEEP_SKIN_OKLAB_DELTA_H: f32 = 0.008;
const MIN_SHADED_DEEP_SKIN_CHROMA_GAIN: f32 = 0.65;
const MIN_MST9_TO_MST10_LUMA_GAP: f32 = 0.030;
const MIN_MST10_OKLAB_LUMA: f32 = 0.16;
const MAX_WB_TINT_PARITY_HUE_DIFF_DEG: f32 = 4.0;
const MIN_USER_HUE_SHIFT_RESPONSE_DEG: f32 = 8.0;
const MAX_GPU_CPU_SKIN_LSB_DIFF: u8 = 2;

const WARM_TEST_TEMP_K: f32 = 6500.0;
const COOL_TEST_TEMP_K: f32 = 4500.0;
const MAGENTA_TEST_TINT: f32 = 15.0;
const GREEN_TEST_TINT: f32 = -15.0;
const USER_ORANGE_HUE_SHIFT_DEG: f32 = 28.0;

#[derive(Clone, Copy)]
struct SkinPatchSpec {
    code: &'static str,
    srgb: [u8; 3],
}

/// Official 10-point Monk Skin Tone scale (`skintone.google`), 6 physiological undertone anchors,
/// and 3 shaded deep-melanin (`0.65×` linear light) anchors verifying backlit shadow stability.
const INCLUSIVE_SKIN_SWATCHES: [SkinPatchSpec; 19] = [
    SkinPatchSpec {
        code: "MST-01",
        srgb: [0xF6, 0xED, 0xE4],
    },
    SkinPatchSpec {
        code: "MST-02",
        srgb: [0xF3, 0xE7, 0xDB],
    },
    SkinPatchSpec {
        code: "MST-03",
        srgb: [0xF7, 0xEA, 0xD0],
    },
    SkinPatchSpec {
        code: "MST-04",
        srgb: [0xEA, 0xDA, 0xBA],
    },
    SkinPatchSpec {
        code: "MST-05",
        srgb: [0xD7, 0xBD, 0x96],
    },
    SkinPatchSpec {
        code: "MST-06",
        srgb: [0xA0, 0x7E, 0x56],
    },
    SkinPatchSpec {
        code: "MST-07",
        srgb: [0x82, 0x5C, 0x43],
    },
    SkinPatchSpec {
        code: "MST-08",
        srgb: [0x60, 0x41, 0x34],
    },
    SkinPatchSpec {
        code: "MST-09",
        srgb: [0x3A, 0x31, 0x2A],
    },
    SkinPatchSpec {
        code: "MST-10",
        srgb: [0x29, 0x24, 0x20],
    },
    SkinPatchSpec {
        code: "ROSY-I",
        srgb: [0xED, 0xC6, 0xBE],
    },
    SkinPatchSpec {
        code: "CHEEK",
        srgb: [0xDC, 0x9E, 0x8E],
    },
    SkinPatchSpec {
        code: "CC-LSK",
        srgb: [0xC2, 0x96, 0x82],
    },
    SkinPatchSpec {
        code: "OLIVE",
        srgb: [0xC3, 0xA4, 0x7F],
    },
    SkinPatchSpec {
        code: "BRONZE",
        srgb: [0x96, 0x6D, 0x4F],
    },
    SkinPatchSpec {
        code: "CC-DSK",
        srgb: [0x73, 0x52, 0x44],
    },
    SkinPatchSpec {
        code: "SH-08",
        srgb: [0x4E, 0x34, 0x29],
    },
    SkinPatchSpec {
        code: "SH-09",
        srgb: [0x2E, 0x27, 0x21],
    },
    SkinPatchSpec {
        code: "SH-10",
        srgb: [0x20, 0x1C, 0x19],
    },
];

/// Non-skin saturated & neutral reference colors that must remain outside the skin manifold.
const NON_SKIN_EXCLUSION_SWATCHES: [SkinPatchSpec; 8] = [
    SkinPatchSpec {
        code: "BLUE-SKY",
        srgb: [98, 122, 157],
    },
    SkinPatchSpec {
        code: "FOLIAGE",
        srgb: [87, 108, 67],
    },
    SkinPatchSpec {
        code: "ORANGE",
        srgb: [214, 126, 44],
    },
    SkinPatchSpec {
        code: "ORG-YEL",
        srgb: [224, 163, 46],
    },
    SkinPatchSpec {
        code: "YELLOW",
        srgb: [231, 199, 31],
    },
    SkinPatchSpec {
        code: "PURE-RED",
        srgb: [175, 54, 60],
    },
    SkinPatchSpec {
        code: "NEUT-5",
        srgb: [122, 122, 121],
    },
    SkinPatchSpec {
        code: "WHITE-95",
        srgb: [243, 243, 242],
    },
];

const COLOR_STOCKS: [FilmStockId; 9] = [
    FilmStockId::Standard,
    FilmStockId::NostalgicSun,
    FilmStockId::Golden200,
    FilmStockId::StreetNeg,
    FilmStockId::Vivid400,
    FilmStockId::Chrome64,
    FilmStockId::SundayMorning,
    FilmStockId::Tungsten800T,
    FilmStockId::CompactCcd,
];

/// Indices of mid-chroma complexion swatches (`MST-04..MST-08`, `ROSY-I..CC-DSK`) where chroma
/// ratios and hue angles are well-conditioned (excluding near-achromatic `C <= 0.02` extremes).
const MID_CHROMA_SKIN_INDICES: [usize; 11] = [3, 4, 5, 6, 7, 10, 11, 12, 13, 14, 15];

fn oklab_lch(rgb01: [f32; 3]) -> (f32, f32, f32) {
    let lab = srgb_to_oklab_cpu(rgb01);
    let c = lab[1].hypot(lab[2]);
    let mut h = lab[2].atan2(lab[1]).to_degrees();
    if h < 0.0 {
        h += FULL_TURN_DEG;
    }
    (lab[0], c, h)
}

fn signed_hue_delta_deg(h_from: f32, h_to: f32) -> f32 {
    (h_to - h_from + HALF_TURN_DEG).rem_euclid(FULL_TURN_DEG) - HALF_TURN_DEG
}

fn strip_spatial(mut r: FilmRecipe) -> FilmRecipe {
    r.vignette_amount = 0.0;
    r.grain_amount = 0.0;
    r.halation_amount = 0.0;
    r.light_leak_intensity = 0.0;
    r
}

fn build_srgb_and_rec2020_strips() -> (Vec<u8>, Vec<[f32; 3]>, u32, u32) {
    let w = INCLUSIVE_SKIN_SWATCHES.len() * PATCH_SIDE;
    let h = PATCH_SIDE;
    let mut srgb = vec![0_u8; w * h * RGB_CHANNELS];
    let mut rec2020 = vec![[0.0_f32; 3]; w * h];
    for y in 0..h {
        for (pi, spec) in INCLUSIVE_SKIN_SWATCHES.iter().enumerate() {
            let lin_2020 = linear_srgb_to_rec2020(
                spec.srgb
                    .map(|b| iec_61966_2_1_eotf(f32::from(b) / BYTE_SCALE)),
            );
            for dx in 0..PATCH_SIDE {
                let idx = y * w + pi * PATCH_SIDE + dx;
                let off = idx * RGB_CHANNELS;
                srgb[off..off + RGB_CHANNELS].copy_from_slice(&spec.srgb);
                rec2020[idx] = lin_2020;
            }
        }
    }
    (
        srgb,
        rec2020,
        u32::try_from(w).expect("strip width fits u32"),
        u32::try_from(h).expect("strip height fits u32"),
    )
}

fn sample_patch_means(rgb: &[u8], w: usize) -> [[f32; 3]; INCLUSIVE_SKIN_SWATCHES.len()] {
    let mut means = [[0.0_f32; 3]; INCLUSIVE_SKIN_SWATCHES.len()];
    for (pi, slot) in means.iter_mut().enumerate() {
        let mut sum = [0.0_f32; 3];
        let mut count = 0_u16;
        for y in PATCH_BORDER..(PATCH_SIDE - PATCH_BORDER) {
            for dx in PATCH_BORDER..(PATCH_SIDE - PATCH_BORDER) {
                let x = pi * PATCH_SIDE + dx;
                let off = (y * w + x) * RGB_CHANNELS;
                sum[0] += f32::from(rgb[off]) / BYTE_SCALE;
                sum[1] += f32::from(rgb[off + 1]) / BYTE_SCALE;
                sum[2] += f32::from(rgb[off + 2]) / BYTE_SCALE;
                count = count.saturating_add(1);
            }
        }
        let inv = 1.0 / f32::from(count.max(1));
        *slot = sum.map(|v| v * inv);
    }
    means
}

fn build_reference_skin_row(
    img_w: usize,
    cell_w: usize,
    cell_h: usize,
    sphere_cols: usize,
) -> Vec<u8> {
    let mut ref_row = vec![0_u8; img_w * cell_h * RGB_CHANNELS];
    for (ci, spec) in INCLUSIVE_SKIN_SWATCHES.iter().enumerate() {
        let base_lin = spec
            .srgb
            .map(|b| iec_61966_2_1_eotf(f32::from(b) / BYTE_SCALE));
        for y in 0..cell_h {
            for dx in 0..cell_w {
                let off = (y * img_w + ci * cell_w + dx) * RGB_CHANNELS;
                if dx < cell_w - sphere_cols {
                    ref_row[off..off + RGB_CHANNELS].copy_from_slice(&spec.srgb);
                } else {
                    let t = f32::from(u16::try_from(y).unwrap_or(0))
                        / f32::from(u16::try_from(cell_h.saturating_sub(1)).unwrap_or(1));
                    let diffuse = 0.35 + 1.05 * (1.0 - t);
                    let spec_glint = ((1.0 - t) - 0.72).max(0.0) * 0.55;
                    let px = base_lin.map(|c| {
                        let srgb = iec_61966_2_1_oetf((c * diffuse + spec_glint).clamp(0.0, 1.0));
                        #[expect(
                            clippy::cast_possible_truncation,
                            clippy::cast_sign_loss,
                            reason = "clamped [0, 255] rounded byte"
                        )]
                        let b = (srgb * BYTE_SCALE).round().clamp(0.0, BYTE_SCALE) as u8;
                        b
                    });
                    ref_row[off..off + RGB_CHANNELS].copy_from_slice(&px);
                }
            }
        }
    }
    ref_row
}

fn render_contact_sheet(out_path: &Path) {
    const CELL_W: usize = 56;
    const CELL_H: usize = 42;
    const SPHERE_COLS: usize = 16;
    let img_w = INCLUSIVE_SKIN_SWATCHES.len() * CELL_W;
    let img_h = (1 + COLOR_STOCKS.len() * 2) * CELL_H;
    let mut canvas = vec![0_u8; img_w * img_h * RGB_CHANNELS];
    let ref_row = build_reference_skin_row(img_w, CELL_W, CELL_H, SPHERE_COLS);
    canvas[..ref_row.len()].copy_from_slice(&ref_row);
    let ref_rec2020: Vec<[f32; 3]> = ref_row
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .map(|&px| {
            linear_srgb_to_rec2020(px.map(|b| iec_61966_2_1_eotf(f32::from(b) / BYTE_SCALE)))
        })
        .collect();
    let (w_u32, h_u32) = (
        u32::try_from(img_w).expect("w fits u32"),
        u32::try_from(CELL_H).expect("h fits u32"),
    );
    for (si, &stock) in COLOR_STOCKS.iter().enumerate() {
        let mut srgb_r = strip_spatial(preset_for_stock(stock).recipe).for_rgb_input();
        srgb_r.exposure_compensation = 0.0;
        let g_srgb = cpu_grade_rgb_reference(&ref_row, w_u32, h_u32, &srgb_r, Some(stock));
        let r0 = 1 + si * 2;
        canvas[r0 * ref_row.len()..(r0 + 1) * ref_row.len()].copy_from_slice(&g_srgb);

        let raw_r = srgb_r.for_raw_input();
        let lut = resolve_active_lut(Some(stock)).map(|l| l.floats);
        let mut g_raw = vec![0_u8; ref_row.len()];
        let _backend = grade_scene_rec2020_plane_into_or_fallback(
            &ref_rec2020,
            &mut g_raw,
            (w_u32, h_u32),
            &raw_r,
            lut.as_deref().map(Vec::as_slice),
            Some(stock),
            None,
        );
        let r1 = r0 + 1;
        canvas[r1 * ref_row.len()..(r1 + 1) * ref_row.len()].copy_from_slice(&g_raw);
    }
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).expect("create parent dir");
    }
    image::RgbImage::from_raw(
        u32::try_from(img_w).expect("w"),
        u32::try_from(img_h).expect("h"),
        canvas,
    )
    .expect("valid rgb sheet")
    .save(out_path)
    .expect("write skin sheet PNG");
}

#[test]
fn inclusive_skin_manifold_covers_mst_1_to_10_and_excludes_non_skin_colors() {
    for spec in INCLUSIVE_SKIN_SWATCHES {
        let lab = srgb_to_oklab_cpu(spec.srgb.map(|b| f32::from(b) / BYTE_SCALE));
        let w = oklch_skin_protection_weight_cpu(lab);
        assert!(
            w >= MIN_SKIN_MANIFOLD_WEIGHT,
            "{} (#{:02X}{:02X}{:02X}) skin weight {w:.3} < {MIN_SKIN_MANIFOLD_WEIGHT}",
            spec.code,
            spec.srgb[0],
            spec.srgb[1],
            spec.srgb[2]
        );
    }
    for spec in NON_SKIN_EXCLUSION_SWATCHES {
        let lab = srgb_to_oklab_cpu(spec.srgb.map(|b| f32::from(b) / BYTE_SCALE));
        let w = oklch_skin_protection_weight_cpu(lab);
        assert!(
            w <= MAX_NON_SKIN_MANIFOLD_WEIGHT,
            "non-skin {} (#{:02X}{:02X}{:02X}) leaked into skin manifold with weight {w:.3}",
            spec.code,
            spec.srgb[0],
            spec.srgb[1],
            spec.srgb[2]
        );
    }
}

#[test]
fn display_srgb_and_raw_cat16_white_balance_agree_in_sign_and_tint_hue() {
    let (strip_srgb, strip_raw, w, h) = build_srgb_and_rec2020_strips();
    let w_usize = w as usize;
    let cc_lsk_idx = 12;
    let ref_rb = f32::from(INCLUSIVE_SKIN_SWATCHES[cc_lsk_idx].srgb[0])
        / f32::from(INCLUSIVE_SKIN_SWATCHES[cc_lsk_idx].srgb[2]);

    let eval_pair = |temp_k: f32, tint: f32| -> ([f32; 3], [f32; 3]) {
        let mut r = FilmRecipe::default().for_rgb_input();
        r.smart_awb = false;
        r.temperature = temp_k;
        r.tint = tint;
        let out_s = cpu_grade_rgb_reference(&strip_srgb, w, h, &r, Some(FilmStockId::Standard));
        let mut out_r = vec![0_u8; strip_srgb.len()];
        let _b = grade_scene_rec2020_plane_into_or_fallback(
            &strip_raw,
            &mut out_r,
            (w, h),
            &r.for_raw_input(),
            None,
            Some(FilmStockId::Standard),
            None,
        );
        (
            sample_patch_means(&out_s, w_usize)[cc_lsk_idx],
            sample_patch_means(&out_r, w_usize)[cc_lsk_idx],
        )
    };

    let (warm_s, warm_r) = eval_pair(WARM_TEST_TEMP_K, 0.0);
    let (cool_s, cool_r) = eval_pair(COOL_TEST_TEMP_K, 0.0);
    assert!(
        warm_s[0] / warm_s[2] > ref_rb && warm_r[0] / warm_r[2] > ref_rb,
        "6500K must warm skin (increase R/B) in both sRGB ({warm_s:?}) and RAW ({warm_r:?})"
    );
    assert!(
        cool_s[0] / cool_s[2] < ref_rb && cool_r[0] / cool_r[2] < ref_rb,
        "4500K must cool skin (decrease R/B) in both sRGB ({cool_s:?}) and RAW ({cool_r:?})"
    );

    for tint in [MAGENTA_TEST_TINT, GREEN_TEST_TINT] {
        let (ts, tr) = eval_pair(5500.0, tint);
        let (_, _, hs) = oklab_lch(ts);
        let (_, _, hr) = oklab_lch(tr);
        let diff = signed_hue_delta_deg(hs, hr).abs();
        assert!(
            diff <= MAX_WB_TINT_PARITY_HUE_DIFF_DEG,
            "tint={tint:+.1} sRGB hue {hs:.1}° vs RAW CAT16 hue {hr:.1}° differed by {diff:.1}°"
        );
    }
}

fn assert_raw_skin_stock_fidelity(
    stock: FilmStockId,
    r_srgb: &FilmRecipe,
    strip_raw: &[[f32; 3]],
    dims: (u32, u32),
    ref_lch: &[(f32, f32, f32); INCLUSIVE_SKIN_SWATCHES.len()],
    std_raw_lch: &[(f32, f32, f32); INCLUSIVE_SKIN_SWATCHES.len()],
) {
    let mut r_raw = r_srgb.for_raw_input();
    if stock == FilmStockId::Tungsten800T {
        r_raw.awb_shift_kelvin = 0.0;
    }
    let lut = resolve_active_lut(Some(stock)).map(|l| l.floats);
    let mut out_raw = vec![0_u8; strip_raw.len() * RGB_CHANNELS];
    let _b = grade_scene_rec2020_plane_into_or_fallback(
        strip_raw,
        &mut out_raw,
        dims,
        &r_raw,
        lut.as_deref().map(Vec::as_slice),
        Some(stock),
        None,
    );
    let means_raw = sample_patch_means(&out_raw, dims.0 as usize);
    let lch_raw: [(f32, f32, f32); INCLUSIVE_SKIN_SWATCHES.len()] =
        std::array::from_fn(|i| oklab_lch(means_raw[i]));
    for &idx in &MID_CHROMA_SKIN_INDICES {
        let name = INCLUSIVE_SKIN_SWATCHES[idx].code;
        let cg_vs_ref = lch_raw[idx].1 / ref_lch[idx].1.max(1e-4);
        let dh_vs_std = signed_hue_delta_deg(std_raw_lch[idx].2, lch_raw[idx].2);
        let delta_h_ok = 2.0
            * (std_raw_lch[idx].1 * lch_raw[idx].1).max(0.0).sqrt()
            * (0.5 * dh_vs_std).to_radians().sin().abs();
        assert!(
            cg_vs_ref <= MAX_MID_SKIN_CHROMA_GAIN_RAW,
            "{stock:?} RAW {name} orange/pink chroma gain {cg_vs_ref:.2}x > {MAX_MID_SKIN_CHROMA_GAIN_RAW}"
        );
        assert!(
            delta_h_ok <= MAX_RAW_SKIN_OKLAB_DELTA_H,
            "{stock:?} RAW {name} OKLab metric hue chord {delta_h_ok:.4} (dh={dh_vs_std:+.1}°) > {MAX_RAW_SKIN_OKLAB_DELTA_H}"
        );
    }
    for idx in [7_usize, 8, 9] {
        let dh = signed_hue_delta_deg(std_raw_lch[idx].2, lch_raw[idx].2);
        assert!(
            dh.abs() <= MAX_DEEP_SKIN_HUE_DRIFT_DEG,
            "{stock:?} RAW {} deep-skin hue flipped by {dh:+.1}°",
            INCLUSIVE_SKIN_SWATCHES[idx].code
        );
    }
    for idx in [16_usize, 17, 18] {
        let dh = signed_hue_delta_deg(std_raw_lch[idx].2, lch_raw[idx].2);
        let cg = lch_raw[idx].1 / std_raw_lch[idx].1.max(1e-4);
        let delta_h_ok = 2.0
            * (std_raw_lch[idx].1 * lch_raw[idx].1).max(0.0).sqrt()
            * (0.5 * dh).to_radians().sin().abs();
        assert!(
            dh.abs() <= MAX_RAW_SHADED_DEEP_SKIN_HUE_DRIFT_DEG
                && delta_h_ok <= MAX_RAW_SHADED_DEEP_SKIN_OKLAB_DELTA_H
                && cg >= MIN_SHADED_DEEP_SKIN_CHROMA_GAIN,
            "{stock:?} RAW {} shaded deep-skin drifted (dh={dh:+.1}°, dH_ok={delta_h_ok:.4}, C={cg:.2}x vs Standard)",
            INCLUSIVE_SKIN_SWATCHES[idx].code
        );
    }
    assert!(
        lch_raw[8].0 - lch_raw[9].0 >= MIN_MST9_TO_MST10_LUMA_GAP
            && lch_raw[9].0 >= MIN_MST10_OKLAB_LUMA,
        "{stock:?} RAW crushed MST-09/10 shadow separation ({:.3} vs {:.3})",
        lch_raw[8].0,
        lch_raw[9].0
    );
}

fn assert_srgb_skin_stock_fidelity(
    stock: FilmStockId,
    lch_srgb: &[(f32, f32, f32); INCLUSIVE_SKIN_SWATCHES.len()],
    ref_lch: &[(f32, f32, f32); INCLUSIVE_SKIN_SWATCHES.len()],
) {
    let min_c_gain = if stock == FilmStockId::SundayMorning {
        MIN_PASTEL_SKIN_CHROMA_GAIN
    } else {
        MIN_COLOR_SKIN_CHROMA_GAIN
    };
    for &idx in &MID_CHROMA_SKIN_INDICES {
        let name = INCLUSIVE_SKIN_SWATCHES[idx].code;
        let dh = signed_hue_delta_deg(ref_lch[idx].2, lch_srgb[idx].2);
        let cg = lch_srgb[idx].1 / ref_lch[idx].1;
        assert!(
            (min_c_gain..=MAX_MID_SKIN_CHROMA_GAIN_SRGB).contains(&cg),
            "{stock:?} sRGB {name} chroma gain {cg:.2}x outside [{min_c_gain}, {MAX_MID_SKIN_CHROMA_GAIN_SRGB}]"
        );
        if stock != FilmStockId::Tungsten800T {
            assert!(
                dh.abs() <= MAX_DAYLIGHT_STOCK_MID_HUE_DRIFT_DEG,
                "{stock:?} sRGB {name} hue shift {dh:+.1}° exceeds ±{MAX_DAYLIGHT_STOCK_MID_HUE_DRIFT_DEG}°"
            );
        }
    }
    for idx in [7_usize, 8, 9] {
        let dh = signed_hue_delta_deg(ref_lch[idx].2, lch_srgb[idx].2);
        assert!(
            dh.abs() <= MAX_DEEP_SKIN_HUE_DRIFT_DEG,
            "{stock:?} sRGB {} deep-skin hue flipped by {dh:+.1}°",
            INCLUSIVE_SKIN_SWATCHES[idx].code
        );
    }
    for idx in [16_usize, 17, 18] {
        let dh = signed_hue_delta_deg(ref_lch[idx].2, lch_srgb[idx].2);
        let cg = lch_srgb[idx].1 / ref_lch[idx].1.max(1e-4);
        assert!(
            dh.abs() <= MAX_SHADED_DEEP_SKIN_HUE_DRIFT_DEG
                && cg >= MIN_SHADED_DEEP_SKIN_CHROMA_GAIN,
            "{stock:?} sRGB {} shaded deep-skin drifted (dh={dh:+.1}°, C={cg:.2}x)",
            INCLUSIVE_SKIN_SWATCHES[idx].code
        );
    }
    for pair in [3_usize, 4, 5, 6, 7, 8, 9].windows(2) {
        assert!(
            lch_srgb[pair[0]].0 > lch_srgb[pair[1]].0,
            "{stock:?} sRGB broke MST lightness ordering between {} and {}",
            INCLUSIVE_SKIN_SWATCHES[pair[0]].code,
            INCLUSIVE_SKIN_SWATCHES[pair[1]].code
        );
    }
    assert!(
        lch_srgb[8].0 - lch_srgb[9].0 >= MIN_MST9_TO_MST10_LUMA_GAP
            && lch_srgb[9].0 >= MIN_MST10_OKLAB_LUMA,
        "{stock:?} sRGB crushed MST-09/10 shadow separation ({:.3} vs {:.3})",
        lch_srgb[8].0,
        lch_srgb[9].0
    );
}

#[test]
fn all_color_stocks_prevent_orange_and_pink_skin_across_mst_1_to_10_srgb_and_raw() {
    let (strip_srgb, strip_raw, w, h) = build_srgb_and_rec2020_strips();
    let w_usize = w as usize;
    let ref_lch: [(f32, f32, f32); INCLUSIVE_SKIN_SWATCHES.len()] = std::array::from_fn(|i| {
        oklab_lch(
            INCLUSIVE_SKIN_SWATCHES[i]
                .srgb
                .map(|b| f32::from(b) / BYTE_SCALE),
        )
    });

    let std_raw_r = strip_spatial(preset_for_stock(FilmStockId::Standard).recipe).for_raw_input();
    let mut std_raw_buf = vec![0_u8; strip_srgb.len()];
    let _std_b = grade_scene_rec2020_plane_into_or_fallback(
        &strip_raw,
        &mut std_raw_buf,
        (w, h),
        &std_raw_r,
        None,
        Some(FilmStockId::Standard),
        None,
    );
    let std_raw_lch: [(f32, f32, f32); INCLUSIVE_SKIN_SWATCHES.len()] = {
        let means = sample_patch_means(&std_raw_buf, w_usize);
        std::array::from_fn(|i| oklab_lch(means[i]))
    };

    for &stock in &COLOR_STOCKS {
        let mut r_srgb = strip_spatial(preset_for_stock(stock).recipe).for_rgb_input();
        r_srgb.exposure_compensation = 0.0;
        if stock == FilmStockId::Tungsten800T {
            r_srgb.awb_shift_kelvin = 0.0;
        }
        let out_srgb = cpu_grade_rgb_reference(&strip_srgb, w, h, &r_srgb, Some(stock));
        let means_srgb = sample_patch_means(&out_srgb, w_usize);
        let lch_srgb: [(f32, f32, f32); INCLUSIVE_SKIN_SWATCHES.len()] =
            std::array::from_fn(|i| oklab_lch(means_srgb[i]));
        assert_srgb_skin_stock_fidelity(stock, &lch_srgb, &ref_lch);
        assert_raw_skin_stock_fidelity(stock, &r_srgb, &strip_raw, (w, h), &ref_lch, &std_raw_lch);
    }

    let mut user_hue_r = strip_spatial(FilmRecipe::default()).for_rgb_input();
    user_hue_r.hsl_hue_orange = USER_ORANGE_HUE_SHIFT_DEG;
    let user_out =
        cpu_grade_rgb_reference(&strip_srgb, w, h, &user_hue_r, Some(FilmStockId::Standard));
    let (_, _, shifted_hue) = oklab_lch(sample_patch_means(&user_out, w_usize)[12]);
    let hue_delta = signed_hue_delta_deg(ref_lch[12].2, shifted_hue);
    assert!(
        hue_delta >= MIN_USER_HUE_SHIFT_RESPONSE_DEG,
        "explicit user hsl_hue_oranges={USER_ORANGE_HUE_SHIFT_DEG}° must rotate skin (got {hue_delta:+.1}°)"
    );

    if let Ok(sheet) = std::env::var("FILMIC_SKIN_SHEET_OUT")
        && !sheet.is_empty()
    {
        render_contact_sheet(Path::new(&sheet));
    }
}

#[test]
fn inclusive_skin_tones_gpu_and_cpu_reference_agree_within_2_lsb() {
    let Ok(vk) = gpu_compute::vulkan::Context::new() else {
        return;
    };
    let Ok(pipeline) = FilmicComputePipeline::new(std::sync::Arc::new(vk)) else {
        return;
    };
    let (strip_srgb, strip_raw, w, h) = build_srgb_and_rec2020_strips();
    for &stock in &COLOR_STOCKS {
        let mut r_srgb = strip_spatial(preset_for_stock(stock).recipe).for_rgb_input();
        r_srgb.exposure_compensation = 0.0;
        if stock == FilmStockId::Tungsten800T {
            // Evaluate 3200K tungsten stock under matched tungsten-to-daylight scene balance.
            r_srgb.awb_shift_kelvin = 0.0;
        }
        let lut33 = resolve_active_lut_33(Some(stock));
        let gpu_srgb = pipeline
            .process_rgb(
                &strip_srgb,
                w,
                h,
                &r_srgb,
                lut33.as_deref().map(Vec::as_slice),
            )
            .expect("GPU sRGB skin strip grade");
        let cpu_srgb = cpu_grade_rgb_reference(&strip_srgb, w, h, &r_srgb, Some(stock));
        let max_srgb_diff = gpu_srgb
            .iter()
            .zip(cpu_srgb.iter())
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        assert!(
            max_srgb_diff <= MAX_GPU_CPU_SKIN_LSB_DIFF,
            "{stock:?} sRGB GPU vs CPU skin parity drifted by {max_srgb_diff} LSB"
        );

        let r_raw = r_srgb.for_raw_input();
        let lut_raw = resolve_active_lut(Some(stock)).map(|l| l.floats);
        let gpu_raw = pipeline
            .process_scene_rec2020_plane_with_noise(
                &strip_raw,
                w,
                h,
                &r_raw,
                lut_raw.as_deref().map(Vec::as_slice),
                None,
            )
            .expect("GPU RAW Rec.2020 skin strip grade");
        let cpu_raw = cpu_grade_scene_rec2020_plane_with_noise_reference(
            &strip_raw,
            w,
            h,
            &r_raw,
            Some(stock),
            None,
        );
        let max_raw_diff = gpu_raw
            .iter()
            .zip(cpu_raw.iter())
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        assert!(
            max_raw_diff <= MAX_GPU_CPU_SKIN_LSB_DIFF,
            "{stock:?} RAW Rec.2020 GPU vs CPU skin parity drifted by {max_raw_diff} LSB"
        );
    }
}
