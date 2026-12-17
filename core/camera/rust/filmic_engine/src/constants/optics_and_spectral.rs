//! Optical finishing, specular-ring damping, gauge-invariant DIR coupler diffusion,
//! flux-conserving multi-scale optical diffusion, CCD sensor response, and 41-band spectral
//! glass filtration constants (`S74.1`–`S75.2`).

use super::{LUMA_B, LUMA_G, LUMA_R};

/// 41-band D65-calibrated `Linear Rec.709` spectral channel weights for [`crate::recipe::MonoContrastFilter::None`].
pub const MONO_FILTER_NONE_WEIGHTS: [f32; 3] = [LUMA_R, LUMA_G, LUMA_B];

/// 41-band D65-calibrated `Linear Rec.709` spectral channel weights for [`crate::recipe::MonoContrastFilter::Yellow`] (Wratten #8).
pub const MONO_FILTER_YELLOW_WEIGHTS: [f32; 3] = [0.234_189_9, 0.726_392_7, 0.039_417_4];

/// 41-band D65-calibrated `Linear Rec.709` spectral channel weights for [`crate::recipe::MonoContrastFilter::Orange`] (Wratten #21).
pub const MONO_FILTER_ORANGE_WEIGHTS: [f32; 3] = [0.434_059, 0.553_116, 0.012_825];

/// 41-band D65-calibrated `Linear Rec.709` spectral channel weights for [`crate::recipe::MonoContrastFilter::Red`] (Wratten #25).
pub const MONO_FILTER_RED_WEIGHTS: [f32; 3] = [0.610_385_8, 0.376_131_7, 0.013_482_5];

/// 41-band D65-calibrated `Linear Rec.709` spectral channel weights for [`crate::recipe::MonoContrastFilter::Green`] (Wratten #11).
pub const MONO_FILTER_GREEN_WEIGHTS: [f32; 3] = [0.069_360_7, 0.869_849_5, 0.060_789_8];

/// 41-band D65-calibrated `Linear Rec.2020` spectral channel weights for [`crate::recipe::MonoContrastFilter::None`].
pub const MONO_FILTER_REC2020_NONE_WEIGHTS: [f32; 3] = [0.262_700_2, 0.677_998_1, 0.059_301_7];

/// 41-band D65-calibrated `Linear Rec.2020` spectral channel weights for [`crate::recipe::MonoContrastFilter::Yellow`] (Wratten #8).
pub const MONO_FILTER_REC2020_YELLOW_WEIGHTS: [f32; 3] = [0.297_749_7, 0.681_285_4, 0.020_964_9];

/// 41-band D65-calibrated `Linear Rec.2020` spectral channel weights for [`crate::recipe::MonoContrastFilter::Orange`] (Wratten #21).
pub const MONO_FILTER_REC2020_ORANGE_WEIGHTS: [f32; 3] = [0.637_710_2, 0.362_289_8, 0.0];

/// 41-band D65-calibrated `Linear Rec.2020` spectral channel weights for [`crate::recipe::MonoContrastFilter::Red`] (Wratten #25).
pub const MONO_FILTER_REC2020_RED_WEIGHTS: [f32; 3] = [0.936_033_4, 0.063_966_6, 0.0];

/// 41-band D65-calibrated `Linear Rec.2020` spectral channel weights for [`crate::recipe::MonoContrastFilter::Green`] (Wratten #11).
pub const MONO_FILTER_REC2020_GREEN_WEIGHTS: [f32; 3] = [0.005_766_5, 0.938_548, 0.055_685_6];

/// Super 8 film gate long-edge dimension in millimeters (`5.79 mm`).
pub const FILM_GAUGE_SUPER8_MM: f32 = 5.79;

/// Half-frame 35mm (`18×24 mm`) gate long-edge dimension in millimeters (`24.0 mm`).
pub const FILM_GAUGE_HALF_FRAME_MM: f32 = 24.0;

/// Full-frame 35mm (`24×36 mm`) gate long-edge dimension in millimeters (`36.0 mm`).
pub const FILM_GAUGE_FULL_FRAME_35_MM: f32 = 36.0;

/// Default film-grain and optical-diffusion reference gate width (`36.0 mm`, matching WGSL).
pub const GRAIN_DEFAULT_GAUGE_MM: f32 = FILM_GAUGE_FULL_FRAME_35_MM;

/// Medium-format `6×4.5` (`41.5×56 mm`) gate long-edge dimension in millimeters (`56.0 mm`).
pub const FILM_GAUGE_MEDIUM_6X45_MM: f32 = 56.0;

/// Medium-format `6×7` (`56×70 mm`) gate long-edge dimension in millimeters (`70.0 mm`).
pub const FILM_GAUGE_MEDIUM_6X7_MM: f32 = 70.0;

/// Large-format `4×5` sheet film gate long-edge dimension in millimeters (`127.0 mm`).
pub const FILM_GAUGE_LARGE_4X5_MM: f32 = 127.0;

/// Minimum clamped physical film gate width in millimeters (`2.0 mm`) for spatial gauge scaling.
pub const DIR_MIN_GAUGE_MM: f32 = 2.0;

/// Maximum clamped physical film gate width in millimeters (`300.0 mm`) for spatial gauge scaling.
pub const DIR_MAX_GAUGE_MM: f32 = 300.0;

/// Minimum pixel step (`0.20 px`) for gauge- and resolution-scaled C-41 DIR coupler neighborhood sampling.
pub const DIR_RADIUS_MIN_PX: f32 = 0.20;

/// Maximum pixel step (`8.0 px`, safely within output tile padded halo) for C-41 DIR coupler sampling.
pub const DIR_RADIUS_MAX_PX: f32 = 8.0;

/// Asymptotic optical-density saturation ceiling (`0.35`) for $C^\infty$ Langmuir DIR coupler inhibition.
pub const DIR_MAX_DENSITY_DELTA: f32 = 0.35;

/// Center tap weight (`0.25 = 4/16`) of the `3×3` Gaussian DIR coupler diffusion kernel.
pub const DIR_GAUSS_CENTER_WEIGHT: f32 = 0.25;

/// Axial neighbor tap weight (`0.125 = 2/16`) of the `3×3` Gaussian DIR coupler diffusion kernel.
pub const DIR_GAUSS_AXIAL_WEIGHT: f32 = 0.125;

/// Diagonal corner tap weight (`0.0625 = 1/16`) of the `3×3` Gaussian DIR coupler diffusion kernel.
pub const DIR_GAUSS_CORNER_WEIGHT: f32 = 0.0625;

/// Minimum local contrast floor (`1e-5`) guarding CAS amplitude division.
pub const CAS_MIN_CONTRAST: f32 = 1.0e-5;

/// Minimum positive normalization denominator (`1e-4`) guarding CAS output division.
pub const CAS_DENOM_MIN: f32 = 1.0e-4;

/// Negative tap weight scale (`-0.125`) for 5-tap Contrast Adaptive Sharpening (`CAS`).
pub const CAS_WEIGHT_SCALE: f32 = -0.125;

/// Cardinal neighbor count (`4.0`) in 5-tap Contrast Adaptive Sharpening (`CAS`).
pub const CAS_NEIGHBOR_COUNT: f32 = 4.0;

/// Maximum clamped sharpening strength (`1.0`) in `CAS`.
pub const CAS_MAX_SHARPENING: f32 = 1.0;

/// Equal 4-neighbor average weight (`0.25`) for Eberhard developer surround luminance.
pub const EBERHARD_SURROUND_WEIGHT: f32 = 0.25;

/// Minimum luminance floor (`0.02`) when evaluating Poisson-Gaussian noise variance in Eberhard acutance.
pub const EBERHARD_NOISE_LUMA_FLOOR: f32 = 0.02;

/// Minimum variance floor (`1e-6`) guarding `sqrt` in Eberhard noise coring.
pub const EBERHARD_NOISE_VAR_FLOOR: f32 = 1.0e-6;

/// Noise-coring threshold multiplier (`1.5 * sigma_n`) in Eberhard developer acutance.
pub const EBERHARD_NOISE_CORE_MULT: f32 = 1.5;

/// Additive halo overshoot fraction (`0.06 * span`) on bright/midtone Eberhard edges.
pub const EBERHARD_HALO_OVERSHOOT: f32 = 0.06;

/// Multiplicative Weber dark-undershoot ceiling (`0.08 * y_min`) preventing dark black-hole halos.
pub const EBERHARD_DARK_REL_UNDERSHOOT: f32 = 0.08;

/// Neighbor peak luminance onset (`0.45`) above which pinpoint specular-ring damping begins.
pub const SPEC_RING_HI_ONSET: f32 = 0.45;

/// Neighbor peak luminance saturation (`0.80`) where pinpoint specular-ring highlight gate reaches `1.0`.
pub const SPEC_RING_HI_FULL: f32 = 0.80;

/// Dark pupil/background luminance (`0.18`) below which specular-ring dark gate is `1.0`.
pub const SPEC_RING_DARK_FULL: f32 = 0.18;

/// Midtone luminance cutoff (`0.36`) at and above which specular-ring damping is exact `1.0` (`0-ULP` midtone identity).
pub const SPEC_RING_DARK_CUTOFF: f32 = 0.36;

/// Positive denominator floor (`0.015`) for local contrast ratio `(y_max - y_0) / max(y_0, 0.015)`.
pub const SPEC_RING_DARK_FLOOR: f32 = 0.015;

/// Local contrast ratio onset (`1.80`) above which pinpoint specular-ring ratio gate engages.
pub const SPEC_RING_RATIO_ONSET: f32 = 1.80;

/// Local contrast ratio saturation (`4.00`) where pinpoint specular-ring ratio gate reaches `1.0`.
pub const SPEC_RING_RATIO_FULL: f32 = 4.00;

/// Maximum scattered light fraction (`0.32`) at `diffusion_amount = 1.0` in physical optical diffusion.
pub const DIFFUSION_MAX_SCATTER_FRACTION: f32 = 0.32;

/// Gauge-normalized micro-contrast core radius factor (`1.40`) for physical optical diffusion PSF.
pub const DIFFUSION_CORE_RADIUS_FACTOR: f32 = 1.40;

/// Minimum pixel radius (`0.30 px`) for the micro-contrast core of physical optical diffusion.
pub const DIFFUSION_CORE_MIN_PX: f32 = 0.30;

/// Maximum pixel radius (`4.0 px`) for the micro-contrast core of physical optical diffusion.
pub const DIFFUSION_CORE_MAX_PX: f32 = 4.0;

/// Dyadic center tap weight (`6/32 = 0.1875`) of the isotropic `3×3` optical diffusion core kernel.
pub const DIFFUSION_CORE_TAP_CENTER: f32 = 0.1875;

/// Dyadic axial tap weight (`5/32 = 0.15625`) of the isotropic `3×3` optical diffusion core kernel.
pub const DIFFUSION_CORE_TAP_AXIAL: f32 = 0.15625;

/// Dyadic corner tap weight (`3/64 = 0.046875`) of the isotropic `3×3` optical diffusion core kernel.
pub const DIFFUSION_CORE_TAP_CORNER: f32 = 0.046_875;

/// Cool inner-core RGB scatter weights (`[12/32, 14/32, 17/32]`); sums with [`DIFFUSION_WIDE_WEIGHT_RGB`] to exact `[1.0, 1.0, 1.0]`.
pub const DIFFUSION_CORE_WEIGHT_RGB: [f32; 3] = [0.375, 0.4375, 0.53125];

/// Warm wide-bloom RGB scatter weights (`[20/32, 18/32, 15/32]`); sums with [`DIFFUSION_CORE_WEIGHT_RGB`] to exact `[1.0, 1.0, 1.0]`.
pub const DIFFUSION_WIDE_WEIGHT_RGB: [f32; 3] = [0.625, 0.5625, 0.46875];

/// Number of discrete visible spectral bands (`380..=780 nm` at `10 nm` step = `41` bands).
pub const SPECTRAL_BAND_COUNT: usize = 41;

/// Shortest wavelength (`380.0 nm`) of the 41-band visible spectral integration grid.
pub const SPECTRAL_MIN_WAVELENGTH_NM: f64 = 380.0;

/// Longest wavelength (`780.0 nm`) of the 41-band visible spectral integration grid.
pub const SPECTRAL_MAX_WAVELENGTH_NM: f64 = 780.0;

/// Uniform wavelength spacing (`10.0 nm`) of the 41-band visible spectral integration grid.
pub const SPECTRAL_STEP_WAVELENGTH_NM: f64 = 10.0;

/// Correlated color temperature (`6504.0 K`) of CIE Standard Illuminant D65.
pub const CIE_D65_COLOR_TEMP_K: f64 = 6_504.0;

/// Second radiation constant (`c_2 = h * c / k_B`) in `nm * K` (`1.4388e7`) for Planckian SPD.
pub const PLANCK_C2_NM_K: f64 = 1.4388e7;

/// Bit 2 (`0x04`) in `FilmSimUniforms::grain_seed_override` selecting 2005 compact CCD sensor response.
pub const COMPACT_CCD_SENSOR_FLAG_BIT: u32 = 1 << 2;

/// Display-luminance onset (`0.55`) above which `CompactCcd2005` applies its crisp upper-midtone/specular knee.
pub const CCD_HIGHLIGHT_KNEE_START: f32 = 0.55;

/// Polynomial knee strength (`0.24`, strictly monotonic `< 1.0`) for `CompactCcd2005` specular brilliance.
pub const CCD_HIGHLIGHT_KNEE_STRENGTH: f32 = 0.24;

/// High-frequency pixel-pitch CCD shot-noise frequency (`38.0` cells/mm) avoiding coarse 35mm dye clumps.
pub const CCD_SHOT_NOISE_FREQ_PER_MM: f32 = 38.0;

/// Nyquist cutoff clamp ratio (`0.90`) for anti-aliased `CompactCcd2005` high-frequency digital shot texture.
pub const CCD_SHOT_NOISE_NYQUIST_RATIO: f32 = 0.90;

/// Smooth black-point floor (`0.02`) below which `CompactCcd2005` digital shot noise tapers to zero.
pub const CCD_SHOT_NOISE_SHADOW_FLOOR: f32 = 0.02;

/// Shadow level (`0.14`) where `CompactCcd2005` digital read/shot noise reaches full onset.
pub const CCD_SHOT_NOISE_SHADOW_FULL: f32 = 0.14;

/// Highlight decay exponent (`1.35`) for `CompactCcd2005` shadow-weighted digital shot-noise envelope.
pub const CCD_SHOT_NOISE_HIGHLIGHT_EXP: f32 = 1.35;

/// Optical density amplitude scale (`0.26`) for `CompactCcd2005` fine digital shot texture.
pub const CCD_SHOT_NOISE_SIGMA_SCALE: f32 = 0.26;

/// Subtle chroma-to-luma shot texture ratio (`0.65`) for `CompactCcd2005` digital sensor noise.
pub const CCD_SHOT_NOISE_CHROMA_RATIO: f32 = 0.65;

/// Minimum resolution-independent spatial scale (`0.5`) for separable Gaussian blur and pre-grade acutance.
pub const BLUR_MIN_SCALE: f32 = 0.5;

/// Maximum resolution-independent spatial scale (`16.0`) for separable Gaussian blur and pre-grade acutance.
pub const BLUR_MAX_SCALE: f32 = 16.0;

/// Linear blurred-excess luminance onset (`0.025`) for `CompactCcd2005` display-referred sRGB specular bloom.
pub const CCD_SPECULAR_BLOOM_SRGB_ONSET: f32 = 0.025;

/// Linear blurred-excess luminance saturation (`0.080`) for `CompactCcd2005` display-referred sRGB specular bloom.
pub const CCD_SPECULAR_BLOOM_SRGB_FULL: f32 = 0.080;

/// Neutral scatter gain (`2.60`) for `CompactCcd2005` display-referred sRGB bright-point specular bloom.
pub const CCD_SPECULAR_BLOOM_SRGB_GAIN: f32 = 2.60;

/// Scene-linear blurred-excess luminance onset (`0.10`) for `CompactCcd2005` RAW specular bloom.
pub const CCD_SPECULAR_BLOOM_RAW_ONSET: f32 = 0.10;

/// Scene-linear blurred-excess luminance saturation (`0.65`) for `CompactCcd2005` RAW specular bloom.
pub const CCD_SPECULAR_BLOOM_RAW_FULL: f32 = 0.65;

/// Neutral scatter gain (`0.45`) for `CompactCcd2005` scene-linear RAW bright-point specular bloom.
pub const CCD_SPECULAR_BLOOM_RAW_GAIN: f32 = 0.45;

/// Linear term (`1.25`) of `tan²(θ_max)` in scene-linear `cos⁴(θ)` natural optical vignette falloff.
pub const VIGNETTE_COS4_K1: f32 = 1.25;

/// Quadratic term (`1.25`) of `tan²(θ_max)` in scene-linear `cos⁴(θ)` natural optical vignette falloff.
pub const VIGNETTE_COS4_K2: f32 = 1.25;

/// `log₂(ISO/100)` onset (`3.0`, ISO 800; strictly zero for `ISO <= 400`) for RAW high-ISO chroma NR floor.
pub const RAW_ADAPTIVE_CHROMA_NR_START_LOG2_ISO: f32 = 3.0;

/// `log₂(ISO/100)` saturation point (`7.0`, ISO 12800) for RAW high-ISO chroma NR floor.
pub const RAW_ADAPTIVE_CHROMA_NR_FULL_LOG2_ISO: f32 = 7.0;

/// Maximum chroma-only NR floor (`0.19`) automatically applied on high-ISO RAW captures.
///
/// Sized so the 3×3 light path (floors up to [`LIGHT_CHROMA_DENOISE_BILATERAL_THRESHOLD`], about
/// ISO 5600) removes at least as much chroma noise as the full 5×5 NLM path did at the earlier
/// `0.13` ceiling, while higher ISOs exceed the threshold and get the full path.
pub const RAW_ADAPTIVE_CHROMA_NR_MAX_FLOOR: f32 = 0.19;

/// Maximum `denoise_chroma` strength (`0.15`, with `denoise_luma <= LIGHT_CHROMA_DENOISE_LUMA_EPS`)
/// routed to the single-pass 8-neighbor 3×3 Opponent `YCbCr` bilateral fast path (`16.5×` fewer
/// shared-memory loads than 5×5 patch NLM) and 3-scale à-trous VST (`WaveletScaleMode::Preview3Scale`)
/// identically across GPU (`film_grade_image.tmpl.wgsl`) and CPU (`cpu_reference_spatial`).
pub const LIGHT_CHROMA_DENOISE_BILATERAL_THRESHOLD: f32 = 0.15;

/// Luma denoise epsilon (`1e-4`) below which a recipe qualifies as chroma-only denoise.
pub const LIGHT_CHROMA_DENOISE_LUMA_EPS: f32 = 1.0e-4;

/// Returns `true` when `(denoise_luma, denoise_chroma)` requests only light chroma-only denoise
/// (`denoise_luma <= LIGHT_CHROMA_DENOISE_LUMA_EPS && 0.0 < denoise_chroma <= 0.15 + 1e-4`),
/// matching `film_grade_image.tmpl.wgsl` 1:1 (including `i16/16384` push-constant quantization at
/// the exact `0.15` boundary, where `round(0.15 * 16384) / 16384 = 0.150024414`).
#[inline]
#[must_use]
pub fn is_light_chroma_only_denoise(denoise_luma: f32, denoise_chroma: f32) -> bool {
    denoise_luma <= LIGHT_CHROMA_DENOISE_LUMA_EPS
        && denoise_chroma > 0.0
        && denoise_chroma
            <= LIGHT_CHROMA_DENOISE_BILATERAL_THRESHOLD + LIGHT_CHROMA_DENOISE_LUMA_EPS
}

/// `log₂(ISO/100)` onset (`3.0`, ISO 800; strictly zero for `ISO <= 800`) for RAW high-ISO synthetic grain attenuation.
pub const RAW_ADAPTIVE_GRAIN_ATTEN_START_LOG2_ISO: f32 = 3.0;

/// `log₂(ISO/100)` full-attenuation point (`7.0`, ISO 12800) for RAW high-ISO synthetic grain attenuation.
pub const RAW_ADAPTIVE_GRAIN_ATTEN_FULL_LOG2_ISO: f32 = 7.0;

/// Maximum synthetic grain attenuation fraction (`0.65`, retaining 35% floor) at extreme sensor ISO/noise.
pub const RAW_ADAPTIVE_GRAIN_ATTEN_MAX: f32 = 0.65;

// === Track S79.4: Linear Pre-Tonemap Optical Mist, Non-Linear Spectral Filter, Full-Density DIR,
// === Clean-Room Analytical Spectral Emulsion Cascade & Multi-Bounce Energy-Conserving Halation ===

/// Default `FilmRecipe::optical_mist_scale` multiplier (`1.0`).
pub const DEFAULT_OPTICAL_MIST_SCALE: f32 = 1.0;

/// Minimum allowed `FilmRecipe::optical_mist_scale` physical radius multiplier (`0.25`).
pub const MIN_OPTICAL_MIST_SCALE: f32 = 0.25;

/// Maximum allowed `FilmRecipe::optical_mist_scale` physical radius multiplier (`4.0`).
pub const MAX_OPTICAL_MIST_SCALE: f32 = 4.0;

/// Minimum allowed `FilmRecipe::optical_mist_warmth` offset (`-1.0`).
pub const MIN_OPTICAL_MIST_WARMTH: f32 = -1.0;

/// Maximum allowed `FilmRecipe::optical_mist_warmth` offset (`1.0`).
pub const MAX_OPTICAL_MIST_WARMTH: f32 = 1.0;

/// Maximum commercial cinema mist stop strength (`2.0`, corresponding to grade `2` on the
/// `1/8, 1/4, 1/2, 1, 2` `log2` stop ladder).
pub const MAX_OPTICAL_MIST_STRENGTH: f32 = 2.0;

/// Lowest non-zero commercial mist stop (`1/8 = 0.125`), below which density tapers linearly to `0`.
pub const OPTICAL_MIST_MIN_STOP: f32 = 0.125;

/// Per-stop linear density increment (`0.20`) across the 5 commercial stops `1/8..=2`.
pub const OPTICAL_MIST_STOP_STEP: f32 = 0.20;

/// Offset (`4.0`) mapping `log2(1/8) = -3` to step `1` and `log2(2) = +1` to step `5` (`1.0`).
pub const OPTICAL_MIST_LOG2_STOP_OFFSET: f32 = 4.0;

/// Active epsilon (`1e-5`) above which `FilmRecipe::optical_mist_strength` engages the GPU pyramid.
pub const OPTICAL_MIST_ACTIVE_EPS: f32 = 1.0e-5;

/// Default multi-bounce halation octave count (`3`, preserving legacy 3-bounce weights 0-ULP).
pub const DEFAULT_HALATION_BOUNCES: u32 = 3;

/// Minimum multi-bounce halation octave count (`1`).
pub const MIN_HALATION_BOUNCES: u32 = 1;

/// Maximum multi-bounce halation octave count (`6`, spanning pyramid octaves `L1..=L6`).
pub const MAX_HALATION_BOUNCES: u32 = 6;

/// Geometric per-bounce decay ratio `rho` (`0.58`) for multi-bounce halation (`1..=6` bounces).
pub const HALATION_BOUNCE_DECAY_RHO: f32 = 0.58;

/// Pre-halation micro-scatter weight (`0.08`) blended at `L0` when energy-conserving halation is active.
pub const HALATION_PRE_SCATTER_L0_WEIGHT: f32 = 0.08;

/// Number of entries in the 1D fold-safe inverse neutral warp LUT (`dirlut`, `256` nodes).
pub const DIR_WARP_LUT_SIZE: usize = 256;

/// Maximum optical-density domain (`4.0` log10 decades, covering `1e-4..=1.0`) of `dirlut`.
pub const DIR_WARP_LUT_MAX_DENSITY: f32 = 4.0;

/// Full-density DIR coupler interlayer coupling scale (`0.55`) multiplying `D_bar` in
/// [`crate::color_science::DirCouplerMode::FullDensityNeutralPreserving`].
pub const DIR_FULL_DENSITY_COUPLING: f32 = 0.55;

/// Common row sum (`+0.15`) of [`crate::color_science::DIR_COUPLER_MATRIX`] across all 3 channels.
pub const DIR_MATRIX_ROW_SUM: f32 = 0.15;

/// Bit 3 (`0x0008`) in `FilmSimUniforms::grain_seed_override` selecting full-density DIR couplers.
pub const DIR_FULL_DENSITY_FLAG_BIT: u32 = 1 << 3;

/// Bit 4 (`0x0010`) in `FilmSimUniforms::grain_seed_override` enabling analytical spectral emulsion cascade.
pub const SPECTRAL_EMULSION_CASCADE_FLAG_BIT: u32 = 1 << 4;

/// Bit 5 (`0x0020`) in `FilmSimUniforms::grain_seed_override` enabling `589 nm` sodium-vapor notch.
pub const SPECTRAL_SODIUM_NOTCH_FLAG_BIT: u32 = 1 << 5;

/// Bit 6 (`0x0040`) in `FilmSimUniforms::grain_seed_override` enabling custom narrowband spectral filter.
pub const SPECTRAL_CUSTOM_NARROWBAND_FLAG_BIT: u32 = 1 << 6;

/// Bit 7 (`0x0080`) in `FilmSimUniforms::grain_seed_override` marking custom narrowband as Bandpass (`1`) vs Notch (`0`).
pub const SPECTRAL_CUSTOM_IS_BANDPASS_BIT: u32 = 1 << 7;

/// Bit shift (`8`) of the quantized 8-bit narrowband spectral strength in `FilmSimUniforms::grain_seed_override`.
pub const SPECTRAL_NARROWBAND_STRENGTH_SHIFT: u32 = 8;

/// Bit shift (`8`) of the quantized 8-bit custom narrowband sharpness (`inv_var / 2`) in `FilmSimUniforms::neg_enabled`.
pub const SPECTRAL_NARROWBAND_SHARPNESS_SHIFT: u32 = 8;

/// Correlated color temperature (`3400.0 K`) of a tungsten-halogen darkroom enlarger lamp.
pub const ENLARGER_LAMP_TEMP_K: f64 = 3_400.0;

/// Minimum allowed wavelength (`380.0 nm`) for [`crate::color_science::SpectralCustomFilter`].
pub const CUSTOM_SPECTRAL_MIN_NM: f32 = 380.0;

/// Maximum allowed wavelength (`780.0 nm`) for [`crate::color_science::SpectralCustomFilter`].
pub const CUSTOM_SPECTRAL_MAX_NM: f32 = 780.0;

/// Minimum allowed transition roll-off width (`2.0 nm`) for [`crate::color_science::SpectralCustomFilter`].
pub const CUSTOM_SPECTRAL_MIN_ROLL_NM: f32 = 2.0;

/// Maximum allowed transition roll-off width (`120.0 nm`) for [`crate::color_science::SpectralCustomFilter`].
pub const CUSTOM_SPECTRAL_MAX_ROLL_NM: f32 = 120.0;

/// Lower bound (`0.05`) on `NegativeScanConfig::d_max`.
pub const NEG_SCAN_MIN_D_MAX: f32 = 0.05;

/// Upper bound (`4.0`) on `NegativeScanConfig::d_max`.
pub const NEG_SCAN_MAX_D_MAX: f32 = 4.0;

/// Lower bound (`0.1`) on `NegativeScanConfig::paper_gamma`.
pub const NEG_SCAN_MIN_PAPER_GAMMA: f32 = 0.1;

/// Upper bound (`8.0`) on `NegativeScanConfig::paper_gamma`.
pub const NEG_SCAN_MAX_PAPER_GAMMA: f32 = 8.0;

/// Lower bound (`1e-4`) on `NegativeScanConfig::print_exposure`.
pub const NEG_SCAN_MIN_PRINT_EXPOSURE: f32 = 1.0e-4;

/// Upper bound (`16.0`) on `NegativeScanConfig::print_exposure`.
pub const NEG_SCAN_MAX_PRINT_EXPOSURE: f32 = 16.0;

/// Upper bound (`2.0`) on `NegativeScanConfig::paper_shoulder`.
pub const NEG_SCAN_MAX_PAPER_SHOULDER: f32 = 2.0;

/// Upper bound (`2.0`) on `NegativeScanConfig::density_offset`.
pub const NEG_SCAN_MAX_DENSITY_OFFSET: f32 = 2.0;
