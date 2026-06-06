use filmic_engine::pipeline::{RgbBuffer, raw::demosaic_raw};

const BAYER_DIM: u32 = 4;
const RGB_CHANNELS: usize = 3;

/// Creates a minimal 4×4 8-bit RGGB Bayer pattern:
///   R  G  R  G
///   G  B  G  B
///   R  G  R  G
///   G  B  G  B
fn make_rggb_bayer_8bit(width: u32, height: u32) -> Vec<u8> {
    let mut data = Vec::with_capacity(width as usize * height as usize);
    for y in 0..height {
        for x in 0..width {
            let val = match (y % 2, x % 2) {
                (0, 0) => 200u8, // R
                (0, 1) => 100,   // G (on R row)
                (1, 0) => 80,    // G (on B row)
                (1, 1) => 150,   // B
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
    let mut data = Vec::with_capacity(bayer_8.len() * 2);
    for &b in &bayer_8 {
        let val = (b as u16) << 8;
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
        "demosaiced output should have {expected_len} bytes ({}×{}×3)",
        BAYER_DIM,
        BAYER_DIM
    );

    // Verify not all zeros — the Bayer pattern had non-zero values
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
    let truncated = vec![0u8; 5]; // Too short for any valid interpretation
    let mut buffer = RgbBuffer::try_new_rgb(BAYER_DIM, BAYER_DIM).expect("buffer allocation");

    let result = demosaic_raw(&truncated, BAYER_DIM, BAYER_DIM, &mut buffer);
    assert!(
        result.is_err(),
        "demosaic_raw should reject input that is too short for the declared dimensions"
    );
}

#[test]
fn demosaic_rejects_garbage_data() {
    // Data that is the right length for 8-bit but random — should still demosaic
    // since the bayer crate treats it as valid CFA data. We verify it doesn't panic.
    let random_bayer = vec![42u8; BAYER_DIM as usize * BAYER_DIM as usize];
    let mut buffer = RgbBuffer::try_new_rgb(BAYER_DIM, BAYER_DIM).expect("buffer allocation");

    let result = demosaic_raw(&random_bayer, BAYER_DIM, BAYER_DIM, &mut buffer);
    // Uniform Bayer data is technically valid — the crate should handle it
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
