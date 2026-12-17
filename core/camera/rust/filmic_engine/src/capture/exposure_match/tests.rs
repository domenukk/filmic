use super::*;
use crate::{
    capture::{
        finishing::{AspectFrame, FramingSpec, OutputResolution},
        transform::TiffOrientation,
    },
    pipeline::cfa::BayerCfa,
};

/// Stored size of the synthetic negatives (small so the tests stay fast and low-memory).
const SENSOR: PixelSize = PixelSize {
    width: 96,
    height: 64,
};
/// A dim, underexposed neutral scene (16-bit), like a highlight-protected RAW.
const DIM_LEVEL: u16 = 6_000;
/// Exposure the synthetic viewfinder rendered above the negative.
const VIEWFINDER_EXTRA_EV: f32 = 1.0;
/// Accepted solve error (EV) against the known viewfinder offset.
const SOLVE_TOLERANCE_EV: f32 = 0.2;

fn neutral_mosaic(level: u16) -> RawMosaic {
    let pixel_count = (SENSOR.width * SENSOR.height) as usize;
    RawMosaic {
        size: SENSOR,
        cfa: BayerCfa::Rggb,
        samples: vec![level; pixel_count],
        dng_noise: None,
        scene_linear: None,
    }
}

fn finishing(reference: Option<PreviewExposureMatch>) -> CaptureFinishing {
    CaptureFinishing {
        framing: FramingSpec {
            crop_factor: 1.0,
            aspect: AspectFrame::Native,
        },
        orientation: TiffOrientation::TopLeft,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: reference,
    }
}

/// Mean luma (IRE) of `mosaic` developed with `recipe` at `ev` through the production path.
fn developed_luma(mosaic: &RawMosaic, recipe: &FilmRecipe, ev: f32) -> f32 {
    let plan = plan_finishing(mosaic.size, finishing(None)).expect("plan");
    let mut probe = recipe.clone();
    probe.exposure_compensation = ev;
    let developed =
        develop_mosaic(mosaic, &probe, None, OutputGeometry::Finished(plan)).expect("develop");
    compute_frame_scopes(
        &developed.graded.pixels,
        developed.graded.width,
        developed.graded.height,
        AwbAlgorithm::WeightedGrayWorld,
    )
    .expect("scopes")
    .mean_luma_ire
}

fn reference(target_mean_luma_ire: f32) -> PreviewExposureMatch {
    PreviewExposureMatch {
        target_mean_luma_ire,
        preview_recipe_offset_ev: 0.0,
        target_luma_std_ire: None,
    }
}

#[test]
fn solve_recovers_the_viewfinder_exposure_offset() {
    let mosaic = neutral_mosaic(DIM_LEVEL);
    let recipe = FilmRecipe::default();
    let target = developed_luma(&mosaic, &recipe, VIEWFINDER_EXTRA_EV);
    let ev =
        solve_preview_exposure_match(&mosaic, &recipe, None, finishing(None), reference(target))
            .expect("solve");
    assert!(
        (ev - VIEWFINDER_EXTRA_EV).abs() <= SOLVE_TOLERANCE_EV,
        "solved {ev} EV, expected ~{VIEWFINDER_EXTRA_EV} EV (target {target} IRE)"
    );
}

#[test]
fn solve_darkens_when_the_negative_is_brighter_than_the_viewfinder() {
    let mosaic = neutral_mosaic(DIM_LEVEL);
    let recipe = FilmRecipe::default();
    let target = developed_luma(&mosaic, &recipe, -VIEWFINDER_EXTRA_EV);
    let ev =
        solve_preview_exposure_match(&mosaic, &recipe, None, finishing(None), reference(target))
            .expect("solve");
    assert!(
        (ev + VIEWFINDER_EXTRA_EV).abs() <= SOLVE_TOLERANCE_EV,
        "solved {ev} EV, expected ~{} EV",
        -VIEWFINDER_EXTRA_EV
    );
}

#[test]
fn preview_recipe_offset_is_preserved_by_the_match() {
    // The viewfinder rendered +1 EV above the development recipe (e.g. a roll pull); a
    // viewfinder that already matches that render needs no extra offset.
    let mosaic = neutral_mosaic(DIM_LEVEL);
    let recipe = FilmRecipe::default();
    let target = developed_luma(&mosaic, &recipe, VIEWFINDER_EXTRA_EV);
    let ev = solve_preview_exposure_match(
        &mosaic,
        &recipe,
        None,
        finishing(None),
        PreviewExposureMatch {
            target_mean_luma_ire: target,
            preview_recipe_offset_ev: VIEWFINDER_EXTRA_EV,
            target_luma_std_ire: None,
        },
    )
    .expect("solve");
    assert!(
        ev.abs() <= SOLVE_TOLERANCE_EV,
        "expected no extra offset, got {ev} EV"
    );
}

#[test]
fn matching_or_unusable_references_leave_exposure_untouched() {
    let mosaic = neutral_mosaic(DIM_LEVEL);
    let recipe = FilmRecipe::default();
    let already_matching = developed_luma(&mosaic, &recipe, 0.0);
    for target in [
        already_matching,
        0.0,
        MIN_TARGET_LUMA_IRE,
        MAX_TARGET_LUMA_IRE,
        f32::NAN,
        f32::INFINITY,
    ] {
        let ev = solve_preview_exposure_match(
            &mosaic,
            &recipe,
            None,
            finishing(None),
            reference(target),
        )
        .expect("solve");
        assert!(
            ev.abs() < f32::EPSILON,
            "target {target} IRE must not shift exposure, got {ev}"
        );
    }
}

#[test]
fn decimated_proxy_keeps_the_bayer_phase_and_bounds_the_long_edge() {
    let width = 1_000_u32;
    let height = 600_u32;
    // Encode the CFA site in the sample so a phase slip is detectable: R=1, G=2, B=3 (RGGB).
    let samples = (0..height)
        .flat_map(|y| {
            (0..width).map(move |x| match (y % 2, x % 2) {
                (0, 0) => 1,
                (1, 1) => 3,
                _ => 2,
            })
        })
        .collect();
    let mosaic = RawMosaic {
        size: PixelSize { width, height },
        cfa: BayerCfa::Rggb,
        samples,
        dng_noise: None,
        scene_linear: None,
    };
    let proxy = decimated_proxy(&mosaic, PROXY_LONG_EDGE_PX).expect("proxy");
    assert!(proxy.size.width as usize <= PROXY_LONG_EDGE_PX);
    assert!(proxy.size.height as usize <= PROXY_LONG_EDGE_PX);
    assert_eq!(proxy.size.width % 2, 0);
    assert_eq!(proxy.size.height % 2, 0);
    assert_eq!(proxy.cfa, BayerCfa::Rggb);
    let w = proxy.size.width as usize;
    for (idx, &sample) in proxy.samples.iter().enumerate() {
        let (y, x) = (idx / w, idx % w);
        let expected = match (y % 2, x % 2) {
            (0, 0) => 1,
            (1, 1) => 3,
            _ => 2,
        };
        assert_eq!(sample, expected, "phase slip at ({x}, {y})");
    }
}

#[test]
fn decimated_proxy_rejects_sub_cell_or_truncated_mosaics() {
    let tiny = RawMosaic {
        size: PixelSize {
            width: 1,
            height: 1,
        },
        cfa: BayerCfa::Rggb,
        samples: vec![0],
        dng_noise: None,
        scene_linear: None,
    };
    assert!(decimated_proxy(&tiny, PROXY_LONG_EDGE_PX).is_none());
    let truncated = RawMosaic {
        size: SENSOR,
        cfa: BayerCfa::Rggb,
        samples: vec![0; 4],
        dng_noise: None,
        scene_linear: None,
    };
    assert!(decimated_proxy(&truncated, PROXY_LONG_EDGE_PX).is_none());
}

fn build_warm_wood_and_doormat_mosaic() -> RawMosaic {
    // Top half: properly exposed warm wood door (~48 IRE in display-referred calibrated 16-bit mosaic).
    // Bottom half: black/charcoal doormat (~5.5 IRE).
    const WOOD_R: u16 = 44_000;
    const WOOD_G: u16 = 28_500;
    const WOOD_B: u16 = 16_000;
    const DOORMAT_LEVEL: u16 = 3_600;

    let width = SENSOR.width as usize;
    let height = SENSOR.height as usize;
    let mut samples = vec![0_u16; width * height];
    for y in 0..height {
        let is_wood = y < height / 2;
        for x in 0..width {
            let value = if is_wood {
                match (y % 2, x % 2) {
                    (0, 0) => WOOD_R,
                    (1, 1) => WOOD_B,
                    _ => WOOD_G,
                }
            } else {
                DOORMAT_LEVEL
            };
            samples[y * width + x] = value;
        }
    }
    RawMosaic {
        size: SENSOR,
        cfa: BayerCfa::Rggb,
        samples,
        dng_noise: None,
        scene_linear: None,
    }
}

fn region_mean_rgb(
    pixels: &[u8],
    width: usize,
    y_start: usize,
    y_end: usize,
    margin: usize,
) -> [f32; 3] {
    const RGB_CHANNELS: usize = 3;
    let mut sum = [0.0_f32; 3];
    let mut count = 0_u32;
    for y in y_start..y_end {
        for x in margin..(width - margin) {
            let off = (y * width + x) * RGB_CHANNELS;
            sum[0] += f32::from(pixels[off]);
            sum[1] += f32::from(pixels[off + 1]);
            sum[2] += f32::from(pixels[off + 2]);
            count = count.saturating_add(1);
        }
    }
    let denom = f32::from(u16::try_from(count).unwrap_or(1));
    sum.map(|v| v / denom)
}

#[test]
fn low_key_warm_wood_and_dark_doormat_guards_against_positive_ev_overbrightening() {
    const ISP_LIFTED_PREVIEW_MEAN_IRE: f32 = 52.0;
    const MAX_GUARDED_EV_BOOST: f32 = 0.40;
    const MAX_DOORMAT_DEVELOPED_LUMA_CODE: f32 = 28.0;
    const MIN_WOOD_RED_BLUE_RATIO: f32 = 1.45;
    const PATCH_MARGIN: usize = 6;

    let mosaic = build_warm_wood_and_doormat_mosaic();
    let recipe = crate::presets::preset_for_stock(FilmStockId::Golden200)
        .recipe
        .for_raw_input();
    let solved_ev = solve_preview_exposure_match(
        &mosaic,
        &recipe,
        Some(FilmStockId::Golden200),
        finishing(None),
        reference(ISP_LIFTED_PREVIEW_MEAN_IRE),
    )
    .expect("solve low-key scene");

    assert!(
        solved_ev <= MAX_GUARDED_EV_BOOST,
        "low-key warm-wood + dark-doormat scene over-brightened by +{solved_ev:.2} EV (> {MAX_GUARDED_EV_BOOST} EV)"
    );

    let plan = plan_finishing(mosaic.size, finishing(None)).expect("plan");
    let mut final_recipe = recipe;
    final_recipe.exposure_compensation += solved_ev;
    final_recipe.grain_amount = 0.0;
    final_recipe.vignette_amount = 0.0;
    let developed = develop_mosaic(
        &mosaic,
        &final_recipe,
        Some(FilmStockId::Golden200),
        OutputGeometry::Finished(plan),
    )
    .expect("develop");

    let graded = &developed.graded;
    let gw = graded.width as usize;
    let gh = graded.height as usize;
    let wood_mean = region_mean_rgb(
        &graded.pixels,
        gw,
        PATCH_MARGIN,
        gh / 2 - PATCH_MARGIN,
        PATCH_MARGIN,
    );
    let doormat_mean = region_mean_rgb(
        &graded.pixels,
        gw,
        gh / 2 + PATCH_MARGIN,
        gh - PATCH_MARGIN,
        PATCH_MARGIN,
    );
    let doormat_luma =
        0.2126 * doormat_mean[0] + 0.7152 * doormat_mean[1] + 0.0722 * doormat_mean[2];
    assert!(
        doormat_luma <= MAX_DOORMAT_DEVELOPED_LUMA_CODE,
        "dark doormat lifted to milky grey ({doormat_luma:.1}/255, solved_ev={solved_ev:.2})"
    );
    assert!(
        wood_mean[0] > wood_mean[1] && wood_mean[1] > wood_mean[2],
        "warm wood must stay warm (R > G > B), got {wood_mean:?}"
    );
    let wood_warmth_ratio = wood_mean[0] / wood_mean[2].max(1.0);
    assert!(
        wood_warmth_ratio >= MIN_WOOD_RED_BLUE_RATIO,
        "warm wood washed into beige (R/B = {wood_warmth_ratio:.2} < {MIN_WOOD_RED_BLUE_RATIO}, rgb={wood_mean:?})"
    );
}

#[test]
fn box_averaged_proxy_eliminates_high_frequency_checkerboard_and_specular_aliasing_bias() {
    // 1024x512 mosaic (> PROXY_LONG_EDGE_PX = 512, 2x2 superpixel block per output cell):
    // Construct two phase-inverted superpixel checkerboards with identical true area mean:
    // Pattern A has bright glints at even superpixels `(cell_row % 2 == 0 && cell_col % 2 == 0)`
    // (which nearest-neighbor stride=2 point-sampling previously sampled 100% of the time!),
    // while Pattern B shifts the glints to odd superpixels `(cell_row % 2 == 1 && cell_col % 2 == 1)`
    // (which nearest-neighbor stride=2 missed 100% of the time!).
    const HI_W: u32 = 1_024;
    const HI_H: u32 = 512;
    const BASE_SAMPLE: u16 = 4_800;
    const GLINT_SAMPLE: u16 = 28_800;
    const EXPECTED_BLOCK_AVG: u16 = (BASE_SAMPLE * 3 + GLINT_SAMPLE) / 4; // 10_800

    let build_glint_mosaic = |glint_phase: usize| -> RawMosaic {
        let w = HI_W as usize;
        let h = HI_H as usize;
        let mut samples = vec![BASE_SAMPLE; w * h];
        for cy in 0..(h / 2) {
            for cx in 0..(w / 2) {
                if (cy % 2 == glint_phase) && (cx % 2 == glint_phase) {
                    let r0 = (cy * 2) * w + cx * 2;
                    let r1 = r0 + w;
                    samples[r0] = GLINT_SAMPLE;
                    samples[r0 + 1] = GLINT_SAMPLE;
                    samples[r1] = GLINT_SAMPLE;
                    samples[r1 + 1] = GLINT_SAMPLE;
                }
            }
        }
        RawMosaic {
            size: PixelSize {
                width: HI_W,
                height: HI_H,
            },
            cfa: BayerCfa::Rggb,
            samples,
            dng_noise: None,
            scene_linear: None,
        }
    };

    let mosaic_even = build_glint_mosaic(0);
    let mosaic_odd = build_glint_mosaic(1);
    let uniform_mean_mosaic = RawMosaic {
        size: PixelSize {
            width: HI_W,
            height: HI_H,
        },
        cfa: BayerCfa::Rggb,
        samples: vec![EXPECTED_BLOCK_AVG; (HI_W * HI_H) as usize],
        dng_noise: None,
        scene_linear: None,
    };

    let proxy_even = decimated_proxy(&mosaic_even, PROXY_LONG_EDGE_PX).expect("even proxy");
    let proxy_odd = decimated_proxy(&mosaic_odd, PROXY_LONG_EDGE_PX).expect("odd proxy");
    assert_eq!(proxy_even.samples, proxy_odd.samples);
    assert!(
        proxy_even
            .samples
            .iter()
            .all(|&s| s.abs_diff(EXPECTED_BLOCK_AVG) <= 1),
        "box-averaged proxy must equal exact superpixel area average {EXPECTED_BLOCK_AVG}"
    );

    let recipe = FilmRecipe::default();
    let target_ire = developed_luma(&uniform_mean_mosaic, &recipe, VIEWFINDER_EXTRA_EV);
    let ev_even = solve_preview_exposure_match(
        &mosaic_even,
        &recipe,
        None,
        finishing(None),
        reference(target_ire),
    )
    .expect("solve even phase");
    let ev_odd = solve_preview_exposure_match(
        &mosaic_odd,
        &recipe,
        None,
        finishing(None),
        reference(target_ire),
    )
    .expect("solve odd phase");
    assert!(
        (ev_even - ev_odd).abs() <= 1e-4,
        "even-phase ({ev_even}) and odd-phase ({ev_odd}) high-frequency patterns must solve identically"
    );
    assert!(
        (ev_even - VIEWFINDER_EXTRA_EV).abs() <= SOLVE_TOLERANCE_EV,
        "box-averaged exposure solve ({ev_even} EV) must recover +{VIEWFINDER_EXTRA_EV} EV without moire bias"
    );
}

/// The proxy must carry the negative's normalized post-demosaic lens opcodes
/// (`FixVignetteRadial`), or it develops darker than the full frame and the solve over-brightens
/// every capture (iPhone DNGs carry radial vignette correction in `OpcodeList3`).
#[test]
fn decimated_proxy_keeps_post_demosaic_lens_opcodes() {
    use crate::pipeline::{
        dng_opcode::{
            DngCalibrationInput, DngFixVignetteRadialOpcode, solve_dng_color_calibration,
        },
        negative::{SceneLinearRawPayload, register_post_demosaic_lens_opcodes},
    };
    const PROXY_LONG_EDGE: usize = 32;
    const LINEAR_LEVEL: f32 = 0.25;
    const VIGNETTE_K0: f64 = 0.4;
    const CENTER: f64 = 0.5;

    let mut mosaic = neutral_mosaic(DIM_LEVEL);
    let source = std::sync::Arc::new(SceneLinearRawPayload {
        cfa_f32: vec![LINEAR_LEVEL; mosaic.samples.len()],
        calibration: solve_dng_color_calibration(&DngCalibrationInput::default()),
        opcode_list_3: Vec::new(),
    });
    register_post_demosaic_lens_opcodes(
        &source,
        &[DngFixVignetteRadialOpcode {
            coeffs: [VIGNETTE_K0, 0.0, 0.0, 0.0, 0.0],
            optical_center: (CENTER, CENTER),
        }],
        &[],
    );
    mosaic.scene_linear = Some(std::sync::Arc::clone(&source));

    let proxy = decimated_proxy(&mosaic, PROXY_LONG_EDGE).expect("scene-linear proxy");
    let proxy_sl = proxy
        .scene_linear
        .expect("proxy keeps the scene-linear payload");
    assert!(!std::sync::Arc::ptr_eq(&proxy_sl, &source));
    assert!(
        SceneLinearRawPayload::has_post_demosaic_opcodes_arc(&proxy_sl),
        "proxy must inherit FixVignetteRadial so its mean luma matches the full development"
    );
}

fn horizontal_ramp_mosaic(low: u16, high: u16) -> RawMosaic {
    let w = SENSOR.width as usize;
    let h = SENSOR.height as usize;
    let mut samples = vec![low; w * h];
    let step_cells = (w / 2).max(1);
    for r in 0..h {
        for c in 0..w {
            let cell = c / 2;
            let t = f64::from(u32::try_from(cell).unwrap_or(0))
                / f64::from(u32::try_from(step_cells.saturating_sub(1).max(1)).unwrap_or(1));
            let lo_f = f64::from(low);
            let hi_f = f64::from(high);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "interpolated sensor codes stay inside [low, high] within u16"
            )]
            let code = (lo_f + (hi_f - lo_f) * t).round().clamp(0.0, 65_535.0) as u16;
            samples[r * w + c] = code;
        }
    }
    RawMosaic {
        size: SENSOR,
        cfa: BayerCfa::Rggb,
        samples,
        dng_noise: None,
        scene_linear: None,
    }
}

fn developed_mean_and_std(mosaic: &RawMosaic, recipe: &FilmRecipe) -> (f32, f32) {
    let plan = plan_finishing(mosaic.size, finishing(None)).expect("plan");
    let developed =
        develop_mosaic(mosaic, recipe, None, OutputGeometry::Finished(plan)).expect("develop");
    let scopes = compute_frame_scopes(
        &developed.graded.pixels,
        developed.graded.width,
        developed.graded.height,
        AwbAlgorithm::WeightedGrayWorld,
    )
    .expect("scopes");
    let std_ire =
        histogram_luma_std_ire(&scopes.luma_histogram).expect("non-empty frame histogram");
    (scopes.mean_luma_ire, std_ire)
}

#[test]
fn histogram_luma_std_ire_handles_empty_uniform_and_bimodal_inputs() {
    assert_eq!(histogram_luma_std_ire(&[]), None);
    let zeros = vec![0_u32; U8_MODULUS];
    assert_eq!(histogram_luma_std_ire(&zeros), None);

    let mut uniform = vec![0_u32; U8_MODULUS];
    uniform[128] = 500;
    let flat_std = histogram_luma_std_ire(&uniform).expect("uniform std");
    assert!(flat_std.abs() <= 1e-4, "expected 0 std, got {flat_std}");

    let mut bimodal = vec![0_u32; U8_MODULUS];
    bimodal[0] = 100;
    bimodal[255] = 100;
    let bimodal_std = histogram_luma_std_ire(&bimodal).expect("bimodal std");
    assert!(
        (bimodal_std - 50.0).abs() <= 1e-3,
        "half 0 / half 100 IRE should have std = 50.0, got {bimodal_std}"
    );
}

#[test]
fn tone_match_recovers_higher_and_lower_viewfinder_contrast_spread() {
    // Wait: balanced mid-key ramp centered near 50 IRE (`AgX` pivot `0.18` * 65535 ≈ 11_800,
    // actually spanning 12_000..46_000 so low-end stays well above deep-shadow clip guard).
    const RAMP_LOW: u16 = 12_000;
    const RAMP_HIGH: u16 = 46_000;
    const EXTRA_CONTRAST: f32 = 0.24;
    const LOWER_CONTRAST: f32 = -0.14;
    const CONTRAST_TOLERANCE: f32 = 0.06;
    const BASE_CONTRAST: f32 = 0.95;

    let mosaic = horizontal_ramp_mosaic(RAMP_LOW, RAMP_HIGH);
    let base_recipe = FilmRecipe {
        contrast: BASE_CONTRAST,
        ..FilmRecipe::default()
    };

    let punchy_recipe = FilmRecipe {
        contrast: BASE_CONTRAST + EXTRA_CONTRAST,
        ..base_recipe.clone()
    };
    let (base_mean, base_std) = developed_mean_and_std(&mosaic, &base_recipe);
    let (punchy_mean, punchy_std) = developed_mean_and_std(&mosaic, &punchy_recipe);
    let up = solve_preview_tone_match(
        &mosaic,
        &base_recipe,
        None,
        finishing(None),
        PreviewExposureMatch {
            target_mean_luma_ire: punchy_mean,
            preview_recipe_offset_ev: 0.0,
            target_luma_std_ire: Some(punchy_std),
        },
    )
    .expect("solve positive contrast");
    assert!(
        (up.contrast_delta - EXTRA_CONTRAST).abs() <= CONTRAST_TOLERANCE,
        "expected contrast_delta ~+{EXTRA_CONTRAST:.2}, got {:+.3} ev={:+.3} (base={base_mean:.2}/{base_std:.2}, target={punchy_mean:.2}/{punchy_std:.2})",
        up.contrast_delta,
        up.exposure_ev
    );

    let soft_recipe = FilmRecipe {
        contrast: BASE_CONTRAST + LOWER_CONTRAST,
        ..base_recipe.clone()
    };
    let (soft_mean, soft_std) = developed_mean_and_std(&mosaic, &soft_recipe);
    let down = solve_preview_tone_match(
        &mosaic,
        &base_recipe,
        None,
        finishing(None),
        PreviewExposureMatch {
            target_mean_luma_ire: soft_mean,
            preview_recipe_offset_ev: 0.0,
            target_luma_std_ire: Some(soft_std),
        },
    )
    .expect("solve negative contrast");
    assert!(
        (down.contrast_delta - LOWER_CONTRAST).abs() <= CONTRAST_TOLERANCE,
        "expected contrast_delta ~{LOWER_CONTRAST:.2}, got {:+.3} ev={:+.3} (base={base_mean:.2}/{base_std:.2}, target={soft_mean:.2}/{soft_std:.2})",
        down.contrast_delta,
        down.exposure_ev
    );
}

#[test]
fn tone_match_shadow_clip_guard_caps_excessive_contrast_boost_on_dark_ramp() {
    const DARK_LOW: u16 = 3_500;
    const DARK_HIGH: u16 = 22_000;
    let mosaic = horizontal_ramp_mosaic(DARK_LOW, DARK_HIGH);
    let base_recipe = FilmRecipe::default();
    let (mean_ire, _) = developed_mean_and_std(&mosaic, &base_recipe);
    let base_plan = plan_finishing(mosaic.size, finishing(None)).expect("plan");
    let base_dev = develop_mosaic(
        &mosaic,
        &base_recipe,
        None,
        OutputGeometry::Finished(base_plan),
    )
    .expect("base dev");
    let base_stats = compute_luma_exposure_stats(&base_dev.graded.pixels);

    let solved = solve_preview_tone_match(
        &mosaic,
        &base_recipe,
        None,
        finishing(None),
        PreviewExposureMatch {
            target_mean_luma_ire: mean_ire,
            preview_recipe_offset_ev: 0.0,
            target_luma_std_ire: Some(40.0),
        },
    )
    .expect("guarded contrast solve");
    let applied = FilmRecipe {
        exposure_compensation: base_recipe.exposure_compensation + solved.exposure_ev,
        contrast: base_recipe.contrast + solved.contrast_delta,
        ..base_recipe
    };
    let dev = develop_mosaic(&mosaic, &applied, None, OutputGeometry::Finished(base_plan))
        .expect("applied dev");
    let got_stats = compute_luma_exposure_stats(&dev.graded.pixels);
    let clip_ceiling = (base_stats.shadow_clipping_ratio + MAX_ADDED_SHADOW_CLIP_RATIO + 0.01)
        .min(MAX_TOTAL_SHADOW_CLIP_RATIO.max(base_stats.shadow_clipping_ratio) + 0.01);
    assert!(
        got_stats.shadow_clipping_ratio <= clip_ceiling,
        "contrast solver clipped shadows past guard: base={:.4}, got={:.4} (delta={:+.3})",
        base_stats.shadow_clipping_ratio,
        got_stats.shadow_clipping_ratio,
        solved.contrast_delta
    );
}

#[test]
fn tone_match_skips_contrast_for_flat_scenes_or_none_target() {
    let flat = neutral_mosaic(DIM_LEVEL);
    let recipe = FilmRecipe::default();
    let (mean_ire, _) = developed_mean_and_std(&flat, &recipe);

    let flat_match = solve_preview_tone_match(
        &flat,
        &recipe,
        None,
        finishing(None),
        PreviewExposureMatch {
            target_mean_luma_ire: mean_ire,
            preview_recipe_offset_ev: 0.0,
            target_luma_std_ire: Some(18.0),
        },
    )
    .expect("flat scene match");
    assert!(
        flat_match.contrast_delta.abs() <= f32::EPSILON,
        "uniform scene must leave contrast untouched, got {}",
        flat_match.contrast_delta
    );

    let ramp = horizontal_ramp_mosaic(4_500, 28_000);
    let (ramp_mean, ramp_std) = developed_mean_and_std(&ramp, &recipe);
    for target_std in [None, Some(ramp_std), Some(f32::NAN), Some(2.0), Some(49.0)] {
        let solved = solve_preview_tone_match(
            &ramp,
            &recipe,
            None,
            finishing(None),
            PreviewExposureMatch {
                target_mean_luma_ire: ramp_mean,
                preview_recipe_offset_ev: 0.0,
                target_luma_std_ire: target_std,
            },
        )
        .expect("deadband/invalid std match");
        assert!(
            solved.contrast_delta.abs() <= f32::EPSILON,
            "target_std {target_std:?} must leave contrast untouched, got {}",
            solved.contrast_delta
        );
    }
}

#[test]
fn tone_match_joint_ev_and_contrast_recenters_bright_ramp() {
    const BRIGHT_EV_DELTA: f32 = 0.65;
    const CONTRAST_DELTA: f32 = 0.22;
    const FINAL_STD_TOL_IRE: f32 = 1.6;
    const FINAL_MEAN_TOL_IRE: f32 = 2.5;

    let mosaic = horizontal_ramp_mosaic(5_000, 32_000);
    let base_recipe = FilmRecipe {
        contrast: 0.91,
        ..FilmRecipe::default()
    };
    let target_recipe = FilmRecipe {
        exposure_compensation: BRIGHT_EV_DELTA,
        contrast: base_recipe.contrast + CONTRAST_DELTA,
        ..base_recipe.clone()
    };
    let (target_mean, target_std) = developed_mean_and_std(&mosaic, &target_recipe);

    let solved = solve_preview_tone_match(
        &mosaic,
        &base_recipe,
        None,
        finishing(None),
        PreviewExposureMatch {
            target_mean_luma_ire: target_mean,
            preview_recipe_offset_ev: 0.0,
            target_luma_std_ire: Some(target_std),
        },
    )
    .expect("joint tone match");
    assert!(solved.exposure_ev > 0.2, "got ev={}", solved.exposure_ev);
    assert!(
        solved.contrast_delta > 0.1,
        "got contrast_delta={}",
        solved.contrast_delta
    );
    let matched_recipe = FilmRecipe {
        exposure_compensation: base_recipe.exposure_compensation + solved.exposure_ev,
        contrast: base_recipe.contrast + solved.contrast_delta,
        ..base_recipe
    };
    let (got_mean, got_std) = developed_mean_and_std(&mosaic, &matched_recipe);
    assert!(
        (got_mean - target_mean).abs() <= FINAL_MEAN_TOL_IRE,
        "mean mismatch: got {got_mean:.2} IRE vs target {target_mean:.2} IRE"
    );
    assert!(
        (got_std - target_std).abs() <= FINAL_STD_TOL_IRE,
        "std mismatch: got {got_std:.2} IRE vs target {target_std:.2} IRE"
    );
}

#[test]
fn backlit_window_room_lifts_subject_to_preview_target_instead_of_stalling_at_low_key_cap() {
    // 88% shadowed indoor walls/radiator (~16 IRE before match) + 12% bright window (~85 IRE):
    // Camera2 AE meters the bright window low while the ISP local-tonemapped YUV viewfinder
    // lifts the room to ~44 IRE. Subject-body p75 (~16 IRE < 20 IRE) must allow > +1.0 EV lift!
    const W: u32 = 160;
    const H: u32 = 120;
    const ROOM_RAW_SAMPLE: u16 = 3_600;
    const WINDOW_RAW_SAMPLE: u16 = 52_000;
    const TARGET_PREVIEW_MEAN_IRE: f32 = 44.0;
    const MIN_EXPECTED_BACKLIT_EV: f32 = 0.90;

    let mut samples = vec![ROOM_RAW_SAMPLE; (W * H) as usize];
    // Top-center 12% skylight patch.
    for y in 4..28 {
        for x in 40..120 {
            samples[(y * W + x) as usize] = WINDOW_RAW_SAMPLE;
        }
    }
    let mosaic = RawMosaic {
        size: PixelSize {
            width: W,
            height: H,
        },
        cfa: BayerCfa::Rggb,
        samples,
        dng_noise: None,
        scene_linear: None,
    };
    let recipe = crate::presets::preset_for_stock(FilmStockId::CompactCcd)
        .recipe
        .for_raw_input();

    let solved_ev = solve_preview_exposure_match(
        &mosaic,
        &recipe,
        Some(FilmStockId::CompactCcd),
        finishing(None),
        reference(TARGET_PREVIEW_MEAN_IRE),
    )
    .expect("solve backlit room");

    assert!(
        solved_ev >= MIN_EXPECTED_BACKLIT_EV,
        "backlit room with 12% window was misclassified as low-key and stalled at +{solved_ev:.2} EV (< +{MIN_EXPECTED_BACKLIT_EV} EV)"
    );
}

#[test]
fn decimated_linear_raw_proxy_plane_box_averages_crop_and_rejects_invalid_bounds() {
    const FULL_SIZE: PixelSize = PixelSize {
        width: 8,
        height: 6,
    };
    const BG_PIXEL: [f32; RGB_CHANNELS] = [9.0, 9.0, 9.0];
    const CROP: PixelRect = PixelRect {
        x: 2,
        y: 1,
        width: 4,
        height: 4,
    };
    const LOW_VAL: f32 = 0.2;
    const HIGH_VAL: f32 = 0.6;
    const EXPECTED_MID: f32 = 0.4;
    const EPS: f32 = 1.0e-5;

    let mut plane = vec![BG_PIXEL; (FULL_SIZE.width * FULL_SIZE.height) as usize];
    for dy in 0..CROP.height {
        for dx in 0..CROP.width {
            let val = if (dx + dy) % 2 == 0 {
                LOW_VAL
            } else {
                HIGH_VAL
            };
            let idx = ((CROP.y + dy) * FULL_SIZE.width + (CROP.x + dx)) as usize;
            plane[idx] = [val, val * 0.5, val * 1.5];
        }
    }
    // Decimate 4x4 checkerboard crop to 2x2: each 2x2 block averages 2 low + 2 high pixels.
    let (proxy, proxy_size) =
        decimated_linear_raw_proxy_plane(&plane, FULL_SIZE, CROP, 2).expect("valid cropped proxy");
    assert_eq!(
        proxy_size,
        PixelSize {
            width: 2,
            height: 2,
        }
    );
    for px in &proxy {
        assert!((px[0] - EXPECTED_MID).abs() <= EPS, "r={}", px[0]);
        assert!((px[1] - EXPECTED_MID * 0.5).abs() <= EPS, "g={}", px[1]);
        assert!((px[2] - EXPECTED_MID * 1.5).abs() <= EPS, "b={}", px[2]);
    }
    // Non-finite pixel inside a 2x2 block is excluded with true pixel-weighted averaging
    // (row 0 retains [HIGH_VAL], row 1 retains [HIGH_VAL, LOW_VAL] => mean = (2*HIGH + LOW)/3).
    plane[(CROP.y * FULL_SIZE.width + CROP.x) as usize] = [f32::NAN, f32::INFINITY, 0.0];
    let (clean_proxy, _) =
        decimated_linear_raw_proxy_plane(&plane, FULL_SIZE, CROP, 2).expect("nan-filtered proxy");
    let expected_nan_mean = (HIGH_VAL + HIGH_VAL + LOW_VAL) / 3.0_f32;
    assert!(
        (clean_proxy[0][0] - expected_nan_mean).abs() <= EPS,
        "expected pixel-weighted r={expected_nan_mean}, got {}",
        clean_proxy[0][0]
    );
    assert!(
        (clean_proxy[0][1] - expected_nan_mean * 0.5).abs() <= EPS,
        "expected pixel-weighted g={}, got {}",
        expected_nan_mean * 0.5,
        clean_proxy[0][1]
    );
    assert!(
        (clean_proxy[0][2] - expected_nan_mean * 1.5).abs() <= EPS,
        "expected pixel-weighted b={}, got {}",
        expected_nan_mean * 1.5,
        clean_proxy[0][2]
    );

    // Out-of-bounds crop, zero crop, and short plane return None.
    assert!(
        decimated_linear_raw_proxy_plane(
            &plane,
            FULL_SIZE,
            PixelRect {
                x: 6,
                y: 0,
                width: 4,
                height: 4,
            },
            2,
        )
        .is_none()
    );
    assert!(
        decimated_linear_raw_proxy_plane(
            &plane,
            FULL_SIZE,
            PixelRect {
                x: 0,
                y: 0,
                width: 0,
                height: 4,
            },
            2,
        )
        .is_none()
    );
    assert!(decimated_linear_raw_proxy_plane(&plane[..4], FULL_SIZE, CROP, 2).is_none());
}

fn synthetic_linear_raw(size: PixelSize, level: f32) -> DecodedLinearRawDng {
    let mut plane = Vec::with_capacity((size.width * size.height) as usize);
    for y in 0..size.height {
        for x in 0..size.width {
            // Subtle tonal variation so contrast/histogram paths exercise real spreads.
            let ramp = if x < size.width / 2 {
                0.72_f32
            } else {
                1.28_f32
            };
            let v_bias = if y < size.height / 2 {
                0.92_f32
            } else {
                1.08_f32
            };
            let v = level * ramp * v_bias;
            plane.push([v, v * 0.98, v * 0.95]);
        }
    }
    DecodedLinearRawDng {
        plane_rec2020: plane,
        size,
        embedded_orientation: TiffOrientation::TopLeft,
        dng_noise: None,
        calibration: Box::new(crate::pipeline::dng_opcode::solve_dng_color_calibration(
            &crate::pipeline::dng_opcode::DngCalibrationInput::default(),
        )),
        vst_denoise_applied: true,
        deconv_applied: true,
        pre_ca_applied: false,
    }
}

fn developed_linear_raw_mean_ire(
    decoded: &DecodedLinearRawDng,
    recipe: &FilmRecipe,
    fin: CaptureFinishing,
    ev_delta: f32,
    contrast_delta: f32,
) -> f32 {
    let mut probe = recipe.clone();
    probe.exposure_compensation += ev_delta;
    probe.contrast += contrast_delta;
    let dev = crate::capture::develop::develop_linear_raw_decoded(
        decoded.clone(),
        &probe,
        None,
        Some(fin),
        OutputGeometry::Stored,
    )
    .expect("develop linear raw");
    compute_frame_scopes(
        &dev.graded.pixels,
        dev.graded.width,
        dev.graded.height,
        AwbAlgorithm::WeightedGrayWorld,
    )
    .expect("scopes")
    .mean_luma_ire
}

#[test]
fn solve_linear_raw_matches_darker_and_brighter_viewfinder_including_crop_and_rotation() {
    const PRORAW_SIZE: PixelSize = PixelSize {
        width: 320,
        height: 240,
    };
    const BRIGHT_LINEAR_LEVEL: f32 = 0.24;
    const PRORAW_BRIGHT_OFFSET_IRE: f32 = 11.0;
    const MAX_MATCH_ERR_IRE: f32 = 1.5;

    let recipe = FilmRecipe::default();
    let base_fin = finishing(None);
    let bright_lr = synthetic_linear_raw(PRORAW_SIZE, BRIGHT_LINEAR_LEVEL);
    let unmatched_ire = developed_linear_raw_mean_ire(&bright_lr, &recipe, base_fin, 0.0, 0.0);
    // Simulate Apple 48 MP ProRAW developing ~11 IRE brighter than the live viewfinder.
    let target_dark_ire = (unmatched_ire - PRORAW_BRIGHT_OFFSET_IRE).max(12.0);
    let solved_dark = solve_preview_tone_match_linear_raw(
        &bright_lr,
        &recipe,
        None,
        base_fin,
        reference(target_dark_ire),
    )
    .expect("solve bright linear raw");
    assert!(
        solved_dark.exposure_ev < -0.20,
        "expected negative EV to pull +11 IRE ProRAW down, got {:.3}",
        solved_dark.exposure_ev
    );
    let matched_dark_ire = developed_linear_raw_mean_ire(
        &bright_lr,
        &recipe,
        base_fin,
        solved_dark.exposure_ev,
        solved_dark.contrast_delta,
    );
    assert!(
        (matched_dark_ire - target_dark_ire).abs() <= MAX_MATCH_ERR_IRE,
        "got {matched_dark_ire:.2} IRE vs target {target_dark_ire:.2} IRE (unmatched {unmatched_ire:.2}, ev={:.3})",
        solved_dark.exposure_ev
    );

    // Also verify zoomed crop + 90-deg rotation uses the cropped ROI (not the bright surround).
    let mut zoomed_lr = synthetic_linear_raw(PRORAW_SIZE, 0.04);
    for y in 0..PRORAW_SIZE.height {
        for x in 0..PRORAW_SIZE.width {
            let in_center = (80..240).contains(&x) && (60..180).contains(&y);
            if !in_center {
                zoomed_lr.plane_rec2020[(y * PRORAW_SIZE.width + x) as usize] = [0.95, 0.95, 0.95];
            }
        }
    }
    let crop_rot_fin = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: 2.0,
            aspect: AspectFrame::Ratio3x2,
        },
        orientation: TiffOrientation::RightTop,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    };
    let center_unmatched =
        developed_linear_raw_mean_ire(&zoomed_lr, &recipe, crop_rot_fin, 0.0, 0.0);
    let target_lift_ire = center_unmatched + 14.0;
    let solved_lift = solve_preview_tone_match_linear_raw(
        &zoomed_lr,
        &recipe,
        None,
        crop_rot_fin,
        reference(target_lift_ire),
    )
    .expect("solve zoomed linear raw");
    assert!(
        solved_lift.exposure_ev > 0.30,
        "expected positive EV for dark zoomed ROI despite bright border, got {:.3}",
        solved_lift.exposure_ev
    );
    let matched_lift_ire = developed_linear_raw_mean_ire(
        &zoomed_lr,
        &recipe,
        crop_rot_fin,
        solved_lift.exposure_ev,
        solved_lift.contrast_delta,
    );
    assert!(
        (matched_lift_ire - target_lift_ire).abs() <= MAX_MATCH_ERR_IRE,
        "zoomed got {matched_lift_ire:.2} IRE vs target {target_lift_ire:.2} IRE (ev={:.3})",
        solved_lift.exposure_ev
    );
}
