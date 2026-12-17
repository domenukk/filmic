//! Canonical Adobe DNG 1.7.1.0 tag identifiers, `McCamy` CCT mired calibration constants,
//! 3-pass Opposed Highlight Reconstruction thresholds, and `LinearRaw` pipeline constants.

/// DNG `PhotometricInterpretation` value (`32803`) for Color Filter Array (Bayer) mosaics.
pub const DNG_PHOTOMETRIC_CFA: u32 = 32_803;

/// DNG `PhotometricInterpretation` value (`34892`) for 3-channel `LinearRaw` (Apple `ProRAW` / Samsung `ExpertRAW`).
pub const DNG_PHOTOMETRIC_LINEAR_RAW: u32 = 34_892;

/// DNG `CameraCalibration1` tag identifier (`0xC623`).
pub const DNG_TAG_CAMERA_CALIBRATION_1: u16 = 0xC623;

/// DNG `CameraCalibration2` tag identifier (`0xC624`).
pub const DNG_TAG_CAMERA_CALIBRATION_2: u16 = 0xC624;

/// DNG `AnalogBalance` tag identifier (`0xC627`).
pub const DNG_TAG_ANALOG_BALANCE: u16 = 0xC627;

/// DNG `BlackLevel` tag identifier (`0xC61A`).
pub const DNG_TAG_BLACK_LEVEL: u16 = 0xC61A;

/// DNG `WhiteLevel` tag identifier (`0xC61D`).
pub const DNG_TAG_WHITE_LEVEL: u16 = 0xC61D;

/// DNG `ActiveArea` tag identifier (`0xC68D`).
pub const DNG_TAG_ACTIVE_AREA: u16 = 0xC68D;

/// Number of fixed-point mired iterations in the unified Adobe DNG `McCamy` CCT dual-illuminant solver (`8`).
pub const MCCAMY_MIRED_SOLVER_ITERATIONS: usize = 8;

/// Micro-reciprocal-degree (`10^6 / K`) numerator constant.
pub const MIRED_NUMERATOR_KELVIN: f32 = 1.0e6;

/// Neutral user white-balance reference temperature (`5500.0 K`) in `FilmRecipe`.
pub const USER_WB_NEUTRAL_KELVIN: f32 = 5_500.0;

/// Neutral user white-balance reference tint (`0.0`) in `FilmRecipe`.
pub const USER_WB_NEUTRAL_TINT: f32 = 0.0;

/// Minimum clamped Kelvin temperature (`1667.0 K`) for CIE Planckian/Daylight locus evaluation.
pub const CIE_LOCUS_MIN_KELVIN: f32 = 1_667.0;

/// Maximum clamped Kelvin temperature (`25000.0 K`) for CIE Planckian/Daylight locus evaluation.
pub const CIE_LOCUS_MAX_KELVIN: f32 = 25_000.0;

/// Full-scale CIE 1960 `uv` Duv offset (`0.05`) corresponding to `|recipe.tint| = 100.0`.
pub const CIE_UV_TINT_FULL_SCALE_DUV: f32 = 0.05;

/// Divisor (`100.0`) normalizing `recipe.tint` (`[-100, +100]`) to unit range `[-1, +1]`.
pub const CIE_UV_TINT_DIVISOR: f32 = 100.0;

/// Sensor saturation fraction (`0.987`) defining the per-channel clip threshold `tau_c = 0.987 * w_c * G_map`.
pub const HLRECON_CLIP_THRESHOLD_FRAC: f32 = 0.987;

/// Smooth $C^1$ blend onset fraction (`0.96 * tau_c`) in Opposed Highlight Reconstruction.
pub const HLRECON_SMOOTH_ONSET_FRAC: f32 = 0.96;

/// Minimum normalized signal fraction (`0.20 * tau_c`) for unclipped boundary halo chrominance sampling.
pub const HLRECON_HALO_MIN_SIGNAL_FRAC: f32 = 0.20;

/// Coarse clip-mask cell edge length in photosites (`3` -> `(W/3) x (H/3)` mask grid).
pub const HLRECON_MASK_CELL_SIZE: usize = 3;

/// Dilation disc radius (`3` coarse cells, `dx^2 + dy^2 <= 9`) isolating the unclipped boundary halo.
pub const HLRECON_HALO_DILATION_CELLS: i32 = 3;

/// Fixed-point integer scale (`1024.0`) for associative GPU/CPU `atomicAdd` reduction of halo chrominance `Delta_c`.
pub const HLRECON_CHROMA_FIXED_SCALE: f32 = 1_024.0;

/// Multiplicative ratio (`2.0`) above all 4 cardinal `+-2` same-color neighbors triggering hot-pixel impulse clamping.
pub const HOT_PIXEL_MULTIPLICATIVE_RATIO: f32 = 2.0;

/// Minimum linear signal floor (`0.02`) required before classifying an isolated photosite as a hot pixel.
pub const HOT_PIXEL_MIN_LINEAR_FLOOR: f32 = 0.02;

/// Maximum neighbor ceiling fraction (`0.35 * tau_c`) ensuring real specular edges are never mistaken for hot pixels.
pub const HOT_PIXEL_MAX_NEIGHBOR_CLIP_FRAC: f32 = 0.35;

/// Number of same-color `+-2` CFA neighbors (`8`) in the 5×5 Defective Pixel Correction window.
pub const SAME_PHASE_DPC_NEIGHBORS: usize = 8;

/// CFA halo radius (`6` pixels -> `28x20` workgroup tile for `16x8` output) of `demosaic_rcd.tmpl.wgsl`.
pub const RCD_TILE_HALO_RADIUS: usize = 6;

/// Numerical floor (`1e-5`) guarding directional ratios and denominators in RCD demosaicing.
pub const RCD_EPSILON: f32 = 1.0e-5;

/// Positive linear damping pedestal (`2e-3`) inside RCD low-pass color ratios preventing dark read-noise zero-crossing spikes.
pub const RCD_RATIO_PEDESTAL: f32 = 2.0e-3;

/// Minimum sensor ISO (`1600`) activating High-ISO Dual `RCD + Wiener LMMSE` flat-region blending.
pub const RCD_DUAL_LMMSE_MIN_ISO: u32 = 1_600;

/// Mid-grey (`0.18`) noise standard-deviation threshold (`0.018`) activating High-ISO Dual `RCD + Wiener LMMSE` at calibrated high noise.
pub const RCD_DUAL_LMMSE_MIN_NOISE_SIGMA: f32 = 0.018;

/// Scene-linear 18% middle-grey reference (`0.18`) for evaluating ISO/calibrated noise threshold in Dual LMMSE.
pub const RCD_DUAL_MIDGREY_REF: f32 = 0.18;

/// Lower Scharr detail-mask onset multiplier (`1.8 * sigma_luma`) below which Dual LMMSE uses pure 9-tap Wiener smoothing.
pub const RCD_DUAL_SCHARR_T0_SIGMA_MULT: f32 = 1.8;

/// Upper Scharr detail-mask saturation multiplier (`3.6 * sigma_luma`) above which Dual LMMSE preserves 100% crisp RCD detail.
pub const RCD_DUAL_SCHARR_T1_SIGMA_MULT: f32 = 3.6;

/// Effective demosaiced luminance noise scale (`0.75`) relative to single-photosite CFA noise std.
pub const RCD_DUAL_LUMA_NOISE_SCALE: f32 = 0.75;

/// Empirical noise-variance multiplier (`1.5`) for 9-tap green luminance Wiener shrinkage in Dual LMMSE.
pub const RCD_WIENER_LUMA_VAR_MULT: f32 = 1.5;

/// Empirical noise-variance multiplier (`2.5`) for 9-tap `(c - G)` chroma-difference Wiener shrinkage in Dual LMMSE.
pub const RCD_WIENER_CHROMA_VAR_MULT: f32 = 2.5;

/// Number of multiplicative Richardson-Lucy iterations (`4`) in optical PSF capture deconvolution.
pub const CAPTURE_DECONV_RL_ITERATIONS: usize = 4;

/// Half-width radius (`3` -> `7x7` separable Gaussian PSF) in `capture_deconv_rl.tmpl.wgsl`.
pub const CAPTURE_DECONV_PSF_RADIUS: i32 = 3;

/// Total 1D tap count (`7`) of the separable optical Gaussian PSF in `capture_deconv_rl.tmpl.wgsl`.
pub const CAPTURE_DECONV_PSF_TAPS: usize = 7;

/// Default optical OLPF / diffraction point-spread Gaussian `sigma` (`0.68 px`).
pub const CAPTURE_DECONV_DEFAULT_SIGMA_PX: f32 = 0.68;

/// Minimum clamped optical Gaussian PSF `sigma` (`0.42 px`) for capture deconvolution.
pub const CAPTURE_DECONV_MIN_SIGMA_PX: f32 = 0.42;

/// Maximum clamped optical Gaussian PSF `sigma` (`1.15 px`) supported without halo truncation in a `7x7` kernel.
pub const CAPTURE_DECONV_MAX_SIGMA_PX: f32 = 1.15;

/// Forward-blurred denominator floor (`1e-4`) inside each multiplicative Richardson-Lucy update step.
pub const CAPTURE_DECONV_DENOM_EPSILON: f32 = 1.0e-4;

/// Observed luminance denominator floor (`1e-5`) when applying chromaticity-preserving RL ratio gain.
pub const CAPTURE_DECONV_LUMA_EPSILON: f32 = 1.0e-5;

/// Linear camera RGB channel saturation threshold (`0.96`) marking clipped/reconstructed highlights for RL suppression.
pub const CAPTURE_DECONV_CLIP_THRESHOLD: f32 = 0.96;

/// Euclidean exclusion radius (`6.0 px`) around clipped highlights within which RL deconvolution gain is strictly `0.0`.
pub const CAPTURE_DECONV_CLIP_ZERO_RADIUS_PX: f32 = 6.0;

/// Outer Hermite feather radius (`8.0 px`) beyond which unclipped pixels receive full RL deconvolution gain.
pub const CAPTURE_DECONV_CLIP_FEATHER_RADIUS_PX: f32 = 8.0;

/// Noise-variance floor multiplier (`2.2 * sigma_n^2`) below which local `5x5` `mCoV` variance is treated as flat sensor noise.
pub const CAPTURE_DECONV_MCOV_NOISE_FLOOR_MULT: f32 = 2.2;

/// Noise-variance transition span multiplier (`3.5 * sigma_n^2`) over which the `mCoV` mask ramps smoothly to `1.0`.
pub const CAPTURE_DECONV_MCOV_NOISE_SPAN_MULT: f32 = 3.5;

/// Minimum relative local contrast floor (`0.008 * mu`) preventing numerical chatter on synthetic zero-noise flats.
pub const CAPTURE_DECONV_MCOV_REL_MU_FLOOR: f32 = 0.008;

/// Maximum positive multiplicative RL luminance gain delta (`+1.0` -> `2.0x` max local boost).
pub const CAPTURE_DECONV_MAX_GAIN_DELTA_POS: f32 = 1.0;

/// Minimum negative multiplicative RL luminance gain delta (`-0.5` -> `0.5x` max local attenuation).
pub const CAPTURE_DECONV_MAX_GAIN_DELTA_NEG: f32 = -0.5;

/// Number of dyadic À-Trous wavelet scales (`5`: `step = 1, 2, 4, 8, 16`, `125x125 px` receptive field) for full capture/export VST denoising.
pub const VST_ATROUS_FULL_SCALES: usize = 5;

/// Number of dyadic À-Trous wavelet scales (`3`: `step = 1, 2, 4`, `29x29 px` receptive field) for fast low-res previews.
pub const VST_ATROUS_PREVIEW_SCALES: usize = 3;

/// Spatial halo radius (`62` pixels = `2 * (1 + 2 + 4 + 8 + 16)`) of the 5-scale `5x5` $B_3$-spline À-Trous wavelet pyramid.
pub const VST_ATROUS_FULL_HALO_PX: u32 = 62;

/// Spatial halo radius (`14` pixels = `2 * (1 + 2 + 4)`) of the 3-scale preview À-Trous wavelet pyramid.
pub const VST_ATROUS_PREVIEW_HALO_PX: u32 = 14;

/// Clamp-free positive floor (`1e-7`) guarding per-channel Poisson slope `a_c` in Generalized Anscombe VST.
pub const VST_MIN_NOISE_A: f32 = 1.0e-7;

/// Generalized Anscombe constant offset (`3/8 = 0.375`) stabilizing unit Poisson variance.
pub const VST_ANSCOMBE_OFFSET: f32 = 0.375;

/// Exact orthonormal `Y0U0V0` luminance row coefficient `1 / sqrt(3)`.
pub const VST_OPP_INV_SQRT3: f32 = 0.577_350_26;

/// Exact orthonormal `Y0U0V0` red-blue opponent row coefficient `1 / sqrt(2)`.
pub const VST_OPP_INV_SQRT2: f32 = 0.707_106_77;

/// Exact orthonormal `Y0U0V0` magenta-green opponent row coefficient `1 / sqrt(6)`.
pub const VST_OPP_INV_SQRT6: f32 = 0.408_248_3;

/// Exact `sqrt(1.5)` (`1.2247449`) constant appearing in Makitalo & Foi's closed-form unbiased inverse VST.
pub const VST_SQRT_1_5: f32 = 1.224_744_9;

/// Asymptotic transition threshold (`1.35`) above which Makitalo & Foi's rational inverse VST expansion is evaluated directly.
pub const VST_INV_ASYMP_Z: f32 = 1.35;

/// Exact $C^1$-tangent lower zero-photon root `Z_a - 2 * D(Z_a) / D'(Z_a)` (`1.1055257`) for unbiased low-photon VST inversion.
pub const VST_INV_ZERO_FLOOR_Z: f32 = 1.105_525_7;

/// Tangent quadratic curvature `D'(Z_a) / (2 * (Z_a - Z_floor))` (`1.9088687`) bridging `[Z_floor, Z_a]` with $C^1$ continuity.
pub const VST_INV_QUAD_COEFF: f32 = 1.908_868_7;

/// Exact $`L_2`$ white-noise norms `||psi_s||_2` across the 5 undecimated 2D $B_3$-spline À-Trous wavelet detail bands.
pub const VST_B3_BAND_NORMS: [f32; VST_ATROUS_FULL_SCALES] =
    [0.8908, 0.2007, 0.0856, 0.0413, 0.0205];

/// Exact center-impulse variance partition weights `d_s(0, 0)` across the 5 undecimated 2D $B_3$-spline À-Trous bands.
pub const VST_B3_IMPULSE_WEIGHTS: [f32; VST_ATROUS_FULL_SCALES] =
    [0.859_375, 0.111_084, 0.022_491, 0.005_310, 0.001_221];

/// Residual center-impulse variance weight `c_5(0, 0)` (`0.000519`) of the 5-scale coarse approximation.
pub const VST_B3_COARSE_WEIGHT: f32 = 0.000_519;

/// Edge-stopping range parameter `tau_edge` (`3.6` unit-variance VST standard deviations) in `Y0U0V0` EAW.
pub const VST_EDGE_STOP_TAU: f32 = 3.6;

/// Relative chrominance weight (`0.12`) inside the `Y0U0V0` EAW edge-stopping metric `dY^2 + w_c * (dU^2 + dV^2)`.
pub const VST_CHROMA_EDGE_WEIGHT: f32 = 0.12;

/// Maximum sanitized `FilmRecipe::chromatic_aberration_amount` (`0.20`, representing `100%` on the
/// UI dial and mapping to `1.0x` pre-demosaic Auto Raw Lateral CA correction strength).
pub const CHROMATIC_ABERRATION_MAX: f32 = 0.20;

/// Halo radius (`128` pixels, `16`-pixel and `2×2` Bayer-phase aligned) for tiled GPU
/// scene-linear pre-grade execution (`auto_ca` `10` + `bayer_denoise` `5` + `demosaic_rcd` `10` +
/// 5-scale `denoise_vst_atrous` `62` + 4-iteration `capture_deconv_rl` `32` = `119 <= 128`).
pub const SCENE_LINEAR_PREGRADE_TILE_HALO_PX: usize = 128;

/// Halo radius (`80` pixels, `16`-pixel and `2×2` Bayer-phase aligned) for tiled GPU
/// scene-linear pre-grade execution when 3-scale `denoise_vst_atrous` (`Preview3Scale`, `14` px
/// radius) is selected (`auto_ca` `10` + `bayer_denoise` `5` + `demosaic_rcd` `10` +
/// 3-scale VST `14` + 4-iteration `capture_deconv_rl` `32` = `71 <= 80`).
pub const SCENE_LINEAR_PREGRADE_LIGHT_TILE_HALO_PX: usize = 80;

/// Per-tile `RGBA32F` working-buffer ceiling (`64 MiB` = `2048×2048` padded tile) for multi-stage
/// standalone scene-linear pre-grade tiling so `12 MP` captures split into `6` balanced tiles
/// instead of `12` while staying comfortably within mobile transient GPU memory budgets.
pub const MAX_SCENE_LINEAR_PREGRADE_TILE_RGBA_BYTES: u64 = 64 * 1024 * 1024;

/// Per-tile `RGBA32F` working-buffer ceiling (`128 MiB` = `2896×2896` max ROI) for fused tiled
/// Bayer pre-grade + multiscale pyramid + grading so 6/7-octave pyramid FIR halos fit cleanly
/// across `4–6` balanced tiles on `12 MP` frames without collapsing into `40–108` tiny tiles.
pub const MAX_FUSED_BAYER_TILE_RGBA_BYTES: u64 = 128 * 1024 * 1024;

/// Tile halo radius (`16` pixels, `>= 6 + 4 = 10 px`) for standalone tiled `auto_ca.tmpl.wgsl`.
pub const AUTO_CA_TILE_HALO_PX: u32 = 16;

/// Tile halo radius (`16` pixels, `>= 6 + 2 + 2 = 10 px`) for standalone tiled `demosaic_rcd.tmpl.wgsl`.
pub const RCD_STANDALONE_TILE_HALO_PX: u32 = 16;

/// Tile halo radius (`64` pixels, `>= 62 px`) for standalone tiled 5-scale `denoise_vst_atrous.tmpl.wgsl`.
pub const VST_STANDALONE_TILE_HALO_PX: u32 = 64;

/// Tile halo radius (`32` pixels, `>= 8 + 4 * 6 = 32 px`) for standalone tiled `capture_deconv_rl.tmpl.wgsl`.
pub const CAPTURE_DECONV_TILE_HALO_PX: u32 = 32;

/// Even- and `3×3`-mask-cell-aligned row alignment (`lcm(2, 3) = 6`) for strip-tiled `bayer_prepare_and_hlrecon`.
pub const HLRECON_STRIP_ROW_ALIGN: usize = 6;

/// Overlap halo rows (`18 = 6 * 3` mask cells, `>= 9 + 2 + 1 = 12 px`) for Pass 0 + Pass 1 strip reduction.
pub const HLRECON_STRIP_HALO_ROWS: usize = 18;

/// Overlap halo rows (`6`, `>= 2 + 1 = 3 px`) for Pass 0 + Pass 2 strip application in `bayer_prepare_and_hlrecon`.
pub const HLRECON_APPLY_STRIP_HALO_ROWS: usize = 6;
