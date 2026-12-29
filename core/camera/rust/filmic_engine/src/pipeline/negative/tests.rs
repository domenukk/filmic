use std::io::Cursor;

use super::*;
use crate::pipeline::{
    dng::{DngExportOptions, export_dng_with_options},
    dng_opcode::{
        DNG_OPCODE_GAIN_MAP_ID, ILLUMINANT_D65_MARKER, RAWLOADER_DEFAULT_XYZ_TO_CAM,
        parse_dng_opcode_list_gain_maps,
    },
};

/// Even mosaic size used by the decode tests.
const SIZE: PixelSize = PixelSize {
    width: 8,
    height: 6,
};
/// A different size for mismatch tests.
const OTHER_SIZE: PixelSize = PixelSize {
    width: 6,
    height: 6,
};
/// Sample step so neighbouring samples differ.
const SAMPLE_STEP: u16 = 997;
/// Per-frame offsets of the burst test; their average is [`BURST_MEAN_OFFSET`].
const BURST_OFFSETS: [u16; 3] = [100, 200, 600];
/// Mean of [`BURST_OFFSETS`].
const BURST_MEAN_OFFSET: u16 = 300;
/// Bytes per little-endian 16-bit sample.
const BYTES_PER_SAMPLE: usize = 2;
/// Bytes that are not a RAW file.
const NOT_A_RAW: &[u8] = b"definitely not a raw file";

fn samples(size: PixelSize, offset: u16) -> Vec<u16> {
    (0u16..)
        .take(usize::try_from(size.pixel_count()).expect("fits"))
        .map(|index| index.wrapping_mul(SAMPLE_STEP) % (u16::MAX / 2) + offset)
        .collect()
}

fn dng_bytes(cfa: BayerCfa, size: PixelSize, data: &[u16]) -> Vec<u8> {
    let le: Vec<u8> = data.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut cursor = Cursor::new(Vec::new());
    let options = DngExportOptions {
        cfa,
        ..DngExportOptions::default()
    };
    export_dng_with_options(&mut cursor, &le, size, &options).expect("export DNG");
    cursor.into_inner()
}

fn mosaic(cfa: BayerCfa, size: PixelSize, offset: u16) -> RawMosaic {
    RawMosaic {
        size,
        cfa,
        samples: samples(size, offset),
        dng_noise: None,
        scene_linear: None,
    }
}

#[test]
fn every_bayer_layout_decodes_with_its_cfa_and_samples() {
    for cfa in BayerCfa::ALL {
        let data = samples(SIZE, 0);
        let decoded = decode_raw_image(&dng_bytes(cfa, SIZE, &data)).expect("decode");
        let negative = normalized_mosaic(decoded).expect("normalize");
        assert_eq!(negative.cfa, cfa);
        assert_eq!(negative.size, SIZE);
        // White level 65535 and black level 0 make normalization the identity.
        assert_eq!(negative.samples, data, "{cfa:?}");
    }
}

#[test]
fn garbage_bytes_fail_to_decode() {
    let err = decode_raw_image(NOT_A_RAW).expect_err("not a RAW");
    assert_eq!(err.kind, CaptureErrorKind::Decode);
}

#[test]
fn burst_merge_averages_matching_frames() {
    let frames = BURST_OFFSETS
        .iter()
        .map(|&offset| mosaic(BayerCfa::Gbrg, SIZE, offset))
        .collect();
    let merged = merge_mosaics(frames).expect("merge");
    assert_eq!(merged.cfa, BayerCfa::Gbrg);
    assert_eq!(merged.samples, samples(SIZE, BURST_MEAN_OFFSET));
}

#[test]
fn burst_merge_rejects_mismatched_or_empty_bursts() {
    let err = merge_mosaics(Vec::new()).expect_err("empty");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
    let err = merge_mosaics(vec![
        mosaic(BayerCfa::Rggb, SIZE, 0),
        mosaic(BayerCfa::Rggb, OTHER_SIZE, 0),
    ])
    .expect_err("size mismatch");
    assert_eq!(err.kind, CaptureErrorKind::DimensionMismatch);
    let err = merge_mosaics(vec![
        mosaic(BayerCfa::Rggb, SIZE, 0),
        mosaic(BayerCfa::Bggr, SIZE, 0),
    ])
    .expect_err("cfa mismatch");
    assert_eq!(err.kind, CaptureErrorKind::CfaMismatch);
}

#[test]
fn alignment_puts_red_samples_on_the_rggb_red_sites() {
    for cfa in BayerCfa::ALL {
        let negative = mosaic(cfa, SIZE, 0);
        let aligned = negative.align_to_rggb().expect("align");
        assert_eq!(aligned.stored_size, SIZE);
        assert_eq!(aligned.aligned_size, aligned.alignment.display_size(SIZE));
        let aligned_samples: Vec<u16> = aligned
            .samples_le
            .as_chunks::<BYTES_PER_SAMPLE>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        for y in 0..aligned.aligned_size.height {
            for x in 0..aligned.aligned_size.width {
                let (sx, sy) = aligned.alignment.stored_pixel(x, y, SIZE);
                let stored_index = (sy * SIZE.width + sx) as usize;
                let aligned_index = (y * aligned.aligned_size.width + x) as usize;
                assert_eq!(
                    aligned_samples[aligned_index],
                    negative.samples[stored_index]
                );
                assert_eq!(
                    cfa.color_at(sy, sx),
                    BayerCfa::Rggb.color_at(y, x),
                    "{cfa:?}"
                );
            }
        }
        assert_eq!(negative.to_le_bytes().len(), aligned.samples_le.len());
    }
}

#[test]
fn camera_to_srgb_matrix_transforms_calibrated_dng_and_skips_synthetic_default() {
    let default_dng_matrix = [
        RAWLOADER_DEFAULT_XYZ_TO_CAM[0],
        RAWLOADER_DEFAULT_XYZ_TO_CAM[1],
        RAWLOADER_DEFAULT_XYZ_TO_CAM[2],
        [0.0, 0.0, 0.0],
    ];
    assert!(
        compute_camera_to_srgb_matrix(&default_dng_matrix).is_none(),
        "rawloader default fallback DNG matrix must be skipped for synthetic sRGB DNGs"
    );

    // Cuttlefish / Android Camera2 D50 ColorMatrix1:
    // [3209/1024, -1655/1024, -502/1024; -1002/1024, 1962/1024, 34/1024; 73/1024, -234/1024, 1438/1024]
    let cuttlefish_xyz_to_cam = [
        [3209.0 / 1024.0, -1655.0 / 1024.0, -502.0 / 1024.0],
        [-1002.0 / 1024.0, 1962.0 / 1024.0, 34.0 / 1024.0],
        [73.0 / 1024.0, -234.0 / 1024.0, 1438.0 / 1024.0],
        [0.0, 0.0, 0.0],
    ];
    let cam_to_srgb = compute_camera_to_srgb_matrix(&cuttlefish_xyz_to_cam)
        .expect("calibrated camera ColorMatrix1 must produce a valid cam_to_srgb matrix");
    for (row_idx, row) in cam_to_srgb.iter().enumerate() {
        let row_sum: f32 = row.iter().sum();
        assert!(
            (row_sum - 1.0).abs() < 2e-3,
            "row {row_idx} sum {row_sum} must preserve neutral white [1, 1, 1]"
        );
    }

    let mut neutral_mosaic = vec![32_768u16; 16];
    apply_camera_to_srgb_on_mosaic(4, 4, BayerCfa::Rggb, &cam_to_srgb, &mut neutral_mosaic);
    let expected_srgb_mid = linear_to_srgb_scalar(32_768.0 / 65_535.0) * 65_535.0;
    for &sample in &neutral_mosaic {
        assert!(
            (f32::from(sample) - expected_srgb_mid).abs() <= 64.0,
            "sample {sample} differed from expected sRGB mid-gray {expected_srgb_mid}"
        );
    }
}

#[test]
fn d65_camera_matrix_and_unclipped_wb_preserve_warm_highlights_and_baseline_exposure() {
    // Typical smartphone D65 ColorMatrix2 (CalibrationIlluminant2 = 21 / D65), where overlapping
    // sensor dye filters have positive sRGB->Cam crosstalk and cam_to_srgb has negative off-diagonals:
    let d65_xyz_to_cam = [
        [2.524, -1.008, -0.362],
        [-0.551, 1.436, 0.080],
        [-0.004, 0.019, 0.904],
        [0.0, 0.0, ILLUMINANT_D65_MARKER],
    ];
    let cam_to_srgb = compute_camera_to_srgb_matrix(&d65_xyz_to_cam)
        .expect("D65 ColorMatrix2 must invert against SRGB_TO_XYZ_D65");
    for (row_idx, row) in cam_to_srgb.iter().enumerate() {
        let sum: f32 = row.iter().sum();
        assert!(
            (sum - 1.0).abs() < 2e-3,
            "D65 row {row_idx} sum {sum} must preserve neutral white"
        );
    }

    // Warm sunlit skin/wall highlight in RGGB: R_raw = 39321 (0.60), G_raw = 32768 (0.50),
    // B_raw = 18350 (0.28) with daylight wb_coeffs = [2.1, 1.0, 1.5, NaN].
    // Previously, normalize_raw_mosaic clamped R * 2.1 = 1.26 to u16::MAX (1.0) before
    // cam_to_srgb, causing the negative G and B cross-terms to pull Red down.
    let raw_bytes = dng_bytes(
        BayerCfa::Rggb,
        PixelSize {
            width: 4,
            height: 4,
        },
        &[
            39_321, 32_768, 39_321, 32_768, //
            32_768, 18_350, 32_768, 18_350, //
            39_321, 32_768, 39_321, 32_768, //
            32_768, 18_350, 32_768, 18_350,
        ],
    );
    let mut raw_image = decode_raw_image(&raw_bytes).expect("decode synthetic RGGB DNG");
    raw_image.wb_coeffs = [2.1, 1.0, 1.5, f32::NAN];
    raw_image.xyz_to_cam = d65_xyz_to_cam;
    let base_mosaic = normalized_mosaic(raw_image.clone()).expect("normalize warm highlight");
    let r_sample = base_mosaic.samples[0];
    let g_sample = base_mosaic.samples[1];
    let b_sample = base_mosaic.samples[5];
    assert!(
        r_sample > g_sample && g_sample > b_sample,
        "warm highlight must stay warm (R > G > B), got R={r_sample}, G={g_sample}, B={b_sample}"
    );

    // Positive BaselineExposure (+0.85 EV) must brighten midtones smoothly.
    let mut mid_image = decode_raw_image(&dng_bytes(
        BayerCfa::Rggb,
        PixelSize {
            width: 4,
            height: 4,
        },
        &[16_384; 16],
    ))
    .expect("decode midtone DNG");
    mid_image.xyz_to_cam = d65_xyz_to_cam;
    let unboosted = normalized_mosaic(mid_image.clone()).expect("unboosted");
    mid_image.xyz_to_cam[3][0] = 0.85;
    let boosted = normalized_mosaic(mid_image).expect("boosted with +0.85 EV BaselineExposure");
    assert!(
        boosted.samples[0] > unboosted.samples[0] + 4_000,
        "BaselineExposure +0.85 EV must brighten midtones: boosted={} vs unboosted={}",
        boosted.samples[0],
        unboosted.samples[0]
    );
}

fn decode_and_normalize_4x4_rggb_patch(
    r_raw: u16,
    g_raw: u16,
    b_raw: u16,
    wb_coeffs: [f32; 4],
    xyz_to_cam: [[f32; 3]; 4],
) -> (u16, u16, u16) {
    let raw_bytes = dng_bytes(
        BayerCfa::Rggb,
        PixelSize {
            width: 4,
            height: 4,
        },
        &[
            r_raw, g_raw, r_raw, g_raw, //
            g_raw, b_raw, g_raw, b_raw, //
            r_raw, g_raw, r_raw, g_raw, //
            g_raw, b_raw, g_raw, b_raw,
        ],
    );
    let mut raw_image = decode_raw_image(&raw_bytes).expect("decode 4x4 RGGB patch DNG");
    raw_image.wb_coeffs = wb_coeffs;
    raw_image.xyz_to_cam = xyz_to_cam;
    let mosaic = normalized_mosaic(raw_image).expect("normalize 4x4 RGGB patch");
    (mosaic.samples[0], mosaic.samples[1], mosaic.samples[5])
}

#[test]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::similar_names,
    reason = "clamped [0.0, 1.0] * 65535.0 fits in u16; channel test variables share prefixes"
)]
fn clipped_bright_spots_and_sky_never_turn_pink_under_daylight_wb() {
    let d65_xyz_to_cam = [
        [2.524, -1.008, -0.362],
        [-0.551, 1.436, 0.080],
        [-0.004, 0.019, 0.904],
        [0.35, 0.0, ILLUMINANT_D65_MARKER],
    ];
    let wb_r = 2.1_f32;
    let wb_g = 1.0_f32;
    let wb_b = 1.7_f32;
    let wb_coeffs = [wb_r, wb_g, wb_b, f32::NAN];

    // 1. Neutral highlights from 1.0x up to 2.5x sensor white:
    for exposure in [1.0_f32, 1.25, 1.50, 1.85, 2.25] {
        let r_raw = ((exposure / wb_r).clamp(0.0, 1.0) * 65_535.0).round() as u16;
        let g_raw = ((exposure / wb_g).clamp(0.0, 1.0) * 65_535.0).round() as u16;
        let b_raw = ((exposure / wb_b).clamp(0.0, 1.0) * 65_535.0).round() as u16;
        let (r_u16, g_u16, b_u16) =
            decode_and_normalize_4x4_rggb_patch(r_raw, g_raw, b_raw, wb_coeffs, d65_xyz_to_cam);
        let r_out = i32::from(r_u16);
        let g_out = i32::from(g_u16);
        let b_out = i32::from(b_u16);
        assert!(
            (r_out - g_out).abs() <= 64 && (b_out - g_out).abs() <= 64,
            "neutral highlight at {exposure}x must stay neutral white (got R={r_out}, G={g_out}, B={b_out})"
        );
    }

    // 2. Bright blue sky where Green clips on the sensor (R_raw = 0.60, G_raw = 1.00, B_raw = 0.85):
    let sky_r = (0.60_f32 * 65_535.0).round() as u16;
    let sky_b = (0.85_f32 * 65_535.0).round() as u16;
    let (sky_r_out, sky_g_out, sky_b_out) =
        decode_and_normalize_4x4_rggb_patch(sky_r, 65_535, sky_b, wb_coeffs, d65_xyz_to_cam);
    assert!(
        sky_b_out >= sky_g_out && sky_g_out >= sky_r_out,
        "bright blue sky with clipped Green must stay blue/cyan (B >= G >= R), never pink: got R={sky_r_out}, G={sky_g_out}, B={sky_b_out}"
    );

    // 3. Overexposed sky where both Green and Blue clip on the sensor (R_raw = 0.78, G_raw = 1.00, B_raw = 1.00):
    let clip_sky_r = (0.78_f32 * 65_535.0).round() as u16;
    let (cs_r, cs_g, cs_b) =
        decode_and_normalize_4x4_rggb_patch(clip_sky_r, 65_535, 65_535, wb_coeffs, d65_xyz_to_cam);
    assert!(
        cs_b >= cs_r && cs_g >= cs_r,
        "clipped sky must never invert Red above Green/Blue: got R={cs_r}, G={cs_g}, B={cs_b}"
    );
}

#[test]
fn opcode_list_2_gain_map_corrects_lens_shading_vignette() {
    // Build a big-endian OpcodeList2 containing 1 GainMap opcode (ID = 9) over a 4x4 mosaic
    // with 2x2 grid gains: top-left = 2.0x, top-right = 2.0x, bottom-left = 2.0x, bottom-right = 2.0x.
    let mut opcode_list = Vec::new();
    opcode_list.extend_from_slice(&1_u32.to_be_bytes()); // 1 opcode
    opcode_list.extend_from_slice(&DNG_OPCODE_GAIN_MAP_ID.to_be_bytes()); // opcode_id = 9
    opcode_list.extend_from_slice(&0x0103_0000_u32.to_be_bytes()); // version
    opcode_list.extend_from_slice(&0_u32.to_be_bytes()); // flags
    let param_bytes_len: u32 = 76 + 4 * 4;
    opcode_list.extend_from_slice(&param_bytes_len.to_be_bytes());
    opcode_list.extend_from_slice(&0_u32.to_be_bytes()); // top = 0
    opcode_list.extend_from_slice(&0_u32.to_be_bytes()); // left = 0
    opcode_list.extend_from_slice(&4_u32.to_be_bytes()); // bottom = 4
    opcode_list.extend_from_slice(&4_u32.to_be_bytes()); // right = 4
    opcode_list.extend_from_slice(&0_u32.to_be_bytes()); // plane = 0
    opcode_list.extend_from_slice(&1_u32.to_be_bytes()); // planes = 1
    opcode_list.extend_from_slice(&1_u32.to_be_bytes()); // row_pitch = 1
    opcode_list.extend_from_slice(&1_u32.to_be_bytes()); // col_pitch = 1
    opcode_list.extend_from_slice(&2_u32.to_be_bytes()); // points_v = 2
    opcode_list.extend_from_slice(&2_u32.to_be_bytes()); // points_h = 2
    opcode_list.extend_from_slice(&1.0_f64.to_be_bytes()); // spacing_v
    opcode_list.extend_from_slice(&1.0_f64.to_be_bytes()); // spacing_h
    opcode_list.extend_from_slice(&0.0_f64.to_be_bytes()); // origin_v
    opcode_list.extend_from_slice(&0.0_f64.to_be_bytes()); // origin_h
    opcode_list.extend_from_slice(&1_u32.to_be_bytes()); // map_planes = 1
    for _ in 0..4 {
        opcode_list.extend_from_slice(&2.0_f32.to_be_bytes());
    }

    let parsed_maps = parse_dng_opcode_list_gain_maps(&opcode_list);
    assert_eq!(parsed_maps.len(), 1);
    assert!((parsed_maps[0].sample_gain(0, 0) - 2.0).abs() < 1e-5);
    assert!((parsed_maps[0].sample_gain(3, 3) - 2.0).abs() < 1e-5);
}

#[test]
fn sub_ifd_baseline_exposure_is_extracted_and_boosts_raw() {
    use crate::pipeline::dng_opcode::extract_dng_tiff_metadata;

    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"II\x2A\x00");
    bytes.extend_from_slice(&8_u32.to_le_bytes()); // IFD0 offset = 8

    // IFD 0: 1 entry (SubIFDs = 0x014A, type 4 = LONG, count 1, offset = 26)
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&0x014A_u16.to_le_bytes());
    bytes.extend_from_slice(&4_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    bytes.extend_from_slice(&26_u32.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());

    // SubIFD at offset 26: 1 entry (BaselineExposure = 0xC62A, type 10 = SRATIONAL, count 1, offset = 44)
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&0xC62A_u16.to_le_bytes());
    bytes.extend_from_slice(&10_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    bytes.extend_from_slice(&44_u32.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());

    // Offset 44: SRATIONAL numerator = 125, denominator = 100 (1.25 EV)
    bytes.extend_from_slice(&125_i32.to_le_bytes());
    bytes.extend_from_slice(&100_i32.to_le_bytes());

    let meta = extract_dng_tiff_metadata(&bytes);
    assert_eq!(meta.baseline_exposure_ev, Some(1.25));
}

/// Side length of the synthetic Quad-Bayer test mosaics (one 4×4 super-block grid of 4×4).
const QUAD_TEST_DIM: usize = 16;
/// Flat green sensor level of the synthetic Quad-Bayer scenes (DN).
const QUAD_GREEN_DN: u16 = 302;
/// Flat blue sensor level of the synthetic Quad-Bayer scenes (DN).
const QUAD_BLUE_DN: u16 = 143;
/// Flat red sensor level of the synthetic Quad-Bayer scenes (DN).
const QUAD_RED_DN: u16 = 250;
/// Scale applied to the flat levels for the 16-bit DNG round trip.
const QUAD_DNG_LEVEL_SCALE: u16 = 100;
/// 10-bit sensor black level used by the in-memory remosaic test.
const QUAD_BLACK_DN: u16 = 64;
/// 10-bit sensor white level used by the in-memory remosaic test.
const QUAD_WHITE_DN: u16 = 1023;
/// Border (pixels) excluded from the remosaic comparison (mirrored-edge interpolation).
const QUAD_COMPARE_MARGIN: usize = 2;
/// Maximum allowed remosaic error on flat colour fields (DN).
const QUAD_MAX_ERROR_DN: i32 = 1;
/// Flat level of the neutral (grey) rejection scene (DN).
const QUAD_FLAT_GREY_DN: u16 = 512;
/// Seed of the deterministic noise generator used by the rejection scene.
const QUAD_NOISE_SEED: u32 = 0x1234_5678;
/// Numerical Recipes LCG multiplier.
const LCG_MULTIPLIER: u32 = 1_664_525;
/// Numerical Recipes LCG increment.
const LCG_INCREMENT: u32 = 1_013_904_223;
/// Bits shifted out of the LCG state to obtain the noise sample.
const QUAD_NOISE_SHIFT: u32 = 26;

fn flat_level(color: CfaColor, scale: u16) -> u16 {
    match color {
        CfaColor::Green => QUAD_GREEN_DN * scale,
        CfaColor::Blue => QUAD_BLUE_DN * scale,
        CfaColor::Red => QUAD_RED_DN * scale,
    }
}

/// Flat colour field laid out as an un-remosaiced Quad-Bayer mosaic.
fn quad_bayer_flat_field(cfa: BayerCfa, scale: u16) -> Vec<u16> {
    (0..QUAD_TEST_DIM * QUAD_TEST_DIM)
        .map(|i| {
            let (r, c) = (i / QUAD_TEST_DIM, i % QUAD_TEST_DIM);
            // 2×2 super-pixels share one colour filter: phase ((r >> 1) & 1, (c >> 1) & 1).
            flat_level(cfa.cell()[(((r >> 1) & 1) << 1) | ((c >> 1) & 1)], scale)
        })
        .collect()
}

/// The same flat colour field laid out as a standard 2×2 Bayer mosaic.
fn standard_bayer_flat_field(cfa: BayerCfa, scale: u16) -> Vec<u16> {
    (0..QUAD_TEST_DIM * QUAD_TEST_DIM)
        .map(|i| {
            let (r, c) = (i / QUAD_TEST_DIM, i % QUAD_TEST_DIM);
            flat_level(cfa.cell()[((r & 1) << 1) | (c & 1)], scale)
        })
        .collect()
}

fn assert_interior_matches(got: &[u16], expected: &[u16]) {
    for r in QUAD_COMPARE_MARGIN..(QUAD_TEST_DIM - QUAD_COMPARE_MARGIN) {
        for c in QUAD_COMPARE_MARGIN..(QUAD_TEST_DIM - QUAD_COMPARE_MARGIN) {
            let g = i32::from(got[r * QUAD_TEST_DIM + c]);
            let e = i32::from(expected[r * QUAD_TEST_DIM + c]);
            assert!(
                (g - e).abs() <= QUAD_MAX_ERROR_DN * i32::from(QUAD_DNG_LEVEL_SCALE),
                "remosaiced sample at ({r},{c}) got {g}, expected {e}"
            );
        }
    }
}

#[test]
fn quad_bayer_mosaic_is_detected_and_remosaiced_to_standard_2x2_bayer() {
    let (width, height) = (QUAD_TEST_DIM, QUAD_TEST_DIM);
    let cfa = BayerCfa::Gbrg; // [G, B, R, G]
    let mut quad_samples = quad_bayer_flat_field(cfa, 1);
    let std_samples = standard_bayer_flat_field(cfa, 1);

    assert!(is_quad_bayer_mosaic(width, height, cfa, &quad_samples));
    assert!(!is_quad_bayer_mosaic(width, height, cfa, &std_samples));

    remosaic_quad_bayer_in_place(
        width,
        height,
        cfa,
        [QUAD_BLACK_DN; 4],
        [QUAD_WHITE_DN; 4],
        &mut quad_samples,
    );

    // Once remosaiced, it is a standard 2x2 Bayer mosaic (idempotent) and matches std_samples!
    assert!(!is_quad_bayer_mosaic(width, height, cfa, &quad_samples));
    for r in QUAD_COMPARE_MARGIN..(height - QUAD_COMPARE_MARGIN) {
        for c in QUAD_COMPARE_MARGIN..(width - QUAD_COMPARE_MARGIN) {
            let got = i32::from(quad_samples[r * width + c]);
            let exp = i32::from(std_samples[r * width + c]);
            assert!(
                (got - exp).abs() <= QUAD_MAX_ERROR_DN,
                "remosaiced sample at ({r},{c}) got {got}, expected {exp}"
            );
        }
    }
}

#[test]
fn quad_bayer_detector_rejects_small_unaligned_and_short_buffers() {
    let cfa = BayerCfa::Rggb;
    let quad = quad_bayer_flat_field(cfa, 1);
    // Too small: below the minimum detector size.
    let small = QUAD_TEST_DIM / 2;
    assert!(!is_quad_bayer_mosaic(small, small, cfa, &quad));
    // Not a multiple of the 4×4 super-block.
    assert!(!is_quad_bayer_mosaic(
        QUAD_TEST_DIM - 2,
        QUAD_TEST_DIM,
        cfa,
        &quad
    ));
    // Buffer shorter than width × height.
    assert!(!is_quad_bayer_mosaic(
        QUAD_TEST_DIM,
        QUAD_TEST_DIM,
        cfa,
        &quad[..quad.len() - 1]
    ));
}

#[test]
fn quad_bayer_detector_ignores_noisy_standard_bayer_and_flat_grey() {
    let cfa = BayerCfa::Bggr;
    let mut state = QUAD_NOISE_SEED;
    let noisy_standard: Vec<u16> = standard_bayer_flat_field(cfa, 1)
        .into_iter()
        .map(|level| {
            state = state
                .wrapping_mul(LCG_MULTIPLIER)
                .wrapping_add(LCG_INCREMENT);
            level + u16::try_from(state >> QUAD_NOISE_SHIFT).expect("6-bit noise fits u16")
        })
        .collect();
    assert!(!is_quad_bayer_mosaic(
        QUAD_TEST_DIM,
        QUAD_TEST_DIM,
        cfa,
        &noisy_standard
    ));
    let flat_grey = vec![QUAD_FLAT_GREY_DN; QUAD_TEST_DIM * QUAD_TEST_DIM];
    assert!(!is_quad_bayer_mosaic(
        QUAD_TEST_DIM,
        QUAD_TEST_DIM,
        cfa,
        &flat_grey
    ));
}

#[test]
fn decoding_a_quad_bayer_dng_remosaics_it_to_standard_bayer() {
    let size = PixelSize {
        width: u32::try_from(QUAD_TEST_DIM).expect("fits"),
        height: u32::try_from(QUAD_TEST_DIM).expect("fits"),
    };
    let cfa = BayerCfa::Rggb;
    let quad = quad_bayer_flat_field(cfa, QUAD_DNG_LEVEL_SCALE);
    let image = decode_raw_image(&dng_bytes(cfa, size, &quad)).expect("decode quad DNG");
    let RawImageData::Integer(decoded) = image.data else {
        panic!("DNG decodes to integer samples");
    };
    assert_interior_matches(
        &decoded,
        &standard_bayer_flat_field(cfa, QUAD_DNG_LEVEL_SCALE),
    );
}

#[test]
fn corrupt_and_truncated_root_tiff_headers_fail_cleanly_without_rawloader_panic() {
    let cases: &[(&str, &[u8])] = &[
        ("empty", b""),
        ("short_le", b"II*\0"),
        ("short_be", b"MM\0*"),
        ("le_ifd0_inside_header", b"II*\0\x04\x00\x00\x00"),
        ("be_ifd0_inside_header", b"MM\0*\x00\x00\x00\x02"),
        ("le_ifd0_past_eof", b"II*\0\x00\x10\x00\x00"),
        ("be_ifd0_past_eof", b"MM\0*\x00\x00\x10\x00"),
        (
            "le_truncated_entries",
            b"II*\0\x08\x00\x00\x00\x05\x00\x00\x01\x04\x00",
        ),
        (
            "be_truncated_entries",
            b"MM\0*\x00\x00\x00\x08\x00\x05\x01\x00\x00\x04",
        ),
    ];
    for &(label, buf) in cases {
        let err = decode_raw_image(buf).expect_err(label);
        assert_eq!(err.kind, CaptureErrorKind::Decode, "{label}");
        assert!(
            !err.detail.contains("panicked"),
            "case '{label}' must fail pre-validation cleanly without rawloader panic: {}",
            err.detail
        );
    }
}

const MATRIX_STD_A: [crate::pipeline::dng::Srational; 9] = [
    crate::pipeline::dng::Srational(13_020, 10_000),
    crate::pipeline::dng::Srational(-6_210, 10_000),
    crate::pipeline::dng::Srational(-1_180, 10_000),
    crate::pipeline::dng::Srational(-3_520, 10_000),
    crate::pipeline::dng::Srational(11_680, 10_000),
    crate::pipeline::dng::Srational(2_080, 10_000),
    crate::pipeline::dng::Srational(-490, 10_000),
    crate::pipeline::dng::Srational(1_540, 10_000),
    crate::pipeline::dng::Srational(6_180, 10_000),
];
const MATRIX_D65: [crate::pipeline::dng::Srational; 9] = [
    crate::pipeline::dng::Srational(11_240, 10_000),
    crate::pipeline::dng::Srational(-4_810, 10_000),
    crate::pipeline::dng::Srational(-920, 10_000),
    crate::pipeline::dng::Srational(-3_110, 10_000),
    crate::pipeline::dng::Srational(11_320, 10_000),
    crate::pipeline::dng::Srational(2_010, 10_000),
    crate::pipeline::dng::Srational(-380, 10_000),
    crate::pipeline::dng::Srational(1_320, 10_000),
    crate::pipeline::dng::Srational(5_490, 10_000),
];
const FORWARD_STD_A: [crate::pipeline::dng::Srational; 9] = [
    crate::pipeline::dng::Srational(4_360, 10_000),
    crate::pipeline::dng::Srational(3_850, 10_000),
    crate::pipeline::dng::Srational(1_430, 10_000),
    crate::pipeline::dng::Srational(2_225, 10_000),
    crate::pipeline::dng::Srational(7_169, 10_000),
    crate::pipeline::dng::Srational(606, 10_000),
    crate::pipeline::dng::Srational(139, 10_000),
    crate::pipeline::dng::Srational(971, 10_000),
    crate::pipeline::dng::Srational(7_142, 10_000),
];
const FORWARD_D65: [crate::pipeline::dng::Srational; 9] = [
    crate::pipeline::dng::Srational(4_520, 10_000),
    crate::pipeline::dng::Srational(3_710, 10_000),
    crate::pipeline::dng::Srational(1_412, 10_000),
    crate::pipeline::dng::Srational(2_310, 10_000),
    crate::pipeline::dng::Srational(7_080, 10_000),
    crate::pipeline::dng::Srational(610, 10_000),
    crate::pipeline::dng::Srational(160, 10_000),
    crate::pipeline::dng::Srational(990, 10_000),
    crate::pipeline::dng::Srational(7_102, 10_000),
];
const NEUTRAL_AS_SHOT: [crate::pipeline::dng::Urational; 3] = [
    crate::pipeline::dng::Urational(4_850, 10_000),
    crate::pipeline::dng::Urational(10_000, 10_000),
    crate::pipeline::dng::Urational(6_120, 10_000),
];

fn build_parity_test_filmic_dng(
    cfa: BayerCfa,
    compression: crate::pipeline::dng::DngCompressionMode,
    with_forward_matrix: bool,
) -> Vec<u8> {
    use crate::pipeline::dng::{
        CaptureAcquisition, LensShadingGrid, SensorBlackLevels, SensorDngMetadata,
        sensor_dng::{PostRawExposureMetadata, write_mosaic_dng_with_post_raw_exposure},
    };

    const PARITY_W: u32 = 96;
    const PARITY_H: u32 = 72;
    const WHITE_LVL: u32 = 16_383;
    const SHADING_ROWS: u32 = 3;
    const SHADING_COLS: u32 = 3;

    let size = PixelSize {
        width: PARITY_W,
        height: PARITY_H,
    };
    let raw_le: Vec<u8> = (0..(PARITY_W * PARITY_H))
        .flat_map(|idx| {
            let v = 1024_u16 + u16::try_from((idx * 173) % 14_500).expect("fits u16");
            v.to_le_bytes()
        })
        .collect();
    let shading_gains: Vec<f32> = (0_u16..u16::try_from(SHADING_ROWS * SHADING_COLS * 4).unwrap())
        .map(|i| 1.0 + f32::from(i) * 0.025)
        .collect();

    let meta = SensorDngMetadata {
        make: "Google",
        model: "Pixel 9 Pro",
        unique_camera_model: "Google Pixel 9 Pro",
        capture_time: None,
        acquisition: CaptureAcquisition::default(),
        cfa,
        orientation: TiffOrientation::RightTop,
        black_levels: SensorBlackLevels::CfaQuad([1020.0, 1024.0, 1028.0, 1032.0]),
        camera_white_level: Some(WHITE_LVL),
        default_crop: Some(PixelRect {
            x: 4,
            y: 4,
            width: PARITY_W - 8,
            height: PARITY_H - 8,
        }),
        color_matrix_1: Some(MATRIX_STD_A),
        color_matrix_2: Some(MATRIX_D65),
        forward_matrix_1: with_forward_matrix.then_some(FORWARD_STD_A),
        forward_matrix_2: with_forward_matrix.then_some(FORWARD_D65),
        calibration_illuminant_1: Some(17),
        calibration_illuminant_2: Some(21),
        as_shot_neutral: Some(NEUTRAL_AS_SHOT),
        lens_shading: Some(LensShadingGrid {
            rows: SHADING_ROWS,
            cols: SHADING_COLS,
            rggb_gains: &shading_gains,
        }),
        xmp_packet: None,
        compression,
    };
    let mut dng = Vec::new();
    write_mosaic_dng_with_post_raw_exposure(
        &mut dng,
        &raw_le,
        size,
        &meta,
        PostRawExposureMetadata {
            recommended_exposure_index: Some(1_600),
            baseline_exposure_ev: Some(if with_forward_matrix { 0.75 } else { 1.0 }),
        },
    )
    .expect("write Filmic DNG");
    dng
}

#[test]
fn fast_filmic_dng_matches_flashraw_bit_for_bit_across_uncompressed_deflate_matrices_and_gain_maps()
{
    use crate::pipeline::dng::DngCompressionMode;

    for cfa in BayerCfa::ALL {
        for compression in [
            DngCompressionMode::FastCaptureStaging,
            DngCompressionMode::ArchivalLossless,
        ] {
            for with_forward_matrix in [false, true] {
                let dng = build_parity_test_filmic_dng(cfa, compression, with_forward_matrix);

                let (fast_img, fast_gms) =
                    fast_filmic_dng::try_decode_fast_filmic_dng_image_and_gain_maps(&dng)
                        .expect("Filmic DNG must hit fast-path")
                        .expect("fast-path decode must succeed");
                let normalized = deflate_dng::normalize_deflate_dng_for_rawloader(&dng)
                    .expect("normalize deflate");
                let mut ref_dec = vendor_raw_decode::decode_with_flashraw(normalized.as_ref())
                    .expect("flashraw reference must succeed");
                let ref_gms = enrich_dng_calibration_extracting_gain_maps(&dng, &mut ref_dec.image);
                let ref_img = ref_dec.image;

                assert_eq!(fast_img.make, ref_img.make);
                assert_eq!(fast_img.model, ref_img.model);
                assert_eq!(fast_img.width, ref_img.width);
                assert_eq!(fast_img.height, ref_img.height);
                assert_eq!(fast_img.cfa.name, ref_img.cfa.name);
                // `fast_filmic_dng` stores spatial 2x2 phase-slot black/white levels while
                // `vendor_raw_decode` exposes spatial slots in `phase_*_f32` and `[R, G1, B, G2]`
                // in `RawImage::{blacklevels, whitelevels}`.
                assert_eq!(
                    fast_img.blacklevels.map(f32::from),
                    ref_dec.phase_blacks_f32
                );
                assert_eq!(
                    fast_img.whitelevels.map(f32::from),
                    ref_dec.phase_whites_f32
                );
                assert_eq!(
                    crate::pipeline::raw::rawloader_rgbg_to_phase_slots(
                        cfa,
                        ref_img.blacklevels.map(f32::from),
                    ),
                    fast_img.blacklevels.map(f32::from)
                );
                assert_eq!(fast_img.orientation, ref_img.orientation);
                assert_eq!(fast_img.xyz_to_cam, ref_img.xyz_to_cam);
                assert_eq!(fast_gms.len(), ref_gms.len());
                for (fast_gm, ref_gm) in fast_gms.iter().zip(ref_gms.iter()) {
                    assert_eq!(fast_gm.gains, ref_gm.gains);
                }

                let (dng_ref_img, dng_ref_gms) = {
                    let mut spec = spec_from_decoded_dng_io(
                        decode_dng_io_mosaic(&dng).expect("dng_io reference must succeed"),
                    );
                    run_stage1_integer_opcodes(&mut spec);
                    (spec.image, spec.opcodes.opcode_list_2)
                };
                assert_eq!(fast_img.blacklevels, dng_ref_img.blacklevels);
                assert_eq!(fast_img.whitelevels, dng_ref_img.whitelevels);
                let (RawImageData::Integer(fast_px), RawImageData::Integer(ref_px)) =
                    (&fast_img.data, &ref_img.data)
                else {
                    panic!("expected integer samples from both fast_filmic_dng and flashraw");
                };
                assert_eq!(
                    fast_px, ref_px,
                    "raw pixel mismatch on {cfa:?} {compression:?} fm={with_forward_matrix}"
                );

                let fast_mosaic = normalized_mosaic_with_gain_maps(fast_img, &fast_gms)
                    .expect("normalize fast mosaic");
                let ref_mosaic = normalized_mosaic_with_gain_maps(dng_ref_img, &dng_ref_gms)
                    .expect("normalize dng_io ref mosaic");
                assert_eq!(fast_mosaic.size, ref_mosaic.size);
                assert_eq!(fast_mosaic.cfa, ref_mosaic.cfa);
                assert_eq!(
                    fast_mosaic.samples, ref_mosaic.samples,
                    "mismatch on {cfa:?} {compression:?} fm={with_forward_matrix}"
                );
                assert_eq!(
                    extract_dng_tiff_orientation(&dng),
                    TiffOrientation::RightTop
                );
            }
        }
    }
}

/// Builds a non-DNG (`DNGVersion` omitted) TIFF/EP Bayer CFA file representing a post-2021 camera
/// body unknown to `rawloader 0.37.1` (`make` / `model` configurable, optional `compression`).
fn build_synthetic_post_2021_tiff_cfa_raw(
    make: &str,
    model: &str,
    compression: u16,
    samples_4x4: &[u16; 16],
) -> Vec<u8> {
    let mut make_nul = make.as_bytes().to_vec();
    make_nul.push(0);
    let mut model_nul = model.as_bytes().to_vec();
    model_nul.push(0);
    let exif_cfa_a302: [u8; 8] = [0, 2, 0, 2, 0, 1, 1, 2]; // 2x2 RGGB via EXIF 0xA302
    let sony_blacks: [u16; 4] = [512, 512, 512, 512];
    let sony_rggb_wb: [u16; 4] = [2_048, 1_024, 1_024, 1_536];

    let entry_count: u16 = 15;
    let ifd_start: u32 = 8;
    let mut data_cursor: u32 = ifd_start + 2 + u32::from(entry_count) * 12 + 4;
    let mut payload = Vec::new();
    let mut alloc_data = |bytes: &[u8]| -> u32 {
        if !payload.len().is_multiple_of(2) {
            payload.push(0);
            data_cursor += 1;
        }
        let off = data_cursor;
        payload.extend_from_slice(bytes);
        data_cursor += u32::try_from(bytes.len()).expect("fits u32");
        off
    };

    let make_off = alloc_data(&make_nul);
    let model_off = alloc_data(&model_nul);
    let bl_bytes: Vec<u8> = sony_blacks.iter().flat_map(|v| v.to_le_bytes()).collect();
    let bl_off = alloc_data(&bl_bytes);
    let wb_bytes: Vec<u8> = sony_rggb_wb.iter().flat_map(|v| v.to_le_bytes()).collect();
    let wb_off = alloc_data(&wb_bytes);
    let cfa_off = alloc_data(&exif_cfa_a302);
    let pixel_bytes: Vec<u8> = samples_4x4.iter().flat_map(|v| v.to_le_bytes()).collect();
    let strip_len = u32::try_from(pixel_bytes.len()).expect("fits u32");
    let strip_off = alloc_data(&pixel_bytes);

    let short1 = |tag: u16, val: u16| -> [u8; 12] {
        let mut e = [0_u8; 12];
        e[0..2].copy_from_slice(&tag.to_le_bytes());
        e[2..4].copy_from_slice(&3_u16.to_le_bytes());
        e[4..8].copy_from_slice(&1_u32.to_le_bytes());
        e[8..10].copy_from_slice(&val.to_le_bytes());
        e
    };
    let long1 = |tag: u16, val: u32| -> [u8; 12] {
        let mut e = [0_u8; 12];
        e[0..2].copy_from_slice(&tag.to_le_bytes());
        e[2..4].copy_from_slice(&4_u16.to_le_bytes());
        e[4..8].copy_from_slice(&1_u32.to_le_bytes());
        e[8..12].copy_from_slice(&val.to_le_bytes());
        e
    };
    let ptr = |tag: u16, ft: u16, count: u32, off: u32| -> [u8; 12] {
        let mut e = [0_u8; 12];
        e[0..2].copy_from_slice(&tag.to_le_bytes());
        e[2..4].copy_from_slice(&ft.to_le_bytes());
        e[4..8].copy_from_slice(&count.to_le_bytes());
        e[8..12].copy_from_slice(&off.to_le_bytes());
        e
    };

    let mut entries = vec![
        long1(0x00FE, 0), // NewSubFileType = full-resolution primary raw
        short1(0x0100, 4),
        short1(0x0101, 4),
        short1(0x0102, 14), // 14-bit sensor
        short1(0x0103, compression),
        short1(0x0106, 32_803), // PhotometricInterpretation = CFA
        ptr(
            0x010F,
            2,
            u32::try_from(make_nul.len()).expect("fits"),
            make_off,
        ),
        ptr(
            0x0110,
            2,
            u32::try_from(model_nul.len()).expect("fits"),
            model_off,
        ),
        long1(0x0111, strip_off),
        short1(0x0115, 1),
        short1(0x0116, 4),
        long1(0x0117, strip_len),
        ptr(0x7310, 3, 4, bl_off), // SonyBlackLevel
        ptr(0x7313, 3, 4, wb_off), // SonyRGGB WB
        ptr(0xA302, 7, 8, cfa_off),
    ];
    entries.sort_by_key(|e| u16::from_le_bytes([e[0], e[1]]));

    let mut out = Vec::new();
    out.extend_from_slice(b"II*\0");
    out.extend_from_slice(&ifd_start.to_le_bytes());
    out.extend_from_slice(&entry_count.to_le_bytes());
    for e in &entries {
        out.extend_from_slice(e);
    }
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&payload);
    out
}

#[test]
fn newer_camera_tiff_cfa_falls_back_to_dng_io_and_cr3_isobmff_reports_unsupported_format() {
    // 1. Post-2021 uncompressed TIFF-CFA camera RAW unknown to rawloader 0.37.1 (`OM Digital Solutions`
    //    `OM-1`, or `SONY` `ILCE-7RM5`) succeeds via `dng_io` fallback in both `decode_dng_mosaic`
    //    and `decode_raw_image`, preserving make/model and applying VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV.
    let raw_samples: [u16; 16] = [
        4_096, 6_144, 4_096, 6_144, //
        6_144, 5_120, 6_144, 5_120, //
        4_096, 6_144, 4_096, 6_144, //
        6_144, 5_120, 6_144, 5_120,
    ];
    for (make, model) in [("OM Digital Solutions", "OM-1"), ("SONY", "ILCE-7RM5")] {
        let tiff_raw = build_synthetic_post_2021_tiff_cfa_raw(make, model, 1, &raw_samples);
        let mosaic = decode_dng_mosaic(&tiff_raw).expect("dng_io fallback must decode TIFF-CFA");
        assert_eq!(mosaic.size.width, 4);
        assert_eq!(mosaic.size.height, 4);
        assert_eq!(mosaic.cfa, BayerCfa::Rggb);
        let sl = mosaic
            .scene_linear
            .as_ref()
            .expect("vendor baseline exposure builds scene-linear payload");
        assert!(
            (sl.calibration.baseline_exposure_ev - VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV).abs()
                < 1.0e-5
        );

        let raw_img = decode_raw_image(&tiff_raw).expect("decode_raw_image fallback must succeed");
        assert_eq!(raw_img.make, make);
        assert_eq!(raw_img.model, model);
        assert!(
            (raw_img.xyz_to_cam[3][0] - VENDOR_RAW_DEFAULT_BASELINE_EXPOSURE_EV).abs() < 1.0e-5
        );
    }

    // 2. Canon ISOBMFF `.CR3` (`ftypcrx `) fails immediately with `CaptureErrorKind::UnsupportedFormat`
    //    and an actionable CR3 diagnostic rather than an opaque rawloader decode failure.
    let mut cr3 = Vec::new();
    cr3.extend_from_slice(&24_u32.to_be_bytes());
    cr3.extend_from_slice(b"ftypcrx ");
    cr3.extend_from_slice(&1_u32.to_be_bytes());
    cr3.extend_from_slice(b"crx isom");
    cr3.extend_from_slice(&[0_u8; 64]);
    assert!(is_canon_cr3_container(&cr3));

    for err in [
        decode_raw_image(&cr3).expect_err("CR3 must fail cleanly"),
        decode_dng_mosaic(&cr3).expect_err("CR3 mosaic must fail cleanly"),
    ] {
        assert_eq!(err.kind, CaptureErrorKind::UnsupportedFormat);
        assert!(
            err.detail.contains("CR3") && err.detail.contains("ftypcrx "),
            "unexpected CR3 diagnostic: {}",
            err.detail
        );
    }

    // 3. Unknown proprietary non-standard TIFF compression (code 65000; note Nikon NEF 34713 is
    //    natively supported by `flashraw 0.7.2`) surfaces `CaptureErrorKind::UnsupportedFormat`
    //    naming both camera and compression code.
    let proprietary_nef = build_synthetic_post_2021_tiff_cfa_raw(
        "NIKON CORPORATION",
        "NIKON Z 9",
        65_000,
        &raw_samples,
    );
    let nef_err = decode_dng_mosaic(&proprietary_nef).expect_err("proprietary codec must fail");
    assert_eq!(nef_err.kind, CaptureErrorKind::UnsupportedFormat);
    assert!(
        nef_err.detail.contains("NIKON Z 9") && nef_err.detail.contains("65000"),
        "expected camera + compression in diagnostic, got: {}",
        nef_err.detail
    );
}
