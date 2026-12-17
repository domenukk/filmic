use super::*;
use crate::video_pipeline::{
    decode_log_rgb10_pixel_to_srgb8, develop_log_frame_10bit_to_graded_rgb8,
    fill_log_display_cube_rgba, grade_video_frame_rgb,
};

const W: u32 = 6;
const H: u32 = 4;

fn recipe_json() -> String {
    FilmRecipe::default()
        .to_json()
        .expect("default recipe serializes")
}

fn mid_gray_bgra(stride: usize) -> Vec<u8> {
    let mut buf = vec![0u8; stride * H as usize];
    for row in buf.chunks_exact_mut(stride) {
        for px in row[..W as usize * BGRA_CHANNELS]
            .as_chunks_mut::<BGRA_CHANNELS>()
            .0
        {
            *px = [120, 128, 136, 255];
        }
    }
    buf
}

#[test]
fn bgra_frame_matches_the_shared_rgb_grade_and_respects_strides() {
    let stride = W as usize * BGRA_CHANNELS + 8;
    let src = mid_gray_bgra(stride);
    let mut dst = vec![0u8; stride * H as usize];
    let mut session = VideoDevelopSession::new(
        &recipe_json(),
        Some("Standard"),
        NegativeTransfer::Sdr,
        W,
        H,
    )
    .expect("session");
    session
        .develop_bgra(&src, stride, &mut dst, stride, 3)
        .expect("develop");

    let rgb: Vec<u8> = (0..W * H).flat_map(|_| [136u8, 128, 120]).collect();
    let expected = grade_video_frame_rgb(
        &rgb,
        W,
        H,
        &sanitize_recipe(FilmRecipe::default()),
        Some(FilmStockId::Standard),
        3,
    )
    .expect("reference grade");
    for (row_idx, row) in dst.chunks_exact(stride).enumerate() {
        for (x, px) in row[..W as usize * BGRA_CHANNELS]
            .as_chunks::<BGRA_CHANNELS>()
            .0
            .iter()
            .enumerate()
        {
            let e = &expected[(row_idx * W as usize + x) * RGB_CHANNELS..][..RGB_CHANNELS];
            assert_eq!(
                [px[BGRA_R], px[BGRA_G], px[BGRA_B], px[BGRA_A]],
                [e[0], e[1], e[2], 255]
            );
        }
        // Row padding beyond the image is left untouched.
        assert!(row[W as usize * BGRA_CHANNELS..].iter().all(|&b| b == 0));
    }
}

#[test]
fn accepts_empty_or_default_recipe_json_and_resolves_stock_preset() {
    let stride = W as usize * BGRA_CHANNELS;
    let src = mid_gray_bgra(stride);
    let mut dst_empty = vec![0u8; stride * H as usize];
    let mut dst_braces = vec![0u8; stride * H as usize];
    let mut session_empty =
        VideoDevelopSession::new("", Some("Kodachrome64"), NegativeTransfer::Sdr, W, H)
            .expect("empty recipe json should fall back to stock preset");
    let mut session_braces =
        VideoDevelopSession::new("{}", Some("Kodachrome64"), NegativeTransfer::Sdr, W, H)
            .expect("empty object recipe json should fall back to stock preset");
    session_empty
        .develop_bgra(&src, stride, &mut dst_empty, stride, 0)
        .expect("develop with empty recipe");
    session_braces
        .develop_bgra(&src, stride, &mut dst_braces, stride, 0)
        .expect("develop with braces recipe");
    assert_eq!(dst_empty, dst_braces);

    let default_session = VideoDevelopSession::new("{}", None, NegativeTransfer::Sdr, W, H);
    assert!(default_session.is_ok());
}

#[test]
fn rejects_bad_arguments() {
    let json = recipe_json();
    assert!(VideoDevelopSession::new(&json, None, NegativeTransfer::Sdr, 0, H).is_err());
    assert!(VideoDevelopSession::new("not json", None, NegativeTransfer::Sdr, W, H).is_err());
    assert!(
        VideoDevelopSession::new(&json, Some("no such stock"), NegativeTransfer::Sdr, W, H)
            .is_err()
    );

    let mut sdr = VideoDevelopSession::new(&json, None, NegativeTransfer::Sdr, W, H).unwrap();
    let stride = W as usize * BGRA_CHANNELS;
    let mut dst = vec![0u8; stride * H as usize];
    // Source buffer one byte short.
    let short = vec![0u8; stride * H as usize - 1];
    assert!(
        sdr.develop_bgra(&short, stride, &mut dst, stride, 0)
            .is_err()
    );
    assert_ne!(sdr.last_error(), "");
    // SDR sessions refuse P010 input.
    let plane = vec![0u8; 64];
    let planes = P010FramePlanes {
        y: &plane,
        y_stride: 12,
        uv: &plane,
        uv_stride: 12,
    };
    assert!(sdr.develop_p010(&planes, &mut dst, stride, 0).is_err());
}

#[test]
fn ycbcr_video_range_conversion_hits_reference_points() {
    // Video-range black, white and neutral gray map to full-range codes.
    assert_eq!(ycbcr10_video_to_rgb10(64, 512, 512), [0, 0, 0]);
    assert_eq!(ycbcr10_video_to_rgb10(940, 512, 512), [1023, 1023, 1023]);
    assert_eq!(rgb10_to_ycbcr10_video([0, 0, 0]), [64, 512, 512]);
    assert_eq!(rgb10_to_ycbcr10_video([1023, 1023, 1023]), [940, 512, 512]);
    let [r, g, b] = ycbcr10_video_to_rgb10(502, 512, 512);
    assert!(r == g && g == b && (511..=512).contains(&r));
    // Positive Cr pushes red up and green down.
    let [r, g, _] = ycbcr10_video_to_rgb10(502, 512, 700);
    assert!(r > 600 && g < 512);
}

#[test]
fn p010_log_frame_develops_through_the_log_pipeline() {
    let w = W as usize;
    let y_stride = w * P010_BYTES_PER_SAMPLE;
    let uv_stride = w * P010_BYTES_PER_SAMPLE;
    let gray_y = (502u16 << P010_SAMPLE_SHIFT).to_le_bytes();
    let gray_c = (512u16 << P010_SAMPLE_SHIFT).to_le_bytes();
    let y: Vec<u8> = (0..w * H as usize).flat_map(|_| gray_y).collect();
    let uv: Vec<u8> = (0..w * (H as usize / 2)).flat_map(|_| gray_c).collect();
    let stride = w * BGRA_CHANNELS;
    let mut dst = vec![0u8; stride * H as usize];

    let mut session =
        VideoDevelopSession::new(&recipe_json(), None, NegativeTransfer::AppleLog, W, H).unwrap();
    let initial_rec2020_ptr = session.linear_rec2020.as_ptr();
    let initial_rec2020_cap = session.linear_rec2020.capacity();
    let initial_rgb8_ptr = session.rgb8.as_ptr();
    let planes = P010FramePlanes {
        y: &y,
        y_stride,
        uv: &uv,
        uv_stride,
    };
    session
        .develop_p010(&planes, &mut dst, stride, 0)
        .expect("develop p010");
    assert_eq!(session.linear_rec2020.as_ptr(), initial_rec2020_ptr);
    assert_eq!(session.linear_rec2020.capacity(), initial_rec2020_cap);
    assert_eq!(session.rgb8.as_ptr(), initial_rgb8_ptr);

    let codes = [512u16; RGB_CHANNELS];
    let rgb10: Vec<u16> = (0..W * H).flat_map(|_| codes).collect();
    let expected = develop_log_frame_10bit_to_graded_rgb8(
        &rgb10,
        W,
        H,
        LogTransferKind::AppleLogBt2020,
        &sanitize_recipe(FilmRecipe::default()),
        None,
        0,
    )
    .unwrap();
    assert_eq!(
        [dst[BGRA_R], dst[BGRA_G], dst[BGRA_B], dst[BGRA_A]],
        [expected[0], expected[1], expected[2], 255]
    );
}

#[test]
fn c_abi_round_trip() {
    let json = recipe_json();
    let stock = "Standard";
    // SAFETY: Valid pointers/lengths into live locals for the whole test.
    unsafe {
        let session = filmic_video_develop_begin(
            json.as_ptr(),
            json.len(),
            stock.as_ptr(),
            stock.len(),
            0,
            W,
            H,
        );
        assert!(!session.is_null());
        let stride = W as usize * BGRA_CHANNELS;
        let src = mid_gray_bgra(stride);
        let mut dst = vec![0u8; src.len()];
        assert!(filmic_video_develop_bgra(
            session,
            src.as_ptr(),
            src.len(),
            stride,
            dst.as_mut_ptr(),
            dst.len(),
            stride,
            0,
        ));
        assert!(
            dst.as_chunks::<BGRA_CHANNELS>()
                .0
                .iter()
                .all(|px| px[BGRA_A] == u8::MAX)
        );
        // Undersized destination fails and reports why.
        assert!(!filmic_video_develop_bgra(
            session,
            src.as_ptr(),
            src.len(),
            stride,
            dst.as_mut_ptr(),
            8,
            stride,
            1,
        ));
        let mut msg = [0u8; 256];
        let n = filmic_video_develop_last_error(session, msg.as_mut_ptr(), msg.len());
        assert!(n > 0);
        filmic_video_develop_end(session);

        assert!(
            filmic_video_develop_begin(json.as_ptr(), json.len(), std::ptr::null(), 0, 9, W, H)
                .is_null()
        );
    }
}

#[test]
fn benchmark_1080p_frame_develop_speed() {
    let w = 1920;
    let h = 1080;
    let stride = w as usize * BGRA_CHANNELS;
    let src = vec![128u8; stride * h as usize];
    let mut dst = vec![0u8; stride * h as usize];
    let mut session = VideoDevelopSession::new(
        &recipe_json(),
        Some("Standard"),
        NegativeTransfer::Sdr,
        w,
        h,
    )
    .expect("session");

    // Warmup
    session
        .develop_bgra(&src, stride, &mut dst, stride, 0)
        .expect("warmup");

    let start = std::time::Instant::now();
    let frames: u32 = 10;
    for i in 1..=u64::from(frames) {
        session
            .develop_bgra(&src, stride, &mut dst, stride, i)
            .expect("develop");
    }
    let elapsed = start.elapsed();
    let frames_f = f64::from(frames);
    let ms_per_frame = elapsed.as_secs_f64() * 1000.0 / frames_f;
    let fps = frames_f / elapsed.as_secs_f64();
    println!("\n>>> 1080p SDR BGRA develop: {ms_per_frame:.1} ms/frame ({fps:.1} fps) <<<");

    let y_stride = w as usize * P010_BYTES_PER_SAMPLE;
    let uv_stride = w as usize * P010_BYTES_PER_SAMPLE;
    let gray_y = (502u16 << P010_SAMPLE_SHIFT).to_le_bytes();
    let gray_c = (512u16 << P010_SAMPLE_SHIFT).to_le_bytes();
    let y: Vec<u8> = (0..w as usize * h as usize).flat_map(|_| gray_y).collect();
    let uv: Vec<u8> = (0..w as usize * (h as usize / 2))
        .flat_map(|_| gray_c)
        .collect();
    let mut p010_session = VideoDevelopSession::new(
        &recipe_json(),
        Some("Standard"),
        NegativeTransfer::AppleLog,
        w,
        h,
    )
    .expect("p010 session");
    let planes = P010FramePlanes {
        y: &y,
        y_stride,
        uv: &uv,
        uv_stride,
    };
    p010_session
        .develop_p010(&planes, &mut dst, stride, 0)
        .expect("warmup p010");
    let start_p010 = std::time::Instant::now();
    for i in 1..=u64::from(frames) {
        p010_session
            .develop_p010(&planes, &mut dst, stride, i)
            .expect("develop p010");
    }
    let elapsed_p010 = start_p010.elapsed();
    let ms_p010 = elapsed_p010.as_secs_f64() * 1000.0 / frames_f;
    let fps_p010 = frames_f / elapsed_p010.as_secs_f64();
    println!(">>> 1080p 10-bit P010 Log develop: {ms_p010:.1} ms/frame ({fps_p010:.1} fps) <<<\n");
}

/// Small lattice for exhaustive Log → display cube checks.
const TEST_CUBE_EDGE: usize = 5;
const TEST_CUBE_FLOATS: usize = TEST_CUBE_EDGE
    * TEST_CUBE_EDGE
    * TEST_CUBE_EDGE
    * crate::video_pipeline::LOG_DISPLAY_CUBE_CHANNELS;
const APPLE_LOG_CODE: u32 = NegativeTransfer::AppleLog as u32;
const SDR_CODE: u32 = NegativeTransfer::Sdr as u32;
const CUBE_ALPHA: f32 = 1.0;
const BYTE_SCALE: f32 = 255.0;
/// Apple Log's brightest code still decodes far above display white, which the roll-off keeps
/// bright but below clipping.
const MIN_WHITE_LEVEL: f32 = 0.9;
const CUBE_FLOAT_EPSILON: f32 = f32::EPSILON;

fn lattice_code(index: usize, edge: usize) -> u16 {
    let max_code = f32::from(crate::video_pipeline::MAX_10BIT_CODE_VALUE);
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "tiny test lattice indices; the rounded code lies in 0..=1023"
    )]
    let code = ((index as f32) / ((edge - 1) as f32) * max_code).round() as u16;
    code
}

#[test]
fn log_display_cube_matches_the_develop_decode_at_every_lattice_point() {
    let mut cube = vec![0.0f32; TEST_CUBE_FLOATS];
    fill_log_display_cube_rgba(LogTransferKind::AppleLogBt2020, TEST_CUBE_EDGE, &mut cube)
        .expect("cube");
    let lut = build_log_decode_lut(LogTransferKind::AppleLogBt2020);
    let (entries, rest) = cube.as_chunks::<{ crate::video_pipeline::LOG_DISPLAY_CUBE_CHANNELS }>();
    assert_eq!(rest.len(), 0);
    for (index, entry) in entries.iter().enumerate() {
        // Red varies fastest, then green, then blue (`CIColorCube` layout).
        let codes = [
            lattice_code(index % TEST_CUBE_EDGE, TEST_CUBE_EDGE),
            lattice_code((index / TEST_CUBE_EDGE) % TEST_CUBE_EDGE, TEST_CUBE_EDGE),
            lattice_code(index / (TEST_CUBE_EDGE * TEST_CUBE_EDGE), TEST_CUBE_EDGE),
        ];
        let srgb = decode_log_rgb10_pixel_to_srgb8(codes, LogTransferKind::AppleLogBt2020, &lut);
        let expected = [
            f32::from(srgb[0]) / BYTE_SCALE,
            f32::from(srgb[1]) / BYTE_SCALE,
            f32::from(srgb[2]) / BYTE_SCALE,
            CUBE_ALPHA,
        ];
        for (ch, (&actual_ch, &expected_ch)) in entry.iter().zip(&expected).enumerate() {
            assert!(
                (actual_ch - expected_ch).abs() <= CUBE_FLOAT_EPSILON,
                "lattice entry {index} ch {ch}: actual={actual_ch}, expected={expected_ch}"
            );
        }
    }
}

#[test]
fn log_display_cube_neutral_axis_rises_from_black_to_bright() {
    let mut cube = vec![0.0f32; TEST_CUBE_FLOATS];
    fill_log_display_cube_rgba(LogTransferKind::AppleLogBt2020, TEST_CUBE_EDGE, &mut cube)
        .expect("cube");
    let (entries, _) = cube.as_chunks::<{ crate::video_pipeline::LOG_DISPLAY_CUBE_CHANNELS }>();
    let neutral: Vec<[f32; 4]> = (0..TEST_CUBE_EDGE)
        .map(|i| entries[i + i * TEST_CUBE_EDGE + i * TEST_CUBE_EDGE * TEST_CUBE_EDGE])
        .collect();
    for &ch in &neutral[0][..RGB_CHANNELS] {
        assert!(
            ch.abs() <= CUBE_FLOAT_EPSILON,
            "neutral black channel must be 0.0, got {ch}"
        );
    }
    for pair in neutral.windows(2) {
        assert!(pair[1][0] > pair[0][0], "neutral axis must rise: {pair:?}");
        assert!(
            (pair[1][0] - pair[1][1]).abs() <= CUBE_FLOAT_EPSILON
                && (pair[1][1] - pair[1][2]).abs() <= CUBE_FLOAT_EPSILON,
            "stays neutral: {:?}",
            pair[1]
        );
    }
    assert!(neutral[TEST_CUBE_EDGE - 1][0] > MIN_WHITE_LEVEL);
}

#[test]
fn log_display_cube_c_abi_rejects_sdr_bad_edges_and_lengths() {
    let mut cube = vec![0.0f32; TEST_CUBE_FLOATS];
    let edge = u32::try_from(TEST_CUBE_EDGE).expect("edge");
    let too_small_edge =
        u32::try_from(crate::video_pipeline::MIN_LOG_DISPLAY_CUBE_EDGE - 1).expect("edge");
    // SAFETY: `cube` is a live, writable buffer of `cube.len()` floats for every call.
    unsafe {
        assert!(filmic_build_log_display_cube(
            APPLE_LOG_CODE,
            edge,
            cube.as_mut_ptr(),
            cube.len()
        ));
        assert!(cube.iter().any(|&v| v > 0.0));
        assert!(!filmic_build_log_display_cube(
            SDR_CODE,
            edge,
            cube.as_mut_ptr(),
            cube.len()
        ));
        assert!(!filmic_build_log_display_cube(
            APPLE_LOG_CODE,
            too_small_edge,
            cube.as_mut_ptr(),
            cube.len()
        ));
        assert!(!filmic_build_log_display_cube(
            APPLE_LOG_CODE,
            edge,
            cube.as_mut_ptr(),
            cube.len() - 1
        ));
        assert!(!filmic_build_log_display_cube(
            APPLE_LOG_CODE,
            edge,
            std::ptr::null_mut(),
            cube.len()
        ));
    }
}
