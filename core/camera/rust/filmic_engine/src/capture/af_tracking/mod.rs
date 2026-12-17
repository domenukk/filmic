//! Autofocus face and object subject tracking (`S5`, `AF-09`).
//!
//! Provides a pure-Rust Single Source of Truth for:
//! - Hardware Camera2 `STATISTICS_FACES` primary subject selection with hysteresis and EMA smoothing,
//! - Fast RGB portrait/skin-tone + eye-contrast face detection when hardware face metadata is absent,
//! - Latched-template Normalized Cross-Correlation (`NCC`) object tracking (`AfSubjectTracker`) with
//!   Schmitt-trigger lock/release hysteresis, `LOST_GRACE_FRAMES`, spatial/size deadband, and
//!   tight scale/aspect clamping (`AF-09`),
//! - Physical subject focus distance estimation in metres for continuous autofocus (`AF-C`).

mod saliency;
pub mod tracker;

use std::sync::{
    Mutex, PoisonError,
    atomic::{AtomicU64, Ordering},
};

pub use saliency::{cpu_evaluate_af_saliency_grid, evaluate_af_saliency_grid};
use serde::{Deserialize, Serialize};
pub use tracker::{
    ACQUIRE_NCC_THRESHOLD, AF_SIZE_DEADBAND_NORM, AF_SPATIAL_DEADBAND_NORM, AfSubjectTracker,
    CONFIRMED_ZOOM_SCALE_MAX_RATIO, CONFIRMED_ZOOM_SCALE_MIN_RATIO, HIGH_CONFIDENCE_ADAPT_NCC,
    HIGH_CONFIDENCE_INITIAL_NCC, HIGH_CONFIDENCE_ZOOM_NCC, INITIAL_TEMPLATE_ANCHOR_WEIGHT,
    LOST_GRACE_FRAMES, MAX_ASPECT_DRIFT_RATIO, MAX_TEMPLATE_EMA_ALPHA, RELEASE_NCC_THRESHOLD,
    TEMPLATE_PATCH_GRID_DIM, TIGHT_SCALE_MAX_RATIO, TIGHT_SCALE_MIN_RATIO, lock_global_af_subject,
    reset_global_af_subject, update_global_af_subject,
};

use crate::gpu_frame_transform::AfSaliencyGridOutput;

/// Default exponential moving average (`EMA`) weight applied to new face bounding boxes.
pub const FACE_TRACKING_EMA_ALPHA: f32 = 0.45;
/// Default exponential moving average (`EMA`) weight applied to new object bounding boxes.
pub const OBJECT_TRACKING_EMA_ALPHA: f32 = 0.40;
/// Minimum normalized width or height of a tracked subject bounding box.
pub const MIN_TRACKED_BOX_NORM: f32 = 0.08;
/// Maximum normalized width or height of a tracked subject bounding box.
pub const MAX_TRACKED_BOX_NORM: f32 = 0.75;
/// Default normalized width of a tracked face box when initializing without prior extent.
pub const DEFAULT_FACE_BOX_WIDTH_NORM: f32 = 0.24;
/// Default normalized height of a tracked face box when initializing without prior extent.
pub const DEFAULT_FACE_BOX_HEIGHT_NORM: f32 = 0.30;
/// Default normalized width/height of a tracked object box.
pub const DEFAULT_OBJECT_BOX_NORM: f32 = 0.22;
/// Reference normalized face height corresponding to a subject at `1.0 m` distance.
pub const REFERENCE_FACE_HEIGHT_AT_1M_NORM: f32 = 0.34;
/// Minimum estimated subject focus distance in metres.
pub const MIN_TRACKED_FOCUS_DISTANCE_M: f32 = 0.25;
/// Maximum estimated subject focus distance in metres.
pub const MAX_TRACKED_FOCUS_DISTANCE_M: f32 = 12.0;
/// Default subject focus distance in metres when no subject is locked.
pub const DEFAULT_NEUTRAL_FOCUS_DISTANCE_M: f32 = 1.2;
/// Minimum confidence required to lock onto a hardware face rectangle.
pub const MIN_HARDWARE_FACE_CONFIDENCE: f32 = 0.15;
/// Minimum confidence required to lock onto an RGB-detected portrait face.
pub const MIN_RGB_FACE_CONFIDENCE: f32 = 0.32;
/// Minimum confidence required to lock onto an RGB-tracked object patch.
pub const MIN_OBJECT_TRACK_CONFIDENCE: f32 = 0.25;

pub(super) const MIN_FRAME_DIMENSION: u32 = 4;
pub(super) const FACE_GRID_COLS: usize = 16;
pub(super) const FACE_GRID_ROWS: usize = 12;
pub(super) const OBJECT_SEARCH_STEPS: usize = 13;
pub(super) const OBJECT_SEARCH_RADIUS_NORM: f32 = 0.10;
pub(super) const OBJECT_COLOR_DIST_GAIN: f32 = 1.55;
pub(super) const OBJECT_COLOR_SIM_MIN: f32 = 0.03;
pub(super) const OBJECT_RADIAL_FALLOFF_GAIN: f32 = 0.72;
pub(super) const OBJECT_RADIAL_FALLOFF_MIN: f32 = 0.06;
pub(super) const OBJECT_INNER_CORE_RADIUS_NORM: f32 = 0.40;
pub(super) const FOREGROUND_OBJECT_CORE_EDGE_MIN: f32 = 0.08;
const ANCHOR_FACE_MAX_CENTER_DIST_NORM: f32 = 0.12;
const ANCHOR_FACE_RADIUS_FRACTION: f32 = 0.35;
pub(super) const MIN_OBJECT_BOX_SCALE_RATIO: f32 = 0.65;
pub(super) const OBJECT_CONFIDENCE_WEIGHT_GAIN: f32 = 1.85;
pub(super) const MAX_OBJECT_TRACK_CONFIDENCE: f32 = 0.95;
const CENTRAL_OBJECT_MIN_NORM: f32 = 0.28;
const CENTRAL_OBJECT_MAX_NORM: f32 = 0.72;
const MIDGROUND_SUBJECT_MIN_NORM: f32 = 0.16;
const MIDGROUND_SUBJECT_MAX_NORM: f32 = 0.84;
const MIDGROUND_OBJECT_FOCUS_DISTANCE_M: f32 = 2.4;
const BACKGROUND_OBJECT_FOCUS_DISTANCE_M: f32 = 4.2;
const PORTRAIT_PRIOR_X_NORM: f32 = 0.50;
const PORTRAIT_PRIOR_Y_NORM: f32 = 0.44;
const PORTRAIT_PRIOR_CLAMP_MIN_NORM: f32 = 0.10;
const PORTRAIT_PRIOR_CLAMP_MAX_NORM: f32 = 0.90;
const PORTRAIT_PRIOR_PEAK_WEIGHT: f32 = 1.15;
const PORTRAIT_PRIOR_FALLOFF: f32 = 0.85;
const PORTRAIT_PRIOR_MIN_WEIGHT: f32 = 0.25;
const FACE_CELL_SCORE_THRESHOLD: f32 = 0.26;
const MIN_CENTROID_CORE_ACTIVE_CELLS: usize = 5;
const PORTRAIT_CENTROID_MIN_NORM: f32 = 0.08;
const PORTRAIT_CENTROID_MAX_NORM: f32 = 0.92;
const PORTRAIT_HEAD_HALF_WIDTH_NORM: f32 = 0.22;
const PORTRAIT_CROWN_HEADROOM_NORM: f32 = 0.30;
const PORTRAIT_CHIN_MARGIN_NORM: f32 = 0.055;
const PORTRAIT_EYE_BAND_UPPER_WEIGHT: f32 = 1.45;
const PORTRAIT_EYE_BAND_LOWER_WEIGHT: f32 = 0.55;
const PORTRAIT_EDGE_SCORE_WEIGHT: f32 = 0.75;
const FACE_MIN_BOX_SCALE: f32 = 0.75;
const FACE_VERTICAL_ASPECT_SCALE: f32 = 1.18;
const FACE_CONFIDENCE_SCALE: f32 = 1.35;
const MAX_RGB_FACE_CONFIDENCE: f32 = 0.96;
pub(super) const SPREAD_SCALE_FACTOR: f32 = 2.6;
const HYSTERESIS_CONTINUITY_WEIGHT: f32 = 0.35;
const AREA_SCORE_WEIGHT: f32 = 0.30;
const CENTER_PROXIMITY_WEIGHT: f32 = 0.20;
const CONFIDENCE_SCORE_WEIGHT: f32 = 0.15;
const MAX_NORM_DIAGONAL: f32 = std::f32::consts::SQRT_2;
pub(super) const WEIGHT_EPSILON: f32 = 1e-5;

const CENTER_GRID_COL_START: usize = 5;
const CENTER_GRID_COL_END: usize = 11;
const CENTER_GRID_ROW_START: usize = 3;
const CENTER_GRID_ROW_END: usize = 9;
const DEFAULT_CENTER_CONFIDENCE: f32 = 0.50;
const CENTER_EDGE_CONFIDENCE_SCALE: f32 = 0.45;

/// Configurable autofocus subject tracking mode (`S5`).
#[flutter_rust_bridge::frb(dart_code = "
  String get wire => switch (this) {
        AfTrackingMode.off => 'off',
        AfTrackingMode.facePriority => 'facePriority',
        AfTrackingMode.objectTracking => 'objectTracking',
        AfTrackingMode.faceAndObject => 'faceAndObject',
      };

  String get code => switch (this) {
        AfTrackingMode.off => 'OFF',
        AfTrackingMode.facePriority => 'FACE',
        AfTrackingMode.objectTracking => 'OBJ',
        AfTrackingMode.faceAndObject => 'FACE+OBJ',
      };

  String get shortLabel => switch (this) {
        AfTrackingMode.off => 'AF Track Off',
        AfTrackingMode.facePriority => 'AF Face',
        AfTrackingMode.objectTracking => 'AF Object',
        AfTrackingMode.faceAndObject => 'AF Face+Obj',
      };

  String get label => switch (this) {
        AfTrackingMode.off => 'Off (Single / Center AF)',
        AfTrackingMode.facePriority => 'Face Priority AF',
        AfTrackingMode.objectTracking => 'Object Tracking AF',
        AfTrackingMode.faceAndObject => 'Face + Object AF',
      };

  String get description => switch (this) {
        AfTrackingMode.off =>
          'Standard continuous or single-point autofocus without subject tracking.',
        AfTrackingMode.facePriority =>
          'Automatically detects and tracks human faces across the frame.',
        AfTrackingMode.objectTracking =>
          'Locks onto a tapped subject or salient foreground object and follows it.',
        AfTrackingMode.faceAndObject =>
          'Prioritizes faces when present and tracks objects when no face is in frame.',
      };

  bool get isEnabled => this != AfTrackingMode.off;

  bool get includesFaces =>
      this == AfTrackingMode.facePriority ||
      this == AfTrackingMode.faceAndObject;

  bool get includesObjects =>
      this == AfTrackingMode.objectTracking ||
      this == AfTrackingMode.faceAndObject;

  String get hudBadge => shortLabel;

  AfTrackingMode get nextMode => switch (this) {
        AfTrackingMode.off => AfTrackingMode.facePriority,
        AfTrackingMode.facePriority => AfTrackingMode.objectTracking,
        AfTrackingMode.objectTracking => AfTrackingMode.faceAndObject,
        AfTrackingMode.faceAndObject => AfTrackingMode.off,
      };
")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AfTrackingMode {
    /// Subject tracking disabled; standard single-point or center AF.
    #[default]
    Off,
    /// Automatically detects and tracks human faces (`STATISTICS_FACES` + RGB portrait detector).
    FacePriority,
    /// Tracks a tapped target or salient foreground object across frames.
    ObjectTracking,
    /// Prioritizes detected faces and seamlessly falls back to object tracking when no face is visible.
    FaceAndObject,
}

impl AfTrackingMode {
    /// Whether this mode actively tracks subjects.
    #[must_use]
    pub const fn is_enabled(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// Whether this mode detects and prioritizes faces.
    #[must_use]
    pub const fn includes_faces(self) -> bool {
        matches!(self, Self::FacePriority | Self::FaceAndObject)
    }

    /// Whether this mode tracks general objects.
    #[must_use]
    pub const fn includes_objects(self) -> bool {
        matches!(self, Self::ObjectTracking | Self::FaceAndObject)
    }
}

/// Classification of the currently tracked autofocus subject (`S5`).
#[flutter_rust_bridge::frb(dart_code = "
  String get code => switch (this) {
        TrackedSubjectKind.none => 'NONE',
        TrackedSubjectKind.face => 'FACE',
        TrackedSubjectKind.object => 'OBJ',
      };

  String get badgeLabel => switch (this) {
        TrackedSubjectKind.none => 'AF',
        TrackedSubjectKind.face => 'FACE AF',
        TrackedSubjectKind.object => 'TRACK AF',
      };
")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TrackedSubjectKind {
    /// No subject currently tracked.
    #[default]
    None,
    /// Human face detected via hardware `STATISTICS_FACES` or RGB portrait saliency.
    Face,
    /// Salient foreground or user-tapped object tracked across frames.
    Object,
}

/// Normalized face bounding box reported by the native camera HAL (`STATISTICS_FACES`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HardwareFaceRect {
    /// Normalized horizontal center in `[0.0, 1.0]`.
    pub center_x_norm: f32,
    /// Normalized vertical center in `[0.0, 1.0]`.
    pub center_y_norm: f32,
    /// Normalized bounding box width in `(0.0, 1.0]`.
    pub width_norm: f32,
    /// Normalized bounding box height in `(0.0, 1.0]`.
    pub height_norm: f32,
    /// Normalized detection confidence in `[0.0, 1.0]`.
    pub confidence: f32,
}

/// Per-frame input state for [`evaluate_af_subject_tracking`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AfTrackingRequest {
    /// Active autofocus tracking mode.
    pub mode: AfTrackingMode,
    /// Width of the 8-bit RGB preview buffer in pixels.
    pub width: u32,
    /// Height of the 8-bit RGB preview buffer in pixels.
    pub height: u32,
    /// Hardware face rectangles reported by Camera2 / `AVFoundation` for this frame, if any.
    pub hardware_faces: Vec<HardwareFaceRect>,
    /// Whether the user has tapped a target point to anchor object tracking.
    pub has_anchor_point: bool,
    /// Normalized horizontal tap anchor in `[0.0, 1.0]`.
    pub anchor_x_norm: f32,
    /// Normalized vertical tap anchor in `[0.0, 1.0]`.
    pub anchor_y_norm: f32,
    /// Whether a valid tracked bounding box existed on the previous frame.
    pub has_previous_track: bool,
    /// Previous frame's tracked horizontal center in `[0.0, 1.0]`.
    pub prev_center_x_norm: f32,
    /// Previous frame's tracked vertical center in `[0.0, 1.0]`.
    pub prev_center_y_norm: f32,
    /// Previous frame's tracked width in `[0.0, 1.0]`.
    pub prev_width_norm: f32,
    /// Previous frame's tracked height in `[0.0, 1.0]`.
    pub prev_height_norm: f32,
}

/// Output of [`evaluate_af_subject_tracking`] for driving the viewfinder HUD and sensor AF region.
#[flutter_rust_bridge::frb(dart_code = "
  const AfTrackingUpdate.inactive([this.mode = AfTrackingMode.off])
      : subjectKind = TrackedSubjectKind.none,
        trackingLocked = false,
        centerXNorm = 0.5,
        centerYNorm = 0.5,
        widthNorm = 0.22,
        heightNorm = 0.22,
        confidence = 0.0,
        estimatedDistanceM = 1.2;

  TrackedSubjectKind get kind => subjectKind;

  double get estimatedFocusDistanceM => estimatedDistanceM;

  double get leftNorm => (centerXNorm - widthNorm * 0.5).clamp(0.0, 1.0);

  double get rightNorm => (centerXNorm + widthNorm * 0.5).clamp(0.0, 1.0);

  double get topNorm => (centerYNorm - heightNorm * 0.5).clamp(0.0, 1.0);

  double get bottomNorm => (centerYNorm + heightNorm * 0.5).clamp(0.0, 1.0);
")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AfTrackingUpdate {
    /// Active tracking mode echoed from the request.
    pub mode: AfTrackingMode,
    /// Kind of subject locked on this frame (`None`, `Face`, or `Object`).
    pub subject_kind: TrackedSubjectKind,
    /// Whether a subject is actively locked and tracked.
    pub tracking_locked: bool,
    /// Smoothed normalized horizontal center in `[0.0, 1.0]`.
    pub center_x_norm: f32,
    /// Smoothed normalized vertical center in `[0.0, 1.0]`.
    pub center_y_norm: f32,
    /// Smoothed normalized bounding-box width in `[0.08, 0.75]`.
    pub width_norm: f32,
    /// Smoothed normalized bounding-box height in `[0.08, 0.75]`.
    pub height_norm: f32,
    /// Detection/tracking confidence in `[0.0, 1.0]`.
    pub confidence: f32,
    /// Estimated physical focus distance to the tracked subject in metres.
    pub estimated_distance_m: f32,
}

impl AfTrackingUpdate {
    /// Returns an unlocked / inactive tracking state for `mode`.
    #[must_use]
    pub const fn inactive(mode: AfTrackingMode) -> Self {
        Self {
            mode,
            subject_kind: TrackedSubjectKind::None,
            tracking_locked: false,
            center_x_norm: 0.5,
            center_y_norm: 0.5,
            width_norm: DEFAULT_OBJECT_BOX_NORM,
            height_norm: DEFAULT_OBJECT_BOX_NORM,
            confidence: 0.0,
            estimated_distance_m: DEFAULT_NEUTRAL_FOCUS_DISTANCE_M,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct RawBox {
    pub(super) cx: f32,
    pub(super) cy: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) confidence: f32,
    pub(super) core_edge: f32,
}

const STREAM_TRACKER_SET_COUNT: usize = 4;
const STREAM_TRACKER_WAYS_PER_SET: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StreamSessionKey {
    width: u32,
    height: u32,
    mode: AfTrackingMode,
    anchor_x_bits: u32,
    anchor_y_bits: u32,
}

impl StreamSessionKey {
    fn from_request(request: &AfTrackingRequest) -> Self {
        Self {
            width: request.width,
            height: request.height,
            mode: request.mode,
            anchor_x_bits: if request.has_anchor_point {
                request.anchor_x_norm.to_bits()
            } else {
                0
            },
            anchor_y_bits: if request.has_anchor_point {
                request.anchor_y_norm.to_bits()
            } else {
                0
            },
        }
    }

    const fn set_index(self) -> usize {
        const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
        const FNV_PRIME: u64 = 0x0100_0000_01b3;
        let mode_code = self.mode as u64;
        let mut h = FNV_OFFSET;
        h = (h ^ (self.width as u64)).wrapping_mul(FNV_PRIME);
        h = (h ^ (self.height as u64)).wrapping_mul(FNV_PRIME);
        h = (h ^ mode_code).wrapping_mul(FNV_PRIME);
        h = (h ^ (self.anchor_x_bits as u64)).wrapping_mul(FNV_PRIME);
        h = (h ^ (self.anchor_y_bits as u64)).wrapping_mul(FNV_PRIME);
        match (h ^ (h >> 32)) & 3 {
            0 => 0,
            1 => 1,
            2 => 2,
            _ => 3,
        }
    }
}

struct StreamTrackerWay {
    key: Option<StreamSessionKey>,
    last_used_tick: u64,
    tracker: AfSubjectTracker,
}

impl StreamTrackerWay {
    const fn empty() -> Self {
        Self {
            key: None,
            last_used_tick: 0,
            tracker: AfSubjectTracker::new(),
        }
    }
}

type StreamTrackerSet = [StreamTrackerWay; STREAM_TRACKER_WAYS_PER_SET];

pub(crate) struct StreamTrackerCache {
    sets: [Mutex<StreamTrackerSet>; STREAM_TRACKER_SET_COUNT],
    tick: AtomicU64,
}

macro_rules! const_stream_tracker_cache {
    () => {
        StreamTrackerCache {
            sets: [const {
                Mutex::new([const { StreamTrackerWay::empty() }; STREAM_TRACKER_WAYS_PER_SET])
            }; STREAM_TRACKER_SET_COUNT],
            tick: AtomicU64::new(1),
        }
    };
}

static GLOBAL_STREAM_TRACKER_CACHE: StreamTrackerCache = const_stream_tracker_cache!();

fn face_matches_anchor(face: &RawBox, (anchor_horiz, anchor_vert): (f32, f32)) -> bool {
    let radius_horiz = (face.w * ANCHOR_FACE_RADIUS_FRACTION).min(ANCHOR_FACE_MAX_CENTER_DIST_NORM);
    let radius_vert = (face.h * ANCHOR_FACE_RADIUS_FRACTION).min(ANCHOR_FACE_MAX_CENTER_DIST_NORM);
    (anchor_horiz - face.cx).abs() <= radius_horiz && (anchor_vert - face.cy).abs() <= radius_vert
}

/// Evaluates face and/or object tracking (and smart default face-or-center autofocus when no
/// specific focus point is selected) for the current preview frame (`S5`, `AF-09`).
#[must_use]
pub fn evaluate_af_subject_tracking(
    rgb_bytes: &[u8],
    request: &AfTrackingRequest,
) -> AfTrackingUpdate {
    evaluate_af_subject_tracking_in_cache(&GLOBAL_STREAM_TRACKER_CACHE, rgb_bytes, request)
}

#[must_use]
pub(crate) fn evaluate_af_subject_tracking_in_cache(
    cache: &StreamTrackerCache,
    rgb_bytes: &[u8],
    request: &AfTrackingRequest,
) -> AfTrackingUpdate {
    let valid_rgb = saliency::has_valid_rgb_frame(rgb_bytes, request.width, request.height);
    let saliency_grid = valid_rgb.then(|| evaluate_af_saliency_grid(rgb_bytes, request));

    if !request.mode.is_enabled() {
        return evaluate_smart_default_focus(request, saliency_grid.as_ref());
    }

    if request.mode.includes_faces() {
        let anchor_norm = (request.anchor_x_norm, request.anchor_y_norm);
        if let Some(hw_face) = select_primary_hardware_face(request)
            && (!request.has_anchor_point || face_matches_anchor(&hw_face, anchor_norm))
        {
            return build_smoothed_update(
                request,
                TrackedSubjectKind::Face,
                hw_face,
                FACE_TRACKING_EMA_ALPHA,
            );
        }
        if let Some(grid) = saliency_grid.as_ref()
            && let Some(rgb_face) = detect_rgb_portrait_face_from_grid(grid, request)
            && (!request.has_anchor_point || face_matches_anchor(&rgb_face, anchor_norm))
        {
            return build_smoothed_update(
                request,
                TrackedSubjectKind::Face,
                rgb_face,
                FACE_TRACKING_EMA_ALPHA,
            );
        }
    }

    if request.mode.includes_objects() || request.has_anchor_point {
        if valid_rgb
            && let Some(out) =
                evaluate_latched_object_stream(cache, rgb_bytes, request, saliency_grid.as_ref())
        {
            return out;
        }
        if let Some(obj_box) =
            saliency::track_rgb_object_patch_with_grid(rgb_bytes, request, saliency_grid.as_ref())
        {
            return build_smoothed_update(
                request,
                TrackedSubjectKind::Object,
                obj_box,
                OBJECT_TRACKING_EMA_ALPHA,
            );
        }
    }

    build_center_default_update(request.mode, saliency_grid.as_ref())
}

fn evaluate_latched_object_with_tracker(
    rgb_bytes: &[u8],
    request: &AfTrackingRequest,
    saliency_grid: Option<&AfSaliencyGridOutput>,
    tracker: &mut AfSubjectTracker,
    reuse_existing_lock: bool,
) -> Option<AfTrackingUpdate> {
    if !reuse_existing_lock {
        let seed = saliency::track_rgb_object_patch_with_grid(rgb_bytes, request, saliency_grid)?;
        let locked = tracker.lock_subject(
            rgb_bytes,
            request.width,
            request.height,
            request.mode,
            (seed.cx, seed.cy),
            (seed.w, seed.h),
        );
        if locked.tracking_locked {
            let mut out = locked;
            out.confidence = seed.confidence.clamp(0.0, 1.0);
            out.estimated_distance_m =
                estimate_object_distance_m(out.center_x_norm, out.center_y_norm, seed.core_edge);
            return Some(out);
        }
        tracker.reset();
        return None;
    }
    Some(tracker.update_frame(rgb_bytes, request.width, request.height))
}

fn select_way_index_for_key(ways: &StreamTrackerSet, key: StreamSessionKey) -> (usize, bool) {
    if let Some(hit_idx) = ways.iter().position(|way| way.key == Some(key)) {
        return (hit_idx, true);
    }
    if let Some(empty_idx) = ways.iter().position(|way| way.key.is_none()) {
        return (empty_idx, false);
    }
    let lru_idx = ways
        .iter()
        .enumerate()
        .min_by_key(|(_, way)| way.last_used_tick)
        .map_or(0, |(idx, _)| idx);
    (lru_idx, false)
}

fn evaluate_latched_object_stream(
    cache: &StreamTrackerCache,
    rgb_bytes: &[u8],
    request: &AfTrackingRequest,
    saliency_grid: Option<&AfSaliencyGridOutput>,
) -> Option<AfTrackingUpdate> {
    let key = StreamSessionKey::from_request(request);
    let set_mutex = &cache.sets[key.set_index()];
    let (mut tracker, had_matching_way) = {
        let mut ways = set_mutex.lock().unwrap_or_else(PoisonError::into_inner);
        let (way_idx, hit) = select_way_index_for_key(&ways, key);
        let taken = if hit {
            ways[way_idx].last_used_tick = cache.tick.fetch_add(1, Ordering::Relaxed);
            std::mem::take(&mut ways[way_idx].tracker)
        } else {
            AfSubjectTracker::new()
        };
        (taken, hit)
    };

    let reuse_existing = request.has_previous_track && had_matching_way && tracker.is_locked();
    let result = evaluate_latched_object_with_tracker(
        rgb_bytes,
        request,
        saliency_grid,
        &mut tracker,
        reuse_existing,
    );

    let mut ways = set_mutex.lock().unwrap_or_else(PoisonError::into_inner);
    let (way_idx, hit) = select_way_index_for_key(&ways, key);
    if result.is_some() {
        ways[way_idx].key = Some(key);
        ways[way_idx].last_used_tick = cache.tick.fetch_add(1, Ordering::Relaxed);
        ways[way_idx].tracker = tracker;
    } else if hit {
        ways[way_idx] = StreamTrackerWay::empty();
    }
    result
}

fn evaluate_smart_default_focus(
    request: &AfTrackingRequest,
    saliency_grid: Option<&AfSaliencyGridOutput>,
) -> AfTrackingUpdate {
    if request.has_anchor_point {
        let mut anchored = AfTrackingUpdate::inactive(request.mode);
        anchored.center_x_norm = request.anchor_x_norm.clamp(0.0, 1.0);
        anchored.center_y_norm = request.anchor_y_norm.clamp(0.0, 1.0);
        return anchored;
    }

    if let Some(hw_face) = select_primary_hardware_face(request) {
        let mut smoothed = build_smoothed_update(
            request,
            TrackedSubjectKind::Face,
            hw_face,
            FACE_TRACKING_EMA_ALPHA,
        );
        smoothed.mode = request.mode;
        smoothed.subject_kind = TrackedSubjectKind::None;
        smoothed.tracking_locked = false;
        return smoothed;
    }

    if let Some(grid) = saliency_grid
        && let Some(rgb_face) = detect_rgb_portrait_face_from_grid(grid, request)
    {
        let mut smoothed = build_smoothed_update(
            request,
            TrackedSubjectKind::Face,
            rgb_face,
            FACE_TRACKING_EMA_ALPHA,
        );
        smoothed.mode = request.mode;
        smoothed.subject_kind = TrackedSubjectKind::None;
        smoothed.tracking_locked = false;
        return smoothed;
    }

    build_center_default_update(request.mode, saliency_grid)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "bounded 6x6 center grid cell count fits losslessly in f32"
)]
fn build_center_default_update(
    mode: AfTrackingMode,
    saliency_grid: Option<&AfSaliencyGridOutput>,
) -> AfTrackingUpdate {
    let mut update = AfTrackingUpdate::inactive(mode);
    let Some(grid) = saliency_grid else {
        return update;
    };
    let mut edge_sum = 0.0_f32;
    let mut count = 0_usize;
    for gy in CENTER_GRID_ROW_START..CENTER_GRID_ROW_END {
        for gx in CENTER_GRID_COL_START..CENTER_GRID_COL_END {
            edge_sum += grid.face_cells[gy * FACE_GRID_COLS + gx][1];
            count += 1;
        }
    }
    if count > 0 {
        let mean_edge = (edge_sum / count as f32).clamp(0.0, 1.0);
        update.confidence =
            (DEFAULT_CENTER_CONFIDENCE + mean_edge * CENTER_EDGE_CONFIDENCE_SCALE).clamp(0.0, 0.95);
        update.estimated_distance_m = DEFAULT_NEUTRAL_FOCUS_DISTANCE_M;
    }
    update
}

fn select_primary_hardware_face(request: &AfTrackingRequest) -> Option<RawBox> {
    let mut best: Option<(f32, RawBox)> = None;
    for face in &request.hardware_faces {
        let conf = face.confidence.clamp(0.0, 1.0);
        if conf < MIN_HARDWARE_FACE_CONFIDENCE {
            continue;
        }
        let cx = face.center_x_norm.clamp(0.0, 1.0);
        let cy = face.center_y_norm.clamp(0.0, 1.0);
        let w = face
            .width_norm
            .clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);
        let h = face
            .height_norm
            .clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);

        let area_score = (w * h).sqrt().clamp(0.0, 1.0);
        let center_dist = ((cx - 0.5).hypot(cy - 0.5) / MAX_NORM_DIAGONAL).clamp(0.0, 1.0);
        let center_score = 1.0 - center_dist;
        let continuity_score = if request.has_previous_track {
            let prev_dist = ((cx - request.prev_center_x_norm)
                .hypot(cy - request.prev_center_y_norm)
                / MAX_NORM_DIAGONAL)
                .clamp(0.0, 1.0);
            1.0 - prev_dist
        } else {
            center_score
        };

        let total_score = AREA_SCORE_WEIGHT * area_score
            + CENTER_PROXIMITY_WEIGHT * center_score
            + HYSTERESIS_CONTINUITY_WEIGHT * continuity_score
            + CONFIDENCE_SCORE_WEIGHT * conf;

        let candidate = RawBox {
            cx,
            cy,
            w,
            h,
            confidence: conf.max(0.75),
            core_edge: 0.0,
        };
        if best.is_none_or(|(best_score, _)| total_score > best_score) {
            best = Some((total_score, candidate));
        }
    }
    best.map(|(_, b)| b)
}

pub(super) fn weighted_spatial_std_devs(
    samples: &[(f32, f32, f32)],
    (cx, cy): (f32, f32),
    weight_sum: f32,
    min_weight: f32,
) -> (f32, f32) {
    let mut var_x = 0.0_f32;
    let mut var_y = 0.0_f32;
    for &(nx, ny, weight) in samples {
        if weight >= min_weight {
            var_x += weight * (nx - cx) * (nx - cx);
            var_y += weight * (ny - cy) * (ny - cy);
        }
    }
    ((var_x / weight_sum).sqrt(), (var_y / weight_sum).sqrt())
}

#[expect(
    clippy::cast_precision_loss,
    reason = "bounded 16x12 coarse grid coordinates fit in f32"
)]
fn detect_rgb_portrait_face_from_grid(
    grid: &AfSaliencyGridOutput,
    request: &AfTrackingRequest,
) -> Option<RawBox> {
    let prior_x = if request.has_previous_track {
        request
            .prev_center_x_norm
            .clamp(PORTRAIT_PRIOR_CLAMP_MIN_NORM, PORTRAIT_PRIOR_CLAMP_MAX_NORM)
    } else {
        PORTRAIT_PRIOR_X_NORM
    };
    let prior_y = if request.has_previous_track {
        request
            .prev_center_y_norm
            .clamp(PORTRAIT_PRIOR_CLAMP_MIN_NORM, PORTRAIT_PRIOR_CLAMP_MAX_NORM)
    } else {
        PORTRAIT_PRIOR_Y_NORM
    };

    let mut weight_sum = 0.0_f32;
    let mut weighted_x = 0.0_f32;
    let mut weighted_y = 0.0_f32;
    let mut active_cells = 0_usize;
    let mut cell_samples = [(0.0_f32, 0.0_f32, 0.0_f32); FACE_GRID_COLS * FACE_GRID_ROWS];

    for gy in 0..FACE_GRID_ROWS {
        let ny = (gy as f32 + 0.5) / FACE_GRID_ROWS as f32;
        for gx in 0..FACE_GRID_COLS {
            let nx = (gx as f32 + 0.5) / FACE_GRID_COLS as f32;
            let base_score = grid.face_cells[gy * FACE_GRID_COLS + gx][0];
            let prior_dist = (nx - prior_x).hypot(ny - prior_y);
            let spatial_weight = (PORTRAIT_PRIOR_PEAK_WEIGHT - PORTRAIT_PRIOR_FALLOFF * prior_dist)
                .clamp(PORTRAIT_PRIOR_MIN_WEIGHT, PORTRAIT_PRIOR_PEAK_WEIGHT);
            let score = base_score * spatial_weight;
            cell_samples[gy * FACE_GRID_COLS + gx] = (nx, ny, score);
            if score >= FACE_CELL_SCORE_THRESHOLD {
                weight_sum += score;
                weighted_x += nx * score;
                weighted_y += ny * score;
                active_cells += 1;
            }
        }
    }

    if active_cells < 2 || weight_sum <= WEIGHT_EPSILON {
        return None;
    }
    let initial_horiz =
        (weighted_x / weight_sum).clamp(PORTRAIT_CENTROID_MIN_NORM, PORTRAIT_CENTROID_MAX_NORM);
    let initial_vert =
        (weighted_y / weight_sum).clamp(PORTRAIT_CENTROID_MIN_NORM, PORTRAIT_CENTROID_MAX_NORM);

    if count_portrait_core_active_cells(&cell_samples, (initial_horiz, initial_vert))
        < MIN_CENTROID_CORE_ACTIVE_CELLS
    {
        return None;
    }

    let (cx, cy) =
        refine_portrait_eye_line_centroid(grid, &cell_samples, (initial_horiz, initial_vert));
    let (std_x, std_y) = weighted_spatial_std_devs(
        &cell_samples,
        (cx, cy),
        weight_sum,
        FACE_CELL_SCORE_THRESHOLD,
    );
    let box_w = (std_x * SPREAD_SCALE_FACTOR)
        .max(DEFAULT_FACE_BOX_WIDTH_NORM * FACE_MIN_BOX_SCALE)
        .clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);
    let box_h = (std_y * SPREAD_SCALE_FACTOR * FACE_VERTICAL_ASPECT_SCALE)
        .max(DEFAULT_FACE_BOX_HEIGHT_NORM * FACE_MIN_BOX_SCALE)
        .clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);
    let mean_active = weight_sum / active_cells as f32;
    let confidence = (mean_active * FACE_CONFIDENCE_SCALE).clamp(0.0, MAX_RGB_FACE_CONFIDENCE);
    if confidence < MIN_RGB_FACE_CONFIDENCE {
        return None;
    }
    Some(RawBox {
        cx,
        cy,
        w: box_w,
        h: box_h,
        confidence,
        core_edge: 0.0,
    })
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "clamped [0.08, 0.92] normalized centroid maps within 16x12 grid indices"
)]
fn count_portrait_core_active_cells(
    cell_samples: &[(f32, f32, f32); FACE_GRID_COLS * FACE_GRID_ROWS],
    (cx, cy): (f32, f32),
) -> usize {
    let centroid_col = ((cx * FACE_GRID_COLS as f32).floor() as usize).clamp(1, FACE_GRID_COLS - 2);
    let centroid_row = ((cy * FACE_GRID_ROWS as f32).floor() as usize).clamp(1, FACE_GRID_ROWS - 2);
    let mut core_active = 0_usize;
    for gy in (centroid_row - 1)..=(centroid_row + 1) {
        for gx in (centroid_col - 1)..=(centroid_col + 1) {
            if cell_samples[gy * FACE_GRID_COLS + gx].2 >= FACE_CELL_SCORE_THRESHOLD {
                core_active += 1;
            }
        }
    }
    core_active
}

fn refine_portrait_eye_line_centroid(
    grid: &AfSaliencyGridOutput,
    cell_samples: &[(f32, f32, f32); FACE_GRID_COLS * FACE_GRID_ROWS],
    (initial_horiz, initial_vert): (f32, f32),
) -> (f32, f32) {
    let min_y = (initial_vert - PORTRAIT_CROWN_HEADROOM_NORM).max(0.0);
    let max_y = (initial_vert + PORTRAIT_CHIN_MARGIN_NORM).min(1.0);
    let mut head_weight_sum = 0.0_f32;
    let mut head_weighted_horiz = 0.0_f32;
    let mut head_weighted_vert = 0.0_f32;

    for (idx, &(nx, ny, score)) in cell_samples.iter().enumerate() {
        if score < FACE_CELL_SCORE_THRESHOLD
            || (nx - initial_horiz).abs() > PORTRAIT_HEAD_HALF_WIDTH_NORM
            || !(min_y..=max_y).contains(&ny)
        {
            continue;
        }
        let edge = grid.face_cells[idx][1];
        let eye_band_weight = if ny <= initial_vert {
            PORTRAIT_EYE_BAND_UPPER_WEIGHT
        } else {
            PORTRAIT_EYE_BAND_LOWER_WEIGHT
        };
        let w = score * eye_band_weight * (1.0 + PORTRAIT_EDGE_SCORE_WEIGHT * edge);
        head_weight_sum += w;
        head_weighted_horiz += nx * w;
        head_weighted_vert += ny * w;
    }

    if head_weight_sum <= WEIGHT_EPSILON {
        return (initial_horiz, initial_vert);
    }
    (
        (head_weighted_horiz / head_weight_sum)
            .clamp(PORTRAIT_CENTROID_MIN_NORM, PORTRAIT_CENTROID_MAX_NORM),
        (head_weighted_vert / head_weight_sum)
            .clamp(PORTRAIT_CENTROID_MIN_NORM, PORTRAIT_CENTROID_MAX_NORM),
    )
}

fn build_smoothed_update(
    request: &AfTrackingRequest,
    subject_kind: TrackedSubjectKind,
    raw: RawBox,
    alpha: f32,
) -> AfTrackingUpdate {
    let blend = alpha.clamp(0.05, 1.0);
    let (cx, cy, w, h) = if request.has_previous_track {
        let prior_horiz_norm = request.prev_center_x_norm.clamp(0.0, 1.0);
        let prior_vert_norm = request.prev_center_y_norm.clamp(0.0, 1.0);
        let prev_w = request
            .prev_width_norm
            .clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);
        let prev_h = request
            .prev_height_norm
            .clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);
        let smoothed_horiz = prior_horiz_norm + blend * (raw.cx - prior_horiz_norm);
        let smoothed_vert = prior_vert_norm + blend * (raw.cy - prior_vert_norm);
        let smoothed_w =
            (prev_w + blend * (raw.w - prev_w)).clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);
        let smoothed_h =
            (prev_h + blend * (raw.h - prev_h)).clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);
        tracker::apply_deadband_and_scale_guard(
            (prior_horiz_norm, prior_vert_norm, prev_w, prev_h),
            (smoothed_horiz, smoothed_vert, smoothed_w, smoothed_h),
            raw.confidence,
        )
    } else {
        (
            raw.cx.clamp(0.0, 1.0),
            raw.cy.clamp(0.0, 1.0),
            raw.w.clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM),
            raw.h.clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM),
        )
    };

    let estimated_distance_m = match subject_kind {
        TrackedSubjectKind::Face => {
            if request.hardware_faces.is_empty() {
                DEFAULT_NEUTRAL_FOCUS_DISTANCE_M
            } else {
                (REFERENCE_FACE_HEIGHT_AT_1M_NORM / h.max(MIN_TRACKED_BOX_NORM))
                    .clamp(MIN_TRACKED_FOCUS_DISTANCE_M, MAX_TRACKED_FOCUS_DISTANCE_M)
            }
        }
        TrackedSubjectKind::Object => estimate_object_distance_m(cx, cy, raw.core_edge),
        TrackedSubjectKind::None => DEFAULT_NEUTRAL_FOCUS_DISTANCE_M,
    };

    AfTrackingUpdate {
        mode: request.mode,
        subject_kind,
        tracking_locked: true,
        center_x_norm: cx,
        center_y_norm: cy,
        width_norm: w,
        height_norm: h,
        confidence: raw.confidence.clamp(0.0, 1.0),
        estimated_distance_m,
    }
}

pub(super) fn estimate_object_distance_m(cx: f32, cy: f32, core_edge: f32) -> f32 {
    if core_edge >= FOREGROUND_OBJECT_CORE_EDGE_MIN
        || ((CENTRAL_OBJECT_MIN_NORM..=CENTRAL_OBJECT_MAX_NORM).contains(&cx)
            && (CENTRAL_OBJECT_MIN_NORM..=CENTRAL_OBJECT_MAX_NORM).contains(&cy))
    {
        return DEFAULT_NEUTRAL_FOCUS_DISTANCE_M;
    }
    let base_depth = if (MIDGROUND_SUBJECT_MIN_NORM..=MIDGROUND_SUBJECT_MAX_NORM).contains(&cx)
        && (MIDGROUND_SUBJECT_MIN_NORM..=MIDGROUND_SUBJECT_MAX_NORM).contains(&cy)
    {
        MIDGROUND_OBJECT_FOCUS_DISTANCE_M
    } else {
        BACKGROUND_OBJECT_FOCUS_DISTANCE_M
    };
    base_depth.clamp(MIN_TRACKED_FOCUS_DISTANCE_M, MAX_TRACKED_FOCUS_DISTANCE_M)
}

#[cfg(test)]
mod tests;
