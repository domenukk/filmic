//! Canonical constants for linear-CFA 4-level pyramid burst alignment, RANSAC planar
//! homography, dense `16x16` subpixel tile flow, Poisson-Gaussian Wiener ghost rejection,
//! radiometric `ISO * t / N^2` exposure-bracket HDR merge, and linear Quad-Bayer remosaicing.

/// Number of pyramid levels (`4`: `L0, L1, L2, L3`) in the CFA-free `2x2` quad luma pyramid.
pub const CFA_PYRAMID_MAX_LEVELS: usize = 4;

/// Minimum level width/height (`4` quads) required to append a coarser pyramid octave.
pub const CFA_PYRAMID_MIN_LEVEL_DIM: usize = 4;

/// Scale factor (`0.25`) averaging the 4 photosites of one `2x2` Bayer quad into CFA-free luma.
pub const CFA_QUAD_MEAN_WEIGHT: f32 = 0.25;

/// Center tap weight (`0.5`) of the 3-tap `[0.25, 0.5, 0.25]` anti-aliased pyramid pre-filter.
pub const CFA_PYRAMID_SMOOTH_CENTER: f32 = 0.5;

/// Side tap weight (`0.25`) of the 3-tap `[0.25, 0.5, 0.25]` anti-aliased pyramid pre-filter.
pub const CFA_PYRAMID_SMOOTH_SIDE: f32 = 0.25;

/// Default luminance ceiling (`2.0`) used when building alignment pyramids from unbounded CFA planes.
pub const CFA_PYRAMID_DEFAULT_LUMA_CAP: f32 = 2.0;

/// Maximum horizontal feature-selection grid columns (`8`) on `L0` for sparse homography tracking.
pub const HOMOGRAPHY_GRID_MAX_COLS: usize = 8;

/// Maximum vertical feature-selection grid rows (`6`) on `L0` for sparse homography tracking.
pub const HOMOGRAPHY_GRID_MAX_ROWS: usize = 6;

/// Trace bonus weight (`0.04`) added to the Shi-Tomasi minimum eigenvalue corner score.
pub const HOMOGRAPHY_CORNER_TRACE_WEIGHT: f32 = 0.04;

/// Minimum structure-tensor corner score (`1.0e-6`) required to track a sparse feature patch.
pub const HOMOGRAPHY_MIN_CORNER_SCORE: f32 = 1.0e-6;

/// Coarse top-level (`L3`) integer search radius (`4` pixels = `+-64` full-res CFA pixels).
pub const HOMOGRAPHY_COARSE_SEARCH_RADIUS: i32 = 4;

/// Fine pyramid level (`L2..L0`) integer refinement radius (`2` pixels around `2 * parent_flow`).
pub const HOMOGRAPHY_REFINE_SEARCH_RADIUS: i32 = 2;

/// Number of inverse-compositional `8x8` Lucas-Kanade bilinear subpixel polish iterations at `L0`.
pub const HOMOGRAPHY_LK_ITERATIONS: usize = 3;

/// Deterministic `SplitMix64` PRNG seed (`0x5EED_5701_CAFE_BABE`) for RANSAC minimal-set sampling.
pub const HOMOGRAPHY_RANSAC_SEED: u64 = 0x5EED_5701_CAFE_BABE;

/// Number of deterministic RANSAC hypotheses (`96`) evaluated for 8-DOF homography / 6-DOF affine.
pub const HOMOGRAPHY_RANSAC_ITERATIONS: usize = 96;

/// Full-resolution CFA reprojection inlier threshold (`1.6` pixels) for RANSAC consensus.
pub const HOMOGRAPHY_INLIER_THRESHOLD_CFA_PX: f64 = 1.6;

/// Minimum RANSAC inlier count (`8`) required to accept a full 8-DOF planar homography.
pub const HOMOGRAPHY_MIN_INLIERS_8DOF: usize = 8;

/// Minimum RANSAC inlier count (`4`) required to accept a 6-DOF affine fallback model.
pub const HOMOGRAPHY_MIN_INLIERS_6DOF: usize = 4;

/// Minimum RANSAC inlier count (`2`) required to accept a 2-DOF translation fallback model.
pub const HOMOGRAPHY_MIN_INLIERS_2DOF: usize = 2;

/// Minimum allowed corner Jacobian determinant (`0.55`) preventing degenerate homography fold-overs.
pub const HOMOGRAPHY_MIN_CORNER_JACOBIAN: f64 = 0.55;

/// Maximum allowed corner Jacobian determinant (`1.80`) preventing explosive projective warps.
pub const HOMOGRAPHY_MAX_CORNER_JACOBIAN: f64 = 1.80;

/// Maximum allowed perspective denominator drift (`0.20`) across frame corners (`|h20*x + h21*y|`).
pub const HOMOGRAPHY_MAX_PERSPECTIVE_DRIFT: f64 = 0.20;

/// Subpixel displacement threshold (`1.0e-3` CFA pixels) below which warps snap to exact identity.
pub const HOMOGRAPHY_IDENTITY_EPSILON_CFA_PX: f64 = 1.0e-3;

/// Standard `L0` quad tile dimension (`16` quads = `32x32` full-res CFA pixels) for dense tile flow.
pub const TILE_FLOW_QUAD_DIM: usize = 16;

/// Compact `L0` quad tile dimension (`8` quads = `16x16` CFA pixels) used when `min(w0, h0) < 32`.
pub const TILE_FLOW_COMPACT_QUAD_DIM: usize = 8;

/// Integer search radius (`2` pixels) per pyramid level (`L2 -> L0`) in dense tile-flow refinement.
pub const TILE_FLOW_SEARCH_RADIUS: i32 = 2;

/// Maximum local residual displacement (`8.0` full-res CFA pixels) allowed atop global homography.
pub const TILE_FLOW_MAX_RESIDUAL_CFA_PX: f32 = 8.0;

/// Minimum tile SAD improvement ratio (`0.90`) over pure global homography required to adopt residual flow.
pub const TILE_FLOW_IMPROVEMENT_RATIO: f32 = 0.90;

/// Minimum `L0` tile variance (`1.0e-6`) required before estimating local non-rigid residual flow.
pub const TILE_FLOW_MIN_TILE_VARIANCE: f32 = 1.0e-6;

/// Calibrated Poisson-Gaussian variance multiplier (`4.5`) in the smooth Wiener ghost-rejection denominator.
pub const WIENER_GHOST_VARIANCE_K: f32 = 4.5;

/// Weight (`0.20`) on instantaneous `2x2` quad squared residual alongside `3x3` same-color mean residual.
pub const WIENER_GHOST_QUAD_POINT_WEIGHT: f32 = 0.20;

/// Numerical floor (`1.0e-7`) guarding zero-noise synthetic tests in Wiener ghost rejection & HDR weights.
pub const WIENER_NOISE_EPSILON: f32 = 1.0e-7;

/// Minimum `max(E_i) / min(E_i)` exposure ratio (`1.15`, ~`0.20 EV`) activating exposure-bracket HDR merge.
pub const HDR_BRACKET_MIN_EXPOSURE_RATIO: f32 = 1.15;

/// Normalized quad saturation fraction (`0.88 * tau_white`) where smooth Hermite clip roll-off begins.
pub const HDR_CLIP_SMOOTH_ONSET_FRAC: f32 = 0.88;

/// Normalized quad saturation fraction (`0.96 * tau_white`) at and above which clipped quads are excluded.
pub const HDR_CLIP_HARD_EXCLUDE_FRAC: f32 = 0.96;

/// Default ISO sensitivity (`100.0`) when DNG EXIF omits `ISOSpeedRatings` / `RecommendedExposureIndex`.
pub const DEFAULT_RADIOMETRIC_ISO: f32 = 100.0;

/// Default exposure time in seconds (`1.0 / 125.0 = 0.008`) when DNG EXIF omits `ExposureTime`.
pub const DEFAULT_RADIOMETRIC_EXPOSURE_S: f32 = 0.008;

/// Default lens aperture f-number (`2.0`) when DNG EXIF omits `FNumber` and `ApertureValue`.
pub const DEFAULT_RADIOMETRIC_F_NUMBER: f32 = 2.0;

/// Normalized `[0, 1]` linear pedestal (`16.0 / 65535.0`) stabilizing Quad-Bayer detail ratio near black.
pub const QUAD_BAYER_LINEAR_DETAIL_PEDESTAL: f32 = 16.0 / 65_535.0;

/// Full-scale 16-bit unsigned integer sensor value (`65535.0`) as `f32`.
pub const CFA_U16_MAX_F32: f32 = 65_535.0;
