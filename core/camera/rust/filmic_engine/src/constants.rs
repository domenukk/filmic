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

/// Number of compiled WGSL compute kernels reported by `filmic_engine_info`.
pub const COMPILED_KERNEL_COUNT: u32 = 6;

/// Number of embedded `.cube` 3D LUTs reported by `filmic_engine_info`.
pub const EMBEDDED_LUT_COUNT: u32 = 7;

/// Daylight white balance multipliers `[R, G, B, E]` used when a RAW file has no usable WB.
pub const DEFAULT_DAYLIGHT_WB_COEFFS: [f32; 4] = [2.04, 1.00, 1.62, 1.00];

/// Lower clamp for estimated RAW white balance gains.
pub const WB_GAIN_MIN: f32 = 0.5;

/// Upper clamp for estimated RAW white balance gains.
pub const WB_GAIN_MAX: f32 = 4.0;

/// Milliseconds per second, for reporting processing times.
pub const MILLIS_PER_SECOND: f32 = 1000.0;

/// Spectral RGB channel weights for [`crate::recipe::MonoContrastFilter::None`] (Rec.709 neutral).
pub const MONO_FILTER_NONE_WEIGHTS: [f32; 3] = [LUMA_R, LUMA_G, LUMA_B];

/// Spectral RGB channel weights for [`crate::recipe::MonoContrastFilter::Yellow`] (Wratten #8).
pub const MONO_FILTER_YELLOW_WEIGHTS: [f32; 3] = [0.34, 0.58, 0.08];

/// Spectral RGB channel weights for [`crate::recipe::MonoContrastFilter::Orange`] (Wratten #21).
pub const MONO_FILTER_ORANGE_WEIGHTS: [f32; 3] = [0.48, 0.47, 0.05];

/// Spectral RGB channel weights for [`crate::recipe::MonoContrastFilter::Red`] (Wratten #25).
pub const MONO_FILTER_RED_WEIGHTS: [f32; 3] = [0.72, 0.26, 0.02];

/// Spectral RGB channel weights for [`crate::recipe::MonoContrastFilter::Green`] (Wratten #11).
pub const MONO_FILTER_GREEN_WEIGHTS: [f32; 3] = [0.16, 0.76, 0.08];

/// Foreground subject plane depth in meters (`1.2 m`) on the synthetic calibration bench.
pub const SYNTHETIC_SUBJECT_DEPTH_M: f32 = 1.2;

/// Mid-ground plane depth in meters (`2.5 m`) on the synthetic calibration bench.
pub const SYNTHETIC_MIDGROUND_DEPTH_M: f32 = 2.5;

/// Background infinity plane depth in meters (`15.0 m`) on the synthetic calibration bench.
pub const SYNTHETIC_BACKGROUND_DEPTH_M: f32 = 15.0;

/// Minimum clamped optical focus distance in meters (`0.1 m`) to prevent division by zero.
pub const MIN_FOCUS_DISTANCE_M: f32 = 0.1;

/// Scale factor converting thin-lens diopter defocus (`|d_f - d_s| / (d_f * d_s)`) into pixel `CoC` radius.
pub const COC_DIOPTER_TO_PX_SCALE: f32 = 3.2;

/// Upper bound on synthetic Circle-of-Confusion blur radius in pixels so test benches remain fast.
pub const MAX_COC_RADIUS_PX: f32 = 4.0;

/// Left boundary (`0.35`) of the central rangefinder focus patch in normalized frame coordinates.
pub const RANGEFINDER_PATCH_X_MIN: f32 = 0.35;

/// Right boundary (`0.65`) of the central rangefinder focus patch in normalized frame coordinates.
pub const RANGEFINDER_PATCH_X_MAX: f32 = 0.65;

/// Top boundary (`0.40`) of the central rangefinder focus patch in normalized frame coordinates.
pub const RANGEFINDER_PATCH_Y_MIN: f32 = 0.40;

/// Bottom boundary (`0.60`) of the central rangefinder focus patch in normalized frame coordinates.
pub const RANGEFINDER_PATCH_Y_MAX: f32 = 0.60;

/// Minimum floor for running peak Sobel sharpness (`1e-4`) in [`crate::scopes::compute_rangefinder_patch_state`].
pub const RANGEFINDER_MIN_PEAK_SHARPNESS: f32 = 1e-4;

/// Relative sharpness deficit threshold (`1e-4`) below which the rangefinder split patch locks (`aligned = true`).
pub const RANGEFINDER_ALIGNED_EPSILON: f32 = 1e-4;

/// Gain factor `k` mapping normalized sharpness deficit `1 - S / S_peak` to `offset_norm`.
pub const RANGEFINDER_OFFSET_GAIN: f32 = 1.0;

/// Scale factor applied to mean Sobel gradient magnitude inside the rangefinder patch.
pub const RANGEFINDER_SHARPNESS_SCALE: f32 = 100.0;

/// Default WebGPU / Vulkan `max_storage_buffer_binding_size` limit (`128 MiB = 134,217,728` bytes).
pub const DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE: u64 = 128 * 1024 * 1024;

#[cfg(test)]
mod tests {
    use super::*;

    const EXPECTED_LUMA_SUM: f32 = 1.0;
    const EXPECTED_U8_MODULUS: usize = 256;
    const EXPECTED_U16_MODULUS: usize = 65_536;
    const EXPECTED_ICC_HEADER_LEN: usize = 12;

    #[test]
    fn test_rec709_and_mono_filter_luma_weights_sum_to_unity() {
        for (name, weights) in [
            ("None (Rec.709)", MONO_FILTER_NONE_WEIGHTS),
            ("Yellow (#8)", MONO_FILTER_YELLOW_WEIGHTS),
            ("Orange (#21)", MONO_FILTER_ORANGE_WEIGHTS),
            ("Red (#25)", MONO_FILTER_RED_WEIGHTS),
            ("Green (#11)", MONO_FILTER_GREEN_WEIGHTS),
        ] {
            let sum = weights[0] + weights[1] + weights[2];
            assert!(
                (sum - EXPECTED_LUMA_SUM).abs() <= LUMA_SUM_TOLERANCE,
                "{name} weights must sum to 1.0 within tolerance, got {sum}"
            );
        }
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
