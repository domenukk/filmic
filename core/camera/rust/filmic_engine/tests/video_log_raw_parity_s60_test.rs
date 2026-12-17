//! Track S60.2b comprehensive verification suite:
//! Unifying `10-Bit Log -> Graded Video` (`develop_log_frame_10bit_to_graded_rgb8`,
//! `develop_log_clip_frames`, and `VideoDevelopSession::develop_p010`) with the `16-Bit RAW ->
//! Finished Image` unbounded `Linear Rec.2020 (D65)` (`SceneLinearRec2020`) grading pipeline.
//!
//! Verifies:
//! 1. High-dynamic-range scene-linear `Rec.2020` patches (`0.18` mid-grey through `3.5` specular
//!    highlights) encoded to 10-bit `AppleLogBt2020`, `Hlg10Bt2020`, and `AcesCctAp1` preserve
//!    strict monotonic highlight differentiation (`luma(3.5) > luma(1.8) > luma(1.0)`) under both
//!    `AgX` and `Sigmoid` via `develop_log_clip_frames` and `VideoDevelopSession::develop_p010`.
//! 2. A 24-patch `ColorChecker` + HDR specular chart graded from 10-bit `AppleLogBt2020` and
//!    `AcesCctAp1` matches the direct `SceneLinearRec2020` RAW still grade
//!    (`grade_scene_rec2020_plane_owned_with_noise_or_fallback`) within tight 10-bit quantization
//!    tolerance (`mean |delta| <= 3.0 LSB`) across `Standard`, `Golden200`, `Tungsten800T`, and
//!    `ClassicBw`.
//! 3. Across consecutive frames (`frame_index = 0, 1, 2`), organic `SplitMix64` grain evolves
//!    (`frame 0 != frame 1 != frame 2` when `grain_amount > 0`) while zero-grain frames
//!    (`grain_amount = 0`, with spatial halation/vignette/clarity active) are bit-identical
//!    (`0 LSB` temporal flicker/pumping).

use filmic_engine::{
    FilmRecipe, FilmStockId, LogTransferKind,
    constants::{
        LUMA_B, LUMA_G, LUMA_R, P010_10BIT_EXTRACTION_SHIFT, RGB_CHANNELS, TONEMAP_MODE_AGX,
        TONEMAP_MODE_SIGMOID,
    },
    develop_log_clip_frames,
    native_video_bridge::develop_session::{
        NegativeTransfer, P010FramePlanes, VideoDevelopSession, rgb10_to_ycbcr10_video,
    },
    pipeline::grading::grade_scene_rec2020_plane_owned_with_noise_or_fallback,
    presets::preset_for_stock,
    recipe::sanitize_recipe,
    video_pipeline::{
        encode_linear_rec2020_pixel_to_log_rgb10, encode_linear_rec2020_to_log_10bit,
        next_video_frame_grain_seed,
    },
};

const PATCH_SIZE_PX: usize = 8;
const PATCH_SIZE_U32: u32 = 8;
const PATCH_INNER_MARGIN_PX: usize = 2;
const CHART_COLS: usize = 6;
const CHART_ROWS: usize = 4;
const CHART_COLS_U32: u32 = 6;
const CHART_ROWS_U32: u32 = 4;
const CHART_WIDTH: u32 = CHART_COLS_U32 * PATCH_SIZE_U32;
const CHART_HEIGHT: u32 = CHART_ROWS_U32 * PATCH_SIZE_U32;

const HDR_RAMP_PATCH_COUNT: usize = 5;
const HDR_RAMP_COLS: usize = HDR_RAMP_PATCH_COUNT;
const HDR_RAMP_ROWS: usize = 2;
const HDR_RAMP_COLS_U32: u32 = 5;
const HDR_RAMP_ROWS_U32: u32 = 2;
const HDR_RAMP_WIDTH: u32 = HDR_RAMP_COLS_U32 * PATCH_SIZE_U32;
const HDR_RAMP_HEIGHT: u32 = HDR_RAMP_ROWS_U32 * PATCH_SIZE_U32;

const MID_GREY_STOP: f32 = 0.18;
const BRIGHT_DIFFUSE_STOP: f32 = 0.55;
const DIFFUSE_WHITE_STOP: f32 = 1.00;
const HIGHLIGHT_STOP_1P8: f32 = 1.80;
const SPECULAR_STOP_3P5: f32 = 3.50;
const WARM_HIGHLIGHT_GREEN_RATIO: f32 = 0.84;
const WARM_HIGHLIGHT_BLUE_RATIO: f32 = 0.58;

const P010_BYTES_PER_SAMPLE: usize = 2;
const CHROMA_SUBSAMPLE: usize = 2;
const BGRA_CHANNELS: usize = 4;
const BGRA_B_IDX: usize = 0;
const BGRA_G_IDX: usize = 1;
const BGRA_R_IDX: usize = 2;
const BGRA_A_IDX: usize = 3;
const OPAQUE_ALPHA_U8: u8 = 255;

const MAX_MEAN_PARITY_LSB: f32 = 3.0;
const MIN_SPECULAR_HEADROOM_LUMA_LSB: f32 = 4.0;
const ACTIVE_TEST_GRAIN_AMOUNT: f32 = 0.45;
const LOCKED_HALATION_AMOUNT: f32 = 0.18;
const LOCKED_VIGNETTE_AMOUNT: f32 = 0.20;
const LOCKED_CLARITY_AMOUNT: f32 = 0.25;
const CONSECUTIVE_FRAME_COUNT: usize = 3;
const ODD_TAIL_WIDTH: u32 = 22;
const ODD_TAIL_HEIGHT: u32 = 16;

/// 24-patch scene-linear `ITU-R BT.2020 (D65)` reference chart combining 18 `ColorChecker`
/// chromatic/skin/foliage/neutral patches with 6 wide-gamut & `> 1.0` specular highlight patches.
const COLORCHECKER_AND_HDR_REC2020_PATCHES: [[f32; RGB_CHANNELS]; CHART_COLS * CHART_ROWS] = [
    // Row 0: Classic skin, foliage, sky, flowers
    [0.115, 0.082, 0.064],
    [0.390, 0.295, 0.232],
    [0.145, 0.192, 0.325],
    [0.112, 0.165, 0.072],
    [0.242, 0.220, 0.415],
    [0.215, 0.440, 0.395],
    // Row 1: Saturated primaries & secondaries in Rec.2020
    [0.520, 0.235, 0.055],
    [0.105, 0.125, 0.435],
    [0.445, 0.108, 0.125],
    [0.095, 0.058, 0.165],
    [0.365, 0.485, 0.088],
    [0.610, 0.365, 0.062],
    // Row 2: Saturated wide-gamut emerald/cyan/crimson + neutral greyscale
    [0.045, 0.380, 0.295],
    [0.085, 0.410, 0.092],
    [0.490, 0.072, 0.068],
    [0.032, 0.032, 0.032],
    [0.180, 0.180, 0.180],
    [0.520, 0.520, 0.520],
    // Row 3: Diffuse white (1.0) + > 1.0 HDR specular & chromatic highlights
    [0.950, 0.950, 0.950],
    [1.350, 1.350, 1.350],
    [2.150, 2.150, 2.150],
    [3.200, 3.200, 3.200],
    [2.600, 1.950, 1.150],
    [1.250, 1.850, 2.900],
];

struct EncodedP010Buffer {
    y: Vec<u8>,
    y_stride: usize,
    uv: Vec<u8>,
    uv_stride: usize,
}

fn build_patch_grid_rec2020(
    patches: &[[f32; RGB_CHANNELS]],
    cols: usize,
    rows: usize,
) -> Vec<[f32; RGB_CHANNELS]> {
    let width = cols * PATCH_SIZE_PX;
    let height = rows * PATCH_SIZE_PX;
    let mut plane = vec![[0.0_f32; RGB_CHANNELS]; width * height];
    for py in 0..height {
        let patch_row = py / PATCH_SIZE_PX;
        for px in 0..width {
            let patch_col = px / PATCH_SIZE_PX;
            plane[py * width + px] = patches[patch_row * cols + patch_col];
        }
    }
    plane
}

fn encode_rec2020_plane_to_p010(
    plane: &[[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    transfer: LogTransferKind,
) -> EncodedP010Buffer {
    let w = width as usize;
    let h = height as usize;
    let cw = w.div_ceil(CHROMA_SUBSAMPLE);
    let ch = h.div_ceil(CHROMA_SUBSAMPLE);
    let y_stride = w * P010_BYTES_PER_SAMPLE;
    let uv_stride = cw * CHROMA_SUBSAMPLE * P010_BYTES_PER_SAMPLE;
    let mut y_bytes = vec![0_u8; y_stride * h];
    let mut uv_bytes = vec![0_u8; uv_stride * ch];

    let ycbcr_plane: Vec<[u16; RGB_CHANNELS]> = plane
        .iter()
        .map(|&px| {
            let rgb10 = encode_linear_rec2020_pixel_to_log_rgb10(px, transfer);
            rgb10_to_ycbcr10_video(rgb10)
        })
        .collect();

    for row in 0..h {
        for col in 0..w {
            let y_code = ycbcr_plane[row * w + col][0];
            let p010_word = (y_code << P010_10BIT_EXTRACTION_SHIFT).to_le_bytes();
            let off = row * y_stride + col * P010_BYTES_PER_SAMPLE;
            y_bytes[off..off + P010_BYTES_PER_SAMPLE].copy_from_slice(&p010_word);
        }
    }

    for crow in 0..ch {
        for ccol in 0..cw {
            let mut blue_sum = 0_u32;
            let mut red_sum = 0_u32;
            let mut count = 0_u32;
            for dy in 0..CHROMA_SUBSAMPLE {
                let py = crow * CHROMA_SUBSAMPLE + dy;
                if py >= h {
                    continue;
                }
                for dx in 0..CHROMA_SUBSAMPLE {
                    let px = ccol * CHROMA_SUBSAMPLE + dx;
                    if px >= w {
                        continue;
                    }
                    let [_, chroma_blue, chroma_red] = ycbcr_plane[py * w + px];
                    blue_sum += u32::from(chroma_blue);
                    red_sum += u32::from(chroma_red);
                    count += 1;
                }
            }
            let denom = count.max(1);
            let blue_avg = u16::try_from((blue_sum + denom / 2) / denom).unwrap_or(0);
            let red_avg = u16::try_from((red_sum + denom / 2) / denom).unwrap_or(0);
            let blue_le = (blue_avg << P010_10BIT_EXTRACTION_SHIFT).to_le_bytes();
            let red_le = (red_avg << P010_10BIT_EXTRACTION_SHIFT).to_le_bytes();
            let off = crow * uv_stride + ccol * CHROMA_SUBSAMPLE * P010_BYTES_PER_SAMPLE;
            uv_bytes[off..off + P010_BYTES_PER_SAMPLE].copy_from_slice(&blue_le);
            uv_bytes[off + P010_BYTES_PER_SAMPLE..off + 2 * P010_BYTES_PER_SAMPLE]
                .copy_from_slice(&red_le);
        }
    }

    EncodedP010Buffer {
        y: y_bytes,
        y_stride,
        uv: uv_bytes,
        uv_stride,
    }
}

fn bgra_to_rgb8_verifying_opaque_alpha(bgra: &[u8], width: u32, height: u32) -> Vec<u8> {
    let pixel_count = (width as usize) * (height as usize);
    assert_eq!(bgra.len(), pixel_count * BGRA_CHANNELS);
    let mut rgb = Vec::with_capacity(pixel_count * RGB_CHANNELS);
    for px in bgra.as_chunks::<BGRA_CHANNELS>().0 {
        assert_eq!(px[BGRA_A_IDX], OPAQUE_ALPHA_U8);
        rgb.push(px[BGRA_R_IDX]);
        rgb.push(px[BGRA_G_IDX]);
        rgb.push(px[BGRA_B_IDX]);
    }
    rgb
}

fn develop_single_p010_frame_to_rgb8(
    session: &mut VideoDevelopSession,
    p010: &EncodedP010Buffer,
    frame_index: u64,
) -> Vec<u8> {
    let dst_stride = (session.width() as usize) * BGRA_CHANNELS;
    let mut dst_bgra = vec![0_u8; dst_stride * (session.height() as usize)];
    let planes = P010FramePlanes {
        y: &p010.y,
        y_stride: p010.y_stride,
        uv: &p010.uv,
        uv_stride: p010.uv_stride,
    };
    session
        .develop_p010(&planes, &mut dst_bgra, dst_stride, frame_index)
        .expect("P010 Log frame development must succeed");
    bgra_to_rgb8_verifying_opaque_alpha(&dst_bgra, session.width(), session.height())
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small patch sample count fits exactly in f32"
)]
fn patch_interior_mean_luma(rgb: &[u8], width: usize, patch_col: usize, patch_row: usize) -> f32 {
    let mut sum = 0.0_f32;
    let mut samples = 0_usize;
    for dy in PATCH_INNER_MARGIN_PX..(PATCH_SIZE_PX - PATCH_INNER_MARGIN_PX) {
        let y = patch_row * PATCH_SIZE_PX + dy;
        for dx in PATCH_INNER_MARGIN_PX..(PATCH_SIZE_PX - PATCH_INNER_MARGIN_PX) {
            let x = patch_col * PATCH_SIZE_PX + dx;
            let idx = (y * width + x) * RGB_CHANNELS;
            let luma = LUMA_R * f32::from(rgb[idx])
                + LUMA_G * f32::from(rgb[idx + 1])
                + LUMA_B * f32::from(rgb[idx + 2]);
            sum += luma;
            samples += 1;
        }
    }
    sum / (samples as f32)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "test buffer byte count fits losslessly in f32"
)]
fn mean_abs_delta_lsb(a: &[u8], b: &[u8]) -> f32 {
    assert_eq!(a.len(), b.len());
    let total: u64 = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| u64::from(x.abs_diff(y)))
        .sum();
    (total as f32) / (a.len() as f32)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "test patch interior channel count fits losslessly in f32"
)]
fn patch_interior_mean_abs_delta_lsb(a: &[u8], b: &[u8], cols: usize, rows: usize) -> f32 {
    assert_eq!(a.len(), b.len());
    let width = cols * PATCH_SIZE_PX;
    let mut total = 0_u64;
    let mut samples = 0_u64;
    for pr in 0..rows {
        for pc in 0..cols {
            for dy in PATCH_INNER_MARGIN_PX..(PATCH_SIZE_PX - PATCH_INNER_MARGIN_PX) {
                let y = pr * PATCH_SIZE_PX + dy;
                for dx in PATCH_INNER_MARGIN_PX..(PATCH_SIZE_PX - PATCH_INNER_MARGIN_PX) {
                    let x = pc * PATCH_SIZE_PX + dx;
                    let base = (y * width + x) * RGB_CHANNELS;
                    for ch in 0..RGB_CHANNELS {
                        total += u64::from(a[base + ch].abs_diff(b[base + ch]));
                        samples += 1;
                    }
                }
            }
        }
    }
    (total as f32) / (samples.max(1) as f32)
}

fn assert_p010_bilinear_chroma_seam_transition(p010_graded: &[u8], log_kind: LogTransferKind) {
    // Row 1 transitions at x=7..8 from Orange [0.520, 0.235, 0.055] to Blue [0.105, 0.125, 0.435].
    // Left-top cosited bilinear 4:2:0 blends chroma at odd x=7 (`wx = 0.5`), shifting R down and B up
    // relative to interior even x=6 (nearest-neighbor would keep x=7 identical to x=6).
    const MIN_SEAM_CHROMA_SHIFT_LSB: u8 = 5;
    let width = CHART_WIDTH as usize;
    let row_y = PATCH_SIZE_PX + 2; // even row inside patch row 1 (`wy = 0.0`)
    let px = |x: usize| {
        let base = (row_y * width + x) * RGB_CHANNELS;
        [
            p010_graded[base],
            p010_graded[base + 1],
            p010_graded[base + 2],
        ]
    };
    let left_even = px(PATCH_SIZE_PX - 2);
    let seam_odd = px(PATCH_SIZE_PX - 1);
    let right_even = px(PATCH_SIZE_PX);
    assert!(
        seam_odd[0] + MIN_SEAM_CHROMA_SHIFT_LSB < left_even[0]
            && seam_odd[2] > left_even[2] + MIN_SEAM_CHROMA_SHIFT_LSB
            && seam_odd[0] > right_even[0],
        "{log_kind:?}: expected smooth bilinear 4:2:0 chroma transition at x=7 seam between orange \
         and blue patches: left_even={left_even:?}, seam_odd={seam_odd:?}, right_even={right_even:?}"
    );
}

fn prepare_reference_raw_still_recipe(base: &FilmRecipe, frame_index: u64) -> FilmRecipe {
    let mut raw = sanitize_recipe(base.clone()).for_raw_input();
    let temp_k = raw.effective_temperature_k();
    let tint = raw.effective_tint();
    raw.temperature = temp_k;
    raw.tint = tint;
    raw.smart_awb = false;
    raw.smart_exposure = false;
    raw.log_mode = filmic_engine::recipe::SensorLogMode::LinearScene;
    raw.time = next_video_frame_grain_seed(0, frame_index);
    raw
}

#[test]
fn hdr_specular_highlights_preserve_monotonic_rolloff_across_all_log_curves_and_tonemappers() {
    let stops = [
        MID_GREY_STOP,
        BRIGHT_DIFFUSE_STOP,
        DIFFUSE_WHITE_STOP,
        HIGHLIGHT_STOP_1P8,
        SPECULAR_STOP_3P5,
    ];
    let mut patches = Vec::with_capacity(HDR_RAMP_COLS * HDR_RAMP_ROWS);
    // Row 0: Neutral D65 scene-linear ramp (0.18 .. 3.50)
    for &s in &stops {
        patches.push([s, s, s]);
    }
    // Row 1: Warm golden-hour specular ramp (0.18 .. 3.50)
    for &s in &stops {
        patches.push([
            s,
            s * WARM_HIGHLIGHT_GREEN_RATIO,
            s * WARM_HIGHLIGHT_BLUE_RATIO,
        ]);
    }
    let plane = build_patch_grid_rec2020(&patches, HDR_RAMP_COLS, HDR_RAMP_ROWS);

    for (log_kind, neg_transfer) in [
        (LogTransferKind::AppleLogBt2020, NegativeTransfer::AppleLog),
        (LogTransferKind::Hlg10Bt2020, NegativeTransfer::Hlg10),
        (LogTransferKind::AcesCctAp1, NegativeTransfer::AcesCct),
    ] {
        let rgb10 = encode_linear_rec2020_to_log_10bit(&plane, log_kind);
        let p010 = encode_rec2020_plane_to_p010(&plane, HDR_RAMP_WIDTH, HDR_RAMP_HEIGHT, log_kind);

        for (tm_label, tm_mode) in [("AgX", TONEMAP_MODE_AGX), ("Sigmoid", TONEMAP_MODE_SIGMOID)] {
            let recipe = FilmRecipe {
                tonemap_mode: filmic_engine::recipe::TonemapMode::from_code(tm_mode),
                grain_amount: 0.0,
                vignette_amount: 0.0,
                halation_amount: 0.0,
                ..FilmRecipe::default()
            };
            let recipe_json = recipe.to_json().expect("recipe JSON serialization");

            let batch_graded = develop_log_clip_frames(
                std::slice::from_ref(&rgb10),
                HDR_RAMP_WIDTH,
                HDR_RAMP_HEIGHT,
                log_kind,
                &recipe,
                Some(FilmStockId::Standard),
            )
            .expect("develop_log_clip_frames must succeed");
            assert_eq!(batch_graded.len(), 1);

            let mut session = VideoDevelopSession::new(
                &recipe_json,
                Some("Standard"),
                neg_transfer,
                HDR_RAMP_WIDTH,
                HDR_RAMP_HEIGHT,
            )
            .expect("VideoDevelopSession::new must succeed");
            let p010_graded = develop_single_p010_frame_to_rgb8(&mut session, &p010, 0);

            for (path_label, graded) in [
                ("develop_log_clip_frames", &batch_graded[0]),
                ("VideoDevelopSession::develop_p010", &p010_graded),
            ] {
                for (row_idx, row_label) in [(0_usize, "neutral"), (1_usize, "warm")] {
                    let lumas: [f32; HDR_RAMP_PATCH_COUNT] = std::array::from_fn(|col| {
                        patch_interior_mean_luma(graded, HDR_RAMP_WIDTH as usize, col, row_idx)
                    });
                    for pair_idx in 0..(HDR_RAMP_PATCH_COUNT - 1) {
                        assert!(
                            lumas[pair_idx + 1] > lumas[pair_idx],
                            "{log_kind:?} / {tm_label} / {path_label} ({row_label}): non-monotonic highlight ramp at stop {} -> {}: lumas={lumas:?}",
                            stops[pair_idx],
                            stops[pair_idx + 1]
                        );
                    }
                    let specular_headroom = lumas[4] - lumas[2];
                    assert!(
                        specular_headroom >= MIN_SPECULAR_HEADROOM_LUMA_LSB,
                        "{log_kind:?} / {tm_label} / {path_label} ({row_label}): >1.0 highlights pre-clipped! luma(3.5)={:.2}, luma(1.0)={:.2}, lumas={lumas:?}",
                        lumas[4],
                        lumas[2]
                    );
                }
            }
        }
    }
}

#[test]
fn colorchecker_and_highlight_chart_matches_raw_scene_rec2020_still_grade_across_stocks() {
    let chart_plane = build_patch_grid_rec2020(
        &COLORCHECKER_AND_HDR_REC2020_PATCHES,
        CHART_COLS,
        CHART_ROWS,
    );

    for stock_id in [
        FilmStockId::Standard,
        FilmStockId::Golden200,
        FilmStockId::Tungsten800T,
        FilmStockId::ClassicBw,
    ] {
        let mut recipe = preset_for_stock(stock_id).recipe;
        recipe.grain_amount = 0.0;
        let recipe_json = recipe.to_json().expect("preset recipe serializes");

        let raw_still_recipe = prepare_reference_raw_still_recipe(&recipe, 0);
        let (still_raw_rgb, _backend) = grade_scene_rec2020_plane_owned_with_noise_or_fallback(
            chart_plane.clone(),
            CHART_WIDTH,
            CHART_HEIGHT,
            &raw_still_recipe,
            None,
            Some(stock_id),
            None,
        );

        for (log_kind, neg_transfer) in [
            (LogTransferKind::AppleLogBt2020, NegativeTransfer::AppleLog),
            (LogTransferKind::AcesCctAp1, NegativeTransfer::AcesCct),
            (LogTransferKind::Hlg10Bt2020, NegativeTransfer::Hlg10),
        ] {
            let rgb10 = encode_linear_rec2020_to_log_10bit(&chart_plane, log_kind);
            let clip_graded = develop_log_clip_frames(
                std::slice::from_ref(&rgb10),
                CHART_WIDTH,
                CHART_HEIGHT,
                log_kind,
                &recipe,
                Some(stock_id),
            )
            .expect("10-bit Log clip frame should grade");

            let clip_mean_delta = mean_abs_delta_lsb(&clip_graded[0], &still_raw_rgb);
            assert!(
                clip_mean_delta <= MAX_MEAN_PARITY_LSB,
                "{stock_id:?} / {log_kind:?} develop_log_clip_frames mean |delta| = {clip_mean_delta:.3} LSB exceeds {MAX_MEAN_PARITY_LSB} LSB"
            );

            let p010 =
                encode_rec2020_plane_to_p010(&chart_plane, CHART_WIDTH, CHART_HEIGHT, log_kind);
            let mut session = VideoDevelopSession::new(
                &recipe_json,
                Some(stock_id.id_str()),
                neg_transfer,
                CHART_WIDTH,
                CHART_HEIGHT,
            )
            .expect("P010 VideoDevelopSession should initialize");
            let p010_graded = develop_single_p010_frame_to_rgb8(&mut session, &p010, 0);

            // Compare 4:2:0 bilinear P010 output against un-subsampled 4:4:4 RAW still grade on
            // patch interiors (`PATCH_INNER_MARGIN_PX`), excluding the 1-px inter-patch bilinear
            // chroma transition seam.
            let p010_mean_delta = patch_interior_mean_abs_delta_lsb(
                &p010_graded,
                &still_raw_rgb,
                CHART_COLS,
                CHART_ROWS,
            );
            assert!(
                p010_mean_delta <= MAX_MEAN_PARITY_LSB,
                "{stock_id:?} / {log_kind:?} VideoDevelopSession::develop_p010 interior mean |delta| = {p010_mean_delta:.3} LSB exceeds {MAX_MEAN_PARITY_LSB} LSB"
            );
            if stock_id == FilmStockId::Standard {
                assert_p010_bilinear_chroma_seam_transition(&p010_graded, log_kind);
            }
        }
    }
}

fn assert_grain_evolves_deterministically(
    frames_rgb10: &[Vec<u16>],
    p010: &EncodedP010Buffer,
    grainy_recipe: &FilmRecipe,
) {
    let grainy_json = grainy_recipe.to_json().expect("grainy recipe JSON");
    let grainy_clip = develop_log_clip_frames(
        frames_rgb10,
        CHART_WIDTH,
        CHART_HEIGHT,
        LogTransferKind::AppleLogBt2020,
        grainy_recipe,
        Some(FilmStockId::Golden200),
    )
    .expect("grainy 3-frame clip should develop");
    assert_eq!(grainy_clip.len(), CONSECUTIVE_FRAME_COUNT);
    assert_ne!(
        grainy_clip[0], grainy_clip[1],
        "frame 0 and frame 1 grain must differ"
    );
    assert_ne!(
        grainy_clip[1], grainy_clip[2],
        "frame 1 and frame 2 grain must differ"
    );
    assert_ne!(
        grainy_clip[0], grainy_clip[2],
        "frame 0 and frame 2 grain must differ"
    );

    let grainy_repeat = develop_log_clip_frames(
        &frames_rgb10[..1],
        CHART_WIDTH,
        CHART_HEIGHT,
        LogTransferKind::AppleLogBt2020,
        grainy_recipe,
        Some(FilmStockId::Golden200),
    )
    .expect("repeat frame 0 should develop");
    assert_eq!(
        grainy_clip[0], grainy_repeat[0],
        "frame 0 grain must be deterministic"
    );

    let mut grainy_session = VideoDevelopSession::new(
        &grainy_json,
        Some("Golden200"),
        NegativeTransfer::AppleLog,
        CHART_WIDTH,
        CHART_HEIGHT,
    )
    .expect("grainy P010 session");
    let frame_zero = develop_single_p010_frame_to_rgb8(&mut grainy_session, p010, 0);
    let frame_one = develop_single_p010_frame_to_rgb8(&mut grainy_session, p010, 1);
    let frame_two = develop_single_p010_frame_to_rgb8(&mut grainy_session, p010, 2);
    assert_ne!(frame_zero, frame_one);
    assert_ne!(frame_one, frame_two);
    assert_ne!(frame_zero, frame_two);
}

fn assert_zero_grain_is_temporally_locked(
    frames_rgb10: &[Vec<u16>],
    p010: &EncodedP010Buffer,
    clean_recipe: &FilmRecipe,
) {
    let clean_json = clean_recipe.to_json().expect("clean recipe JSON");
    let clean_clip = develop_log_clip_frames(
        frames_rgb10,
        CHART_WIDTH,
        CHART_HEIGHT,
        LogTransferKind::AppleLogBt2020,
        clean_recipe,
        Some(FilmStockId::Golden200),
    )
    .expect("zero-grain 3-frame clip should develop");
    assert_eq!(
        clean_clip[0], clean_clip[1],
        "zero-grain frames 0 & 1 must be bit-identical"
    );
    assert_eq!(
        clean_clip[1], clean_clip[2],
        "zero-grain frames 1 & 2 must be bit-identical"
    );

    let mut clean_session = VideoDevelopSession::new(
        &clean_json,
        Some("Golden200"),
        NegativeTransfer::AppleLog,
        CHART_WIDTH,
        CHART_HEIGHT,
    )
    .expect("zero-grain P010 session");
    let locked_zero = develop_single_p010_frame_to_rgb8(&mut clean_session, p010, 0);
    let locked_one = develop_single_p010_frame_to_rgb8(&mut clean_session, p010, 1);
    let locked_two = develop_single_p010_frame_to_rgb8(&mut clean_session, p010, 2);
    assert_eq!(
        locked_zero, locked_one,
        "P010 zero-grain frames 0 & 1 must be bit-identical"
    );
    assert_eq!(
        locked_one, locked_two,
        "P010 zero-grain frames 1 & 2 must be bit-identical"
    );
}

#[test]
fn temporal_grain_evolves_across_frames_while_zero_grain_is_bit_identical() {
    let chart_plane = build_patch_grid_rec2020(
        &COLORCHECKER_AND_HDR_REC2020_PATCHES,
        CHART_COLS,
        CHART_ROWS,
    );
    let rgb10 = encode_linear_rec2020_to_log_10bit(&chart_plane, LogTransferKind::AppleLogBt2020);
    let p010 = encode_rec2020_plane_to_p010(
        &chart_plane,
        CHART_WIDTH,
        CHART_HEIGHT,
        LogTransferKind::AppleLogBt2020,
    );
    let frames_rgb10: Vec<Vec<u16>> = (0..CONSECUTIVE_FRAME_COUNT)
        .map(|_| rgb10.clone())
        .collect();

    let mut grainy_recipe = preset_for_stock(FilmStockId::Golden200).recipe;
    grainy_recipe.grain_amount = ACTIVE_TEST_GRAIN_AMOUNT;
    grainy_recipe.halation_amount = LOCKED_HALATION_AMOUNT;
    grainy_recipe.vignette_amount = LOCKED_VIGNETTE_AMOUNT;
    grainy_recipe.clarity = LOCKED_CLARITY_AMOUNT;
    assert_grain_evolves_deterministically(&frames_rgb10, &p010, &grainy_recipe);

    let mut clean_recipe = grainy_recipe;
    clean_recipe.grain_amount = 0.0;
    assert_zero_grain_is_temporally_locked(&frames_rgb10, &p010, &clean_recipe);
}

#[test]
fn wide_gamut_display_p3_and_non_simd_multiple_p010_tail_match_raw_still_pipeline() {
    let pixel_count = (ODD_TAIL_WIDTH * ODD_TAIL_HEIGHT) as usize;
    // Saturated wide-gamut Rec.2020 emerald-cyan patch outside sRGB but inside Display P3/Rec.2020.
    let wide_patch = [0.06_f32, 0.44_f32, 0.34_f32];
    let plane = vec![wide_patch; pixel_count];

    let mut p3_recipe = preset_for_stock(FilmStockId::Vivid400).recipe;
    p3_recipe.grain_amount = 0.0;
    p3_recipe.vignette_amount = 0.0;
    p3_recipe.color_space = filmic_engine::color_science::OutputColorSpace::DisplayP3;
    let p3_json = p3_recipe.to_json().expect("Display P3 recipe JSON");

    let raw_still_recipe = prepare_reference_raw_still_recipe(&p3_recipe, 0);
    let (still_p3, _backend) = grade_scene_rec2020_plane_owned_with_noise_or_fallback(
        plane.clone(),
        ODD_TAIL_WIDTH,
        ODD_TAIL_HEIGHT,
        &raw_still_recipe,
        None,
        Some(FilmStockId::Vivid400),
        None,
    );

    let p010 = encode_rec2020_plane_to_p010(
        &plane,
        ODD_TAIL_WIDTH,
        ODD_TAIL_HEIGHT,
        LogTransferKind::AcesCctAp1,
    );
    let mut session = VideoDevelopSession::new(
        &p3_json,
        Some("Vivid400"),
        NegativeTransfer::AcesCct,
        ODD_TAIL_WIDTH,
        ODD_TAIL_HEIGHT,
    )
    .expect("odd-width AcesCct P010 session");
    let graded_p010 = develop_single_p010_frame_to_rgb8(&mut session, &p010, 0);

    let mean_delta = mean_abs_delta_lsb(&graded_p010, &still_p3);
    assert!(
        mean_delta <= MAX_MEAN_PARITY_LSB,
        "Display P3 wide-gamut + SIMD scalar tail mean |delta| = {mean_delta:.3} LSB exceeds {MAX_MEAN_PARITY_LSB} LSB"
    );
}

#[test]
fn android_mediacodec_hlg10_decoded_frame_develops_through_scene_rec2020_including_quarter_turns() {
    use filmic_engine::{
        native_video_bridge::{
            DecodedFrameFormat, DecodedSampleBits, DecodedTransfer, DecodedYuvMatrix, RawYuvPlane,
            RawYuvPlanes, YuvSampleFormat, develop_decoded_frame_into_planes,
        },
        yuv_preview::YuvPlane,
    };

    const ROT_0_DEG: u16 = 0;
    const ROT_90_DEG: u16 = 90;
    const SDR_LUMA_MIN: u8 = 16;
    const SDR_LUMA_MAX: u8 = 235;

    let chart_plane = build_patch_grid_rec2020(
        &COLORCHECKER_AND_HDR_REC2020_PATCHES,
        CHART_COLS,
        CHART_ROWS,
    );
    let p010 = encode_rec2020_plane_to_p010(
        &chart_plane,
        CHART_WIDTH,
        CHART_HEIGHT,
        LogTransferKind::Hlg10Bt2020,
    );
    let mut recipe = preset_for_stock(FilmStockId::Tungsten800T).recipe;
    recipe.grain_amount = 0.0;
    let recipe_json = recipe.to_json().expect("Tungsten800T recipe JSON");

    for rotation_degrees in [ROT_0_DEG, ROT_90_DEG] {
        let format = DecodedFrameFormat {
            width: CHART_WIDTH,
            height: CHART_HEIGHT,
            bits: DecodedSampleBits::TenInSixteen,
            matrix: DecodedYuvMatrix::Bt2020,
            full_range: false,
            transfer: DecodedTransfer::Hlg10Bt2020,
            rotation_degrees,
        };
        let (out_w, out_h) = format.upright_dimensions();
        let out_pixels = (out_w as usize) * (out_h as usize);
        let mut out_y = vec![0_u8; out_pixels];
        let mut out_uv = vec![0_u8; out_pixels / CHROMA_SUBSAMPLE];
        let raw_planes = RawYuvPlanes {
            y: RawYuvPlane {
                ptr: out_y.as_mut_ptr(),
                len: out_y.len(),
                row_stride: out_w as usize,
                pixel_stride: 1,
            },
            u: RawYuvPlane {
                ptr: out_uv.as_mut_ptr(),
                len: out_uv.len(),
                row_stride: out_w as usize,
                pixel_stride: CHROMA_SUBSAMPLE,
            },
            v: None,
        };
        // SAFETY: `out_y` and `out_uv` are live, exclusively owned buffers for the call.
        let ok = unsafe {
            develop_decoded_frame_into_planes(
                [
                    YuvPlane {
                        data: &p010.y,
                        row_stride: p010.y_stride,
                        pixel_stride: P010_BYTES_PER_SAMPLE,
                    },
                    YuvPlane {
                        data: &p010.uv,
                        row_stride: p010.uv_stride,
                        pixel_stride: CHROMA_SUBSAMPLE * P010_BYTES_PER_SAMPLE,
                    },
                    YuvPlane {
                        data: &p010.uv[P010_BYTES_PER_SAMPLE..],
                        row_stride: p010.uv_stride,
                        pixel_stride: CHROMA_SUBSAMPLE * P010_BYTES_PER_SAMPLE,
                    },
                ],
                &format,
                &recipe_json,
                Some("Cinestill800T"),
                0,
                (out_w, out_h, YuvSampleFormat::Sdr8),
                raw_planes,
            )
        };
        assert!(
            ok,
            "HLG10 MediaCodec develop failed at rot={rotation_degrees}"
        );
        assert!(
            out_y
                .iter()
                .all(|&b| (SDR_LUMA_MIN..=SDR_LUMA_MAX).contains(&b)),
            "SDR NV12 output luma must stay in 16..=235"
        );
        assert!(out_y.iter().any(|&b| b != out_y[0]));
    }
}
