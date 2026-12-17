//! Video look keyframe timeline and smoothstep [`FilmRecipe`] crossfading.
//!
//! Enables fading smoothly from one film look or stock to another across a recorded clip's
//! timeline (e.g. monochrome at `0:00` fading smoothly into warm color at `0:03`). Keyframes are
//! embedded optionally alongside a [`FilmRecipe`] JSON payload (`video_grade_keyframes` +
//! `video_total_frames`) so existing single-recipe JSON callers remain 100% compatible.

use serde::{Deserialize, Serialize};

use crate::{
    color_science::evaluate_freeform_spline_curve,
    constants::COLOR_MATRIX_LEN,
    native_video_bridge::develop_session::VideoTrackTransform,
    presets::FilmStockId,
    recipe::{
        CHROMA_CURVE_KNOT_COUNT, CHROMA_CURVE_NEUTRAL_MULTIPLIER, ColorBalanceThreeWay,
        ColorCurvesConfig, FilmRecipe, FreeformSplineCurve, GraduatedNdRecipe,
        IDENTITY_COLOR_MATRIX, LocalLaplacianConfig, MAX_SPLINE_CONTROL_POINTS,
        SPLINE_KNOT_DEDUP_EPSILON, SplineControlPoint, sanitize_recipe,
    },
};

const KEYFRAMES_JSON_SENTINEL: &str = "\"video_grade_keyframes\"";
const TRIM_START_JSON_SENTINEL: &str = "\"video_trim_start_ms\"";
const TRIM_END_JSON_SENTINEL: &str = "\"video_trim_end_ms\"";
const PLAYBACK_SPEED_JSON_SENTINEL: &str = "\"video_playback_speed\"";
const CROP_ZOOM_JSON_SENTINEL: &str = "\"video_crop_zoom\"";
const PAN_X_JSON_SENTINEL: &str = "\"video_pan_x\"";
const PAN_Y_JSON_SENTINEL: &str = "\"video_pan_y\"";
const TRACK_TRANSFORM_JSON_SENTINEL: &str = "\"video_track_transform\"";
const SMOOTHSTEP_THREE: f32 = 3.0;
const SMOOTHSTEP_TWO: f32 = 2.0;
const ENDPOINT_SNAP_EPSILON: f32 = 1e-3;
const FULL_CIRCLE_DEGREES: f32 = 360.0;
const HALF_CIRCLE_DEGREES: f32 = 180.0;
const MIN_KEYFRAME_SPAN_EPSILON: f32 = 1e-6;
const WHEEL_NEUTRAL_SAT_EPSILON: f32 = 1e-4;
/// Identity crop zoom factor (`1.0` = full uncropped frame).
pub const MIN_VIDEO_CROP_ZOOM: f32 = 1.0;
/// Maximum non-destructive video reframe crop zoom factor (`2.0×`).
pub const MAX_VIDEO_CROP_ZOOM: f32 = 2.0;
/// Maximum normalized pan offset magnitude (`[-1.0, 1.0]`).
pub const MAX_VIDEO_PAN_OFFSET: f32 = 1.0;
const IDENTITY_ZOOM_EPSILON: f32 = 5e-4;
const IDENTITY_SPEED_EPSILON: f32 = 5e-3;
const MIN_VIDEO_PLAYBACK_SPEED: f32 = 0.25;
const MAX_VIDEO_PLAYBACK_SPEED: f32 = 4.0;
const DEFAULT_VIDEO_PLAYBACK_SPEED: f32 = 1.0;

const fn default_crop_zoom() -> f32 {
    MIN_VIDEO_CROP_ZOOM
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde skip_serializing_if requires taking the field by shared reference"
)]
const fn is_identity_track_transform(transform: &VideoTrackTransform) -> bool {
    transform.is_identity()
}

/// Per-frame non-destructive crop & pan transform evaluated from [`VideoGradeTimelineEnvelope`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VideoFrameReframe {
    /// Zoom factor in `[1.0, 2.0]` (`1.0` = full frame).
    pub crop_zoom: f32,
    /// Horizontal pan anchor in `[-1.0, 1.0]` (`-1` = left, `0` = center, `+1` = right).
    pub pan_x: f32,
    /// Vertical pan anchor in `[-1.0, 1.0]` (`-1` = top, `0` = center, `+1` = bottom).
    pub pan_y: f32,
}

impl Default for VideoFrameReframe {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl VideoFrameReframe {
    /// Identity (uncropped, centered) video frame transform.
    pub const IDENTITY: Self = Self {
        crop_zoom: MIN_VIDEO_CROP_ZOOM,
        pan_x: 0.0,
        pan_y: 0.0,
    };

    /// Sanitizes non-finite or out-of-range zoom and pan coordinates.
    #[must_use]
    pub const fn sanitized(self) -> Self {
        let zoom = if self.crop_zoom.is_finite() {
            self.crop_zoom
                .clamp(MIN_VIDEO_CROP_ZOOM, MAX_VIDEO_CROP_ZOOM)
        } else {
            MIN_VIDEO_CROP_ZOOM
        };
        let px = if self.pan_x.is_finite() {
            self.pan_x
                .clamp(-MAX_VIDEO_PAN_OFFSET, MAX_VIDEO_PAN_OFFSET)
        } else {
            0.0
        };
        let py = if self.pan_y.is_finite() {
            self.pan_y
                .clamp(-MAX_VIDEO_PAN_OFFSET, MAX_VIDEO_PAN_OFFSET)
        } else {
            0.0
        };
        Self {
            crop_zoom: zoom,
            pan_x: px,
            pan_y: py,
        }
    }

    /// Returns `true` when this reframe performs no visible crop (`crop_zoom ≈ 1.0`).
    #[must_use]
    pub fn is_identity(self) -> bool {
        let clean = self.sanitized();
        (clean.crop_zoom - MIN_VIDEO_CROP_ZOOM).abs() <= IDENTITY_ZOOM_EPSILON
    }
}

/// Clean-room interpolation easing curves for timed [`VideoGradeKeyframe`] transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum KeyframeEasing {
    /// Constant-rate linear interpolation $e(t) = t$.
    Linear,
    /// Step/hold transition: holds the start keyframe (`0.0`) until `t >= 1.0` (`1.0`).
    Step,
    /// Cubic ease-in $e(t) = t^3$.
    EaseIn,
    /// Cubic ease-out $e(t) = 1 - (1 - t)^3$.
    EaseOut,
    /// Cubic Hermite smoothstep $e(t) = t^2(3 - 2t)$ (default for backwards compatibility).
    #[default]
    Smoothstep,
}

impl KeyframeEasing {
    /// Exhaustive list of all [`KeyframeEasing`] variants.
    pub const ALL: [Self; 5] = [
        Self::Linear,
        Self::Step,
        Self::EaseIn,
        Self::EaseOut,
        Self::Smoothstep,
    ];

    /// Evaluates the easing curve for a normalized transition fraction `raw_t` in `[0.0, 1.0]`.
    #[inline]
    #[must_use]
    pub fn apply(self, raw_t: f32) -> f32 {
        if !raw_t.is_finite() {
            return 0.0;
        }
        let t = raw_t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::Step => {
                if t >= 1.0 {
                    1.0
                } else {
                    0.0
                }
            }
            Self::EaseIn => t * t * t,
            Self::EaseOut => {
                let inv = 1.0 - t;
                1.0 - inv * inv * inv
            }
            Self::Smoothstep => t * t * (SMOOTHSTEP_THREE - SMOOTHSTEP_TWO * t),
        }
    }
}

/// Interpolates two [`VideoFrameReframe`] states using an explicit [`KeyframeEasing`] curve.
#[must_use]
pub fn lerp_video_reframe_with_easing(
    a: VideoFrameReframe,
    b: VideoFrameReframe,
    raw_t: f32,
    easing: KeyframeEasing,
) -> VideoFrameReframe {
    let ca = a.sanitized();
    let cb = b.sanitized();
    let t = easing.apply(raw_t);
    VideoFrameReframe {
        crop_zoom: lerp_f32(ca.crop_zoom, cb.crop_zoom, t),
        pan_x: lerp_f32(ca.pan_x, cb.pan_x, t),
        pan_y: lerp_f32(ca.pan_y, cb.pan_y, t),
    }
    .sanitized()
}

/// Smoothly interpolates two [`VideoFrameReframe`] states using cubic smoothstep easing.
#[must_use]
pub fn lerp_video_reframe(
    a: VideoFrameReframe,
    b: VideoFrameReframe,
    raw_t: f32,
) -> VideoFrameReframe {
    lerp_video_reframe_with_easing(a, b, raw_t, KeyframeEasing::Smoothstep)
}

/// Single timed grading and reframe keyframe pinned along a clip's normalized timeline (`[0.0, 1.0]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoGradeKeyframe {
    /// Normalized clip position (`0.0` = start frame, `1.0` = end frame).
    pub time_fraction: f32,
    /// Optional stock identifier pinned at this keyframe.
    #[serde(default)]
    pub stock_id: Option<FilmStockId>,
    /// Complete [`FilmRecipe`] active at [`Self::time_fraction`].
    pub recipe: FilmRecipe,
    /// Non-destructive crop zoom factor in `[1.0, 2.0]` pinned at this keyframe.
    #[serde(default = "default_crop_zoom")]
    pub crop_zoom: f32,
    /// Horizontal pan anchor in `[-1.0, 1.0]` pinned at this keyframe.
    #[serde(default)]
    pub pan_x: f32,
    /// Vertical pan anchor in `[-1.0, 1.0]` pinned at this keyframe.
    #[serde(default)]
    pub pan_y: f32,
    /// Interpolation curve applied across the span starting at this keyframe.
    #[serde(default)]
    pub easing: KeyframeEasing,
}

impl VideoGradeKeyframe {
    /// Returns the sanitized [`VideoFrameReframe`] pinned at this keyframe.
    #[must_use]
    pub const fn reframe(&self) -> VideoFrameReframe {
        VideoFrameReframe {
            crop_zoom: self.crop_zoom,
            pan_x: self.pan_x,
            pan_y: self.pan_y,
        }
        .sanitized()
    }
}

/// Optional timeline envelope deserialized alongside a flat [`FilmRecipe`] JSON document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct VideoGradeTimelineEnvelope {
    /// Ordered or unordered look keyframes along `[0.0, 1.0]`.
    #[serde(default)]
    pub video_grade_keyframes: Vec<VideoGradeKeyframe>,
    /// Estimated total frame count of the clip (or trimmed span) being developed.
    #[serde(default)]
    pub video_total_frames: u64,
    /// Optional non-destructive cut-in timestamp in milliseconds.
    #[serde(default)]
    pub video_trim_start_ms: Option<u64>,
    /// Optional non-destructive cut-out timestamp in milliseconds.
    #[serde(default)]
    pub video_trim_end_ms: Option<u64>,
    /// Full source clip duration in milliseconds (for mapping trimmed frames back to original
    /// `[0.0, 1.0]` keyframe positions).
    #[serde(default)]
    pub video_source_duration_ms: Option<u64>,
    /// Optional playback speed multiplier (`0.25..=4.0`, `1.0` = normal speed).
    #[serde(default)]
    pub video_playback_speed: Option<f32>,
    /// Optional static clip-wide crop zoom factor (`1.0..=2.0`) when fewer than 2 keyframes exist.
    #[serde(default)]
    pub video_crop_zoom: Option<f32>,
    /// Optional static clip-wide horizontal pan anchor (`-1.0..=1.0`).
    #[serde(default)]
    pub video_pan_x: Option<f32>,
    /// Optional static clip-wide vertical pan anchor (`-1.0..=1.0`).
    #[serde(default)]
    pub video_pan_y: Option<f32>,
    /// When `true`, `frame_index` (`0..video_total_frames`) maps directly to `[0.0, 1.0]` without
    /// remapping through `video_trim_start_ms`/`video_trim_end_ms` (for keyframes already authored
    /// against a pre-trimmed clip span).
    #[serde(default)]
    pub video_timeline_is_pretrimmed: bool,
    /// Optional dihedral `D4` sensor-to-display track orientation (from `AVFoundation`
    /// `videoTrack.preferredTransform`), enabling exact upright-space geometry, local masks, and
    /// spot healing while preserving sensor-order container output buffers.
    #[serde(default, skip_serializing_if = "is_identity_track_transform")]
    pub video_track_transform: VideoTrackTransform,
}

impl VideoGradeTimelineEnvelope {
    /// Returns the sanitized static clip-wide [`VideoFrameReframe`] fallback encoded on `self`.
    #[must_use]
    pub fn static_reframe(&self) -> VideoFrameReframe {
        VideoFrameReframe {
            crop_zoom: self.video_crop_zoom.unwrap_or(MIN_VIDEO_CROP_ZOOM),
            pan_x: self.video_pan_x.unwrap_or(0.0),
            pan_y: self.video_pan_y.unwrap_or(0.0),
        }
        .sanitized()
    }

    /// Returns `true` when any keyframe or static clip setting performs a non-identity crop/pan.
    #[must_use]
    pub fn has_any_reframe(&self) -> bool {
        !self.static_reframe().is_identity()
            || self
                .video_grade_keyframes
                .iter()
                .any(|kf| !kf.reframe().is_identity())
    }

    /// Returns `true` when any evaluated frame activates horizon roll or perspective keystone.
    #[must_use]
    pub fn has_any_keystone(&self, base_recipe: &FilmRecipe) -> bool {
        if self.video_grade_keyframes.is_empty() {
            !base_recipe.horizon_keystone_config().is_identity()
        } else {
            self.video_grade_keyframes
                .iter()
                .any(|kf| !kf.recipe.horizon_keystone_config().is_identity())
        }
    }
}

/// Cubic Hermite smoothstep $s(t) = t^2(3 - 2t)$ clamped to `[0.0, 1.0]`.
#[inline]
#[must_use]
pub fn smoothstep_unit(raw_t: f32) -> f32 {
    if !raw_t.is_finite() {
        return 0.0;
    }
    let t = raw_t.clamp(0.0, 1.0);
    t * t * (SMOOTHSTEP_THREE - SMOOTHSTEP_TWO * t)
}

#[inline]
fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Shortest-arc angular interpolation for circular hue angles in `[0, 360)`.
#[inline]
fn lerp_hue_deg(a: f32, b: f32, t: f32) -> f32 {
    let na = a.rem_euclid(FULL_CIRCLE_DEGREES);
    let nb = b.rem_euclid(FULL_CIRCLE_DEGREES);
    let mut delta = nb - na;
    if delta > HALF_CIRCLE_DEGREES {
        delta -= FULL_CIRCLE_DEGREES;
    } else if delta < -HALF_CIRCLE_DEGREES {
        delta += FULL_CIRCLE_DEGREES;
    }
    (na + delta * t).rem_euclid(FULL_CIRCLE_DEGREES)
}

fn lerp_color_matrix(a: &[f32], b: &[f32], t: f32) -> Vec<f32> {
    let ma = if a.len() == COLOR_MATRIX_LEN {
        a
    } else {
        &IDENTITY_COLOR_MATRIX
    };
    let mb = if b.len() == COLOR_MATRIX_LEN {
        b
    } else {
        &IDENTITY_COLOR_MATRIX
    };
    let mut out = Vec::with_capacity(COLOR_MATRIX_LEN);
    for idx in 0..COLOR_MATRIX_LEN {
        out.push(lerp_f32(ma[idx], mb[idx], t));
    }
    out
}

/// Interpolates between two [`FilmRecipe`] snapshots using an explicit [`KeyframeEasing`] curve.
///
/// Exhaustively interpolates every continuous `f32` field on [`FilmRecipe`] (enforced at compile
/// time via exhaustive struct destructuring so newly added fields can never be silently dropped),
/// circular split-toning / color-wheel hues via shortest-arc interpolation, and the 16-element
/// `color_matrix`. When crossfading between two distinct stocks, clears the discrete 3D stock LUT
/// mid-transition (`0.001 < eased_t < 0.999`) so continuous fields fade without a discrete LUT pop.
#[must_use]
pub fn lerp_film_recipe_with_easing(
    a: &FilmRecipe,
    b: &FilmRecipe,
    raw_t: f32,
    easing: KeyframeEasing,
) -> FilmRecipe {
    let t = easing.apply(raw_t);
    if t <= ENDPOINT_SNAP_EPSILON {
        return a.clone();
    }
    if t >= 1.0 - ENDPOINT_SNAP_EPSILON {
        return b.clone();
    }
    let mut out = if t < 0.5 { a.clone() } else { b.clone() };
    lerp_all_film_recipe_fields(&mut out, a, b, t);
    sanitize_recipe(out)
}

/// Smoothly interpolates between two [`FilmRecipe`] snapshots using cubic smoothstep easing.
///
/// Convenience wrapper around [`lerp_film_recipe_with_easing`] with [`KeyframeEasing::Smoothstep`].
#[must_use]
pub fn lerp_film_recipe(a: &FilmRecipe, b: &FilmRecipe, raw_t: f32) -> FilmRecipe {
    lerp_film_recipe_with_easing(a, b, raw_t, KeyframeEasing::Smoothstep)
}

fn lerp_wheel_hue_deg(hue_a: f32, sat_a: f32, hue_b: f32, sat_b: f32, t: f32) -> f32 {
    let a_active = sat_a.is_finite() && sat_a > WHEEL_NEUTRAL_SAT_EPSILON;
    let b_active = sat_b.is_finite() && sat_b > WHEEL_NEUTRAL_SAT_EPSILON;
    match (a_active, b_active) {
        (false, true) => hue_b.rem_euclid(FULL_CIRCLE_DEGREES),
        (true, false) => hue_a.rem_euclid(FULL_CIRCLE_DEGREES),
        _ => lerp_hue_deg(hue_a, hue_b, t),
    }
}

fn lerp_color_balance_three_way(
    a: ColorBalanceThreeWay,
    b: ColorBalanceThreeWay,
    t: f32,
) -> ColorBalanceThreeWay {
    let ColorBalanceThreeWay {
        shadow_luma: start_shad_luma,
        midtone_hue_deg: start_mid_hue,
        midtone_saturation: start_mid_sat,
        midtone_luma: start_mid_luma,
        highlight_luma: start_high_luma,
    } = a;
    let ColorBalanceThreeWay {
        shadow_luma: end_shad_luma,
        midtone_hue_deg: end_mid_hue,
        midtone_saturation: end_mid_sat,
        midtone_luma: end_mid_luma,
        highlight_luma: end_high_luma,
    } = b;
    ColorBalanceThreeWay {
        shadow_luma: lerp_f32(start_shad_luma, end_shad_luma, t),
        midtone_hue_deg: lerp_wheel_hue_deg(
            start_mid_hue,
            start_mid_sat,
            end_mid_hue,
            end_mid_sat,
            t,
        ),
        midtone_saturation: lerp_f32(start_mid_sat, end_mid_sat, t),
        midtone_luma: lerp_f32(start_mid_luma, end_mid_luma, t),
        highlight_luma: lerp_f32(start_high_luma, end_high_luma, t),
    }
}

fn lerp_freeform_spline_opt(
    a: Option<&FreeformSplineCurve>,
    b: Option<&FreeformSplineCurve>,
    t: f32,
) -> Option<FreeformSplineCurve> {
    if a.is_none() && b.is_none() {
        return None;
    }
    let id = FreeformSplineCurve::identity();
    let ca = a.map_or_else(|| id.clone(), FreeformSplineCurve::sanitized);
    let cb = b.map_or_else(|| id.clone(), FreeformSplineCurve::sanitized);
    let mut xs: Vec<f32> = Vec::with_capacity(ca.points.len() + cb.points.len() + 2);
    xs.push(0.0);
    xs.push(1.0);
    for pt in ca.points.iter().chain(cb.points.iter()) {
        xs.push(pt.x);
    }
    xs.sort_by(f32::total_cmp);
    let mut unique_xs: Vec<f32> = Vec::with_capacity(xs.len().min(MAX_SPLINE_CONTROL_POINTS));
    for x in xs {
        if unique_xs
            .last()
            .is_some_and(|prev| (x - *prev).abs() <= SPLINE_KNOT_DEDUP_EPSILON)
        {
            continue;
        }
        unique_xs.push(x);
    }
    if unique_xs.len() > MAX_SPLINE_CONTROL_POINTS {
        let last_idx = unique_xs.len() - 1;
        let last_out = MAX_SPLINE_CONTROL_POINTS - 1;
        let sampled: Vec<f32> = (0..MAX_SPLINE_CONTROL_POINTS)
            .map(|i| unique_xs[(i * last_idx) / last_out])
            .collect();
        unique_xs = sampled;
    }
    let points = unique_xs
        .into_iter()
        .map(|x| {
            let ya = evaluate_freeform_spline_curve(&ca, x);
            let yb = evaluate_freeform_spline_curve(&cb, x);
            SplineControlPoint::new(x, lerp_f32(ya, yb, t).clamp(0.0, 1.0))
        })
        .collect();
    Some(FreeformSplineCurve { points })
}

fn lerp_chroma_knots_opt(
    a: Option<[f32; CHROMA_CURVE_KNOT_COUNT]>,
    b: Option<[f32; CHROMA_CURVE_KNOT_COUNT]>,
    t: f32,
) -> Option<[f32; CHROMA_CURVE_KNOT_COUNT]> {
    if a.is_none() && b.is_none() {
        return None;
    }
    let neutral = [CHROMA_CURVE_NEUTRAL_MULTIPLIER; CHROMA_CURVE_KNOT_COUNT];
    let ka = a.map_or(neutral, crate::recipe::sanitize_chroma_knots);
    let kb = b.map_or(neutral, crate::recipe::sanitize_chroma_knots);
    Some(std::array::from_fn(|i| lerp_f32(ka[i], kb[i], t)))
}

fn lerp_color_curves_config(
    a: Option<&ColorCurvesConfig>,
    b: Option<&ColorCurvesConfig>,
    t: f32,
) -> Option<ColorCurvesConfig> {
    if a.is_none() && b.is_none() {
        return None;
    }
    let empty = ColorCurvesConfig::default();
    let ca = a.unwrap_or(&empty);
    let cb = b.unwrap_or(&empty);
    Some(
        ColorCurvesConfig {
            master_luma: lerp_freeform_spline_opt(
                ca.master_luma.as_ref(),
                cb.master_luma.as_ref(),
                t,
            ),
            red: lerp_freeform_spline_opt(ca.red.as_ref(), cb.red.as_ref(), t),
            green: lerp_freeform_spline_opt(ca.green.as_ref(), cb.green.as_ref(), t),
            blue: lerp_freeform_spline_opt(ca.blue.as_ref(), cb.blue.as_ref(), t),
            chroma_by_luma: lerp_chroma_knots_opt(ca.chroma_by_luma, cb.chroma_by_luma, t),
            chroma_by_chroma: lerp_chroma_knots_opt(ca.chroma_by_chroma, cb.chroma_by_chroma, t),
            guided_oklab_chroma_smooth: lerp_f32(
                ca.guided_oklab_chroma_smooth,
                cb.guided_oklab_chroma_smooth,
                t,
            ),
        }
        .sanitized(),
    )
}

#[inline]
fn lerp_signed_angle_deg(a: f32, b: f32, t: f32) -> f32 {
    let mut delta = b - a;
    if delta > HALF_CIRCLE_DEGREES {
        delta -= FULL_CIRCLE_DEGREES;
    } else if delta < -HALF_CIRCLE_DEGREES {
        delta += FULL_CIRCLE_DEGREES;
    }
    let raw = a + delta * t;
    if raw > HALF_CIRCLE_DEGREES {
        raw - FULL_CIRCLE_DEGREES
    } else if raw < -HALF_CIRCLE_DEGREES {
        raw + FULL_CIRCLE_DEGREES
    } else {
        raw
    }
}

fn lerp_graduated_nd_opt(
    a: Option<GraduatedNdRecipe>,
    b: Option<GraduatedNdRecipe>,
    t: f32,
) -> Option<GraduatedNdRecipe> {
    let (ca, cb) = match (a, b) {
        (None, None) => return None,
        (Some(sa), Some(sb)) => (sa.sanitized(), sb.sanitized()),
        (Some(sa), None) => {
            let clean = sa.sanitized();
            (
                clean,
                GraduatedNdRecipe {
                    density_stops: 0.0,
                    ..clean
                },
            )
        }
        (None, Some(sb)) => {
            let clean = sb.sanitized();
            (
                GraduatedNdRecipe {
                    density_stops: 0.0,
                    ..clean
                },
                clean,
            )
        }
    };
    Some(
        GraduatedNdRecipe {
            density_stops: lerp_f32(ca.density_stops, cb.density_stops, t),
            anchor_x: lerp_f32(ca.anchor_x, cb.anchor_x, t),
            anchor_y: lerp_f32(ca.anchor_y, cb.anchor_y, t),
            angle_deg: lerp_signed_angle_deg(ca.angle_deg, cb.angle_deg, t),
            softness: lerp_f32(ca.softness, cb.softness, t),
            tint_rgb: std::array::from_fn(|ch| lerp_f32(ca.tint_rgb[ch], cb.tint_rgb[ch], t)),
        }
        .sanitized(),
    )
}

fn lerp_local_laplacian_opt(
    a: Option<LocalLaplacianConfig>,
    b: Option<LocalLaplacianConfig>,
    t: f32,
) -> Option<LocalLaplacianConfig> {
    let (ca, cb) = match (a, b) {
        (None, None) => return None,
        (Some(sa), Some(sb)) => (sa.sanitized(), sb.sanitized()),
        (Some(sa), None) => {
            let clean = sa.sanitized();
            (
                clean,
                LocalLaplacianConfig {
                    edge_sigma: clean.edge_sigma,
                    ..LocalLaplacianConfig::default()
                },
            )
        }
        (None, Some(sb)) => {
            let clean = sb.sanitized();
            (
                LocalLaplacianConfig {
                    edge_sigma: clean.edge_sigma,
                    ..LocalLaplacianConfig::default()
                },
                clean,
            )
        }
    };
    Some(
        LocalLaplacianConfig {
            detail_fine: lerp_f32(ca.detail_fine, cb.detail_fine, t),
            detail_medium: lerp_f32(ca.detail_medium, cb.detail_medium, t),
            detail_coarse: lerp_f32(ca.detail_coarse, cb.detail_coarse, t),
            edge_sigma: lerp_f32(ca.edge_sigma, cb.edge_sigma, t),
            shadow_lift: lerp_f32(ca.shadow_lift, cb.shadow_lift, t),
            highlight_pull: lerp_f32(ca.highlight_pull, cb.highlight_pull, t),
        }
        .sanitized(),
    )
}

fn lerp_all_film_recipe_fields(out: &mut FilmRecipe, a: &FilmRecipe, b: &FilmRecipe, t: f32) {
    macro_rules! lerp_exhaustive {
        (
            lerp_f32: [ $($lin:ident),* $(,)? ],
            lerp_hue: [ $($hue:ident),* $(,)? ],
            custom: [ $($cust:ident),* $(,)? ],
            discrete: [ $($disc:ident),* $(,)? ],
        ) => {
            // Compile-time exhaustive destructuring: adding any field to `FilmRecipe` forces an
            // explicit classification here so no continuous field can ever be silently dropped.
            let FilmRecipe {
                $($lin: _,)*
                $($hue: _,)*
                $($cust: _,)*
                $($disc: _,)*
            } = a;
            $(out.$lin = lerp_f32(a.$lin, b.$lin, t);)*
            $(out.$hue = lerp_hue_deg(a.$hue, b.$hue, t);)*
        };
    }

    lerp_exhaustive!(
        lerp_f32: [
            temperature, tint, shadow_lift, highlight_rolloff, saturation, contrast, clarity,
            sharpening, denoise_chroma, denoise_luma, face_priority_weight, vignette_amount,
            vignette_midpoint, vignette_feather,
            hdr_intensity, curves_midpoint, light_leak_intensity, halation_amount, grain_amount,
            grain_roughness, grain_color_correlation, chromatic_aberration_amount,
            lens_distortion_amount, exposure_compensation, peaking_sensitivity, curves_toe_r,
            curves_toe_g, curves_toe_b, curves_shoulder_r, curves_shoulder_g, curves_shoulder_b,
            hsl_sat_reds, hsl_sat_oranges, hsl_sat_yellows, hsl_sat_greens, hsl_sat_cyans,
            hsl_sat_blues, hsl_sat_purples, hsl_sat_magentas, hsl_lum_reds, hsl_lum_oranges,
            hsl_lum_yellows, hsl_lum_greens, hsl_lum_cyans, hsl_lum_blues, hsl_lum_purples,
            hsl_lum_magentas, split_shadow_saturation, split_highlight_saturation, split_balance,
            time, black_level, dpc_threshold, gic_threshold, lens_shading_r, lens_shading_g,
            lens_shading_b, local_tonemap_strength, flare_anamorphic_streak, flare_ghost_intensity,
            spectral_dispersion_amount, lens_distortion_k2, toner_intensity, toner_balance,
            hd_gamma, hd_toe, hd_shoulder, solarization_intensity, solarization_threshold,
            bleach_bypass_intensity, infrared_intensity, hsl_hue_red, hsl_hue_orange,
            hsl_hue_yellow, hsl_hue_green, hsl_hue_aqua, hsl_hue_blue, hsl_hue_purple,
            hsl_hue_magenta, capture_sharpening, dir_coupler_strength, horizon_roll_deg,
            keystone_pitch, keystone_yaw, default_exposure_ev, awb_shift_kelvin, awb_shift_tint,
            defringe_amount, moire_suppression, diffusion_amount, dehaze_amount, hdr_headroom,
            stock_intensity, optical_mist_strength, optical_mist_scale, optical_mist_warmth,
            halation_highlight_boost,
        ],
        lerp_hue: [split_shadow_hue, split_highlight_hue],
        custom: [
            color_matrix, color_balance_three_way, film_stock, color_curves, graduated_nd,
            local_laplacian_config, highlight_reconstruct,
        ],
        discrete: [
            smart_awb, smart_exposure, iso, exposure_time_ns, name, author, description,
            peaking_color, overlays, log_mode, tonemap_mode, is_raw, color_space,
            mono_contrast_filter, flare_streak_tint, aperture_blades, desqueeze_ratio,
            framing_mask, framing_mask_mode, darkroom_toner, cross_process_mode,
            solarization_mode, bleach_bypass_mode, infrared_mode, film_format_gauge,
            negative_scan_inversion, lens_correction, color_slices, spot_heals, local_layers,
            optical_mist_profile, spectral_glass_filter, spectral_custom_filter,
            negative_scan_config, dir_coupler_mode, spectral_emulsion_mode,
            spectral_enlarger_config, halation_bounces, halation_energy_conserving,
            gamut_warning_space, channel_isolation_mode, dehaze_mode, local_contrast_mode,
        ],
    );

    out.color_matrix = lerp_color_matrix(&a.color_matrix, &b.color_matrix, t);
    out.color_balance_three_way =
        lerp_color_balance_three_way(a.color_balance_three_way, b.color_balance_three_way, t);
    out.color_curves =
        lerp_color_curves_config(a.color_curves.as_ref(), b.color_curves.as_ref(), t);
    out.graduated_nd = lerp_graduated_nd_opt(a.graduated_nd, b.graduated_nd, t);
    out.local_laplacian_config =
        lerp_local_laplacian_opt(a.local_laplacian_config, b.local_laplacian_config, t);
    let hl_a = a.highlight_reconstruct.sanitized();
    let hl_b = b.highlight_reconstruct.sanitized();
    out.highlight_reconstruct = crate::recipe::HighlightReconstructConfig {
        mode: if t < 0.5 { hl_a.mode } else { hl_b.mode },
        white_level_scale: lerp_f32(hl_a.white_level_scale, hl_b.white_level_scale, t),
        desat_strength: lerp_f32(hl_a.desat_strength, hl_b.desat_strength, t),
        softness: lerp_f32(hl_a.softness, hl_b.softness, t),
    }
    .sanitized();
    if a.film_stock != b.film_stock {
        out.film_stock = None;
    }
}

/// Evaluates sorted [`VideoGradeKeyframe`]s at normalized clip position `time_fraction` (`[0, 1]`).
///
/// Returns `None` when `keyframes` is empty.
#[must_use]
pub fn evaluate_video_grade_timeline(
    keyframes: &[VideoGradeKeyframe],
    time_fraction: f32,
) -> Option<(FilmRecipe, Option<FilmStockId>)> {
    if keyframes.is_empty() {
        return None;
    }
    let t = if time_fraction.is_finite() {
        time_fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut sorted: Vec<&VideoGradeKeyframe> = keyframes.iter().collect();
    sorted.sort_by(|lhs, rhs| {
        lhs.time_fraction
            .clamp(0.0, 1.0)
            .total_cmp(&rhs.time_fraction.clamp(0.0, 1.0))
    });
    let first = sorted[0];
    if sorted.len() == 1 || t <= first.time_fraction.clamp(0.0, 1.0) {
        return Some((
            sanitize_recipe(first.recipe.clone()),
            first.stock_id.or(first.recipe.film_stock),
        ));
    }
    let last = sorted[sorted.len() - 1];
    if t >= last.time_fraction.clamp(0.0, 1.0) {
        return Some((
            sanitize_recipe(last.recipe.clone()),
            last.stock_id.or(last.recipe.film_stock),
        ));
    }
    for pair in sorted.windows(2) {
        let left = pair[0];
        let right = pair[1];
        let t0 = left.time_fraction.clamp(0.0, 1.0);
        let t1 = right.time_fraction.clamp(0.0, 1.0);
        if t <= t1 {
            let span = t1 - t0;
            if span <= MIN_KEYFRAME_SPAN_EPSILON {
                return Some((
                    sanitize_recipe(right.recipe.clone()),
                    right.stock_id.or(right.recipe.film_stock),
                ));
            }
            let local_t = ((t - t0) / span).clamp(0.0, 1.0);
            let eased_t = left.easing.apply(local_t);
            let blended =
                lerp_film_recipe_with_easing(&left.recipe, &right.recipe, local_t, left.easing);
            let stock = if eased_t <= ENDPOINT_SNAP_EPSILON {
                left.stock_id.or(left.recipe.film_stock)
            } else if eased_t >= 1.0 - ENDPOINT_SNAP_EPSILON {
                right.stock_id.or(right.recipe.film_stock)
            } else if left.stock_id == right.stock_id {
                left.stock_id.or(blended.film_stock)
            } else {
                None
            };
            return Some((blended, stock));
        }
    }
    Some((
        sanitize_recipe(last.recipe.clone()),
        last.stock_id.or(last.recipe.film_stock),
    ))
}

/// Parses an optional [`VideoGradeTimelineEnvelope`] from `recipe_json` when keyframes,
/// non-identity reframe fields, or a non-identity `video_track_transform` are present.
#[must_use]
pub fn parse_video_timeline_from_json(recipe_json: &str) -> Option<VideoGradeTimelineEnvelope> {
    let has_keyframes = recipe_json.contains(KEYFRAMES_JSON_SENTINEL);
    let has_static_reframe = recipe_json.contains(CROP_ZOOM_JSON_SENTINEL)
        || recipe_json.contains(PAN_X_JSON_SENTINEL)
        || recipe_json.contains(PAN_Y_JSON_SENTINEL);
    let has_track_transform = recipe_json.contains(TRACK_TRANSFORM_JSON_SENTINEL);
    if !has_keyframes && !has_static_reframe && !has_track_transform {
        return None;
    }
    let Ok(mut env) = serde_json::from_str::<VideoGradeTimelineEnvelope>(recipe_json) else {
        return None;
    };
    if env.video_grade_keyframes.is_empty()
        && env.static_reframe().is_identity()
        && env.video_track_transform.is_identity()
    {
        return None;
    }
    env.video_grade_keyframes.sort_by(|lhs, rhs| {
        lhs.time_fraction
            .clamp(0.0, 1.0)
            .total_cmp(&rhs.time_fraction.clamp(0.0, 1.0))
    });
    Some(env)
}

/// Returns `true` when `recipe_json` carries non-destructive video trim bounds, playback speed
/// scaling, or static reframe parameters that require re-developing the clip.
#[must_use]
pub fn has_video_trim_in_json(recipe_json: &str) -> bool {
    if !recipe_json.contains(TRIM_START_JSON_SENTINEL)
        && !recipe_json.contains(TRIM_END_JSON_SENTINEL)
        && !recipe_json.contains(PLAYBACK_SPEED_JSON_SENTINEL)
        && !recipe_json.contains(CROP_ZOOM_JSON_SENTINEL)
    {
        return false;
    }
    let Ok(env) = serde_json::from_str::<VideoGradeTimelineEnvelope>(recipe_json) else {
        return false;
    };
    let has_trim =
        env.video_trim_start_ms.is_some_and(|start| start > 0) || env.video_trim_end_ms.is_some();
    let has_speed = env.video_playback_speed.is_some_and(|speed| {
        speed.is_finite()
            && (speed.clamp(MIN_VIDEO_PLAYBACK_SPEED, MAX_VIDEO_PLAYBACK_SPEED)
                - DEFAULT_VIDEO_PLAYBACK_SPEED)
                .abs()
                > IDENTITY_SPEED_EPSILON
    });
    let has_crop = !env.static_reframe().is_identity();
    has_trim || has_speed || has_crop
}

fn quantized_ratio_f32(num: u64, denom: u64) -> f32 {
    const QUANT_SCALE_U64: u64 = 65_535;
    const QUANT_SCALE_F32: f32 = 65_535.0;
    let safe_denom = denom.max(1);
    let clamped = num.min(safe_denom);
    let quant_u64 = clamped
        .saturating_mul(QUANT_SCALE_U64)
        .saturating_add(safe_denom / 2)
        / safe_denom;
    let quant_u16 = u16::try_from(quant_u64.min(QUANT_SCALE_U64)).unwrap_or(u16::MAX);
    (f32::from(quant_u16) / QUANT_SCALE_F32).clamp(0.0, 1.0)
}

fn resolve_source_fraction(timeline: &VideoGradeTimelineEnvelope, frame_index: u64) -> f32 {
    let denom = timeline.video_total_frames.saturating_sub(1).max(1);
    let local_frac = quantized_ratio_f32(frame_index, denom);
    if !timeline.video_timeline_is_pretrimmed
        && let Some(source_ms) = timeline.video_source_duration_ms
        && source_ms > 0
        && (timeline.video_trim_start_ms.is_some() || timeline.video_trim_end_ms.is_some())
    {
        let start_ms = timeline.video_trim_start_ms.unwrap_or(0).min(source_ms);
        let end_ms = timeline
            .video_trim_end_ms
            .unwrap_or(source_ms)
            .clamp(start_ms, source_ms);
        let start_f = quantized_ratio_f32(start_ms, source_ms);
        let end_f = quantized_ratio_f32(end_ms, source_ms);
        (start_f + (end_f - start_f) * local_frac).clamp(0.0, 1.0)
    } else {
        local_frac
    }
}

/// Evaluates [`VideoFrameReframe`] (smoothly interpolated crop & pan) at `time_fraction`.
#[must_use]
pub fn evaluate_video_reframe_timeline(
    keyframes: &[VideoGradeKeyframe],
    time_fraction: f32,
) -> Option<VideoFrameReframe> {
    if keyframes.is_empty() {
        return None;
    }
    let t = if time_fraction.is_finite() {
        time_fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut sorted: Vec<&VideoGradeKeyframe> = keyframes.iter().collect();
    sorted.sort_by(|lhs, rhs| {
        lhs.time_fraction
            .clamp(0.0, 1.0)
            .total_cmp(&rhs.time_fraction.clamp(0.0, 1.0))
    });
    let first = sorted[0];
    if sorted.len() == 1 || t <= first.time_fraction.clamp(0.0, 1.0) {
        return Some(first.reframe());
    }
    let last = sorted[sorted.len() - 1];
    if t >= last.time_fraction.clamp(0.0, 1.0) {
        return Some(last.reframe());
    }
    for pair in sorted.windows(2) {
        let left = pair[0];
        let right = pair[1];
        let t0 = left.time_fraction.clamp(0.0, 1.0);
        let t1 = right.time_fraction.clamp(0.0, 1.0);
        if t <= t1 {
            let span = t1 - t0;
            if span <= MIN_KEYFRAME_SPAN_EPSILON {
                return Some(right.reframe());
            }
            let local_t = ((t - t0) / span).clamp(0.0, 1.0);
            return Some(lerp_video_reframe_with_easing(
                left.reframe(),
                right.reframe(),
                local_t,
                left.easing,
            ));
        }
    }
    Some(last.reframe())
}

/// Evaluates `timeline` at `frame_index` given its `video_total_frames` denominator (and remapping
/// into the source clip's normalized timeline when trim bounds are active).
#[must_use]
pub fn evaluate_video_timeline_for_frame(
    timeline: &VideoGradeTimelineEnvelope,
    frame_index: u64,
) -> Option<(FilmRecipe, Option<FilmStockId>)> {
    let source_frac = resolve_source_fraction(timeline, frame_index);
    evaluate_video_grade_timeline(&timeline.video_grade_keyframes, source_frac)
}

/// Evaluates per-frame non-destructive crop & pan reframe for `frame_index`, combining keyframed
/// motion (when keyframes exist) with any static clip reframe fallback.
#[must_use]
pub fn evaluate_video_reframe_for_frame(
    timeline: &VideoGradeTimelineEnvelope,
    frame_index: u64,
) -> VideoFrameReframe {
    let source_frac = resolve_source_fraction(timeline, frame_index);
    if let Some(kf_reframe) =
        evaluate_video_reframe_timeline(&timeline.video_grade_keyframes, source_frac)
        && (!kf_reframe.is_identity() || timeline.video_grade_keyframes.len() >= 2)
    {
        return kf_reframe;
    }
    timeline.static_reframe()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::preset_for_stock;

    #[test]
    fn keyframes_smoothly_fade_bw_to_color_without_mid_transition_lut_pop() {
        let bw = preset_for_stock(FilmStockId::IronAndSilver).recipe;
        let warm = preset_for_stock(FilmStockId::Golden200).recipe;
        let kfs = vec![
            VideoGradeKeyframe {
                time_fraction: 1.0,
                stock_id: Some(FilmStockId::Golden200),
                recipe: warm.clone(),
                crop_zoom: 1.0,
                pan_x: 0.0,
                pan_y: 0.0,
                easing: KeyframeEasing::Smoothstep,
            },
            VideoGradeKeyframe {
                time_fraction: 0.0,
                stock_id: Some(FilmStockId::IronAndSilver),
                recipe: bw.clone(),
                crop_zoom: 1.0,
                pan_x: 0.0,
                pan_y: 0.0,
                easing: KeyframeEasing::Smoothstep,
            },
        ];
        let (start, start_stock) =
            evaluate_video_grade_timeline(&kfs, 0.0).expect("start keyframe");
        let (mid, mid_stock) = evaluate_video_grade_timeline(&kfs, 0.5).expect("mid keyframe");
        let (end, end_stock) = evaluate_video_grade_timeline(&kfs, 1.0).expect("end keyframe");

        assert_eq!(start_stock, Some(FilmStockId::IronAndSilver));
        assert!(start.saturation < 0.01);
        assert_eq!(mid_stock, None);
        assert!(
            (mid.saturation - f32::midpoint(bw.saturation, warm.saturation)).abs() < 0.02,
            "midpoint saturation should be halfway between B&W and Golden 200: {}",
            mid.saturation
        );
        assert_eq!(end_stock, Some(FilmStockId::Golden200));
        assert!((end.saturation - warm.saturation).abs() < 0.01);
    }

    #[test]
    fn json_envelope_roundtrips_alongside_flat_recipe() {
        let bw = preset_for_stock(FilmStockId::IronAndSilver).recipe;
        let warm = preset_for_stock(FilmStockId::Golden200).recipe;
        let envelope = VideoGradeTimelineEnvelope {
            video_total_frames: 101,
            video_grade_keyframes: vec![
                VideoGradeKeyframe {
                    time_fraction: 0.0,
                    stock_id: Some(FilmStockId::IronAndSilver),
                    recipe: bw.clone(),
                    crop_zoom: 1.0,
                    pan_x: -0.5,
                    pan_y: 0.0,
                    easing: KeyframeEasing::Smoothstep,
                },
                VideoGradeKeyframe {
                    time_fraction: 1.0,
                    stock_id: Some(FilmStockId::Golden200),
                    recipe: warm.clone(),
                    crop_zoom: 1.5,
                    pan_x: 0.5,
                    pan_y: 0.2,
                    easing: KeyframeEasing::Smoothstep,
                },
            ],
            ..VideoGradeTimelineEnvelope::default()
        };
        let payload = serde_json::to_string(&envelope).expect("serialize timeline");
        let env = parse_video_timeline_from_json(&payload).expect("parsed timeline");
        assert_eq!(env.video_total_frames, 101);
        assert!(!has_video_trim_in_json(&payload));
        let rf_start = evaluate_video_reframe_for_frame(&env, 0);
        let rf_mid = evaluate_video_reframe_for_frame(&env, 50);
        let rf_end = evaluate_video_reframe_for_frame(&env, 100);
        assert!(rf_start.is_identity());
        assert!((rf_mid.crop_zoom - 1.25).abs() < 0.01);
        assert!(rf_mid.pan_x.abs() < 0.01);
        assert!((rf_end.crop_zoom - 1.5).abs() < 0.01);
        assert!((rf_end.pan_x - 0.5).abs() < 0.01);

        let speed_payload = r#"{"video_playback_speed":0.5}"#;
        assert!(has_video_trim_in_json(speed_payload));
        assert!(!has_video_trim_in_json(r#"{"video_playback_speed":1.0}"#));

        let trimmed_envelope = VideoGradeTimelineEnvelope {
            video_total_frames: 51,
            video_trim_start_ms: Some(1_500),
            video_trim_end_ms: Some(3_000),
            video_source_duration_ms: Some(3_000),
            video_grade_keyframes: vec![
                VideoGradeKeyframe {
                    time_fraction: 0.0,
                    stock_id: Some(FilmStockId::IronAndSilver),
                    recipe: bw.clone(),
                    crop_zoom: 1.0,
                    pan_x: 0.0,
                    pan_y: 0.0,
                    easing: KeyframeEasing::Smoothstep,
                },
                VideoGradeKeyframe {
                    time_fraction: 1.0,
                    stock_id: Some(FilmStockId::Golden200),
                    recipe: warm.clone(),
                    crop_zoom: 1.0,
                    pan_x: 0.0,
                    pan_y: 0.0,
                    easing: KeyframeEasing::Smoothstep,
                },
            ],
            ..VideoGradeTimelineEnvelope::default()
        };
        let trimmed_payload = serde_json::to_string(&trimmed_envelope).expect("serialize trimmed");
        assert!(has_video_trim_in_json(&trimmed_payload));
        let parsed_trimmed =
            parse_video_timeline_from_json(&trimmed_payload).expect("parsed trimmed");
        let (first_trimmed, _) =
            evaluate_video_timeline_for_frame(&parsed_trimmed, 0).expect("trimmed frame 0");
        assert!(
            (first_trimmed.saturation - f32::midpoint(bw.saturation, warm.saturation)).abs() < 0.03,
            "trim starting at 50% of clip should start at midpoint crossfade saturation: {}",
            first_trimmed.saturation
        );
        assert_eq!(env.video_grade_keyframes.len(), 2);
        let (r0, _) = evaluate_video_timeline_for_frame(&env, 0).expect("frame 0");
        let (r50, _) = evaluate_video_timeline_for_frame(&env, 50).expect("frame 50");
        let (r100, _) = evaluate_video_timeline_for_frame(&env, 100).expect("frame 100");
        assert!(r0.saturation < r50.saturation && r50.saturation < r100.saturation);
    }
}
