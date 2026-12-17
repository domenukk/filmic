//! 2005 compact CCD (`CompactCcd` / `Digicam '05`) highlight knee, zero DIR coupler, fine
//! shadow-weighted shot texture, subtle neutral bright-point specular bloom, and GPU/CPU parity
//! tests for Track S74.1.

use filmic_engine::{
    constants::{LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS, U8_MAX_F32},
    cpu_reference::{
        cpu_grade_float_plane_with_uniforms_reference, cpu_grade_rgb_reference,
        grain_emulsion::ccd_shot_noise_weight_reference,
        pregrade_optics::apply_ccd_specular_bloom_pixel,
    },
    gpu_compute_kernels::FilmSimUniforms,
    presets::{
        FilmStockId, SensorEmulsionModel, preset_for_stock, resolve_active_lut_33,
        sensitometry_for_stock,
    },
    tone_curves::apply_ccd_highlight_knee_scalar,
};

use super::{
    MAX_PARITY_LSB, NOISE_H, NOISE_W, PATCH_H, PATCH_W, TEST_GRAIN_TIME_SEC, build_solid_rgb8,
    cielab_chroma, clean_stock_srgb_recipe, gpu_pipeline_if_available, max_u8_diff, pixel_rgb01,
    srgb_to_cielab,
};

const CCD_KNEE_MID_GREY: f32 = 0.50;
const CCD_KNEE_ONSET: f32 = 0.55;
const CCD_KNEE_HIGHLIGHT_PROBE: f32 = 0.80;
const CCD_KNEE_MIN_LIFT: f32 = 0.010;
const CCD_SHOT_PROBE_SHADOW: f32 = 0.18;
const CCD_SHOT_PROBE_MID: f32 = 0.50;
const CCD_SHOT_PROBE_HIGH: f32 = 0.85;
const CCD_PARITY_GRAIN_AMOUNT: f32 = 0.12;
const CCD_PARITY_SKY_SRGB: [u8; 3] = [128, 152, 198];

const BLOOM_FRAME_W: u32 = 64;
const BLOOM_FRAME_H: u32 = 64;
const BLOOM_CENTER_XY: usize = 32;
const BLOOM_RAW_BG_LINEAR: f32 = 0.012;
const BLOOM_RAW_SPECULAR_LINEAR: f32 = 3.5;
const BLOOM_RAW_SPOT_HALF: usize = 1;
const BLOOM_SRGB_BG: [u8; 3] = [18, 18, 18];
const BLOOM_SRGB_SPECULAR: [u8; 3] = [255, 255, 255];
const BLOOM_SRGB_SPOT_HALF: usize = 2;
const BLOOM_FAR_CORNER_XY: usize = 4;
const MIN_CCD_BLOOM_RAW_LUMA_LIFT_LSB: f32 = 4.0;
const MAX_CCD_BLOOM_RAW_LUMA_LIFT_LSB: f32 = 40.0;
const MIN_CCD_BLOOM_SRGB_LUMA_LIFT_LSB: f32 = 1.5;
const MAX_CCD_BLOOM_SRGB_LUMA_LIFT_LSB: f32 = 24.0;
const MAX_CCD_BLOOM_CHROMA: f32 = 3.5;
const MAX_CCD_BLOOM_RED_HALATION_RB_LSB: f32 = 1.5;
const MAX_CCD_BLOOM_MAGENTA_AXIS: f32 = 0.85;
const BLOOM_UNIT_TEST_DARK: [f32; 3] = [0.012, 0.012, 0.012];
const BLOOM_UNIT_TEST_BLURRED: [f32; 3] = [0.75, 0.75, 0.75];
const BLOOM_UNIT_TEST_MID: [f32; 3] = [0.50, 0.50, 0.50];
const MID_GREY_FLAT_SRGB: [u8; 3] = [128, 128, 128];

fn luma_lsb(px01: [f32; 3]) -> f32 {
    (LUMA_R * px01[0] + LUMA_G * px01[1] + LUMA_B * px01[2]) * U8_MAX_F32
}

fn cardinal_ring_mean_rgb01(buf: &[u8], w: u32, center: usize, offset: usize) -> [f32; 3] {
    let taps = [
        pixel_rgb01(buf, w, center + offset, center),
        pixel_rgb01(buf, w, center - offset, center),
        pixel_rgb01(buf, w, center, center + offset),
        pixel_rgb01(buf, w, center, center - offset),
    ];
    std::array::from_fn(|ch| 0.25 * (taps[0][ch] + taps[1][ch] + taps[2][ch] + taps[3][ch]))
}

#[test]
fn compact_ccd_2005_knee_zero_dir_coupler_shot_texture_and_gpu_cpu_parity() {
    let sens = sensitometry_for_stock(FilmStockId::CompactCcd);
    assert_eq!(sens.sensor_model, SensorEmulsionModel::CompactCcd2005);
    assert!(
        sens.dir_coupler_strength <= f32::EPSILON,
        "CompactCcd must have zero analog DIR coupler strength, got {}",
        sens.dir_coupler_strength
    );

    let ccd_preset = preset_for_stock(FilmStockId::CompactCcd).recipe;
    assert!(
        ccd_preset.halation_amount.abs() <= f32::EPSILON,
        "CompactCcd must keep zero red/orange film halation, got {}",
        ccd_preset.halation_amount
    );
    assert!(
        ccd_preset.diffusion_amount > 0.0,
        "CompactCcd must wire subtle bright-point specular bloom via diffusion_amount"
    );

    let bloom_unit = apply_ccd_specular_bloom_pixel(
        BLOOM_UNIT_TEST_DARK,
        BLOOM_UNIT_TEST_BLURRED,
        ccd_preset.diffusion_amount,
        true,
    );
    assert!(
        bloom_unit[0] > BLOOM_UNIT_TEST_DARK[0]
            && (bloom_unit[0] - bloom_unit[1]).abs() <= f32::EPSILON
            && (bloom_unit[1] - bloom_unit[2]).abs() <= f32::EPSILON,
        "CompactCcd bloom kernel must produce strictly achromatic lift on bright specular neighbors, got {bloom_unit:?}"
    );
    let bloom_flat = apply_ccd_specular_bloom_pixel(
        BLOOM_UNIT_TEST_MID,
        BLOOM_UNIT_TEST_MID,
        ccd_preset.diffusion_amount,
        false,
    );
    for ch in 0..RGB_CHANNELS {
        assert!(
            (bloom_flat[ch] - BLOOM_UNIT_TEST_MID[ch]).abs() <= 1.0e-5,
            "CompactCcd bloom must not wash flat midtones: {bloom_flat:?}"
        );
    }

    assert!(
        (apply_ccd_highlight_knee_scalar(CCD_KNEE_MID_GREY) - CCD_KNEE_MID_GREY).abs()
            <= f32::EPSILON
    );
    assert!(
        (apply_ccd_highlight_knee_scalar(CCD_KNEE_ONSET) - CCD_KNEE_ONSET).abs() <= f32::EPSILON
    );
    let lifted = apply_ccd_highlight_knee_scalar(CCD_KNEE_HIGHLIGHT_PROBE);
    assert!(
        lifted >= CCD_KNEE_HIGHLIGHT_PROBE + CCD_KNEE_MIN_LIFT,
        "CompactCcd highlight knee must lift 0.80 crisply, got {lifted:.4}"
    );
    assert!((apply_ccd_highlight_knee_scalar(0.0) - 0.0).abs() <= f32::EPSILON);
    assert!((apply_ccd_highlight_knee_scalar(1.0) - 1.0).abs() <= f32::EPSILON);

    assert!(
        ccd_shot_noise_weight_reference(CCD_SHOT_PROBE_SHADOW)
            > ccd_shot_noise_weight_reference(CCD_SHOT_PROBE_MID)
            && ccd_shot_noise_weight_reference(CCD_SHOT_PROBE_MID)
                > ccd_shot_noise_weight_reference(CCD_SHOT_PROBE_HIGH),
        "CCD shot noise envelope must be shadow-weighted"
    );

    let Some(pipeline) = gpu_pipeline_if_available() else {
        return;
    };
    let mut recipe = ccd_preset.for_rgb_input();
    recipe.time = TEST_GRAIN_TIME_SEC;
    recipe.grain_amount = CCD_PARITY_GRAIN_AMOUNT;
    let scene = build_solid_rgb8(NOISE_W, NOISE_H, CCD_PARITY_SKY_SRGB);
    let lut = resolve_active_lut_33(Some(FilmStockId::CompactCcd));
    let gpu = pipeline
        .process_rgb(
            &scene,
            NOISE_W,
            NOISE_H,
            &recipe,
            lut.as_deref().map(Vec::as_slice),
        )
        .expect("GPU CompactCcd grade");
    let cpu = cpu_grade_rgb_reference(
        &scene,
        NOISE_W,
        NOISE_H,
        &recipe,
        Some(FilmStockId::CompactCcd),
    );
    let max_diff = max_u8_diff(&gpu, &cpu);
    assert!(
        max_diff <= MAX_PARITY_LSB,
        "CompactCcd2005 GPU vs CPU parity (knee + shot texture) drifted by {max_diff} LSB (> {MAX_PARITY_LSB})"
    );
}

fn assert_raw_specular_bloom_and_parity(
    pipeline: Option<&filmic_engine::gpu_compute_pipeline::FilmicComputePipeline>,
) {
    let w = BLOOM_FRAME_W as usize;
    let h = BLOOM_FRAME_H as usize;
    let mut raw_plane = vec![[BLOOM_RAW_BG_LINEAR; RGB_CHANNELS]; w * h];
    for dy in (BLOOM_CENTER_XY - BLOOM_RAW_SPOT_HALF)..=(BLOOM_CENTER_XY + BLOOM_RAW_SPOT_HALF) {
        for dx in (BLOOM_CENTER_XY - BLOOM_RAW_SPOT_HALF)..=(BLOOM_CENTER_XY + BLOOM_RAW_SPOT_HALF)
        {
            raw_plane[dy * w + dx] = [BLOOM_RAW_SPECULAR_LINEAR; RGB_CHANNELS];
        }
    }
    let mut ccd_raw_recipe = preset_for_stock(FilmStockId::CompactCcd)
        .recipe
        .for_raw_input();
    ccd_raw_recipe.grain_amount = 0.0;
    ccd_raw_recipe.vignette_amount = 0.0;
    let mut ccd_raw_no_bloom = ccd_raw_recipe.clone();
    ccd_raw_no_bloom.diffusion_amount = 0.0;

    let raw_u = FilmSimUniforms::from_recipe(
        &ccd_raw_recipe,
        (BLOOM_FRAME_W, BLOOM_FRAME_H),
        Some(FilmStockId::CompactCcd),
    );
    let raw_no_bloom_u = FilmSimUniforms::from_recipe(
        &ccd_raw_no_bloom,
        (BLOOM_FRAME_W, BLOOM_FRAME_H),
        Some(FilmStockId::CompactCcd),
    );
    let cpu_raw_bloom = cpu_grade_float_plane_with_uniforms_reference(
        &raw_plane,
        BLOOM_FRAME_W,
        BLOOM_FRAME_H,
        &ccd_raw_recipe,
        None,
        &raw_u,
    );
    let cpu_raw_base = cpu_grade_float_plane_with_uniforms_reference(
        &raw_plane,
        BLOOM_FRAME_W,
        BLOOM_FRAME_H,
        &ccd_raw_no_bloom,
        None,
        &raw_no_bloom_u,
    );
    let raw_ring_offset = BLOOM_RAW_SPOT_HALF + 1;
    let raw_ring_bloom = cardinal_ring_mean_rgb01(
        &cpu_raw_bloom,
        BLOOM_FRAME_W,
        BLOOM_CENTER_XY,
        raw_ring_offset,
    );
    let raw_ring_base = cardinal_ring_mean_rgb01(
        &cpu_raw_base,
        BLOOM_FRAME_W,
        BLOOM_CENTER_XY,
        raw_ring_offset,
    );
    let raw_far_bg = pixel_rgb01(
        &cpu_raw_bloom,
        BLOOM_FRAME_W,
        BLOOM_FAR_CORNER_XY,
        BLOOM_FAR_CORNER_XY,
    );
    let raw_lift_vs_no_bloom = luma_lsb(raw_ring_bloom) - luma_lsb(raw_ring_base);
    let raw_lift_vs_bg = luma_lsb(raw_ring_bloom) - luma_lsb(raw_far_bg);
    assert!(
        (MIN_CCD_BLOOM_RAW_LUMA_LIFT_LSB..=MAX_CCD_BLOOM_RAW_LUMA_LIFT_LSB)
            .contains(&raw_lift_vs_no_bloom)
            && raw_lift_vs_bg >= MIN_CCD_BLOOM_RAW_LUMA_LIFT_LSB,
        "CompactCcd RAW specular bloom must softly lift dark neighbors: lift_vs_off={raw_lift_vs_no_bloom:.2} LSB, lift_vs_bg={raw_lift_vs_bg:.2} LSB (ring={raw_ring_bloom:?}, base={raw_ring_base:?}, bg={raw_far_bg:?})"
    );
    let raw_ring_lab = srgb_to_cielab(raw_ring_bloom);
    let raw_ring_c = cielab_chroma(raw_ring_lab);
    let raw_rb_lsb = (raw_ring_bloom[0] - raw_ring_bloom[2]) * U8_MAX_F32;
    assert!(
        raw_ring_c < MAX_CCD_BLOOM_CHROMA
            && raw_ring_lab[1] <= MAX_CCD_BLOOM_MAGENTA_AXIS
            && raw_rb_lsb <= MAX_CCD_BLOOM_RED_HALATION_RB_LSB,
        "CompactCcd RAW specular bloom must stay neutral/pearly (zero red/lavender cast): C*={raw_ring_c:.2}, R-B={raw_rb_lsb:.2} LSB, Lab={raw_ring_lab:?}"
    );
    if let Some(pipe) = pipeline {
        let gpu_raw_bloom = pipe
            .process_float_plane_with_uniforms(
                &raw_plane,
                BLOOM_FRAME_W,
                BLOOM_FRAME_H,
                &ccd_raw_recipe,
                None,
                raw_u,
            )
            .expect("GPU CompactCcd RAW bloom");
        let diff = max_u8_diff(&gpu_raw_bloom, &cpu_raw_bloom);
        assert!(
            diff <= MAX_PARITY_LSB,
            "CompactCcd RAW specular bloom GPU vs CPU parity drifted by {diff} LSB"
        );
    }
}

fn assert_srgb_specular_bloom_and_midtone_clean(
    pipeline: Option<&filmic_engine::gpu_compute_pipeline::FilmicComputePipeline>,
) {
    let w = BLOOM_FRAME_W as usize;
    let mut srgb_frame = build_solid_rgb8(BLOOM_FRAME_W, BLOOM_FRAME_H, BLOOM_SRGB_BG);
    for dy in (BLOOM_CENTER_XY - BLOOM_SRGB_SPOT_HALF)..=(BLOOM_CENTER_XY + BLOOM_SRGB_SPOT_HALF) {
        for dx in
            (BLOOM_CENTER_XY - BLOOM_SRGB_SPOT_HALF)..=(BLOOM_CENTER_XY + BLOOM_SRGB_SPOT_HALF)
        {
            let off = (dy * w + dx) * RGB_CHANNELS;
            srgb_frame[off..off + RGB_CHANNELS].copy_from_slice(&BLOOM_SRGB_SPECULAR);
        }
    }
    let ccd_srgb_recipe = clean_stock_srgb_recipe(FilmStockId::CompactCcd);
    let mut ccd_srgb_no_bloom = ccd_srgb_recipe.clone();
    ccd_srgb_no_bloom.diffusion_amount = 0.0;
    let cpu_srgb_bloom = cpu_grade_rgb_reference(
        &srgb_frame,
        BLOOM_FRAME_W,
        BLOOM_FRAME_H,
        &ccd_srgb_recipe,
        Some(FilmStockId::CompactCcd),
    );
    let cpu_srgb_base = cpu_grade_rgb_reference(
        &srgb_frame,
        BLOOM_FRAME_W,
        BLOOM_FRAME_H,
        &ccd_srgb_no_bloom,
        Some(FilmStockId::CompactCcd),
    );
    let srgb_ring_offset = BLOOM_SRGB_SPOT_HALF + 1;
    let srgb_ring_bloom = cardinal_ring_mean_rgb01(
        &cpu_srgb_bloom,
        BLOOM_FRAME_W,
        BLOOM_CENTER_XY,
        srgb_ring_offset,
    );
    let srgb_ring_base = cardinal_ring_mean_rgb01(
        &cpu_srgb_base,
        BLOOM_FRAME_W,
        BLOOM_CENTER_XY,
        srgb_ring_offset,
    );
    let srgb_far_bg = pixel_rgb01(
        &cpu_srgb_bloom,
        BLOOM_FRAME_W,
        BLOOM_FAR_CORNER_XY,
        BLOOM_FAR_CORNER_XY,
    );
    let srgb_lift_lsb = luma_lsb(srgb_ring_bloom) - luma_lsb(srgb_ring_base);
    let srgb_lift_vs_bg = luma_lsb(srgb_ring_bloom) - luma_lsb(srgb_far_bg);
    assert!(
        (MIN_CCD_BLOOM_SRGB_LUMA_LIFT_LSB..=MAX_CCD_BLOOM_SRGB_LUMA_LIFT_LSB)
            .contains(&srgb_lift_lsb)
            && srgb_lift_vs_bg >= MIN_CCD_BLOOM_SRGB_LUMA_LIFT_LSB,
        "CompactCcd sRGB specular bloom must softly lift dark neighbors: lift_vs_off={srgb_lift_lsb:.2} LSB, lift_vs_bg={srgb_lift_vs_bg:.2} LSB (bloom={srgb_ring_bloom:?}, base={srgb_ring_base:?}, bg={srgb_far_bg:?})"
    );
    let srgb_ring_lab = srgb_to_cielab(srgb_ring_bloom);
    let srgb_ring_c = cielab_chroma(srgb_ring_lab);
    let srgb_rb_lsb = (srgb_ring_bloom[0] - srgb_ring_bloom[2]) * U8_MAX_F32;
    assert!(
        srgb_ring_c < MAX_CCD_BLOOM_CHROMA
            && srgb_ring_lab[1] <= MAX_CCD_BLOOM_MAGENTA_AXIS
            && srgb_rb_lsb <= MAX_CCD_BLOOM_RED_HALATION_RB_LSB,
        "CompactCcd sRGB specular bloom must stay neutral/pearly: C*={srgb_ring_c:.2}, R-B={srgb_rb_lsb:.2} LSB, Lab={srgb_ring_lab:?}"
    );
    if let Some(pipe) = pipeline {
        let gpu_srgb_bloom = pipe
            .process_rgb(
                &srgb_frame,
                BLOOM_FRAME_W,
                BLOOM_FRAME_H,
                &ccd_srgb_recipe,
                None,
            )
            .expect("GPU CompactCcd sRGB bloom");
        let diff = max_u8_diff(&gpu_srgb_bloom, &cpu_srgb_bloom);
        assert!(
            diff <= MAX_PARITY_LSB,
            "CompactCcd sRGB specular bloom GPU vs CPU parity drifted by {diff} LSB"
        );
    }

    let flat_mid = build_solid_rgb8(PATCH_W, PATCH_H, MID_GREY_FLAT_SRGB);
    let mid_bloom = cpu_grade_rgb_reference(
        &flat_mid,
        PATCH_W,
        PATCH_H,
        &ccd_srgb_recipe,
        Some(FilmStockId::CompactCcd),
    );
    let mid_no_bloom = cpu_grade_rgb_reference(
        &flat_mid,
        PATCH_W,
        PATCH_H,
        &ccd_srgb_no_bloom,
        Some(FilmStockId::CompactCcd),
    );
    assert_eq!(
        max_u8_diff(&mid_bloom, &mid_no_bloom),
        0,
        "CompactCcd specular bloom must not wash flat midtone contrast"
    );
}

#[test]
fn compact_ccd_2005_bright_point_specular_bloom_is_subtle_neutral_and_gpu_cpu_parity() {
    let pipeline = gpu_pipeline_if_available();
    assert_raw_specular_bloom_and_parity(pipeline.as_ref());
    assert_srgb_specular_bloom_and_midtone_clean(pipeline.as_ref());
}
