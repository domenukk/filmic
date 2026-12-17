//! Canonical optical, sensor, wavelet, deconvolution, and burst-alignment constants plus exact
//! numeric conversion helpers shared across `raw-develop`'s WGSL and `wide::f32x8` SIMD stages.

use dng_io::BayerCfa;

/// Sensor saturation fraction (`0.987`) defining per-channel clip threshold `tau_c`.
pub const HLRECON_CLIP_THRESHOLD_FRAC: f32 = 0.987;
/// Smooth `C^1` blend onset fraction (`0.96 * tau_c`) in Opposed Highlight Reconstruction.
pub const HLRECON_SMOOTH_ONSET_FRAC: f32 = 0.96;
/// Minimum normalized signal fraction (`0.20 * tau_c`) for boundary-halo chrominance sampling.
pub const HLRECON_HALO_MIN_SIGNAL_FRAC: f32 = 0.20;
/// Coarse clip-mask cell edge length in photosites (`3`).
pub const HLRECON_MASK_CELL_SIZE: usize = 3;
/// Dilation disc radius (`3` coarse cells) isolating the unclipped boundary halo.
pub const HLRECON_HALO_DILATION_CELLS: i32 = 3;
/// Fixed-point integer scale (`1024.0`) for associative GPU/CPU `atomicAdd` halo reduction.
pub const HLRECON_CHROMA_FIXED_SCALE: f32 = 1_024.0;
/// Number of dilated multi-scale chromaticity propagation probes (`30`: `±2`, `±4`, `±8`, `±12`, `±16`).
pub const HLRECON_PROP_PROBE_COUNT: usize = 30;
/// Dilated multi-scale even photosite probe offsets (`|dy| <= 4` for 0-ULP strip-tiled parity).
pub const HLRECON_PROP_PROBE_OFFSETS: [(i32, i32); HLRECON_PROP_PROBE_COUNT] = [
    (-2, 0),
    (2, 0),
    (0, -2),
    (0, 2),
    (-2, -2),
    (2, -2),
    (-2, 2),
    (2, 2),
    (-4, 0),
    (4, 0),
    (0, -4),
    (0, 4),
    (-4, -4),
    (4, -4),
    (-4, 4),
    (4, 4),
    (-8, 0),
    (8, 0),
    (-8, -4),
    (8, -4),
    (-8, 4),
    (8, 4),
    (-12, 0),
    (12, 0),
    (-16, 0),
    (16, 0),
    (-16, -4),
    (16, -4),
    (-16, 4),
    (16, 4),
];
/// Unclipped-confidence transition span (`0.08 * tau`) below sensor saturation for probe quads.
pub const HLRECON_PROP_UNCLIP_MARGIN_SPAN: f32 = 0.08;
/// Additional signal span (`0.15 * min_wb`, ramping `0.20..0.35`) above [`HLRECON_HALO_MIN_SIGNAL_FRAC`].
pub const HLRECON_PROP_SIGNAL_FULL_SPAN: f32 = 0.15;
/// Minimum per-channel floor (`0.04 * min_wb`) protecting pinpoint catchlights on dark iris/skin.
pub const HLRECON_PROP_MIN_CHANNEL_FLOOR: f32 = 0.04;
/// Minimum-channel confidence transition span (`0.08 * min_wb`, ramping `0.04..0.12`).
pub const HLRECON_PROP_MIN_CHANNEL_SPAN: f32 = 0.08;
/// Lower clamp (`0.25`) on propagated channel-to-unclipped-anchor color ratios.
pub const HLRECON_PROP_MIN_RATIO: f32 = 0.25;
/// Upper clamp (`3.50`) on propagated channel-to-unclipped-anchor color ratios.
pub const HLRECON_PROP_MAX_RATIO: f32 = 3.50;
/// Confidence half-saturation knee (`0.0015`) blending multi-scale local propagation with global opposed fallback.
pub const HLRECON_PROP_CONF_KNEE: f32 = 0.0015;
/// Positive denominator floor (`1e-4`) for unclipped anchor sums in chromaticity propagation.
pub const HLRECON_PROP_MIN_LOCAL_SUM: f32 = 1.0e-4;
/// Upper safety multiplier (`4.0`) capping propagated highlight reconstruction above local anchor/clip.
pub const HLRECON_PROP_MAX_RECON_MULT: f32 = 4.0;
/// Multiplicative ratio (`2.0`) above 4 cardinal same-color neighbors in legacy DPC.
pub const HOT_PIXEL_MULTIPLICATIVE_RATIO: f32 = 2.0;
/// Legacy linear signal floor (`0.02`).
pub const HOT_PIXEL_MIN_LINEAR_FLOOR: f32 = 0.02;
/// Maximum neighbor ceiling fraction (`0.35 * tau_c`) in legacy DPC.
pub const HOT_PIXEL_MAX_NEIGHBOR_CLIP_FRAC: f32 = 0.35;
/// Positive white-balance denominator floor (`1e-4`) for cross-color hot-pixel optical guard.
pub const HOT_PIXEL_WB_EPSILON: f32 = 1.0e-4;
/// Default nominal base-ISO shot-noise slope (`6.0e-5`) when `(noise_a, noise_b)` is unset.
pub const HOT_PIXEL_DEFAULT_NOISE_A: f32 = 6.0e-5;
/// Default nominal base-ISO read-noise variance (`9.0e-8`, `sigma = 3e-4`) when `(noise_a, noise_b)` is unset.
pub const HOT_PIXEL_DEFAULT_NOISE_B: f32 = 9.0e-8;
/// Minimum raw sensor noise variance floor (`(1.5e-4)^2 = 2.25e-8`) for hot-pixel detection.
pub const HOT_PIXEL_MIN_NOISE_VAR: f32 = 2.25e-8;
/// Gaussian mean-AD / MAD scale factor (`1.4826022`) converting trimmed spread `s_hat` to sigma.
pub const HOT_PIXEL_MAD_TO_SIGMA: f32 = 1.482_602_2;
/// Outlier z-score threshold (`5.6 * sigma_eff`, `< 3.5e-7` Gaussian false-positive rate `< 1e-6`).
pub const HOT_PIXEL_K_SIGMA: f32 = 5.6;
/// Minimum multiplicative ratio (`1.65 * mu_hat`) preventing clamping on bright uniform patches.
pub const HOT_PIXEL_REL_MIN_MULT: f32 = 1.65;
/// Maximum trimmed background ceiling (`0.65 * tau_c`) protecting saturated diffuse highlights.
pub const HOT_PIXEL_MAX_TRIMMED_CLIP_FRAC: f32 = 0.65;
/// Cross-channel lens-PSF spill threshold (`0.25 * excess`) preserving optical pinpoint stars.
pub const HOT_PIXEL_STAR_SPILL_FRAC: f32 = 0.25;
/// Minimum cross-channel spill SNR (`3.0 * sigma_n`) preventing random read noise from sparing hot pixels.
pub const HOT_PIXEL_STAR_MIN_SIGMA_MULT: f32 = 3.0;
/// Collinear `±1` optical 1-px line spill threshold (`0.50 * excess`).
pub const HOT_PIXEL_LINE_SPILL_FRAC: f32 = 0.50;
/// Reciprocal `1.0 / 6.0` for top-2 trimmed 8-neighbor statistics.
pub const HOT_PIXEL_INV_TRIMMED_SIX: f32 = 1.0 / 6.0;
/// Minimum required cross-channel `3×3` PSF spill neighbors (`2`) confirming an optical star.
pub const HOT_PIXEL_MIN_STAR_CROSS_HITS: u32 = 2;
/// Default scene-linear fine black-level pedestal offset (`0.0`, exact identity).
pub const DEFAULT_RAW_BLACK_PEDESTAL: f32 = 0.0;
/// Maximum clamped fine black-level pedestal offset (`0.25` of sensor `[black, white]` span).
pub const MAX_RAW_BLACK_PEDESTAL: f32 = 0.25;
/// Default recipe defective-pixel threshold (`0.1`, mapping to `1.0×` Pass-0 hot-pixel sensitivity).
pub const DEFAULT_RAW_DPC_THRESHOLD: f32 = 0.1;
/// Minimum clamped Pass-0 hot-pixel threshold multiplier (`0.25×`) when `dpc_threshold` is small.
pub const MIN_HOT_PIXEL_DPC_SCALE: f32 = 0.25;
/// Maximum clamped Pass-0 hot-pixel threshold multiplier (`10.0×`) when `dpc_threshold == 1.0`.
pub const MAX_HOT_PIXEL_DPC_SCALE: f32 = 10.0;
/// Default recipe green-imbalance (`Gr/Gb` GIC) threshold (`0.1`, mapping to `0.25` blend weight).
pub const DEFAULT_RAW_GIC_THRESHOLD: f32 = 0.1;
/// Default `Gr/Gb` GIC blend weight (`0.25`) preserved bit-identically at [`DEFAULT_RAW_GIC_THRESHOLD`].
pub const GIC_DEFAULT_BLEND_FACTOR: f32 = 0.25;
/// Maximum `Gr/Gb` GIC blend weight (`0.50` = full `0.5 * (Gr + Gb)` equilibration at `1.0`).
pub const GIC_MAX_BLEND_FACTOR: f32 = 0.50;
/// Tolerance (`1e-6`) detecting exact default recipe Bayer calibration controls.
pub const RAW_SENSOR_CAL_EPSILON: f32 = 1.0e-6;

/// Maps a recipe `dpc_threshold` (`0.0..=1.0`, default `0.1`) to `(hot_pixel_enabled, threshold_scale)`,
/// preserving exact `1.0_f32` identity at [`DEFAULT_RAW_DPC_THRESHOLD`].
#[inline]
#[must_use]
pub const fn resolve_dpc_hot_pixel_scale(dpc_threshold: f32) -> (bool, f32) {
    if !dpc_threshold.is_finite() {
        return (true, 1.0);
    }
    if dpc_threshold <= 0.0 {
        return (false, 1.0);
    }
    if (dpc_threshold - DEFAULT_RAW_DPC_THRESHOLD).abs() <= RAW_SENSOR_CAL_EPSILON {
        return (true, 1.0);
    }
    let scaled = dpc_threshold / DEFAULT_RAW_DPC_THRESHOLD;
    let clamped = scaled.clamp(MIN_HOT_PIXEL_DPC_SCALE, MAX_HOT_PIXEL_DPC_SCALE);
    (true, clamped)
}

/// Maps `gic_threshold` (`0.0..=1.0`, default `0.1`) to a monotonic `Gr/Gb` blend weight in
/// `[0.0, 0.50]`, preserving exact `0.25_f32` identity at [`DEFAULT_RAW_GIC_THRESHOLD`].
#[inline]
#[must_use]
pub const fn gic_blend_for_threshold(gic_threshold: f32) -> f32 {
    if !gic_threshold.is_finite() || gic_threshold <= 0.0 {
        return 0.0;
    }
    if gic_threshold <= DEFAULT_RAW_GIC_THRESHOLD {
        return GIC_DEFAULT_BLEND_FACTOR * (gic_threshold / DEFAULT_RAW_GIC_THRESHOLD);
    }
    let t =
        ((gic_threshold - DEFAULT_RAW_GIC_THRESHOLD) / (1.0 - DEFAULT_RAW_GIC_THRESHOLD)).min(1.0);
    GIC_DEFAULT_BLEND_FACTOR + (GIC_MAX_BLEND_FACTOR - GIC_DEFAULT_BLEND_FACTOR) * t
}
/// Number of offsets (`48`) in the `1 <= dx^2 + dy^2 <= 16` X-Trans same-color spiral search.
pub const XTRANS_HOT_SPIRAL_LEN: usize = 48;
/// Spiral offsets (`1 <= dx^2 + dy^2 <= 16`) ordered by squared Euclidean radius for X-Trans DPC.
pub const XTRANS_HOT_SPIRAL_OFFSETS: [(isize, isize); XTRANS_HOT_SPIRAL_LEN] = [
    (-1, 0),
    (1, 0),
    (0, -1),
    (0, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
    (-2, 0),
    (2, 0),
    (0, -2),
    (0, 2),
    (-2, -1),
    (2, -1),
    (-2, 1),
    (2, 1),
    (-1, -2),
    (1, -2),
    (-1, 2),
    (1, 2),
    (-2, -2),
    (2, -2),
    (-2, 2),
    (2, 2),
    (-3, 0),
    (3, 0),
    (0, -3),
    (0, 3),
    (-3, -1),
    (3, -1),
    (-3, 1),
    (3, 1),
    (-1, -3),
    (1, -3),
    (-1, 3),
    (1, 3),
    (-3, -2),
    (3, -2),
    (-3, 2),
    (3, 2),
    (-2, -3),
    (2, -3),
    (-2, 3),
    (2, 3),
    (-4, 0),
    (4, 0),
    (0, -4),
    (0, 4),
];
/// Number of same-color `±2` CFA neighbors (`8`) in the `5×5` DPC window.
pub const SAME_PHASE_DPC_NEIGHBORS: usize = 8;

/// Lower chroma-difference outlier deadband (`0.04` linear) for edge-aware false-color suppression.
pub const RCD_FALSE_COLOR_DEADBAND_LO: f32 = 0.04;
/// Upper chroma-difference outlier ramp (`0.10` linear) for full false-color impulse clamping.
pub const RCD_FALSE_COLOR_DEADBAND_HI: f32 = 0.10;
/// Lower noise-std multiplier (`2.0 * sigma`) preventing false-color clamping on flat Gaussian noise.
pub const RCD_FALSE_COLOR_NOISE_LO_MULT: f32 = 2.0;
/// Upper noise-std multiplier (`3.8 * sigma`) for full false-color suppression above sensor noise.
pub const RCD_FALSE_COLOR_NOISE_HI_MULT: f32 = 3.8;
/// Lower middle-channel energy floor (`0.08`) protecting 1-px monochromatic stars (`mid_ch <= 0.04`)
/// while suppressing multi-channel cyan/magenta/yellow false color and zipper edges.
pub const RCD_FALSE_COLOR_MID_CH_LO: f32 = 0.08;
/// Upper middle-channel energy ramp (`0.20`) saturating the false-color multi-channel gate.
pub const RCD_FALSE_COLOR_MID_CH_HI: f32 = 0.20;
/// Scale (`0.125 = 1/8`) averaging the 8 outer cross-color ring samples in RCD optical-pinpoint DPC.
pub const RCD_DPC_OUTER_CROSS_WEIGHT: f32 = 0.125;
/// Lower peak linear RGB threshold (`0.75`) where pinpoint clipped-specular repair begins.
pub const RCD_SPECULAR_PEAK_LO: f32 = 0.75;
/// Upper peak linear RGB threshold (`1.05`) where pinpoint clipped-specular peak gate saturates.
pub const RCD_SPECULAR_PEAK_HI: f32 = 1.05;
/// Lower center luminance floor (`0.30`) protecting deep-chroma reflective objects from specular repair.
pub const RCD_SPECULAR_LUMA_FLOOR_LO: f32 = 0.30;
/// Upper center luminance floor (`0.50`) saturating the specular luminance gate.
pub const RCD_SPECULAR_LUMA_FLOOR_HI: f32 = 0.50;
/// Lower `Y - median_3x3(Y)` elevation (`0.12`) isolating pinpoint catchlights from broad bright patches.
pub const RCD_SPECULAR_LUMA_SPIKE_LO: f32 = 0.12;
/// Upper `Y - median_3x3(Y)` elevation (`0.35`) saturating the pinpoint specular isolation gate.
pub const RCD_SPECULAR_LUMA_SPIKE_HI: f32 = 0.35;
/// Lower relative chroma deviation (`0.10 * peak`) triggering pinpoint specular chroma repair.
pub const RCD_SPECULAR_REL_CHROMA_LO: f32 = 0.10;
/// Upper relative chroma deviation (`0.28 * peak`) saturating pinpoint specular chroma repair.
pub const RCD_SPECULAR_REL_CHROMA_HI: f32 = 0.28;
/// Lower peak threshold (`0.95`) where pinpoint specular target transitions from median chroma to neutral white.
pub const RCD_SPECULAR_ACHROMATIC_LO: f32 = 0.95;
/// Upper peak threshold (`1.25`) where clipped pinpoint specular target is pure achromatic white.
pub const RCD_SPECULAR_ACHROMATIC_HI: f32 = 1.25;
/// Lower all-channel minimum threshold (`0.95`) where 3-channel sensor-clipped highlights begin neutralizing.
pub const RCD_CLIPPED_SPECULAR_MIN_LO: f32 = 0.95;
/// Upper all-channel minimum threshold (`1.25`) where 3-channel sensor-clipped highlights reach neutral white.
pub const RCD_CLIPPED_SPECULAR_MIN_HI: f32 = 1.25;
/// Lower peak threshold (`1.10`) guarding unclipped `<= 1.0` diffuse whites from 3-channel clip neutralization.
pub const RCD_CLIPPED_SPECULAR_PEAK_LO: f32 = 1.10;
/// Upper peak threshold (`1.35`) saturating the 3-channel clipped-specular peak gate.
pub const RCD_CLIPPED_SPECULAR_PEAK_HI: f32 = 1.35;

/// CFA halo radius (`6` px -> `28×20` tile for `16×8` output) of `demosaic_rcd`.
pub const RCD_TILE_HALO_RADIUS: usize = 6;
/// CFA halo radius (`6` px -> `28×20` tile for `16×8` output) of `demosaic_xtrans`.
pub const XTRANS_TILE_HALO_RADIUS: usize = 6;
/// Directional gradient denominator floor (`1e-5`) in X-Trans `6×6` green interpolation.
pub const XTRANS_DIR_COST_EPS: f32 = 1.0e-5;
/// Weight normalization denominator floor (`1e-6`) in X-Trans `6×6` demosaicing.
pub const XTRANS_WEIGHT_DENOM_EPS: f32 = 1.0e-6;
/// Green-edge similarity floor (`1e-4`) in X-Trans `5×5` color-difference interpolation.
pub const XTRANS_CHROMA_EDGE_EPS: f32 = 1.0e-4;
/// Center parallel-line weight (`2.0`) for X-Trans directional gradient variance.
pub const XTRANS_CENTER_LINE_WEIGHT: f32 = 2.0;
/// Adjacent parallel-line weight (`1.0`) for X-Trans directional gradient variance.
pub const XTRANS_SIDE_LINE_WEIGHT: f32 = 1.0;
/// Cardinal axis step normalization (`1.0 / (1^2 + 0^2)`) in X-Trans directional energy.
pub const XTRANS_CARDINAL_STEP_SCALE: f32 = 1.0;
/// Diagonal axis step normalization (`1.0 / (1^2 + 1^2)`) in X-Trans directional energy.
pub const XTRANS_DIAGONAL_STEP_SCALE: f32 = 0.5;
/// Numerical denominator floor (`1e-5`) in RCD demosaicing.
pub const RCD_EPSILON: f32 = 1.0e-5;
/// Positive linear damping pedestal (`2e-3`) stabilizing dark low-pass color ratios in RCD.
pub const RCD_RATIO_PEDESTAL: f32 = 2.0e-3;
/// Minimum sensor ISO (`1600`) activating high-ISO Dual `RCD + Wiener LMMSE` blending.
pub const RCD_DUAL_LMMSE_MIN_ISO: u32 = 1_600;
/// Mid-grey (`0.18`) noise std threshold (`0.018`) activating high-ISO Dual `LMMSE`.
pub const RCD_DUAL_LMMSE_MIN_NOISE_SIGMA: f32 = 0.018;
/// Scene-linear 18% middle-grey reference (`0.18`).
pub const RCD_DUAL_MIDGREY_REF: f32 = 0.18;
/// Lower Scharr detail-mask onset multiplier (`1.8 * sigma_luma`).
pub const RCD_DUAL_SCHARR_T0_SIGMA_MULT: f32 = 1.8;
/// Upper Scharr detail-mask saturation multiplier (`3.6 * sigma_luma`).
pub const RCD_DUAL_SCHARR_T1_SIGMA_MULT: f32 = 3.6;
/// Demosaiced luminance noise scale (`0.75`) relative to single-site CFA noise std.
pub const RCD_DUAL_LUMA_NOISE_SCALE: f32 = 0.75;
/// Empirical noise-variance multiplier (`1.5`) for 9-tap green luminance Wiener shrinkage.
pub const RCD_WIENER_LUMA_VAR_MULT: f32 = 1.5;
/// Empirical noise-variance multiplier (`2.5`) for 9-tap `(C - G)` chroma Wiener shrinkage.
pub const RCD_WIENER_CHROMA_VAR_MULT: f32 = 2.5;

/// Number of multiplicative Richardson-Lucy iterations (`4`).
pub const CAPTURE_DECONV_RL_ITERATIONS: usize = 4;
/// Half-width radius (`3` -> `7×7` separable Gaussian PSF).
pub const CAPTURE_DECONV_PSF_RADIUS: i32 = 3;
/// Default optical Gaussian PSF `sigma` (`0.68 px`).
pub const CAPTURE_DECONV_DEFAULT_SIGMA_PX: f32 = 0.68;
/// Minimum optical Gaussian PSF `sigma` (`0.42 px`).
pub const CAPTURE_DECONV_MIN_SIGMA_PX: f32 = 0.42;
/// Maximum optical Gaussian PSF `sigma` (`1.15 px`).
pub const CAPTURE_DECONV_MAX_SIGMA_PX: f32 = 1.15;
/// Forward-blurred denominator floor (`1e-4`) in each RL iteration.
pub const CAPTURE_DECONV_DENOM_EPSILON: f32 = 1.0e-4;
/// Observed luminance ratio floor (`1e-5`) in chromaticity-preserving RL gain application.
pub const CAPTURE_DECONV_LUMA_EPSILON: f32 = 1.0e-5;
/// Linear RGB highlight clip threshold (`0.96`) suppressing RL ringing near saturation.
pub const CAPTURE_DECONV_CLIP_THRESHOLD: f32 = 0.96;
/// Inner clip-exclusion radius (`6.0 px`) with zero RL gain.
pub const CAPTURE_DECONV_CLIP_ZERO_RADIUS_PX: f32 = 6.0;
/// Outer Hermite clip-feather radius (`8.0 px`) returning to full RL gain.
pub const CAPTURE_DECONV_CLIP_FEATHER_RADIUS_PX: f32 = 8.0;
/// Noise-variance floor multiplier (`2.2`) for `5×5` `mCoV` gating.
pub const CAPTURE_DECONV_MCOV_NOISE_FLOOR_MULT: f32 = 2.2;
/// Noise-variance transition span multiplier (`3.5`) for `mCoV` gating.
pub const CAPTURE_DECONV_MCOV_NOISE_SPAN_MULT: f32 = 3.5;
/// Minimum relative contrast floor (`0.008 * mu`) in `mCoV` gating.
pub const CAPTURE_DECONV_MCOV_REL_MU_FLOOR: f32 = 0.008;
/// Maximum positive RL luminance gain delta (`+1.0` -> `2.0x`).
pub const CAPTURE_DECONV_MAX_GAIN_DELTA_POS: f32 = 1.0;
/// Minimum negative RL luminance gain delta (`-0.5` -> `0.5x`).
pub const CAPTURE_DECONV_MAX_GAIN_DELTA_NEG: f32 = -0.5;

/// Full 5-scale dyadic à-trous wavelet count (`step = 1..16`, `125×125 px` receptive field).
pub const VST_ATROUS_FULL_SCALES: usize = 5;
/// Fast 3-scale preview à-trous wavelet count (`step = 1..4`, `29×29 px` receptive field).
pub const VST_ATROUS_PREVIEW_SCALES: usize = 3;
/// Spatial halo radius (`62 px`) for full 5-scale à-trous wavelet tiling.
pub const VST_ATROUS_FULL_HALO_PX: u32 = 62;
/// Spatial halo radius (`14 px`) for preview 3-scale à-trous wavelet tiling.
pub const VST_ATROUS_PREVIEW_HALO_PX: u32 = 14;
/// Positive floor (`1e-7`) for Poisson slope `a_c` in Generalized Anscombe VST.
pub const VST_MIN_NOISE_A: f32 = 1.0e-7;
/// Generalized Anscombe `3/8` (`0.375`) variance-stabilizing offset.
pub const VST_ANSCOMBE_OFFSET: f32 = 0.375;
/// Orthonormal `Y0U0V0` luminance weight `1 / sqrt(3)`.
pub const VST_OPP_INV_SQRT3: f32 = 0.577_350_26;
/// Orthonormal `Y0U0V0` red-blue weight `1 / sqrt(2)`.
pub const VST_OPP_INV_SQRT2: f32 = 0.707_106_77;
/// Orthonormal `Y0U0V0` magenta-green weight `1 / sqrt(6)`.
pub const VST_OPP_INV_SQRT6: f32 = 0.408_248_3;
/// Exact `sqrt(1.5)` (`1.2247449`) for Mäkitalo-Foi unbiased inverse VST.
pub const VST_SQRT_1_5: f32 = 1.224_744_9;
/// Asymptotic threshold (`1.35`) in Mäkitalo-Foi inverse VST.
pub const VST_INV_ASYMP_Z: f32 = 1.35;
/// Lower `C^1` zero-photon floor (`1.1055257`) in Mäkitalo-Foi inverse VST.
pub const VST_INV_ZERO_FLOOR_Z: f32 = 1.105_525_7;
/// Quadratic bridge curvature (`1.9088687`) over `[Z_floor, Z_asymp]`.
pub const VST_INV_QUAD_COEFF: f32 = 1.908_868_7;
/// Undecimated 2D `B3`-spline white-noise band norms `||psi_s||_2`.
pub const VST_B3_BAND_NORMS: [f32; VST_ATROUS_FULL_SCALES] =
    [0.8908, 0.2007, 0.0856, 0.0413, 0.0205];
/// Center-impulse variance weights across the 5 `B3`-spline detail bands.
pub const VST_B3_IMPULSE_WEIGHTS: [f32; VST_ATROUS_FULL_SCALES] =
    [0.859_375, 0.111_084, 0.022_491, 0.005_310, 0.001_221];
/// Residual variance weight (`0.000519`) of the 5-scale coarse approximation.
pub const VST_B3_COARSE_WEIGHT: f32 = 0.000_519;
/// Default edge-stopping parameter `tau_edge` (`3.6` unit-variance VST sigmas).
pub const VST_EDGE_STOP_TAU: f32 = 3.6;
/// Default relative chrominance weight (`0.12`) in the EAW distance metric.
pub const VST_CHROMA_EDGE_WEIGHT: f32 = 0.12;
/// Dial full-scale constant (`0.20` -> `1.0x`) for [`crate::normalize_auto_ca_strength`].
pub const CHROMATIC_ABERRATION_MAX: f32 = 0.20;

/// Maximum octaves (`4`) in [`crate::CfaLumaPyramid`].
pub const CFA_PYRAMID_MAX_LEVELS: usize = 4;
/// Minimum octave dimension (`4` quads).
pub const CFA_PYRAMID_MIN_LEVEL_DIM: usize = 4;
/// `2×2` quad average weight (`0.25`).
pub const CFA_QUAD_MEAN_WEIGHT: f32 = 0.25;
/// 3-tap anti-alias center weight (`0.5`).
pub const CFA_PYRAMID_SMOOTH_CENTER: f32 = 0.5;
/// 3-tap anti-alias side weight (`0.25`).
pub const CFA_PYRAMID_SMOOTH_SIDE: f32 = 0.25;
/// Default luminance cap (`2.0`) for linear-CFA pyramid construction.
pub const CFA_PYRAMID_DEFAULT_LUMA_CAP: f32 = 2.0;
/// Maximum horizontal Shi-Tomasi grid cells (`8`).
pub const HOMOGRAPHY_GRID_MAX_COLS: usize = 8;
/// Maximum vertical Shi-Tomasi grid cells (`6`).
pub const HOMOGRAPHY_GRID_MAX_ROWS: usize = 6;
/// Structure-tensor trace weight (`0.04`).
pub const HOMOGRAPHY_CORNER_TRACE_WEIGHT: f32 = 0.04;
/// Minimum corner score (`1e-6`).
pub const HOMOGRAPHY_MIN_CORNER_SCORE: f32 = 1.0e-6;
/// Coarse top-octave search radius (`4` quads = `±64` CFA px).
pub const HOMOGRAPHY_COARSE_SEARCH_RADIUS: i32 = 4;
/// Fine octave refinement radius (`2` quads).
pub const HOMOGRAPHY_REFINE_SEARCH_RADIUS: i32 = 2;
/// L0 Lucas-Kanade subpixel polish iterations (`3`).
pub const HOMOGRAPHY_LK_ITERATIONS: usize = 3;
/// Deterministic `SplitMix64` RANSAC seed.
pub const HOMOGRAPHY_RANSAC_SEED: u64 = 0x5EED_5701_CAFE_BABE;
/// Deterministic RANSAC hypothesis count (`96`).
pub const HOMOGRAPHY_RANSAC_ITERATIONS: usize = 96;
/// RANSAC inlier reprojection threshold (`1.6` CFA px).
pub const HOMOGRAPHY_INLIER_THRESHOLD_CFA_PX: f64 = 1.6;
/// Minimum inliers (`8`) for 8-DOF planar homography.
pub const HOMOGRAPHY_MIN_INLIERS_8DOF: usize = 8;
/// Minimum inliers (`4`) for 6-DOF affine fallback.
pub const HOMOGRAPHY_MIN_INLIERS_6DOF: usize = 4;
/// Minimum inliers (`2`) for 2-DOF translation fallback.
pub const HOMOGRAPHY_MIN_INLIERS_2DOF: usize = 2;
/// Minimum corner Jacobian determinant (`0.55`).
pub const HOMOGRAPHY_MIN_CORNER_JACOBIAN: f64 = 0.55;
/// Maximum corner Jacobian determinant (`1.80`).
pub const HOMOGRAPHY_MAX_CORNER_JACOBIAN: f64 = 1.80;
/// Maximum corner perspective drift (`0.20`).
pub const HOMOGRAPHY_MAX_PERSPECTIVE_DRIFT: f64 = 0.20;
/// Near-identity corner displacement threshold (`1e-3` CFA px).
pub const HOMOGRAPHY_IDENTITY_EPSILON_CFA_PX: f64 = 1.0e-3;
/// Standard L0 quad tile edge (`16` quads = `32` CFA px) for dense tile flow.
pub const TILE_FLOW_QUAD_DIM: usize = 16;
/// Compact L0 quad tile edge (`8` quads = `16` CFA px) on small frames.
pub const TILE_FLOW_COMPACT_QUAD_DIM: usize = 8;
/// Per-octave search radius (`2` quads) for dense tile flow.
pub const TILE_FLOW_SEARCH_RADIUS: i32 = 2;
/// Maximum local tile-flow residual magnitude (`8.0` CFA px).
pub const TILE_FLOW_MAX_RESIDUAL_CFA_PX: f32 = 8.0;
/// Required tile SAD improvement factor (`0.90`) over pure homography.
pub const TILE_FLOW_IMPROVEMENT_RATIO: f32 = 0.90;
/// Minimum L0 tile variance (`1e-6`) for local flow estimation.
pub const TILE_FLOW_MIN_TILE_VARIANCE: f32 = 1.0e-6;
/// Poisson-Gaussian variance multiplier (`4.5`) in Wiener ghost rejection.
pub const WIENER_GHOST_VARIANCE_K: f32 = 4.5;
/// Weight (`0.20`) on `2×2` quad MSE alongside `3×3` same-color mean diff.
pub const WIENER_GHOST_QUAD_POINT_WEIGHT: f32 = 0.20;
/// Numerical floor (`1e-7`) in Wiener and HDR weights.
pub const WIENER_NOISE_EPSILON: f32 = 1.0e-7;
/// Minimum `max(E)/min(E)` ratio (`1.15`) activating exposure-bracket HDR merge.
pub const HDR_BRACKET_MIN_EXPOSURE_RATIO: f32 = 1.15;
/// Quad saturation onset (`0.88`) where HDR clip roll-off begins.
pub const HDR_CLIP_SMOOTH_ONSET_FRAC: f32 = 0.88;
/// Quad saturation ceiling (`0.96`) excluding clipped HDR taps.
pub const HDR_CLIP_HARD_EXCLUDE_FRAC: f32 = 0.96;
/// Default radiometric ISO (`100.0`).
pub const DEFAULT_RADIOMETRIC_ISO: f32 = 100.0;
/// Default radiometric exposure time (`1/125 s = 0.008`).
pub const DEFAULT_RADIOMETRIC_EXPOSURE_S: f32 = 0.008;
/// Default radiometric aperture (`f/2.0`).
pub const DEFAULT_RADIOMETRIC_F_NUMBER: f32 = 2.0;
/// Linear damping pedestal (`16 / 65535`) for Quad-Bayer detail transfer.
pub const QUAD_BAYER_LINEAR_DETAIL_PEDESTAL: f32 = 16.0 / 65_535.0;
/// Full-scale `u16::MAX` as `f32` (`65535.0`).
pub const CFA_U16_MAX_F32: f32 = 65_535.0;

/// Default number of dyadic à-trous wavelet scales (`3`) in pre-demosaic mosaic denoising.
pub const MOSAIC_DENOISE_DEFAULT_SCALES: usize = 3;
/// Maximum supported dyadic à-trous wavelet scales (`4`) in pre-demosaic mosaic denoising.
pub const MOSAIC_DENOISE_MAX_SCALES: usize = 4;
/// Minimum Poisson-Gaussian noise variance floor (`1e-9`) in pre-demosaic mosaic denoising.
pub const MOSAIC_DENOISE_MIN_VAR: f32 = 1.0e-9;
/// Default edge-stopping threshold (`3.2` sigmas) in pre-demosaic mosaic wavelet denoising.
pub const MOSAIC_DENOISE_DEFAULT_EDGE_TAU: f32 = 3.2;
/// Default detail-slope preservation fraction (`0.15`) in pre-demosaic mosaic soft thresholding.
pub const MOSAIC_DENOISE_DEFAULT_DETAIL_SLOPE: f32 = 0.15;
/// Per-scale noise-threshold gains across up to 4 dyadic à-trous mosaic wavelet levels.
pub const MOSAIC_DENOISE_SCALE_GAINS: [f32; MOSAIC_DENOISE_MAX_SCALES] = [2.40, 1.85, 1.35, 0.95];
/// Intra-superblock X-Trans same-color residual shrinkage gain (`1.45`).
pub const MOSAIC_DENOISE_XTRANS_INTRA_GAIN: f32 = 1.45;
/// Number of Red photosites (`2`) inside every `3×3` Fujifilm X-Trans superblock.
pub const XTRANS_SUPERBLOCK_RED_COUNT: f32 = 2.0;
/// Number of Green photosites (`5`) inside every `3×3` Fujifilm X-Trans superblock.
pub const XTRANS_SUPERBLOCK_GREEN_COUNT: f32 = 5.0;
/// Number of Blue photosites (`2`) inside every `3×3` Fujifilm X-Trans superblock.
pub const XTRANS_SUPERBLOCK_BLUE_COUNT: f32 = 2.0;

/// 8-byte binary header magic (`FNNET001`) identifying validated external neural demosaic weight packs.
pub const NEURAL_WEIGHTS_MAGIC: [u8; 8] = *b"FNNET001";
/// Supported `.fnnet` binary weight-pack schema version (`1`).
pub const NEURAL_WEIGHTS_VERSION: u32 = 1;
/// Hidden feature channel count (`8`, packing 1:1 into `wide::f32x8` and two `vec4<f32>`).
pub const NEURAL_HIDDEN_CHANNELS: usize = 8;
/// Spatial convolution kernel width (`3` -> `3×3` taps) for the compact neural demosaicer.
pub const NEURAL_KERNEL_SIZE: usize = 3;
/// Output head channels (`12` = `9` KPN `3×3` softmax weights + `3` RGB detail residuals).
pub const NEURAL_OUTPUT_HEADS: usize = 12;
/// Perceptual `sqrt` variance-stabilizing pedestal (`1e-3`) in joint neural demosaic+denoise.
pub const NEURAL_PU_PEDESTAL: f32 = 1.0e-3;
/// `LeakyReLU` negative slope (`0.1`) in the compact neural demosaic+denoise network.
pub const NEURAL_LEAKY_RELU_SLOPE: f32 = 0.1;
/// Maximum allowed absolute weight magnitude (`64.0`) during `.fnnet` validation.
pub const NEURAL_MAX_WEIGHT_ABS: f32 = 64.0;
/// Bounded additive residual scale (`0.18`) applied to `tanh` RGB detail head outputs.
pub const NEURAL_RESIDUAL_SCALE: f32 = 0.18;

/// Default pyramid depth (`4` levels) for wide-halo edge-aware chroma defringing.
pub const CA_DEFRINGE_DEFAULT_LEVELS: usize = 4;
/// Maximum pyramid depth (`4` levels) for wide-halo edge-aware chroma defringing.
pub const CA_DEFRINGE_MAX_LEVELS: usize = 4;
/// Default green-gradient edge threshold (`0.08`) separating sharp fringed edges from smooth chroma.
pub const CA_DEFRINGE_DEFAULT_EDGE_THRESHOLD: f32 = 0.08;
/// Minimum edge threshold floor (`1e-4`) guarding division in chroma defringe confidence weighting.
pub const CA_DEFRINGE_MIN_EDGE_THRESHOLD: f32 = 1.0e-4;
/// Coarse pyramid confidence decay (`0.96`) during top-down chroma defringe reconstruction.
pub const CA_DEFRINGE_COARSE_DECAY: f32 = 0.96;
/// Confidence ramp ceiling (`0.05`) governing coarse chroma pull weight.
pub const CA_DEFRINGE_CONF_RAMP: f32 = 0.05;
/// Denominator safety floor (`1e-6`) in wide-halo chroma defringe pyramid reductions.
pub const CA_DEFRINGE_WEIGHT_EPS: f32 = 1.0e-6;

/// X-Trans superblock edge length (`3` photosites) for CFA-free luminance pyramid extraction.
pub const XTRANS_BURST_SUPERBLOCK_DIM: usize = 3;
/// Bayer superblock edge length (`2` photosites) for CFA-free luminance pyramid extraction.
pub const BAYER_BURST_SUPERBLOCK_DIM: usize = 2;
/// Separable Catmull-Rom kernel scale (`2.0 px`) for X-Trans Red/Blue same-color subgrid resampling.
pub const XTRANS_CATMULL_SCALE_RB: f32 = 2.0;
/// Separable Catmull-Rom kernel scale (`1.5 px`) for X-Trans Green same-color subgrid resampling.
pub const XTRANS_CATMULL_SCALE_G: f32 = 1.5;

pub(crate) const LUMA_R: f32 = 0.2126;
pub(crate) const LUMA_G: f32 = 0.7152;
pub(crate) const LUMA_B: f32 = 0.0722;

/// Packs the four 2-bit DNG color codes (`0 = R, 1 = G, 2 = B`) of `cfa`'s `2×2` cell into bits
/// `[0..8]` (`slot = (y & 1) << 1 | (x & 1)`) for RAW WGSL compute shaders.
#[inline]
#[must_use]
pub const fn pack_cfa_quad_colors(cfa: BayerCfa) -> u32 {
    let [c0, c1, c2, c3] = cfa.dng_pattern();
    (c0 as u32) | ((c1 as u32) << 2) | ((c2 as u32) << 4) | ((c3 as u32) << 6)
}

#[inline]
pub(crate) fn clamp_ordered_f32(val: f32, lo: f32, hi: f32) -> f32 {
    if !val.is_finite() {
        return lo;
    }
    let (a, b) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    val.max(a).min(b)
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "finite f64 clamped to [f32::MIN, f32::MAX] converts via hardware round-to-nearest-even"
)]
pub(crate) fn f64_to_f32(val: f64) -> f32 {
    if !val.is_finite() {
        return 0.0;
    }
    val.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32
}

#[inline]
#[expect(
    clippy::cast_precision_loss,
    reason = "image dimensions and pixel indices fit losslessly in 53-bit f64 mantissa"
)]
pub(crate) const fn usize_to_f64(v: usize) -> f64 {
    v as f64
}

#[inline]
#[expect(
    clippy::cast_precision_loss,
    reason = "pixel and tile coordinates fit within IEEE 754 f32 range"
)]
pub(crate) const fn usize_to_f32(v: usize) -> f32 {
    v as f32
}

#[inline]
#[expect(
    clippy::cast_precision_loss,
    reason = "signed pixel offsets and coordinates fit within IEEE 754 f32 range"
)]
pub(crate) const fn isize_to_f32(v: isize) -> f32 {
    v as f32
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "finite f64 clamped to [i32::MIN, i32::MAX] converts without overflow"
)]
pub(crate) fn f32_to_i32_sat(val: f32) -> i32 {
    if !val.is_finite() {
        return 0;
    }
    f64::from(val).clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "finite f64 clamped to [-4.5e15, +4.5e15] fits losslessly inside i64"
)]
pub(crate) fn f32_to_i64_sat(val: f32) -> i64 {
    const SAFE_I64_LIMIT: f64 = 4_503_599_627_370_496.0;
    if !val.is_finite() {
        return 0;
    }
    f64::from(val).clamp(-SAFE_I64_LIMIT, SAFE_I64_LIMIT) as i64
}

#[inline]
pub(crate) fn f32_floor_isize(val: f32) -> isize {
    isize::try_from(f32_to_i32_sat(val.floor())).unwrap_or(0)
}

#[inline]
pub(crate) fn f32_round_isize(val: f32) -> isize {
    isize::try_from(f32_to_i32_sat(val.round())).unwrap_or(0)
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "finite non-negative floored f64 clamped to [0.0, u32::MAX] fits in u32 and usize"
)]
pub(crate) fn f32_floor_usize(val: f32) -> usize {
    if !val.is_finite() || val <= 0.0 {
        return 0;
    }
    (f64::from(val.floor()).min(f64::from(u32::MAX)) as u32) as usize
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "finite non-negative rounded f32 clamped to [0.0, u16::MAX] fits in u16"
)]
pub(crate) fn f32_round_u16(val: f32, ceiling: f32) -> u16 {
    if !val.is_finite() || val <= 0.0 {
        return 0;
    }
    let hi = ceiling.clamp(0.0, f32::from(u16::MAX));
    val.round().clamp(0.0, hi) as u16
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] rounded f32 fits in u8"
)]
pub(crate) fn f32_unit_to_u8(val: f32) -> u8 {
    if !val.is_finite() || val <= 0.0 {
        return 0;
    }
    (val.clamp(0.0, 1.0) * 255.0).round() as u8
}
