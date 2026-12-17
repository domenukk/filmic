use super::*;

const TEST_WIDTH: usize = 4;
const TEST_HEIGHT: usize = 4;
const TEST_PIXEL_COUNT: usize = TEST_WIDTH * TEST_HEIGHT;
const TEST_TOLERANCE_F32: f32 = 1e-4;
const TEST_U8_QUARTER: u8 = 64;
const TEST_U8_HALF: u8 = 128;
const TEST_U8_MAX: u8 = 255;
const TEST_HASH_MULTIPLIER: usize = 17;
const TEST_U8_MODULUS: usize = 256;
const TEST_HALF_NORM: f32 = 0.5;
const TEST_QUARTER_NORM: f32 = 0.25;
const TEST_EIGHTH_NORM: f32 = 0.125;
const TEST_SIXTEENTH_NORM: f32 = 0.0625;
const TEST_U16_HALF_FLOAT: f32 = 32_768.0;

#[test]
#[expect(
    clippy::cast_precision_loss,
    reason = "small test pixel index fits losslessly in f32"
)]
fn test_rgba_f32_to_srgb8_into_matches_allocating_variant() {
    let pixels: Vec<RgbaPixel> = (0..TEST_PIXEL_COUNT)
        .map(|i| {
            let norm = (i as f32) / (TEST_PIXEL_COUNT as f32);
            [norm, 1.0 - norm, TEST_HALF_NORM, OPAQUE_ALPHA]
        })
        .collect();

    let allocated = rgba_f32_to_srgb8(&pixels);
    let mut in_place = vec![0u8; pixels.len() * RGB_CHANNELS];
    rgba_f32_to_srgb8_into(&pixels, &mut in_place);

    assert_eq!(allocated, in_place);
}

#[test]
fn test_write_srgb8_rgb_clamps_out_of_bounds() {
    let mut dst = [0u8; RGB_CHANNELS];
    write_srgb8_rgb(&mut dst, -TEST_HALF_NORM, 1.5, 0.0);
    assert_eq!(dst[0], 0);
    assert_eq!(dst[1], TEST_U8_MAX);
    assert_eq!(dst[2], 0);

    write_srgb8_rgb(&mut dst, 1.0, TEST_HALF_NORM, TEST_QUARTER_NORM);
    assert_eq!(dst[0], TEST_U8_MAX);
    assert_eq!(dst[1], TEST_U8_HALF);
    assert_eq!(dst[2], TEST_U8_QUARTER);
}

#[test]
fn test_f32_f16_roundtrip_precision() {
    let test_values = [
        0.0_f32,
        1.0,
        TEST_HALF_NORM,
        TEST_QUARTER_NORM,
        TEST_EIGHTH_NORM,
        TEST_SIXTEENTH_NORM,
    ];
    for &val in &test_values {
        let half = f32_to_f16(val);
        let back = f16_to_f32(half);
        assert!(
            (val - back).abs() <= TEST_TOLERANCE_F32,
            "f32/f16 roundtrip failed for {val}: got {back}"
        );
    }
}

#[test]
fn test_fill_rgb_floats_matches_rgb8_to_rgba_f32() {
    let rgb_bytes: Vec<u8> = (0..(TEST_PIXEL_COUNT * RGB_CHANNELS))
        .map(|i| u8::try_from((i * TEST_HASH_MULTIPLIER) % TEST_U8_MODULUS).unwrap_or(0))
        .collect();
    let mut float_pixels = vec![[0.0_f32; RGBA_CHANNELS]; TEST_PIXEL_COUNT];
    fill_rgb_floats(&mut float_pixels, &rgb_bytes);

    for (idx, &pixel) in rgb_bytes.as_chunks::<RGB_CHANNELS>().0.iter().enumerate() {
        let expected = rgb8_to_rgba_f32(pixel);
        for c in 0..RGBA_CHANNELS {
            assert!((float_pixels[idx][c] - expected[c]).abs() < TEST_TOLERANCE_F32);
        }
    }
}

#[test]
fn test_fill_bayer_floats_8bit_and_16bit() {
    let bayer8 = [0u8, TEST_U8_QUARTER, TEST_U8_HALF, TEST_U8_MAX];
    let mut f32_from_8 = [0.0_f32; 4];
    fill_bayer_floats(&mut f32_from_8, &bayer8, false);
    assert!(f32_from_8[0].abs() < TEST_TOLERANCE_F32);
    assert!((f32_from_8[1] - f32::from(TEST_U8_QUARTER) / U8_MAX_F32).abs() < TEST_TOLERANCE_F32);
    assert!((f32_from_8[3] - 1.0).abs() < TEST_TOLERANCE_F32);

    let bayer16_bytes = [
        0x00, 0x00, // 0
        0xFF, 0xFF, // 65535
        0x00, 0x80, // 32768
        0x00, 0x40, // 16384
    ];
    let mut f32_from_16 = [0.0_f32; 4];
    fill_bayer_floats(&mut f32_from_16, &bayer16_bytes, true);
    assert!(f32_from_16[0].abs() < TEST_TOLERANCE_F32);
    assert!((f32_from_16[1] - 1.0).abs() < TEST_TOLERANCE_F32);
    assert!((f32_from_16[2] - TEST_U16_HALF_FLOAT / U16_MAX_F32).abs() < TEST_TOLERANCE_F32);
}

#[test]
#[expect(
    clippy::cast_precision_loss,
    reason = "small test index fits losslessly in f32"
)]
fn test_fill_rgb_and_rgba_to_srgb8_bit_exact_with_scalar_across_bands_and_tails() {
    const PARALLEL_COUNT: usize = 20_013;
    const PRIME_STRIDE: usize = 37;
    const PRIME_OFFSET: usize = 11;
    const FRAC_MODULUS: usize = 1024;
    const FRAC_BIAS: f32 = 64.0;
    const FRAC_SPAN: f32 = 896.0;
    const NEG_OUT_OF_RANGE: f32 = -1.25;
    const POS_OUT_OF_RANGE: f32 = 2.5;
    let rgb_bytes: Vec<u8> = (0..(PARALLEL_COUNT * RGB_CHANNELS))
        .map(|i| u8::try_from((i * PRIME_STRIDE + PRIME_OFFSET) % TEST_U8_MODULUS).unwrap_or(0))
        .collect();

    let mut actual_rgba = vec![[0.0_f32; RGBA_CHANNELS]; PARALLEL_COUNT];
    fill_rgb_floats(&mut actual_rgba, &rgb_bytes);
    let (rgb_pixels, _) = rgb_bytes.as_chunks::<RGB_CHANNELS>();
    for (idx, (&a, &src)) in actual_rgba.iter().zip(rgb_pixels.iter()).enumerate() {
        let expected = rgb8_to_rgba_f32(src);
        for c in 0..RGBA_CHANNELS {
            assert_eq!(
                a[c].to_bits(),
                expected[c].to_bits(),
                "fill_rgb_floats mismatch at pixel {idx} channel {c}"
            );
        }
    }

    let mut rgba_inputs = actual_rgba;
    rgba_inputs[0] = [NEG_OUT_OF_RANGE, POS_OUT_OF_RANGE, f32::NAN, OPAQUE_ALPHA];
    rgba_inputs[1] = [f32::NEG_INFINITY, f32::INFINITY, -0.0, 0.0];
    for (idx, px) in rgba_inputs.iter_mut().enumerate().skip(2) {
        let frac = ((idx % FRAC_MODULUS) as f32 - FRAC_BIAS) / FRAC_SPAN;
        px[0] = frac;
        px[1] = 1.0 - frac;
    }

    let mut actual_srgb = vec![0_u8; PARALLEL_COUNT * RGB_CHANNELS];
    rgba_f32_to_srgb8_into(&rgba_inputs, &mut actual_srgb);
    let expected_srgb: Vec<u8> = rgba_inputs
        .iter()
        .flat_map(|&px| rgba_to_srgb8(px))
        .collect();
    assert_eq!(actual_srgb, expected_srgb);
}
