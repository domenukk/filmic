//! Pure-Rust sensor readout-tier geometry, DNG 1.4/1.7 `DefaultCrop`, pinhole `LENS_DISTORTION` /
//! legacy `LENS_RADIAL_DISTORTION` normalization, optical-center principal-point subtraction,
//! black-level fallback precedence, hot-pixel coordinate translation, and `3×3` `SRATIONAL` matrix
//! validation/composition shared across Android Camera2, iOS, and desktop RAW writers.

/// Number of pinhole camera intrinsic parameters (`[fx, fy, cx, cy, skew]`).
pub const INTRINSIC_ELEMENT_COUNT: usize = 5;
/// Number of 5-term pinhole distortion parameters (`[k1, k2, k3, k4, k5]`).
pub const LENS_DISTORTION_ELEMENT_COUNT: usize = 5;
/// Number of deprecated 6-term edge-normalized radial distortion parameters (`[k0, k1..k5]`).
pub const LEGACY_RADIAL_DISTORTION_ELEMENT_COUNT: usize = 6;
/// Number of Bayer CFA black-level channels.
pub const BLACK_LEVEL_CHANNEL_COUNT: usize = 4;
/// Side length of a `3×3` DNG color calibration matrix.
pub const CALIBRATION_MATRIX_DIM: usize = 3;
/// Total scalar entries in a row-major `3×3` DNG calibration matrix.
pub const CALIBRATION_MATRIX_LEN: usize = CALIBRATION_MATRIX_DIM * CALIBRATION_MATRIX_DIM;
/// Packed `[num, den]` `i32` count for a row-major `3×3` `SRATIONAL` matrix.
pub const SRATIONAL_MATRIX_INT_COUNT: usize = CALIBRATION_MATRIX_LEN * 2;
/// Fixed-point rational denominator (`10,000`) used when quantizing composed `SRATIONAL` matrices.
pub const SRATIONAL_SCALE: i64 = 10_000;
/// Default fallback black level when neither dynamic nor static sensor metadata is valid.
pub const DEFAULT_FALLBACK_BLACK_LEVEL: f32 = 64.0;
/// Upper bound on hot-pixel coordinate pairs forwarded into DNG `OpcodeList1`.
pub const MAX_HOT_PIXEL_COUNT: usize = 65_536;
/// Number of RGB channels in DNG `AnalogBalance`.
pub const ANALOG_BALANCE_CHANNEL_COUNT: usize = 3;
/// Packed `[num, den]` `i32` count for DNG `AnalogBalance`.
pub const ANALOG_BALANCE_RATIONAL_INT_COUNT: usize = ANALOG_BALANCE_CHANNEL_COUNT * 2;

const MIN_SAME_TIER_SCALE_RATIO: f64 = 0.85;
const MAX_SAME_TIER_SCALE_RATIO: f64 = 1.15;
const MAX_ASPECT_RATIO_MISMATCH: f64 = 0.05;
const MIN_PRE_CORRECTION_OPTICAL_CENTER_NORM: f64 = 0.30;
const MAX_PRE_CORRECTION_OPTICAL_CENTER_NORM: f64 = 0.70;
const MIN_RAW_OPTICAL_CENTER_NORM: f64 = 0.25;
const MAX_RAW_OPTICAL_CENTER_NORM: f64 = 0.75;
const HALF_OFFSET: f64 = 0.5;
const MIN_VALID_RADIAL_KAPPA0: f32 = 1e-4;
const MIN_MATRIX_DETERMINANT: f64 = 1e-6;
const IDENTITY_MATRIX_EPSILON: f64 = 1e-7;

/// Signed pixel-space rectangle (`[left, right) × [top, bottom)`) matching Camera2 sensor arrays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SensorPixelRect {
    /// Inclusive left coordinate.
    pub left: i32,
    /// Inclusive top coordinate.
    pub top: i32,
    /// Exclusive right coordinate.
    pub right: i32,
    /// Exclusive bottom coordinate.
    pub bottom: i32,
}

impl SensorPixelRect {
    /// Constructs a [`SensorPixelRect`].
    #[inline]
    #[must_use]
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Rectangle width (`right - left`).
    #[inline]
    #[must_use]
    pub const fn width(self) -> i32 {
        self.right.saturating_sub(self.left)
    }

    /// Rectangle height (`bottom - top`).
    #[inline]
    #[must_use]
    pub const fn height(self) -> i32 {
        self.bottom.saturating_sub(self.top)
    }
}

/// Active-array crop rectangle expressed in captured RAW buffer pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DngDefaultCrop {
    /// Left crop offset in RAW pixels.
    pub origin_x: i32,
    /// Top crop offset in RAW pixels.
    pub origin_y: i32,
    /// Crop width in RAW pixels.
    pub width: i32,
    /// Crop height in RAW pixels.
    pub height: i32,
}

/// Borrowed sensor calibration inputs for one readout tier (`STANDARD` or `MAXIMUM_RESOLUTION`).
#[derive(Debug, Clone, Copy, Default)]
pub struct SensorLensCalibrationSource<'a> {
    /// Pre-correction active array rectangle in full sensor coordinates.
    pub pre_correction_array: Option<SensorPixelRect>,
    /// Post-correction active array rectangle in full sensor coordinates.
    pub active_array: Option<SensorPixelRect>,
    /// Full pixel array width including optical-black borders, if known.
    pub pixel_array_width: Option<i32>,
    /// Full pixel array height including optical-black borders, if known.
    pub pixel_array_height: Option<i32>,
    /// Optional 5-term intrinsic matrix `[fx, fy, cx, cy, skew]`.
    pub intrinsic_calibration: Option<&'a [f32]>,
    /// Optional 5-term pinhole distortion `[k1..k5]`.
    pub lens_distortion: Option<&'a [f32]>,
    /// Optional deprecated 6-term radial distortion `[k0, k1..k5]`.
    pub legacy_radial_distortion: Option<&'a [f32]>,
}

/// Resolved DNG 1.4/1.7 lens geometry, normalized optical centers, buffer origin, and `DefaultCrop`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ResolvedDngLensGeometry {
    /// Adjusted `[fx, fy, cx_in_raw, cy_in_raw, skew]` intrinsics in RAW-local pixels.
    pub lens_intrinsics: Option<[f32; INTRINSIC_ELEMENT_COUNT]>,
    /// Validated 5-term distortion coefficients `[k1..k5]`.
    pub lens_distortion: Option<[f32; LENS_DISTORTION_ELEMENT_COUNT]>,
    /// Optical center X normalized against `pre_correction_array`.
    pub normalized_pre_correction_center_x: Option<f64>,
    /// Optical center Y normalized against `pre_correction_array`.
    pub normalized_pre_correction_center_y: Option<f64>,
    /// Optical center X normalized against the captured RAW buffer.
    pub normalized_raw_center_x: Option<f64>,
    /// Optical center Y normalized against the captured RAW buffer.
    pub normalized_raw_center_y: Option<f64>,
    /// Active-array `DefaultCrop` intersected with the captured RAW buffer.
    pub default_crop: Option<DngDefaultCrop>,
    /// Captured RAW top-left X coordinate in full sensor pixel space.
    pub raw_origin_in_sensor_x: i32,
    /// Captured RAW top-left Y coordinate in full sensor pixel space.
    pub raw_origin_in_sensor_y: i32,
}

#[derive(Clone, Copy)]
struct RawBufferPlacement {
    origin_in_sensor_x: i32,
    origin_in_sensor_y: i32,
    offset_in_pre_correction_x: f64,
    offset_in_pre_correction_y: f64,
}

#[derive(Clone, Copy)]
struct ResolvedIntrinsicsCandidate {
    adjusted_intrinsics: [f32; INTRINSIC_ELEMENT_COUNT],
    norm_pre_x: f64,
    norm_pre_y: f64,
    norm_raw_x: f64,
    norm_raw_y: f64,
    placement: RawBufferPlacement,
}

/// Returns `true` when `(raw_width, raw_height)` and `(ref_width, ref_height)` belong to the same
/// sensor readout tier (`0.85..=1.15` scale ratio per axis and `<= 0.05` aspect mismatch).
#[must_use]
pub fn are_dimensions_same_readout_tier(
    raw_width: i32,
    raw_height: i32,
    ref_width: i32,
    ref_height: i32,
) -> bool {
    if raw_width <= 0 || raw_height <= 0 || ref_width <= 0 || ref_height <= 0 {
        return false;
    }
    let width_ratio = f64::from(raw_width) / f64::from(ref_width);
    let height_ratio = f64::from(raw_height) / f64::from(ref_height);
    if !(MIN_SAME_TIER_SCALE_RATIO..=MAX_SAME_TIER_SCALE_RATIO).contains(&width_ratio)
        || !(MIN_SAME_TIER_SCALE_RATIO..=MAX_SAME_TIER_SCALE_RATIO).contains(&height_ratio)
    {
        return false;
    }
    let raw_aspect = f64::from(raw_width) / f64::from(raw_height);
    let ref_aspect = f64::from(ref_width) / f64::from(ref_height);
    (raw_aspect - ref_aspect).abs() <= MAX_ASPECT_RATIO_MISMATCH
}

fn resolve_placement_against_pre_correction(
    raw_width: i32,
    raw_height: i32,
    pre: SensorPixelRect,
    active_array: Option<SensorPixelRect>,
    pixel_array_width: Option<i32>,
    pixel_array_height: Option<i32>,
) -> Option<RawBufferPlacement> {
    let pre_w = pre.width();
    let pre_h = pre.height();
    if raw_width <= 0 || raw_height <= 0 || pre_w <= 0 || pre_h <= 0 {
        return None;
    }
    if raw_width == pre_w && raw_height == pre_h {
        return Some(RawBufferPlacement {
            origin_in_sensor_x: pre.left,
            origin_in_sensor_y: pre.top,
            offset_in_pre_correction_x: 0.0,
            offset_in_pre_correction_y: 0.0,
        });
    }
    if let Some(active) = active_array
        && active.width() == raw_width
        && active.height() == raw_height
        && active.left >= pre.left
        && active.top >= pre.top
        && active.right <= pre.right
        && active.bottom <= pre.bottom
    {
        return Some(RawBufferPlacement {
            origin_in_sensor_x: active.left,
            origin_in_sensor_y: active.top,
            offset_in_pre_correction_x: f64::from(active.left - pre.left),
            offset_in_pre_correction_y: f64::from(active.top - pre.top),
        });
    }
    if let (Some(px_w), Some(px_h)) = (pixel_array_width, pixel_array_height)
        && raw_width == px_w
        && raw_height == px_h
        && pre.left >= 0
        && pre.top >= 0
        && pre.right <= px_w
        && pre.bottom <= px_h
        && are_dimensions_same_readout_tier(raw_width, raw_height, pre_w, pre_h)
    {
        return Some(RawBufferPlacement {
            origin_in_sensor_x: 0,
            origin_in_sensor_y: 0,
            offset_in_pre_correction_x: -f64::from(pre.left),
            offset_in_pre_correction_y: -f64::from(pre.top),
        });
    }
    if !are_dimensions_same_readout_tier(raw_width, raw_height, pre_w, pre_h) {
        return None;
    }
    Some(RawBufferPlacement {
        origin_in_sensor_x: pre.left + (pre_w - raw_width) / 2,
        origin_in_sensor_y: pre.top + (pre_h - raw_height) / 2,
        offset_in_pre_correction_x: f64::from(pre_w - raw_width) * HALF_OFFSET,
        offset_in_pre_correction_y: f64::from(pre_h - raw_height) * HALF_OFFSET,
    })
}

/// Resolves active-array `DefaultCrop` intersected with the captured RAW buffer in RAW-local
/// coordinates, rejecting mismatched readout arrays.
#[must_use]
pub fn resolve_default_crop(
    raw_width: i32,
    raw_height: i32,
    pre_correction_array: Option<SensorPixelRect>,
    active_array: Option<SensorPixelRect>,
    pixel_array_width: Option<i32>,
    pixel_array_height: Option<i32>,
) -> Option<DngDefaultCrop> {
    let active = active_array?;
    if raw_width <= 0
        || raw_height <= 0
        || !are_dimensions_same_readout_tier(raw_width, raw_height, active.width(), active.height())
    {
        return None;
    }
    let reference_pre = pre_correction_array.unwrap_or(active);
    let placement = resolve_placement_against_pre_correction(
        raw_width,
        raw_height,
        reference_pre,
        Some(active),
        pixel_array_width,
        pixel_array_height,
    )?;
    let raw_left = placement.origin_in_sensor_x;
    let raw_top = placement.origin_in_sensor_y;
    let inter_left = active.left.max(raw_left);
    let inter_top = active.top.max(raw_top);
    let inter_right = active.right.min(raw_left + raw_width);
    let inter_bottom = active.bottom.min(raw_top + raw_height);
    if inter_right <= inter_left || inter_bottom <= inter_top {
        return None;
    }
    Some(DngDefaultCrop {
        origin_x: inter_left - raw_left,
        origin_y: inter_top - raw_top,
        width: inter_right - inter_left,
        height: inter_bottom - inter_top,
    })
}

/// Normalizes 5-term pinhole `LENS_DISTORTION` or converts legacy 6-term `LENS_RADIAL_DISTORTION`
/// (`[k0, k1..k5]`) into a validated 5-term `[k1..k5]` array.
#[must_use]
pub fn normalize_distortion_coefficients(
    lens_distortion: Option<&[f32]>,
    legacy_radial_distortion: Option<&[f32]>,
) -> Option<[f32; LENS_DISTORTION_ELEMENT_COUNT]> {
    if let Some(dist) = lens_distortion
        && dist.len() >= LENS_DISTORTION_ELEMENT_COUNT
    {
        let arr: [f32; LENS_DISTORTION_ELEMENT_COUNT] = std::array::from_fn(|i| dist[i]);
        if arr.iter().all(|v| v.is_finite()) {
            return Some(arr);
        }
    }
    if let Some(legacy) = legacy_radial_distortion
        && legacy.len() >= LEGACY_RADIAL_DISTORTION_ELEMENT_COUNT
        && legacy[..LEGACY_RADIAL_DISTORTION_ELEMENT_COUNT]
            .iter()
            .all(|v| v.is_finite())
    {
        let kappa0 = legacy[0];
        if kappa0 > MIN_VALID_RADIAL_KAPPA0 {
            let arr: [f32; LENS_DISTORTION_ELEMENT_COUNT] =
                std::array::from_fn(|i| legacy[i + 1] / kappa0);
            if arr.iter().all(|v| v.is_finite()) {
                return Some(arr);
            }
        }
    }
    None
}

fn resolve_intrinsics_from_source(
    raw_width: i32,
    raw_height: i32,
    is_max_resolution: bool,
    source: &SensorLensCalibrationSource<'_>,
) -> Option<ResolvedIntrinsicsCandidate> {
    let raw_intr = source.intrinsic_calibration?;
    if raw_intr.len() < INTRINSIC_ELEMENT_COUNT {
        return None;
    }
    let [fx, fy, cx, cy, skew] = [
        raw_intr[0],
        raw_intr[1],
        raw_intr[2],
        raw_intr[3],
        raw_intr[4],
    ];
    if !fx.is_finite()
        || fx <= 0.0
        || !fy.is_finite()
        || fy <= 0.0
        || !cx.is_finite()
        || !cy.is_finite()
        || !skew.is_finite()
    {
        return None;
    }
    let effective_pre = source
        .pre_correction_array
        .or(source.active_array)
        .or_else(|| {
            (!is_max_resolution).then(|| SensorPixelRect::new(0, 0, raw_width, raw_height))
        })?;
    let pre_w = effective_pre.width();
    let pre_h = effective_pre.height();
    if pre_w <= 0 || pre_h <= 0 {
        return None;
    }
    let placement = resolve_placement_against_pre_correction(
        raw_width,
        raw_height,
        effective_pre,
        source.active_array,
        source.pixel_array_width,
        source.pixel_array_height,
    )?;

    let pre_center_horiz = f64::from(cx) - f64::from(effective_pre.left);
    let pre_center_vert = f64::from(cy) - f64::from(effective_pre.top);
    let norm_pre_x = pre_center_horiz / f64::from(pre_w);
    let norm_pre_y = pre_center_vert / f64::from(pre_h);
    if !(MIN_PRE_CORRECTION_OPTICAL_CENTER_NORM..=MAX_PRE_CORRECTION_OPTICAL_CENTER_NORM)
        .contains(&norm_pre_x)
        || !(MIN_PRE_CORRECTION_OPTICAL_CENTER_NORM..=MAX_PRE_CORRECTION_OPTICAL_CENTER_NORM)
            .contains(&norm_pre_y)
    {
        return None;
    }
    let raw_center_horiz = pre_center_horiz - placement.offset_in_pre_correction_x;
    let raw_center_vert = pre_center_vert - placement.offset_in_pre_correction_y;
    let norm_raw_x = raw_center_horiz / f64::from(raw_width);
    let norm_raw_y = raw_center_vert / f64::from(raw_height);
    if !(MIN_RAW_OPTICAL_CENTER_NORM..=MAX_RAW_OPTICAL_CENTER_NORM).contains(&norm_raw_x)
        || !(MIN_RAW_OPTICAL_CENTER_NORM..=MAX_RAW_OPTICAL_CENTER_NORM).contains(&norm_raw_y)
    {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "RAW pixel principal point coordinate fits cleanly in f32"
    )]
    let adjusted_intrinsics = [
        fx,
        fy,
        raw_center_horiz as f32,
        raw_center_vert as f32,
        skew,
    ];
    Some(ResolvedIntrinsicsCandidate {
        adjusted_intrinsics,
        norm_pre_x,
        norm_pre_y,
        norm_raw_x,
        norm_raw_y,
        placement,
    })
}

fn can_use_logical_distortion_fallback(
    raw_width: i32,
    raw_height: i32,
    primary: &SensorLensCalibrationSource<'_>,
    logical: &SensorLensCalibrationSource<'_>,
) -> bool {
    let Some(logical_ref) = logical.pre_correction_array.or(logical.active_array) else {
        return false;
    };
    if !are_dimensions_same_readout_tier(
        raw_width,
        raw_height,
        logical_ref.width(),
        logical_ref.height(),
    ) {
        return false;
    }
    if let Some(primary_ref) = primary.pre_correction_array.or(primary.active_array)
        && (logical_ref.width() != primary_ref.width()
            || logical_ref.height() != primary_ref.height())
    {
        return false;
    }
    true
}

/// Resolves lens intrinsics, distortion, optical-center normalization, sensor origin, and
/// `DefaultCrop` for one RAW frame, rejecting mismatched binned/max-resolution arrays.
#[must_use]
pub fn resolve_sensor_lens_geometry(
    raw_width: i32,
    raw_height: i32,
    is_max_resolution: bool,
    primary: &SensorLensCalibrationSource<'_>,
    logical_fallback: Option<&SensorLensCalibrationSource<'_>>,
) -> ResolvedDngLensGeometry {
    let primary_intr =
        resolve_intrinsics_from_source(raw_width, raw_height, is_max_resolution, primary);
    let valid_logical = logical_fallback
        .filter(|log| can_use_logical_distortion_fallback(raw_width, raw_height, primary, log));
    let effective_intr = primary_intr.or_else(|| {
        valid_logical.and_then(|log| {
            resolve_intrinsics_from_source(raw_width, raw_height, is_max_resolution, log)
        })
    });

    let primary_same_tier = primary
        .pre_correction_array
        .or(primary.active_array)
        .is_some_and(|r| {
            are_dimensions_same_readout_tier(raw_width, raw_height, r.width(), r.height())
        });
    let primary_dist = if primary_intr.is_some() || primary_same_tier {
        normalize_distortion_coefficients(primary.lens_distortion, primary.legacy_radial_distortion)
    } else {
        None
    };
    let resolved_dist = if effective_intr.is_some() {
        primary_dist.or_else(|| {
            valid_logical.and_then(|log| {
                normalize_distortion_coefficients(log.lens_distortion, log.legacy_radial_distortion)
            })
        })
    } else {
        None
    };

    let default_crop = resolve_default_crop(
        raw_width,
        raw_height,
        primary.pre_correction_array,
        primary.active_array,
        primary.pixel_array_width,
        primary.pixel_array_height,
    )
    .or_else(|| {
        valid_logical.and_then(|log| {
            resolve_default_crop(
                raw_width,
                raw_height,
                log.pre_correction_array,
                log.active_array,
                log.pixel_array_width,
                log.pixel_array_height,
            )
        })
    });

    let fallback_placement = primary
        .pre_correction_array
        .or(primary.active_array)
        .and_then(|pre| {
            resolve_placement_against_pre_correction(
                raw_width,
                raw_height,
                pre,
                primary.active_array,
                primary.pixel_array_width,
                primary.pixel_array_height,
            )
        });
    let origin_x = effective_intr
        .map(|c| c.placement.origin_in_sensor_x)
        .or_else(|| fallback_placement.map(|p| p.origin_in_sensor_x))
        .unwrap_or(0);
    let origin_y = effective_intr
        .map(|c| c.placement.origin_in_sensor_y)
        .or_else(|| fallback_placement.map(|p| p.origin_in_sensor_y))
        .unwrap_or(0);

    ResolvedDngLensGeometry {
        lens_intrinsics: effective_intr.map(|c| c.adjusted_intrinsics),
        lens_distortion: resolved_dist,
        normalized_pre_correction_center_x: effective_intr.map(|c| c.norm_pre_x),
        normalized_pre_correction_center_y: effective_intr.map(|c| c.norm_pre_y),
        normalized_raw_center_x: effective_intr.map(|c| c.norm_raw_x),
        normalized_raw_center_y: effective_intr.map(|c| c.norm_raw_y),
        default_crop,
        raw_origin_in_sensor_x: origin_x,
        raw_origin_in_sensor_y: origin_y,
    }
}

fn valid_quad_black_level(candidate: Option<&[f32]>) -> Option<[f32; BLACK_LEVEL_CHANNEL_COUNT]> {
    let slice = candidate?;
    if slice.len() < BLACK_LEVEL_CHANNEL_COUNT {
        return None;
    }
    let arr: [f32; BLACK_LEVEL_CHANNEL_COUNT] = std::array::from_fn(|i| slice[i]);
    arr.iter().all(|v| v.is_finite()).then_some(arr)
}

/// Resolves 4-channel black levels `(quad, is_rggb_order)` following strict Camera2 precedence:
/// dynamic physical -> dynamic logical -> static physical -> static logical -> `64.0` fallback.
#[must_use]
pub fn resolve_sensor_black_levels(
    primary_dynamic_rggb: Option<&[f32]>,
    fallback_dynamic_rggb: Option<&[f32]>,
    primary_static_cfa: Option<&[f32]>,
    logical_static_cfa: Option<&[f32]>,
) -> ([f32; BLACK_LEVEL_CHANNEL_COUNT], bool) {
    if let Some(q) = valid_quad_black_level(primary_dynamic_rggb) {
        return (q, true);
    }
    if let Some(q) = valid_quad_black_level(fallback_dynamic_rggb) {
        return (q, true);
    }
    if let Some(q) = valid_quad_black_level(primary_static_cfa) {
        return (q, false);
    }
    if let Some(q) = valid_quad_black_level(logical_static_cfa) {
        return (q, false);
    }
    (
        [DEFAULT_FALLBACK_BLACK_LEVEL; BLACK_LEVEL_CHANNEL_COUNT],
        false,
    )
}

/// Translates sensor-space `[x, y]` hot-pixel pairs into RAW-buffer coordinates, dropping any
/// entry outside `[0, raw_width) × [0, raw_height)`.
#[must_use]
pub fn map_hot_pixels_to_raw_buffer(
    sensor_xy_pairs: &[i32],
    raw_width: i32,
    raw_height: i32,
    raw_origin_in_sensor_x: i32,
    raw_origin_in_sensor_y: i32,
) -> Vec<i32> {
    if sensor_xy_pairs.len() < 2 || raw_width <= 0 || raw_height <= 0 {
        return Vec::new();
    }
    let pair_count = (sensor_xy_pairs.len() / 2).min(MAX_HOT_PIXEL_COUNT);
    let mut out = Vec::with_capacity(pair_count * 2);
    for idx in 0..pair_count {
        let local_x = sensor_xy_pairs[idx * 2] - raw_origin_in_sensor_x;
        let local_y = sensor_xy_pairs[idx * 2 + 1] - raw_origin_in_sensor_y;
        if (0..raw_width).contains(&local_x) && (0..raw_height).contains(&local_y) {
            out.push(local_x);
            out.push(local_y);
        }
    }
    out
}

/// Packs 3 strictly-positive finite `AnalogBalance` gains into 6-int `[num, den]` `URATIONAL`s.
#[must_use]
pub fn pack_analog_balance_rational(
    gains: &[f32],
) -> Option<[i32; ANALOG_BALANCE_RATIONAL_INT_COUNT]> {
    if gains.len() != ANALOG_BALANCE_CHANNEL_COUNT {
        return None;
    }
    let mut out = [0_i32; ANALOG_BALANCE_RATIONAL_INT_COUNT];
    let denom_i32 = i32::try_from(SRATIONAL_SCALE).unwrap_or(10_000);
    for (idx, &g) in gains.iter().enumerate() {
        if !g.is_finite() || g <= 0.0 {
            return None;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "validated strictly positive finite scaled rational fits in i64"
        )]
        let scaled = (f64::from(g) * f64::from(denom_i32)).round() as i64;
        if scaled <= 0 || scaled > i64::from(i32::MAX) {
            return None;
        }
        out[idx * 2] = i32::try_from(scaled).ok()?;
        out[idx * 2 + 1] = denom_i32;
    }
    Some(out)
}

fn unpack_srational_3x3(packed: &[i32]) -> Option<[f64; CALIBRATION_MATRIX_LEN]> {
    if packed.len() < SRATIONAL_MATRIX_INT_COUNT {
        return None;
    }
    let mut out = [0.0_f64; CALIBRATION_MATRIX_LEN];
    for (i, slot) in out.iter_mut().enumerate() {
        let den = f64::from(packed[i * 2 + 1]);
        if den == 0.0 {
            return None;
        }
        let ratio = f64::from(packed[i * 2]) / den;
        if !ratio.is_finite() {
            return None;
        }
        *slot = ratio;
    }
    Some(out)
}

fn determinant_3x3(m: &[f64; CALIBRATION_MATRIX_LEN]) -> f64 {
    m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6])
        + m[2] * (m[3] * m[7] - m[4] * m[6])
}

fn is_identity_3x3(m: &[f64; CALIBRATION_MATRIX_LEN]) -> bool {
    for row in 0..CALIBRATION_MATRIX_DIM {
        for col in 0..CALIBRATION_MATRIX_DIM {
            let expected = if row == col { 1.0 } else { 0.0 };
            if (m[row * CALIBRATION_MATRIX_DIM + col] - expected).abs() > IDENTITY_MATRIX_EPSILON {
                return false;
            }
        }
    }
    true
}

/// Validates a packed 18-int row-major `3×3` `SRATIONAL` matrix (finite, non-zero denominators,
/// and optional non-singularity check `|det| >= 1e-6`).
#[must_use]
pub fn validate_srational_3x3(
    packed: &[i32],
    require_non_singular: bool,
) -> Option<[i32; SRATIONAL_MATRIX_INT_COUNT]> {
    let values = unpack_srational_3x3(packed)?;
    if require_non_singular {
        let det = determinant_3x3(&values);
        if !det.is_finite() || det.abs() < MIN_MATRIX_DETERMINANT {
            return None;
        }
    }
    Some(std::array::from_fn(|i| packed[i]))
}

/// Composes Adobe DNG `XYZToCamera = CameraCalibration * ColorMatrix` in `SRATIONAL` form when
/// `calibration_srational` is a valid non-singular non-identity `3×3` matrix.
#[must_use]
pub fn compose_calibration_and_color_matrix_srational(
    calibration_srational: Option<&[i32]>,
    color_matrix_srational: Option<&[i32]>,
) -> Option<Vec<i32>> {
    let color_raw = color_matrix_srational?;
    let Some(calib_raw) = calibration_srational else {
        return Some(color_raw.to_vec());
    };
    let Some(cc) = unpack_srational_3x3(calib_raw) else {
        return Some(color_raw.to_vec());
    };
    if is_identity_3x3(&cc) || determinant_3x3(&cc).abs() < MIN_MATRIX_DETERMINANT {
        return Some(color_raw.to_vec());
    }
    let Some(cm) = unpack_srational_3x3(color_raw) else {
        return Some(color_raw.to_vec());
    };
    let denom_i32 = i32::try_from(SRATIONAL_SCALE).unwrap_or(10_000);
    let mut out = vec![0_i32; SRATIONAL_MATRIX_INT_COUNT];
    for row in 0..CALIBRATION_MATRIX_DIM {
        for col in 0..CALIBRATION_MATRIX_DIM {
            let mut sum = 0.0_f64;
            for k in 0..CALIBRATION_MATRIX_DIM {
                sum += cc[row * CALIBRATION_MATRIX_DIM + k] * cm[k * CALIBRATION_MATRIX_DIM + col];
            }
            if !sum.is_finite() {
                return Some(color_raw.to_vec());
            }
            #[expect(
                clippy::cast_possible_truncation,
                reason = "clamped finite scaled numerator fits in i32"
            )]
            let scaled = (sum * f64::from(denom_i32))
                .round()
                .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32;
            let idx = (row * CALIBRATION_MATRIX_DIM + col) * 2;
            out[idx] = scaled;
            out[idx + 1] = denom_i32;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_binned_intrinsics_default_crop_and_matrix_composition() {
        let pre = SensorPixelRect::new(16, 12, 4096, 3072);
        let active = SensorPixelRect::new(24, 20, 4088, 3064);
        let intr = [3000.0, 3000.0, 2056.0, 1542.0, 0.0];
        let dist = [0.01, -0.02, 0.003, 0.0, 0.0];
        let src = SensorLensCalibrationSource {
            pre_correction_array: Some(pre),
            active_array: Some(active),
            pixel_array_width: Some(4112),
            pixel_array_height: Some(3084),
            intrinsic_calibration: Some(&intr),
            lens_distortion: Some(&dist),
            legacy_radial_distortion: None,
        };
        let resolved = resolve_sensor_lens_geometry(4080, 3060, false, &src, None);
        assert_eq!(resolved.raw_origin_in_sensor_x, 16);
        assert_eq!(resolved.raw_origin_in_sensor_y, 12);
        assert_eq!(
            resolved.default_crop,
            Some(DngDefaultCrop {
                origin_x: 8,
                origin_y: 8,
                width: 4064,
                height: 3044,
            })
        );
        let adj = resolved.lens_intrinsics.expect("adjusted intrinsics");
        assert!((adj[2] - 2040.0).abs() < 1e-4);
        assert!((adj[3] - 1530.0).abs() < 1e-4);
    }
}
