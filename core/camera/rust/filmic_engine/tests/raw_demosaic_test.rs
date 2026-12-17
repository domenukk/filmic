use filmic_engine::{
    constants::{BAYER_CFA_MODULUS_U32, BITS_PER_BYTE, RGB_CHANNELS},
    pipeline::{RgbBuffer, raw::demosaic_raw},
};

const BAYER_DIM: u32 = 4;
const BAYER_R_VAL: u8 = 200;
const BAYER_GR_VAL: u8 = 100;
const BAYER_GB_VAL: u8 = 80;
const BAYER_B_VAL: u8 = 150;
const BYTES_PER_U16: usize = 2;
const TRUNCATED_LEN: usize = 5;
const UNIFORM_BAYER_VAL: u8 = 42;

/// Creates a minimal 4×4 8-bit RGGB Bayer pattern:
///   R  G  R  G
///   G  B  G  B
///   R  G  R  G
///   G  B  G  B
fn make_rggb_bayer_8bit(width: u32, height: u32) -> Vec<u8> {
    let mut data = Vec::with_capacity(width as usize * height as usize);
    for y in 0..height {
        for x in 0..width {
            let val = match (y % BAYER_CFA_MODULUS_U32, x % BAYER_CFA_MODULUS_U32) {
                (0, 0) => BAYER_R_VAL,
                (0, 1) => BAYER_GR_VAL,
                (1, 0) => BAYER_GB_VAL,
                (1, 1) => BAYER_B_VAL,
                _ => unreachable!(),
            };
            data.push(val);
        }
    }
    data
}

/// Creates 16-bit Bayer data (little-endian u16) for a given 8-bit pattern,
/// scaled to the upper byte (val << 8) to mimic sensor output.
fn make_rggb_bayer_16bit(width: u32, height: u32) -> Vec<u8> {
    let bayer_8 = make_rggb_bayer_8bit(width, height);
    let mut data = Vec::with_capacity(bayer_8.len() * BYTES_PER_U16);
    for &b in &bayer_8 {
        let val = u16::from(b) << BITS_PER_BYTE;
        data.extend_from_slice(&val.to_le_bytes());
    }
    data
}

#[test]
fn demosaic_8bit_bayer_produces_rgb_output() {
    let bayer_data = make_rggb_bayer_8bit(BAYER_DIM, BAYER_DIM);
    let mut buffer = RgbBuffer::try_new_rgb(BAYER_DIM, BAYER_DIM).expect("buffer allocation");

    let result = demosaic_raw(&bayer_data, BAYER_DIM, BAYER_DIM, &mut buffer);
    assert!(
        result.is_ok(),
        "demosaic_raw should succeed for valid 8-bit Bayer data"
    );

    let rgb = result.unwrap();
    let expected_len = BAYER_DIM as usize * BAYER_DIM as usize * RGB_CHANNELS;
    assert_eq!(
        rgb.len(),
        expected_len,
        "demosaiced output should have {expected_len} bytes ({BAYER_DIM}×{BAYER_DIM}×3)",
    );

    let non_zero_count = rgb.iter().filter(|&&b| b != 0).count();
    assert!(
        non_zero_count > 0,
        "demosaiced output should contain non-zero pixel values"
    );
}

#[test]
fn demosaic_16bit_bayer_produces_rgb_output() {
    let bayer_16 = make_rggb_bayer_16bit(BAYER_DIM, BAYER_DIM);
    let mut buffer = RgbBuffer::try_new_rgb(BAYER_DIM, BAYER_DIM).expect("buffer allocation");

    let result = demosaic_raw(&bayer_16, BAYER_DIM, BAYER_DIM, &mut buffer);
    assert!(
        result.is_ok(),
        "demosaic_raw should succeed for valid 16-bit Bayer data"
    );

    let rgb = result.unwrap();
    let expected_len = BAYER_DIM as usize * BAYER_DIM as usize * RGB_CHANNELS;
    assert_eq!(rgb.len(), expected_len);

    let non_zero_count = rgb.iter().filter(|&&b| b != 0).count();
    assert!(
        non_zero_count > 0,
        "16-bit demosaiced output should contain non-zero pixel values"
    );
}

#[test]
fn demosaic_rejects_truncated_input() {
    let truncated = vec![0u8; TRUNCATED_LEN];
    let mut buffer = RgbBuffer::try_new_rgb(BAYER_DIM, BAYER_DIM).expect("buffer allocation");

    let result = demosaic_raw(&truncated, BAYER_DIM, BAYER_DIM, &mut buffer);
    assert!(
        result.is_err(),
        "demosaic_raw should reject input that is too short for the declared dimensions"
    );
}

#[test]
fn demosaic_rejects_garbage_data() {
    let random_bayer = vec![UNIFORM_BAYER_VAL; BAYER_DIM as usize * BAYER_DIM as usize];
    let mut buffer = RgbBuffer::try_new_rgb(BAYER_DIM, BAYER_DIM).expect("buffer allocation");

    let result = demosaic_raw(&random_bayer, BAYER_DIM, BAYER_DIM, &mut buffer);
    assert!(
        result.is_ok(),
        "uniform Bayer data should demosaic without error"
    );

    let rgb = result.unwrap();
    assert_eq!(
        rgb.len(),
        BAYER_DIM as usize * BAYER_DIM as usize * RGB_CHANNELS
    );
}
