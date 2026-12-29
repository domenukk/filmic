//! Regression tests verifying oversized PNG/BMP headers fail cleanly before allocation.

#[cfg(feature = "png")]
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
#[cfg(feature = "png")]
const CRC32_IEEE_POLY: u32 = 0xEDB8_8320;
#[cfg(feature = "png")]
const HUGE_PNG_EDGE: u32 = 100_000;
#[cfg(feature = "png")]
const PIXEL_LIMIT_PNG_EDGE: u32 = 20_000;

#[cfg(feature = "png")]
fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (CRC32_IEEE_POLY & mask);
        }
    }
    !crc
}

#[cfg(feature = "png")]
fn crafted_png_header(width: u32, height: u32, bit_depth: u8, color_type: u8) -> Vec<u8> {
    let mut ihdr = Vec::with_capacity(17);
    ihdr.extend_from_slice(b"IHDR");
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(bit_depth);
    ihdr.push(color_type);
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    let crc = crc32_ieee(&ihdr);

    let mut png = Vec::with_capacity(8 + 4 + ihdr.len() + 4);
    png.extend_from_slice(&PNG_SIGNATURE);
    png.extend_from_slice(&13_u32.to_be_bytes());
    png.extend_from_slice(&ihdr);
    png.extend_from_slice(&crc.to_be_bytes());
    png
}

#[cfg(feature = "png")]
#[test]
fn decode_png_rejects_oversized_dimensions_without_allocating() {
    let huge = crafted_png_header(HUGE_PNG_EDGE, HUGE_PNG_EDGE, 8, 2);
    assert!(huge.len() <= 50);
    assert!(img_codecs::decode_png_to_linear_rec2020(&huge).is_err());

    let over_pixels = crafted_png_header(PIXEL_LIMIT_PNG_EDGE, PIXEL_LIMIT_PNG_EDGE, 16, 6);
    assert!(img_codecs::decode_png_to_linear_rec2020(&over_pixels).is_err());
}

#[test]
fn decode_bmp_rejects_truncated_large_payload_before_allocating() {
    let mut bmp = vec![0_u8; 54];
    bmp[0..2].copy_from_slice(b"BM");
    bmp[2..6].copy_from_slice(&54_u32.to_le_bytes());
    bmp[10..14].copy_from_slice(&54_u32.to_le_bytes());
    bmp[14..18].copy_from_slice(&40_u32.to_le_bytes());
    bmp[18..22].copy_from_slice(&8_192_i32.to_le_bytes());
    bmp[22..26].copy_from_slice(&8_192_i32.to_le_bytes());
    bmp[26..28].copy_from_slice(&1_u16.to_le_bytes());
    bmp[28..30].copy_from_slice(&24_u16.to_le_bytes());
    assert!(matches!(
        img_codecs::decode_bmp_to_rgb8(&bmp),
        Err(img_codecs::PhotoEncodeError::Bmp(_))
    ));
}
