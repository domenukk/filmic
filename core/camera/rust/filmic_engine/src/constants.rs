//! Canonical domain, color-science, bit-depth, and container constants for `filmic_engine`.
//!
//! All numeric bounds, channel counts, bit-depth moduli, luma weights, and container
//! magic headers live here as the Single Source of Truth across production modules and tests.

/// Rec.709 / sRGB red luminance weight.
pub const LUMA_R: f32 = 0.2126;

/// Rec.709 / sRGB green luminance weight.
pub const LUMA_G: f32 = 0.7152;

/// Rec.709 / sRGB blue luminance weight.
pub const LUMA_B: f32 = 0.0722;

/// Maximum 8-bit luminance value as `f32`.
pub const LUMINANCE_MAX: f32 = 255.0;

/// Tolerance for verifying that [`LUMA_R`] + [`LUMA_G`] + [`LUMA_B`] equals `1.0`.
pub const LUMA_SUM_TOLERANCE: f32 = 1e-4;

/// Number of color channels in packed RGB8 buffers.
pub const RGB_CHANNELS: usize = 3;

/// Number of channels in packed RGBA8 / RGBA16F buffers.
pub const RGBA_CHANNELS: usize = 4;

/// Number of phase channels in a 2×2 Bayer CFA quad (R, G1, G2, B).
pub const CFA_CHANNELS: usize = 4;

/// Bytes per 16-bit unsigned integer sample.
pub const BYTES_PER_U16: usize = 2;

/// Number of distinct values representable by a `u8` (`256`), used as an exclusive modulus.
pub const U8_MODULUS: usize = (u8::MAX as usize) + 1;

/// Maximum `u8` value (`255`) as `usize`, used for prime-cycle test gradients.
pub const U8_MAX_MODULUS: usize = u8::MAX as usize;

/// Number of distinct values representable by a `u16` (`65_536`), used as an exclusive modulus.
pub const U16_MODULUS: usize = (u16::MAX as usize) + 1;

/// Number of distinct values representable by a `u16` (`65_536`) as `u32`.
pub const U16_MODULUS_U32: u32 = (u16::MAX as u32) + 1;

/// Multiplier (`257 = 0x0101`) that maps an 8-bit value `v` (`0..=255`) uniformly across `0..=65535`.
pub const BYTE_TO_U16_SCALE: u16 = 257;

/// Multiplier (`257`) as `u32` for 16-bit test pattern generation.
pub const BYTE_TO_U16_SCALE_U32: u32 = 257;

/// Mid-gray 8-bit pixel value (`128`).
pub const MID_GRAY_U8: u8 = 128;

/// Mid-range 16-bit pixel value (`32_768`).
pub const MID_GRAY_U16: u16 = 32_768;

/// Bytes per kilobyte (`1024.0`) for human-readable file size reporting.
pub const BYTES_PER_KIB_F64: f64 = 1024.0;

/// JPEG Start-Of-Image (SOI) marker (`0xFF, 0xD8`).
pub const JPEG_SOI_MARKER: [u8; 2] = [0xFF, 0xD8];

/// JPEG APP2 marker (`0xFF, 0xE2`) used for embedded ICC profiles.
pub const JPEG_APP2_MARKER: [u8; 2] = [0xFF, 0xE2];

/// ICC profile APP2 segment signature (`"ICC_PROFILE\0"`).
pub const ICC_PROFILE_HEADER: &[u8] = b"ICC_PROFILE\0";

/// Maximum payload bytes per JPEG APP2 ICC chunk (`65533 - 16 = 65517`).
pub const ICC_MAX_CHUNK_DATA: usize = 65_517;

/// Overhead bytes per JPEG APP2 ICC segment header (`2` marker + `2` length + `12` signature + `2` chunk numbers = `18`).
pub const ICC_SEGMENT_OVERHEAD: usize = 18;

/// TIFF little-endian magic header (`"II\x2A\x00"`).
pub const TIFF_LE_HEADER: &[u8; 4] = b"II\x2A\x00";

/// TIFF big-endian magic header (`"MM\x00\x2A"`).
pub const TIFF_BE_HEADER: &[u8; 4] = b"MM\x00\x2A";

/// Minimum valid TIFF/DNG header size in bytes (`8`).
pub const MIN_TIFF_HEADER_BYTES: usize = 8;

/// Modulo period (`2`) of a 2×2 RGGB Bayer Color Filter Array tile as `u32`.
pub const BAYER_CFA_MODULUS_U32: u32 = 2;

/// Number of bits per byte (`8`).
pub const BITS_PER_BYTE: u32 = 8;

/// Number of bytes per 32-bit SPIR-V instruction word (`4`).
pub const SPIRV_WORD_BYTES: usize = 4;

#[cfg(test)]
mod tests {
    use super::*;

    const EXPECTED_LUMA_SUM: f32 = 1.0;
    const EXPECTED_U8_MODULUS: usize = 256;
    const EXPECTED_U16_MODULUS: usize = 65_536;
    const EXPECTED_ICC_HEADER_LEN: usize = 12;

    #[test]
    fn test_rec709_luma_weights_sum_to_unity() {
        let sum = LUMA_R + LUMA_G + LUMA_B;
        assert!(
            (sum - EXPECTED_LUMA_SUM).abs() <= LUMA_SUM_TOLERANCE,
            "Rec.709 luma weights must sum to 1.0 within tolerance, got {sum}"
        );
    }

    #[test]
    fn test_bit_depth_and_scaling_invariants() {
        assert_eq!(U8_MODULUS, EXPECTED_U8_MODULUS);
        assert_eq!(U8_MAX_MODULUS, usize::from(u8::MAX));
        assert_eq!(U16_MODULUS, EXPECTED_U16_MODULUS);
        assert_eq!(usize::try_from(U16_MODULUS_U32), Ok(U16_MODULUS));
        assert_eq!(u16::from(u8::MAX) * BYTE_TO_U16_SCALE, u16::MAX);
        assert_eq!(u32::from(BYTE_TO_U16_SCALE), BYTE_TO_U16_SCALE_U32);
        assert_eq!(u16::from(MID_GRAY_U8) * 256, MID_GRAY_U16);
        assert_eq!(BAYER_CFA_MODULUS_U32, 2);
        assert_eq!(BITS_PER_BYTE, u8::BITS);
        assert_eq!(SPIRV_WORD_BYTES, size_of::<u32>());
    }

    #[test]
    fn test_container_headers_and_icc_constants() {
        assert_eq!(JPEG_SOI_MARKER, [0xFF, 0xD8]);
        assert_eq!(JPEG_APP2_MARKER, [0xFF, 0xE2]);
        assert_eq!(ICC_PROFILE_HEADER.len(), EXPECTED_ICC_HEADER_LEN);
        assert_eq!(TIFF_LE_HEADER.len(), 4);
        assert_eq!(TIFF_BE_HEADER.len(), 4);
        assert!(MIN_TIFF_HEADER_BYTES >= TIFF_LE_HEADER.len());
        assert!(u16::try_from(ICC_MAX_CHUNK_DATA + ICC_SEGMENT_OVERHEAD).is_ok());
    }
}
