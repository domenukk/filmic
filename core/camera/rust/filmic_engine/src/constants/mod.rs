//! Canonical domain, color-science, bit-depth, and container constants for `filmic_engine`.
//!
//! All numeric bounds, channel counts, bit-depth moduli, luma weights, and container
//! magic headers live here as the Single Source of Truth across production modules and tests.

pub mod burst_hdr;
pub mod civil_time;
pub mod color_spaces;
pub mod optics_and_spectral;
pub mod raw_pipeline;

pub use burst_hdr::*;
pub use civil_time::*;
pub use color_spaces::*;
pub use optics_and_spectral::*;
pub use raw_pipeline::*;

/// Rec.709 / sRGB red luminance weight.
pub const LUMA_R: f32 = 0.2126;

/// Rec.709 / sRGB green luminance weight.
pub const LUMA_G: f32 = 0.7152;

/// Rec.709 / sRGB blue luminance weight.
pub const LUMA_B: f32 = 0.0722;

/// Maximum 8-bit luminance value as `f32`.
pub const LUMINANCE_MAX: f32 = 255.0;

/// Maximum value of an unsigned 8-bit channel as `f32`.
pub const U8_MAX_F32: f32 = 255.0;

/// Tolerance for verifying that [`LUMA_R`] + [`LUMA_G`] + [`LUMA_B`] equals `1.0`.
pub const LUMA_SUM_TOLERANCE: f32 = 1e-4;

/// Standard IEC 61966-2-1 sRGB linear cut point (`0.0031308`).
pub const SRGB_LINEAR_CUT: f32 = 0.003_130_8;

/// Standard IEC 61966-2-1 sRGB linear toe slope (`12.92`).
pub const SRGB_LINEAR_SLOPE: f32 = 12.92;

/// Standard IEC 61966-2-1 sRGB gamma scale (`1.055`).
pub const SRGB_GAMMA_SCALE: f32 = 1.055;

/// Standard IEC 61966-2-1 sRGB gamma offset (`0.055`).
pub const SRGB_GAMMA_OFFSET: f32 = 0.055;

/// Standard IEC 61966-2-1 sRGB inverse gamma exponent (`1.0 / 2.4`).
pub const SRGB_INV_GAMMA: f32 = 1.0 / 2.4;

/// Number of color channels in packed RGB8 buffers.
pub const RGB_CHANNELS: usize = 3;

/// Number of elements in a 4×4 affine color matrix (row-major).
pub const COLOR_MATRIX_LEN: usize = 16;

/// Number of channels in packed RGBA8 / RGBA16F buffers.
pub const RGBA_CHANNELS: usize = 4;

/// Number of phase channels in a 2×2 Bayer CFA quad (R, G1, G2, B).
pub const CFA_CHANNELS: usize = 4;

/// RAW Bayer Red channel index (`0`).
pub const RAW_CHANNEL_R: usize = 0;

/// RAW Bayer Green channel index (`1`).
pub const RAW_CHANNEL_G1: usize = 1;

/// RAW Bayer Blue channel index (`2`).
pub const RAW_CHANNEL_B: usize = 2;

/// RAW Bayer second Green channel index (`3`).
pub const RAW_CHANNEL_G2: usize = 3;

/// Standard RGB Red channel index (`0`).
pub const RGB_CHANNEL_R: usize = 0;

/// Standard RGB Green channel index (`1`).
pub const RGB_CHANNEL_G: usize = 1;

/// Standard RGB Blue channel index (`2`).
pub const RGB_CHANNEL_B: usize = 2;

/// Minimum worker threads for parallel batch processing jobs (`1`).
pub const MIN_CONCURRENT_BATCH_THREADS: usize = 1;

/// Maximum worker threads for parallel batch processing jobs (`128`).
pub const MAX_CONCURRENT_BATCH_THREADS: usize = 128;

/// Shift to extract the 10 most significant bits from a 16-bit P010 pixel sample (`16 - 10 = 6`).
pub const P010_10BIT_EXTRACTION_SHIFT: u32 = 6;

/// Maximum 10-bit code value as `f32` (`1023.0`).
pub const MAX_10BIT_VALUE_F32: f32 = 1023.0;

/// Bytes per 16-bit unsigned integer sample.
pub const BYTES_PER_U16: usize = 2;

/// Bytes per 16-bit RGB sample (`2 bytes * 3 channels = 6 bytes`).
pub const BYTES_PER_U16_RGB: usize = BYTES_PER_U16 * RGB_CHANNELS;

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

/// Number of bytes in a kibibyte (`1024`).
pub const BYTES_PER_KIB: usize = 1024;

/// PNG Magic signature bytes (`\x89PNG\r\n\x1a\n`).
pub const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// JPEG Start-Of-Image (SOI) marker (`0xFF, 0xD8`).
pub const JPEG_SOI_MARKER: [u8; 2] = [0xFF, 0xD8];

/// JPEG APP2 marker (`0xFF, 0xE2`) used for embedded ICC profiles.
pub const JPEG_APP2_MARKER: [u8; 2] = [0xFF, 0xE2];

/// ICC profile APP2 segment signature (`"ICC_PROFILE\0"`).
pub const ICC_PROFILE_HEADER: &[u8] = b"ICC_PROFILE\0";

/// Standard 29-byte JPEG APP1 XMP namespace header (`"http://ns.adobe.com/xap/1.0/\0"`).
pub const XMP_APP1_HEADER: &[u8; 29] = b"http://ns.adobe.com/xap/1.0/\0";

/// Extended 35-byte JPEG APP1 `ExtendedXMP` namespace header (`"http://ns.adobe.com/xmp/extension/\0"`).
pub const XMP_EXT_APP1_HEADER: &[u8; 35] = b"http://ns.adobe.com/xmp/extension/\0";

/// Legacy recipe author name migrated to `"Filmic"` during [`crate::recipe::FilmRecipe::sanitize`].
pub const LEGACY_RECIPE_AUTHOR: &str = "Camera Zero";

/// Filmic XMP attribute name for the schema version (`"filmic:FormatVersion"`).
pub const XMP_ATTR_FORMAT_VERSION: &str = "filmic:FormatVersion";

/// Filmic XMP attribute name for the compact recipe JSON (`"filmic:RecipeJson"`).
pub const XMP_ATTR_RECIPE_JSON: &str = "filmic:RecipeJson";

/// Filmic XMP attribute name for ISO-6709 GPS coordinates (`"filmic:GpsIso6709"`).
pub const XMP_ATTR_GPS_ISO6709: &str = "filmic:GpsIso6709";

/// Filmic XMP attribute name for user-authored frame captions (`"filmic:UserCaption"`).
pub const XMP_ATTR_USER_CAPTION: &str = "filmic:UserCaption";

/// Filmic XMP attribute name for an active custom `.cube` LUT title (`"filmic:CustomLutTitle"`).
pub const XMP_ATTR_CUSTOM_LUT_TITLE: &str = "filmic:CustomLutTitle";

/// Filmic XMP attribute name for an active custom `.cube` LUT BLAKE3 hash (`"filmic:CustomLutBlake3"`).
pub const XMP_ATTR_CUSTOM_LUT_BLAKE3: &str = "filmic:CustomLutBlake3";

/// Filmic XMP attribute name for Film Sim default exposure bias (`"filmic:DefaultExposureEv"`).
pub const XMP_ATTR_DEFAULT_EXPOSURE_EV: &str = "filmic:DefaultExposureEv";

/// Filmic XMP attribute name for Film Sim AWB warmth shift in Kelvin (`"filmic:AwbShiftKelvin"`).
pub const XMP_ATTR_AWB_SHIFT_KELVIN: &str = "filmic:AwbShiftKelvin";

/// Filmic XMP attribute name for Film Sim AWB green/magenta tint shift (`"filmic:AwbShiftTint"`).
pub const XMP_ATTR_AWB_SHIFT_TINT: &str = "filmic:AwbShiftTint";

/// Minimum user white-balance temperature in Kelvin (`2000.0 K`).
pub const MIN_TEMP_K: f32 = 2_000.0;

/// Maximum user white-balance temperature in Kelvin (`12000.0 K`).
pub const MAX_TEMP_K: f32 = 12_000.0;

/// Canonical daylight D65 neutral white-balance temperature in Kelvin (`5500.0 K`).
pub const DEFAULT_TEMP_K: f32 = 5_500.0;

/// Minimum manual green/magenta tint offset (`-100.0`).
pub const MIN_TINT: f32 = -100.0;

/// Maximum manual green/magenta tint offset (`+100.0`).
pub const MAX_TINT: f32 = 100.0;

/// Neutral manual green/magenta tint offset (`0.0`).
pub const DEFAULT_TINT: f32 = 0.0;

/// Minimum Film Sim intrinsic default exposure compensation offset (`-2.0 EV`).
pub const DEFAULT_EXPOSURE_EV_MIN: f32 = -2.0;

/// Maximum Film Sim intrinsic default exposure compensation offset (`+2.0 EV`).
pub const DEFAULT_EXPOSURE_EV_MAX: f32 = 2.0;

/// Minimum Film Sim Auto White Balance warmth/coolness shift (`-2000.0 K`).
pub const AWB_SHIFT_KELVIN_MIN: f32 = -2_000.0;

/// Maximum Film Sim Auto White Balance warmth/coolness shift (`+2000.0 K`).
pub const AWB_SHIFT_KELVIN_MAX: f32 = 2_000.0;

/// Minimum Film Sim Auto White Balance green/magenta tint shift (`-50.0`).
pub const AWB_SHIFT_TINT_MIN: f32 = -50.0;

/// Maximum Film Sim Auto White Balance green/magenta tint shift (`+50.0`).
pub const AWB_SHIFT_TINT_MAX: f32 = 50.0;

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
pub const EMBEDDED_LUT_COUNT: u32 = 4;

/// Daylight white balance multipliers `[R, G, B, E]` used when a RAW file has no usable WB.
pub const DEFAULT_DAYLIGHT_WB_COEFFS: [f32; 4] = [2.04, 1.00, 1.62, 1.00];

/// Lower clamp for estimated RAW white balance gains.
pub const WB_GAIN_MIN: f32 = 0.5;

/// Upper clamp for estimated RAW white balance gains.
pub const WB_GAIN_MAX: f32 = 4.0;

/// Neutral (identity) white balance gain: the channel is left untouched.
pub const WB_GAIN_IDENTITY: f32 = 1.0;

/// Epsilon below which white balance multipliers are considered equal / uncalibrated.
pub const WB_EQUALITY_EPSILON: f32 = 1e-3;

/// Fractional bits of the Q16.16 fixed-point gains used when white-balancing RAW mosaics.
pub const WB_GAIN_Q16_SHIFT: u32 = 16;

/// `1.0` expressed as a Q16.16 fixed-point gain (`1 << WB_GAIN_Q16_SHIFT`).
pub const WB_GAIN_Q16_ONE: u32 = 1 << WB_GAIN_Q16_SHIFT;

/// [`WB_GAIN_Q16_ONE`] as `f32` (`65_536.0`), the scale between float and Q16.16 gains.
pub const WB_GAIN_Q16_ONE_F32: f32 = 65_536.0;

/// Milliseconds per second, for reporting processing times.
pub const MILLIS_PER_SECOND: f32 = 1000.0;
/// Milliseconds per second as an `f64` float.
pub const MILLIS_PER_SECOND_F64: f64 = 1000.0;

/// Scale factor (`100.0`) to convert normalized `[0.0, 1.0]` fractions to percentage points `[0.0, 100.0]`.
pub const PERCENT_SCALE: f32 = 100.0;

/// Lower bound of the canonical `AgX` `log2` encoding window in scene-linear EV.
/// Mirrors `AGX_MIN_EV` in `shaders/include/color_science.tmpl.wgsl`.
pub const AGX_MIN_EV: f32 = -12.473_93;

/// Upper bound of the canonical `AgX` `log2` encoding window in scene-linear EV.
/// Mirrors `AGX_MAX_EV` in `shaders/include/color_science.tmpl.wgsl`.
pub const AGX_MAX_EV: f32 = 4.026_069;

/// Smallest scene-linear value fed to the `AgX` `log2` encoding (avoids `log2(0)`).
pub const AGX_MIN_LINEAR: f32 = 1e-10;

/// `AgX` default-contrast sigmoid polynomial coefficients, highest power (`x⁶`) first.
/// Mirrors `AGX_C6..AGX_C0` in `shaders/include/color_science.tmpl.wgsl`.
pub const AGX_SIGMOID_COEFFICIENTS: [f32; 7] =
    [15.5, -40.14, 31.96, -6.868, 0.4298, 0.1191, -0.002_32];

/// ACES filmic fit coefficients `[a, b, c, d, e]` (`(x(ax+b)) / (x(cx+d)+e)`).
/// Mirrors `ACES_A..ACES_E` in `shaders/include/color_science.tmpl.wgsl`.
pub const ACES_FIT_COEFFICIENTS: [f32; 5] = [2.51, 0.03, 2.43, 0.59, 0.14];

/// [`crate::recipe::FilmRecipe::tonemap_mode`] code selecting the `AgX` tonemap.
pub const TONEMAP_MODE_AGX: i32 = 0;

/// [`crate::recipe::FilmRecipe::tonemap_mode`] code selecting the ACES fit.
pub const TONEMAP_MODE_ACES: i32 = 1;

/// [`crate::recipe::FilmRecipe::tonemap_mode`] code selecting the Reinhard curve.
pub const TONEMAP_MODE_REINHARD: i32 = 2;

/// [`crate::recipe::FilmRecipe::tonemap_mode`] code selecting the energy-conserving hue-preserving `Sigmoid` curve.
pub const TONEMAP_MODE_SIGMOID: i32 = 3;

/// Maximum valid [`crate::recipe::FilmRecipe::tonemap_mode`] code (`0..=3`).
pub const TONEMAP_MODE_MAX: i32 = TONEMAP_MODE_SIGMOID;

/// Hyperbolic toe knee (`0.06`) anchoring `shadow_lift` at pure black (`0.0 -> 0.0`).
pub const SHADOW_LIFT_BLACK_ANCHOR_TAU: f32 = 0.06;

/// Default relative black-point exposure headroom (`-10.0 EV` below `0.18` middle grey) for parametric `AgX`.
pub const AGX_DEFAULT_MIN_EV_REL: f32 = -10.0;

/// Default relative white-point exposure headroom (`+6.5 EV` above `0.18` middle grey) for parametric `AgX`.
pub const AGX_DEFAULT_MAX_EV_REL: f32 = 6.5;

/// Default normalized contrast slope at the `0.18` middle-grey pivot for parametric hyperbolic-power `AgX`.
pub const AGX_DEFAULT_SLOPE: f32 = 2.45;

/// Default hyperbolic toe power exponent for parametric `AgX`.
pub const AGX_DEFAULT_TOE_POWER: f32 = 1.65;

/// Default hyperbolic shoulder power exponent for parametric `AgX`.
pub const AGX_DEFAULT_SHOULDER_POWER: f32 = 3.10;

/// Scene-linear middle-grey reflectance pivot (`0.18`) for `AgX` and `Sigmoid` view transforms.
pub const AGX_PIVOT_LINEAR: f32 = 0.18;

/// Display-encoded middle-grey target (`0.50`) at [`AGX_PIVOT_LINEAR`] for parametric `AgX`.
pub const AGX_PIVOT_DISPLAY: f32 = 0.50;

/// Default generalized log-logistic contrast exponent (`c`) for `Sigmoid` (`tonemap_mode == 3`).
pub const SIGMOID_DEFAULT_CONTRAST: f32 = 1.45;

/// Display-encoded middle-grey target (`0.48`) at [`AGX_PIVOT_LINEAR`] for `Sigmoid`.
pub const SIGMOID_PIVOT_DISPLAY: f32 = 0.48;

/// Maximum 7-octave (`L0..L6`) decomposition depth for high-megapixel `multiscale_pyramid` frames.
pub const PYRAMID_MAX_OCTAVES: usize = 7;

/// 6-octave (`L0..L5`) decomposition depth for 4K / 12 MP `multiscale_pyramid` frames.
pub const PYRAMID_6_OCTAVES: usize = 6;

/// Standard 5-octave (`L0..L4`) decomposition depth for `<= 2K` `multiscale_pyramid` frames.
pub const PYRAMID_STANDARD_OCTAVES: usize = 5;

/// Fast 3-octave (`L0..L2`) decomposition depth for tiny (`< 16 px`) frames in `multiscale_pyramid`.
pub const PYRAMID_FAST_OCTAVES: usize = 3;

/// Minimum frame dimension (`16 px`) required to execute 5 pyramid octaves (`L0..L4`).
pub const PYRAMID_MIN_DIM_FOR_5_OCTAVES: u32 = 16;

/// Minimum frame dimension (`64 px`) required to execute 6 pyramid octaves (`L0..L5`).
pub const PYRAMID_MIN_DIM_FOR_6_OCTAVES: u32 = 64;

/// Minimum frame dimension (`128 px`) required to execute 7 pyramid octaves (`L0..L6`).
pub const PYRAMID_MIN_DIM_FOR_7_OCTAVES: u32 = 128;

/// Minimum `spatial_scale` (`max(w, h) / 1080`) that unlocks `L5` (`6` octaves).
pub const PYRAMID_HIGH_MP_SCALE_L5: f32 = 2.25;

/// Minimum `spatial_scale` (`max(w, h) / 1080`) that unlocks `L5` + `L6` (`7` octaves, `>= 24 MP`).
pub const PYRAMID_HIGH_MP_SCALE_L6: f32 = 4.0;

/// Exact FIR support halo radius (`80 px`) for seamless 16-px-aligned 5-octave pyramid ROI tiling.
pub const PYRAMID_FIR_HALO_PX: u32 = 80;

/// Exact FIR support halo radius (`224 px` = `7 × 32`, `>= 190 px`) for seamless 32-px-aligned 6-octave pyramid ROI tiling.
pub const PYRAMID_L5_FIR_HALO_PX: u32 = 224;

/// Exact FIR support halo radius (`384 px` = `6 × 64`, `>= 382 px`) for seamless 64-px-aligned 7-octave pyramid ROI tiling.
pub const PYRAMID_L6_FIR_HALO_PX: u32 = 384;

/// Exact FIR support halo radius (`20 px`) for 3-octave pyramid ROI tiling on tiny frames.
pub const PYRAMID_FAST_FIR_HALO_PX: u32 = 20;

/// Activity threshold (`1e-5`) for scene-linear Tone Equalizer shadow/highlight controls.
pub const TONE_EQ_ACTIVE_EPS: f32 = 1.0e-5;

/// Edge-preserving variance regularization `epsilon` (`0.020`) for multi-scale log2-luminance EIGF.
pub const TONE_EQ_EIGF_EPSILON: f32 = 0.020;

/// Edge-stopping range scale `sigma_r` (`0.70 EV`) in log2 luminance space during pyramid collapse.
pub const TONE_EQ_EDGE_SIGMA_EV: f32 = 0.70;

/// Weight sum floor (`1e-6`) guarding normalized edge-stopped pyramid upsampling against division by zero.
pub const TONE_EQ_EDGE_WEIGHT_FLOOR: f32 = 1.0e-6;

/// Upper log2-luminance pivot (`-1.20 EV`) below which the Tone Equalizer shadow-recovery band engages.
pub const TONE_EQ_SHADOW_PIVOT_EV: f32 = 1.20;

/// Log2-luminance transition span (`4.30 EV`, reaching unity at `-5.50 EV`) for shadow recovery.
pub const TONE_EQ_SHADOW_SPAN_EV: f32 = 4.30;

/// Maximum scene-linear shadow-zone log2 exposure adjustment (`±2.25 EV`) at full `shadow_lift`.
pub const TONE_EQ_SHADOW_MAX_EV: f32 = 2.25;

/// Lower log2-luminance onset (`-2.25 EV`) above which the Tone Equalizer highlight-recovery band engages.
pub const TONE_EQ_HIGHLIGHT_START_EV: f32 = -2.25;

/// Log2-luminance transition span (`3.00 EV`, reaching unity at `+0.75 EV`) for highlight recovery.
pub const TONE_EQ_HIGHLIGHT_SPAN_EV: f32 = 3.00;

/// Maximum scene-linear highlight-zone log2 exposure pullback (`-1.10 EV`) at full `highlight_rolloff`.
pub const TONE_EQ_HIGHLIGHT_MAX_EV: f32 = 1.10;

/// Symmetric exposure clamp (`±3.0 EV`) bounding combined Tone Equalizer log2 gain.
pub const TONE_EQ_MAX_DELTA_EV: f32 = 3.0;

/// Minimum positive shadow lift (`+0.15 EV`) before deep-shadow chroma-noise safety roll-off engages.
pub const TONE_EQ_CHROMA_LIFT_START_EV: f32 = 0.15;

/// Positive lift span (`1.35 EV`) saturating the lift gate of deep-shadow chroma safety roll-off.
pub const TONE_EQ_CHROMA_LIFT_SPAN_EV: f32 = 1.35;

/// Deep-shadow log2-luminance depth (`4.20`, i.e., `l_base < -4.20 EV`) protecting skin and foliage from desaturation.
pub const TONE_EQ_CHROMA_SHADOW_START_EV: f32 = 4.20;

/// Deep-shadow log2-luminance span (`3.80 EV`, saturating at `-8.0 EV`) for chroma safety roll-off.
pub const TONE_EQ_CHROMA_SHADOW_SPAN_EV: f32 = 3.80;

/// Maximum luminance-preserving chroma pull-in (`28%`) on extreme `-8 EV` lifted shadow noise.
pub const TONE_EQ_SHADOW_CHROMA_MAX_DESAT: f32 = 0.28;

/// Display value above which the highlight roll-off blends toward white.
/// Mirrors `HIGHLIGHT_ROLLOFF_START` in `shaders/include/color_science.tmpl.wgsl`.
pub const HIGHLIGHT_ROLLOFF_START: f32 = 0.8;

/// Contrast values within this distance of `1.0` leave the image untouched.
pub const CONTRAST_EPSILON: f32 = 0.01;

/// Display-space pivot of the contrast, HDR contrast, and master S-curve controls.
pub const S_CURVE_NEUTRAL_MIDPOINT: f32 = 0.5;

/// Scale factor applied to [`crate::recipe::FilmRecipe::hdr_intensity`] in the RAW capture tone
/// chain (`1.0 + hdr_intensity * HDR_CONTRAST_SCALE`).
/// Mirrors `HDR_CONTRAST_SCALE` in `shaders/film_grade_image.tmpl.wgsl`.
pub const HDR_CONTRAST_SCALE: f32 = 0.25;

/// Curve midpoints within this distance of [`S_CURVE_NEUTRAL_MIDPOINT`] skip the S-curve.
pub const S_CURVE_EPSILON: f32 = 0.01;

/// Guard against a zero denominator in the S-curve exponent.
pub const S_CURVE_MIN_DENOM: f32 = 0.001;

/// Floor applied to the S-curve `pow` base so `pow(0, k)` never produces NaN gradients.
pub const S_CURVE_POW_FLOOR: f32 = 1e-6;

/// Default dimension size (`33`) of the 3D LUT lattice per axis as `u8`.
pub const DEFAULT_LUT_DIM_U8: u8 = 33;

/// Default dimension size (`33`) of the 3D LUT lattice per axis.
pub const DEFAULT_LUT_DIM: usize = DEFAULT_LUT_DIM_U8 as usize;

/// Spatial box filter radius (`2`) for false color exposure analysis.
pub const FALSE_COLOR_BOX_FILTER_RADIUS: usize = 2;

/// Spatial box filter radius (`4`) for zebra stripe over/under-exposure analysis.
pub const ZEBRA_BOX_FILTER_RADIUS: usize = 4;

/// Total number of 3D LUT entries ($33^3 = 35,937$) in a default lattice.
pub const DEFAULT_LUT_ENTRIES: usize = DEFAULT_LUT_DIM * DEFAULT_LUT_DIM * DEFAULT_LUT_DIM;

/// Total number of float elements ($35,937 \times 4 = 143,748$) in an RGBA 3D LUT lattice.
pub const DEFAULT_LUT_FLOATS: usize = DEFAULT_LUT_ENTRIES * RGBA_CHANNELS;

/// Default WebGPU / Vulkan `max_storage_buffer_binding_size` limit (`128 MiB = 134,217,728` bytes).
pub const DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE: u64 = 128 * 1024 * 1024;

/// Desktop / high-memory non-mobile per-dispatch storage buffer binding ceiling (`256 MiB`),
/// raising `50 MP` (`8160×6144`) pyramid/warp tile sizing up to `2880×2880` (`<= 9` tiles)
/// when adapter limits allow, while post-dispatch scratch trimming keeps Peak RSS bounded.
pub const DESKTOP_MAX_STORAGE_BUFFER_BINDING_SIZE: u64 = 256 * 1024 * 1024;

/// Mobile (`Android` / `iOS`) per-dispatch storage buffer binding ceiling (`64 MiB`), used for
/// explicit 64 MiB memory-cap verification on 50 MP frames.
pub const MOBILE_MAX_STORAGE_BUFFER_BINDING_SIZE: u64 = 64 * 1024 * 1024;

/// Watchdog-safe mobile (`Android` Mali/Adreno & `iOS`) single-dispatch compute pixel ceiling
/// (`8,388,608` pixels = `8 Mi px`, bounded above by adapter `maxStorageBufferRange` and paired
/// with balanced tile splitting so 12 MP `4000×3000` frames split into `4–6` balanced `2–4 MP`
/// tiles instead of collapsing into `40–108` pyramid-halo tiles).
pub const MOBILE_MAX_SINGLE_SUBMISSION_PIXELS: u64 = 8 * 1024 * 1024;

/// Watchdog-safe mobile (`Android` / `iOS`) single-dispatch `RGBA_F32` storage binding budget
/// (`128 MiB = 134,217,728` bytes = [`MOBILE_MAX_SINGLE_SUBMISSION_PIXELS`] × [`RGBA_F32_BYTES_PER_PIXEL`]).
pub const MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES: u64 =
    MOBILE_MAX_SINGLE_SUBMISSION_PIXELS * RGBA_F32_BYTES_PER_PIXEL;

/// Per-submission mobile (`Android`) capture tile `RGBA_F32` storage binding ceiling (`48 MiB` =
/// `3,145,728` pixels ≈ `1760×1760` padded tile) applied while the live camera viewfinder is
/// actively rendering so no single capture command buffer monopolizes the GPU queue long enough
/// to trigger `500 ms` preview fence timeouts.
pub const MOBILE_LIVE_VIEWFINDER_MAX_DISPATCH_BINDING_BYTES: u64 = 48 * 1024 * 1024;

/// Brief inter-tile pause in milliseconds (`12 ms`) yielded on mobile between multi-tile still
/// compute submissions when the live camera viewfinder is actively rendering so 30 fps Vulkan
/// preview frames interleave without hitting `500 ms` fence timeouts.
pub const LIVE_PREVIEW_GPU_INTERLEAVE_YIELD_MS: u64 = 12;

/// Radius of the 5×5 Malvar-He-Cutler Bayer demosaicing kernel footprint.
pub const DEMOSAIC_HALO_RADIUS: u32 = 2;

/// Radius of the same-phase 5×5 bilateral Bayer denoiser (9×9 photosite span).
pub const DENOISE_HALO_RADIUS: u32 = 4;

/// Radius of the 5-tap separable Gaussian halation bloom blur (1D expansion).
pub const BLUR_HALO_RADIUS: u32 = 4;

/// Radius of the color grading search apron (clarity, halation, CAS, NLM).
pub const GRADE_HALO_RADIUS: u32 = 3;

/// Total pipeline halo padding radius across all compute passes (2 + 4 + 4 + 3 = 13).
pub const TOTAL_PIPELINE_HALO_RADIUS: u32 =
    DEMOSAIC_HALO_RADIUS + DENOISE_HALO_RADIUS + BLUR_HALO_RADIUS + GRADE_HALO_RADIUS;

/// Bytes per RGBA f32 pixel (`4 * 4 = 16`).
pub const RGBA_F32_BYTES_PER_PIXEL: u64 = 16;

/// Alignment of tile dimensions to GPU compute workgroup boundaries (`32`).
pub const TILE_WORKGROUP_ALIGNMENT: u32 = 32;

/// Sentinel JPEG quality (`0`) indicating a live viewfinder frame that skips JPEG encoding.
pub const LIVE_PREVIEW_NO_JPEG_QUALITY: u8 = 0;

/// Sentinel JPEG quality (`1`) indicating a live viewfinder or interactive slider frame
/// that skips both JPEG encoding and ungraded BMP encoding (returning only `preview_bmp_bytes`).
pub const LIVE_PREVIEW_GRADED_ONLY_QUALITY: u8 = 1;

/// Sentinel JPEG quality (`2`) indicating a zero-copy `FlutterTexture` scope/telemetry tick
/// that evaluates downscaled scopes and a compact shutter-card BMP on CPU without touching
/// the shared GPU compute queue.
pub const LIVE_PREVIEW_TEXTURE_SCOPE_QUALITY: u8 = 2;

/// Maximum downscaled long-edge dimension (`160`) for CPU-graded shutter-card thumbnails and
/// scope evaluation during zero-copy `FlutterTexture` preview (`jpeg_quality == 2`).
pub const LIVE_PREVIEW_TEXTURE_THUMB_MAX_DIM: u32 = 160;

/// Maximum long-edge dimension (`2048`) eligible for the zero-allocation cached `17³` point-grade
/// LUT CPU fallback while the hardware GPU is occupied by still capture or warmup.
pub const LIVE_PREVIEW_LUT_FALLBACK_MAX_DIM: u32 = 2048;

/// Maximum downscaled dimension (`64`) for real-time live viewfinder scope evaluation (`jpeg_quality <= 1`).
pub const LIVE_PREVIEW_SCOPE_MAX_DIM: u32 = 64;

/// Largest live-preview graded RGB scratch buffer (in bytes, one packed 1080p RGB8 frame) that
/// is retained between viewfinder frames; larger one-off frames release their buffer.
pub const LIVE_PREVIEW_MAX_RETAINED_SCRATCH_BYTES: usize = 1920 * 1080 * RGB_CHANNELS;

/// Canonical TIFF/DNG Make tag value written to exported DNG IFD0 headers.
pub const DNG_MAKE_FILMIC: &str = "Filmic";

/// Canonical TIFF/DNG Model tag value written to exported DNG IFD0 headers.
pub const DNG_MODEL_FILMIC: &str = "Filmic Digital Negative";

/// Linear coefficient for perceptual film grain polynomial scaling (`0.60`).
pub const GRAIN_LINEAR_WEIGHT: f32 = 0.60;

/// Quadratic coefficient for perceptual film grain polynomial scaling (`0.40`).
pub const GRAIN_QUADRATIC_WEIGHT: f32 = 0.40;

/// Warm dye cloud dispersion coefficient for the red layer in organic film grain (`1.02`).
pub const GRAIN_DYE_DISPERSION_RED: f32 = 1.02;

/// Warm dye cloud dispersion coefficient for the green layer in organic film grain (`1.00`).
pub const GRAIN_DYE_DISPERSION_GREEN: f32 = 1.00;

/// Warm dye cloud dispersion coefficient for the blue layer in organic film grain (`0.98`).
pub const GRAIN_DYE_DISPERSION_BLUE: f32 = 0.98;

/// Minimum uniform random sample `u_1` threshold (`1e-6`) for Box-Muller Gaussian noise generation.
pub const BOX_MULLER_MIN_U1: f32 = 1e-6;

/// Deterministic secondary salt offset (`1337`) for Box-Muller noise phase angle (`u_2`).
pub const GRAIN_SALT_SECONDARY_OFFSET: u32 = 1337;

/// Reference long-edge resolution (`1080.0`) for normalizing silver-halide film grain coordinates on high-resolution frames.
pub const GRAIN_REFERENCE_LONG_EDGE: f32 = 1080.0;

/// Fine silver-halide grain octave pitch (`64.0` cells/mm across a 36 mm full-frame gate, `~1.7–2.2 px/cell` at 1:1 12–16 MP RAW).
pub const GRAIN_OCTAVE_FREQ_0: f32 = 64.0;

/// Medium chromogenic dye-cloud cluster octave pitch (`28.0` cells/mm across a 36 mm gate, `~1.3–2.0 px/cell` on 1280–2048 px previews).
pub const GRAIN_OCTAVE_FREQ_1: f32 = 28.0;

/// Coarse emulsion micro-mottle & low-resolution Nyquist-safe anchor pitch (`8.5` cells/mm across a 36 mm gate, `~1.9 px/cell` at 640 px).
pub const GRAIN_OCTAVE_FREQ_2: f32 = 8.5;

/// Floating-point decimal precision (`6`) for standard 3D `.cube` LUT lattice exports.
pub const CUBE_LUT_FLOAT_PRECISION: usize = 6;

/// Canonical file extension string for `.cube` 3D LUT tables without leading dot.
pub const CUBE_EXTENSION_STR: &str = "cube";

/// Canonical file extension string for `.dng` negatives without leading dot.
pub const DNG_EXTENSION_STR: &str = "dng";

/// Canonical file extension string for `.filmic` recipes without leading dot.
pub const FILMIC_EXTENSION_STR: &str = "filmic";

/// Default light leak corner intensity.
pub const LIGHT_LEAK_CORNER_INTENSITY: f32 = 0.85;

/// Vignette midtone falloff power exponent.
pub const VIGNETTE_FALLOFF_EXPONENT: f32 = 2.2;

/// Halation red diffusion blur radius multiplier.
pub const HALATION_DIFFUSION_RADIUS_SCALE: f32 = 1.6;

/// Contrast Adaptive Sharpening (CAS) peak limiter floor.
pub const CAS_PEAK_LIMITER_FLOOR: f32 = 1e-5;

/// Local tone mapping spatial filter Gaussian kernel radius.
pub const LOCAL_TM_GAUSSIAN_RADIUS: i32 = 2;

/// Subtractive color mixing cyan/magenta/yellow density exponent.
pub const SUBTRACTIVE_CMY_DENSITY_EXPONENT: f32 = 1.4;

/// Split toning shadow tint pivot threshold.
pub const SPLIT_TONE_SHADOW_PIVOT: f32 = 0.33;

/// Split toning highlight tint pivot threshold.
pub const SPLIT_TONE_HIGHLIGHT_PIVOT: f32 = 0.67;

/// Clarity local contrast bilateral range variance.
pub const CLARITY_BILATERAL_RANGE_SIGMA: f32 = 0.15;

/// Cross-platform monotonic stopwatch (`std::time::Instant` on native, `performance.now()` on
/// `wasm32`, where `Instant::now()` panics).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stopwatch {
    #[cfg(not(target_arch = "wasm32"))]
    started: std::time::Instant,
    #[cfg(target_arch = "wasm32")]
    started_ms: f64,
}

/// Browser monotonic clock in milliseconds (`performance.now()`), or wall-clock
/// `Date.now()` in a context without a `Window` (e.g. a worker).
#[cfg(target_arch = "wasm32")]
fn browser_now_ms() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or_else(js_sys::Date::now, |performance| performance.now())
}

impl Stopwatch {
    /// Starts a new stopwatch measurement.
    #[inline]
    #[must_use]
    pub(crate) fn start() -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            started: std::time::Instant::now(),
            #[cfg(target_arch = "wasm32")]
            started_ms: browser_now_ms(),
        }
    }

    /// Returns the elapsed time in milliseconds as `f64`.
    #[inline]
    #[must_use]
    pub(crate) fn elapsed_ms_f64(self) -> f64 {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.started.elapsed().as_secs_f64() * MILLIS_PER_SECOND_F64
        }
        #[cfg(target_arch = "wasm32")]
        {
            browser_now_ms() - self.started_ms
        }
    }

    /// Returns the elapsed time in milliseconds.
    #[inline]
    #[must_use]
    pub(crate) fn elapsed_ms(self) -> f32 {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.started.elapsed().as_secs_f32() * MILLIS_PER_SECOND
        }
        #[cfg(target_arch = "wasm32")]
        {
            let secs = (self.elapsed_ms_f64() / MILLIS_PER_SECOND_F64).max(0.0);
            std::time::Duration::try_from_secs_f64(secs)
                .map_or(0.0, |d| d.as_secs_f32() * MILLIS_PER_SECOND)
        }
    }
}

/// Standard file extension for Adobe/Iridas 3D LUT documents (`".cube"`).
pub const CUBE_FILE_EXTENSION: &str = ".cube";

/// Archival photo delivery quality (`95`): JPEG keeps full-resolution 4:4:4 chroma.
pub const PHOTO_QUALITY_ARCHIVAL: u8 = 95;

/// Balanced photo delivery quality (`88`): JPEG switches to 4:2:0 chroma (~3x smaller files).
pub const PHOTO_QUALITY_BALANCED: u8 = 88;

/// Lowest JPEG quality that keeps full-resolution 4:4:4 chroma; lower qualities use 4:2:0.
pub const CHROMA_444_MIN_QUALITY: u8 = 95;

/// Quality of the compact optimized JPEG preview / ungraded thumbnails returned to the UI (`90`).
pub const PREVIEW_THUMBNAIL_JPEG_QUALITY: u8 = 90;

/// `libwebp` lossy encoder effort (`method`, `0` = fastest ... `6` = smallest output).
pub const WEBP_ENCODER_METHOD: u8 = 4;

/// Standard default JPEG quality (the archival preset, `95`).
pub const DEFAULT_JPEG_QUALITY: u8 = PHOTO_QUALITY_ARCHIVAL;

/// Minimum valid JPEG compression quality (`1`).
pub const MIN_JPEG_QUALITY: u8 = 1;

/// Maximum valid JPEG compression quality (`100`).
pub const MAX_JPEG_QUALITY: u8 = 100;

/// Default output directory name for batch processing jobs (`"output"`).
pub const DEFAULT_BATCH_OUTPUT_DIR: &str = "output";

/// Default fallback file stem for unnamed batch outputs (`"output"`).
pub const DEFAULT_FALLBACK_FILE_STEM: &str = "output";

/// Standard 64-character terminal horizontal box divider line.
pub const BOX_DIVIDER: &str = "────────────────────────────────────────────────────────────────";

/// Standard 64-character terminal horizontal box divider line with trailing newline.
pub const BOX_DIVIDER_NL: &str =
    "────────────────────────────────────────────────────────────────\n";

// --- FFI-adjacent constants (kept outside `crate::api` so FRB does not export them) ---

/// Error message when attempting to develop a frame with `HardwareLogSource::None`.
pub const ERR_NONE_LOG_SOURCE: &str = "cannot develop log video frame with HardwareLogSource::None";

/// Error message when a single-frame batch produces no output frames.
pub const ERR_EMPTY_DEVELOPED_BATCH: &str = "develop_log_video_clip_frames returned no frames";

/// Error message when benchmarking a mode whose 180-degree shutter denominator is zero.
pub const ERR_INVALID_SHUTTER_DENOMINATOR: &str =
    "video benchmark mode produced invalid 180-degree shutter denominator";

/// Neutral RGB white-balance channel gains `[R, G, B]` for single-frame SDR grading (`S7`).
pub const NEUTRAL_WB_GAINS: [f32; 3] = [1.0, 1.0, 1.0];

/// Neutral exposure compensation delta in EV stops (`S7`).
pub const NEUTRAL_EV_DELTA: f32 = 0.0;

/// Scale factor when deriving a `u64` grain base seed from `recipe.time` (`S7`).
pub const GRAIN_BASE_SEED_TIME_SCALE: f32 = 10_000.0;

/// `LOG_SYNTHETIC_MID_GRAY` used by `api/video/mod.rs`.
pub const LOG_SYNTHETIC_MID_GRAY: u64 = 470;

/// `LOG_SYNTHETIC_R_STEP` used by `api/video/mod.rs`.
pub const LOG_SYNTHETIC_R_STEP: u64 = 13;

/// `LOG_SYNTHETIC_G_STEP` used by `api/video/mod.rs`.
pub const LOG_SYNTHETIC_G_STEP: u64 = 29;

/// `LOG_SYNTHETIC_B_STEP` used by `api/video/mod.rs`.
pub const LOG_SYNTHETIC_B_STEP: u64 = 47;

/// `LOG_SYNTHETIC_FRAME_STRIDE` used by `api/video/mod.rs`.
pub const LOG_SYNTHETIC_FRAME_STRIDE: u64 = 61;

/// `LOG_10BIT_CODE_MASK` used by `api/video/mod.rs`.
pub const LOG_10BIT_CODE_MASK: u64 = 0x3FF;

/// `BMP_HEADER_BYTES` used by `api/video/mod.rs`.
pub const BMP_HEADER_BYTES: usize = 54;

/// `BMP_SIGNATURE_B` used by `api/video/mod.rs`.
pub const BMP_SIGNATURE_B: u8 = 0x42;

/// `BMP_SIGNATURE_M` used by `api/video/mod.rs`.
pub const BMP_SIGNATURE_M: u8 = 0x4D;

/// `BMP_WIDTH_OFFSET` used by `api/video/mod.rs`.
pub const BMP_WIDTH_OFFSET: usize = 18;

/// `BMP_HEIGHT_OFFSET` used by `api/video/mod.rs`.
pub const BMP_HEIGHT_OFFSET: usize = 22;

/// `BMP_BPP_OFFSET` used by `api/video/mod.rs`.
pub const BMP_BPP_OFFSET: usize = 28;

/// `BMP_BITS_PER_PIXEL_24` used by `api/video/mod.rs`.
pub const BMP_BITS_PER_PIXEL_24: u16 = 24;

/// `SRGB_EOTF_CUT` used by `api/video/mod.rs`.
pub const SRGB_EOTF_CUT: f32 = 0.04045;

/// `SRGB_EOTF_LINEAR_SLOPE` used by `api/video/mod.rs`.
pub const SRGB_EOTF_LINEAR_SLOPE: f32 = 12.92;

/// `SRGB_EOTF_OFFSET` used by `api/video/mod.rs`.
pub const SRGB_EOTF_OFFSET: f32 = 0.055;

/// `SRGB_EOTF_SCALE` used by `api/video/mod.rs`.
pub const SRGB_EOTF_SCALE: f32 = 1.055;

/// `SRGB_EOTF_GAMMA` used by `api/video/mod.rs`.
pub const SRGB_EOTF_GAMMA: f32 = 2.4;

/// `MIN_REINHARD_DENOM` used by `api/video/mod.rs`.
pub const MIN_REINHARD_DENOM: f32 = 0.04;

/// `HEX_RADIX` used by `api/develop_helpers.rs`.
pub const HEX_RADIX: u32 = 16;

/// `EMPTY_GPU_CACHE_DIR_ERROR` used by `api/gpu_cache.rs`.
pub const EMPTY_GPU_CACHE_DIR_ERROR: &str = "GPU cache directory must not be empty";

/// `RECIPE_DEEP_LINK_SCHEME_PREFIX` used by `api/mod.rs`.
pub const RECIPE_DEEP_LINK_SCHEME_PREFIX: &str = "filmic://recipe?";

/// `QUERY_KEY_JSON` used by `api/mod.rs`.
pub const QUERY_KEY_JSON: &str = "json";

/// `QUERY_KEY_EXPLANATION` used by `api/mod.rs`.
pub const QUERY_KEY_EXPLANATION: &str = "explanation";

/// `QUERY_KEY_DESCRIPTION` used by `api/mod.rs`.
pub const QUERY_KEY_DESCRIPTION: &str = "description";

/// Maximum prefix bytes (`256 KiB`) read from a DNG file header when extracting IFD0 + Exif `SubIFD` tags.
pub const DNG_EXIF_HEADER_READ_BYTES: u64 = 256 * 1024;

/// Helmholtz-Kohlrausch brightness-chroma coupling scale `k_HK` in `B_HK(L, C) = L * (1 + k_HK * C^p_HK)`.
pub const OKLCH_HK_SCALE: f32 = 0.24;

/// Helmholtz-Kohlrausch brightness-chroma exponent `p_HK` (`1.3365`).
pub const OKLCH_HK_EXP: f32 = 1.3365;

/// Neutral-grey chroma taper knee `epsilon_C` in `C^2 / (C^2 + epsilon_C^2)` for 8-band `OKLCH` hue shifts.
pub const OKLCH_HUE_SHIFT_CHROMA_EPS: f32 = 0.020;

/// Minimum GPU `BUFFER_MODE` 3D LUT cube edge dimension (`17`).
pub const MIN_GPU_LUT_DIM: usize = 17;

/// Maximum GPU `BUFFER_MODE` 3D LUT cube edge dimension (`65`).
pub const MAX_GPU_LUT_DIM: usize = 65;

/// O'Neill PCG-RXS-M-XS-32 LCG multiplier (`747_796_405`).
pub const PCG_STATE_MUL: u32 = 747_796_405;

/// O'Neill PCG-RXS-M-XS-32 LCG odd increment (`2_891_336_453`).
pub const PCG_STATE_INC: u32 = 2_891_336_453;

/// O'Neill PCG-RXS-M-XS-32 output permutation multiplier (`277_803_737`).
pub const PCG_PERM_MUL: u32 = 277_803_737;

/// Exact IEEE-754 power-of-two scale (`2^-24 = 1.0 / 16_777_216.0`) mapping `u32 >> 8` into `[0, 1)`.
pub const INV_24BIT_FLOAT: f32 = 1.0 / 16_777_216.0;

/// Exact unit-variance scale `sqrt(3.0)` for 4-sample Irwin-Hall standard normal `(u0+u1+u2+u3 - 2) * sqrt(3)`.
pub const IRWIN_HALL_4_SCALE: f32 = 1.732_050_8;

/// Number of newly compiled GPU capture pipelines between incremental `VkPipelineCache` disk flushes.
pub const CAPTURE_WARMUP_CACHE_SYNC_STRIDE: usize = 3;

/// Inter-kernel sleep duration in milliseconds when live viewfinder frames are active during
/// cold-cache GPU capture-pipeline warm-up.
pub const WARMUP_LIVE_PREVIEW_PACE_MS: u64 = 160;

/// Maximum output long-edge resolution (`2048 px`) for off-main-thread `wasm32` Web Worker RAW/DNG development.
pub const WASM_WORKER_RAW_MAX_LONG_EDGE_PX: u32 = 2048;

/// Minimum linear RGB sample intensity (`1.001`) above SDR white (`1.0`) indicating scene-referred HDR headroom on imported photos.
pub const HDR_IMPORT_HEADROOM_THRESHOLD: f32 = 1.001;

/// Epsilon (`1e-4`) above `MIN_CROP_FACTOR` (`1.0`) at which digital framing crop becomes active.
pub const ACTIVE_FRAMING_CROP_EPSILON: f32 = 1e-4;

/// Maximum 1:1 ROI loupe crop output edge in pixels (`2048 px`).
pub const LOUPE_MAX_OUTPUT_EDGE_PX: u32 = 2048;

/// Minimum spatial grading halo radius in pixels (`32 px`) around a 1:1 DNG loupe crop.
pub const LOUPE_MIN_GRADING_HALO_PX: u32 = 32;

/// Minimum pixel count (`131_072`, e.g. `> 64×48` viewfinder thumbnail) required before dispatching
/// GPU `scopes_accumulate`; smaller thumbnails run on `< 0.03 ms` CPU SIMD with zero Vulkan stall.
pub const GPU_SCOPES_MIN_PIXELS: usize = 131_072;

/// Length (`4,096`) of the linear-to-sRGB OETF lookup table returned by `img_codecs::srgb_linear_to_f32_lut_4096`.
pub const OETF_LUT_4096_LEN: usize = 4_096;

/// Maximum float index (`4,095.0`) into the 4,096-entry linear-to-sRGB OETF lookup table.
pub const OETF_LUT_4096_MAX_IDX_F32: f32 = 4_095.0;

/// Canonical hosted Filmic Web Studio URL used for clickable `https://` Film Sim share links
/// and scannable QR codes across native and web platforms.
pub const CANONICAL_WEB_STUDIO_URL: &str = "https://domenukk.github.io/filmic/app/";

/// Clamps `x` to `[lo, hi]` without panicking even if `lo > hi` or any argument is non-finite.
#[inline]
#[must_use]
pub(crate) const fn clamp_ordered_f32(x: f32, lo: f32, hi: f32) -> f32 {
    let safe_lo = if lo.is_finite() { lo } else { 0.0 };
    let safe_hi = if hi.is_finite() {
        hi.max(safe_lo)
    } else {
        safe_lo
    };
    if x.is_finite() {
        x.clamp(safe_lo, safe_hi)
    } else {
        safe_lo
    }
}

/// Clamps `x` to `[lo, hi]` without panicking even if `lo > hi` or any argument is non-finite.
#[inline]
#[must_use]
pub(crate) const fn clamp_ordered_f64(x: f64, lo: f64, hi: f64) -> f64 {
    let safe_lo = if lo.is_finite() { lo } else { 0.0 };
    let safe_hi = if hi.is_finite() {
        hi.max(safe_lo)
    } else {
        safe_lo
    };
    if x.is_finite() {
        x.clamp(safe_lo, safe_hi)
    } else {
        safe_lo
    }
}

#[cfg(test)]
mod tests;
