//! Latched-template Normalized Cross-Correlation (`NCC`) subject tracker with Schmitt trigger
//! hysteresis, lost-frame grace hold, spatial/size output deadband, and aspect-locked scale
//! clamping (`AF-09`).

use std::sync::Mutex;

use super::{
    AfTrackingMode, AfTrackingUpdate, DEFAULT_OBJECT_BOX_NORM, MAX_TRACKED_BOX_NORM,
    MIN_TRACKED_BOX_NORM, OBJECT_TRACKING_EMA_ALPHA, TrackedSubjectKind,
    estimate_object_distance_m,
    saliency::{has_valid_rgb_frame, local_sobel_gradient, sample_rgb_normalized},
};

/// Grid dimension (`9 × 9` sample points) of the latched subject template patch.
pub const TEMPLATE_PATCH_GRID_DIM: usize = 9;
/// Feature channels per template grid sample (`R, G, B, edge_gradient`).
const TEMPLATE_CHANNELS: usize = 4;
/// Flattened descriptor length (`9 * 9 * 4 = 324` zero-mean unit-norm floats).
const TEMPLATE_DESCRIPTOR_LEN: usize =
    TEMPLATE_PATCH_GRID_DIM * TEMPLATE_PATCH_GRID_DIM * TEMPLATE_CHANNELS;

/// Schmitt-trigger upper Normalized Cross-Correlation (`NCC`) threshold required to acquire or
/// re-acquire subject lock (`ACQUIRE_NCC_THRESHOLD > RELEASE_NCC_THRESHOLD`).
pub const ACQUIRE_NCC_THRESHOLD: f32 = 0.62;
/// Schmitt-trigger lower `NCC` threshold below which an active lock enters the grace-frame counter.
pub const RELEASE_NCC_THRESHOLD: f32 = 0.42;
/// Minimum `NCC` required before the adaptive `ema_template` may update at all.
pub const HIGH_CONFIDENCE_ADAPT_NCC: f32 = 0.82;
/// Minimum `NCC` specifically against the immutable `initial_template` required before updating
/// `ema_template` (prevents slow background takeover).
pub const HIGH_CONFIDENCE_INITIAL_NCC: f32 = 0.72;
/// Minimum `NCC` against `initial_template` required to unlock zoom/approach scale ratios beyond
/// `[TIGHT_SCALE_MIN_RATIO, TIGHT_SCALE_MAX_RATIO]`.
pub const HIGH_CONFIDENCE_ZOOM_NCC: f32 = 0.85;
/// Maximum EMA adaptation alpha applied to `ema_template` on high-confidence frames.
pub const MAX_TEMPLATE_EMA_ALPHA: f32 = 0.05;
/// Anchor pull-back weight blending `ema_template` back toward `initial_template` on every update.
pub const INITIAL_TEMPLATE_ANCHOR_WEIGHT: f32 = 0.30;
/// Consecutive low-NCC grace frames tolerated before dropping `tracking_locked` to `false`.
pub const LOST_GRACE_FRAMES: u32 = 4;
/// Normalized center displacement deadband (`0.010` in `[0.008, 0.012]`) suppressing AF rect jitter.
pub const AF_SPATIAL_DEADBAND_NORM: f32 = 0.010;
/// Normalized width/height deadband (`0.010` in `[0.008, 0.012]`) suppressing AF box size jitter.
pub const AF_SIZE_DEADBAND_NORM: f32 = 0.010;

/// Tight minimum tracked box scale ratio relative to initial locked box when zoom is unconfirmed.
pub const TIGHT_SCALE_MIN_RATIO: f32 = 0.94;
/// Tight maximum tracked box scale ratio relative to initial locked box when zoom is unconfirmed.
pub const TIGHT_SCALE_MAX_RATIO: f32 = 1.06;
/// Minimum tracked box scale ratio when high-confidence NCC confirms subject recession.
pub const CONFIRMED_ZOOM_SCALE_MIN_RATIO: f32 = 0.60;
/// Maximum tracked box scale ratio when high-confidence NCC confirms subject approach.
pub const CONFIRMED_ZOOM_SCALE_MAX_RATIO: f32 = 1.65;
/// Maximum relative aspect-ratio deviation (`±4%`) around the initial locked aspect ratio.
pub const MAX_ASPECT_DRIFT_RATIO: f32 = 0.04;

const COARSE_SEARCH_RADIUS_NORM: f32 = 0.12;
const COARSE_SEARCH_STEPS: usize = 9;
const FINE_SEARCH_RADIUS_NORM: f32 = 0.020;
const FINE_SEARCH_STEPS: usize = 5;
const CANDIDATE_SCALE_FACTORS: [f32; 5] = [0.90, 0.96, 1.00, 1.04, 1.10];
const INITIAL_TEMPLATE_SCORE_WEIGHT: f32 = 0.68;
const EMA_TEMPLATE_SCORE_WEIGHT: f32 = 0.32;
const MIN_NORM_VARIANCE_EPSILON: f32 = 1e-6;
const SPATIAL_MOTION_PENALTY_GAIN: f32 = 0.25;

#[derive(Clone, Copy)]
struct FrameSlice<'a> {
    rgb_bytes: &'a [u8],
    width: u32,
    height: u32,
}

#[derive(Debug, Clone, Copy)]
struct BoxState {
    cx: f32,
    cy: f32,
    w: f32,
    h: f32,
}

/// Zero-mean, unit-L2-norm patch template descriptor (`9 × 9 × 4`).
#[derive(Debug, Clone)]
struct TemplatePatch {
    values: [f32; TEMPLATE_DESCRIPTOR_LEN],
    mean_core_edge: f32,
    valid: bool,
}

impl Default for TemplatePatch {
    fn default() -> Self {
        Self {
            values: [0.0; TEMPLATE_DESCRIPTOR_LEN],
            mean_core_edge: 0.0,
            valid: false,
        }
    }
}

/// Deterministic stateful subject tracker (`AF-09`) maintaining an immutable `initial_template`
/// latched at `lock_subject`, a bounded `ema_template`, Schmitt-trigger lock hysteresis with
/// `LOST_GRACE_FRAMES`, and an output spatial/size deadband.
#[derive(Debug, Clone)]
pub struct AfSubjectTracker {
    mode: AfTrackingMode,
    initialized: bool,
    locked: bool,
    lost_frames: u32,
    last_ncc: f32,
    initial_template: TemplatePatch,
    ema_template: TemplatePatch,
    initial_box: BoxState,
    initial_aspect_ratio: f32,
    smoothed_box: BoxState,
    published_box: BoxState,
    last_core_edge: f32,
}

impl Default for AfSubjectTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl AfSubjectTracker {
    /// Creates an unlocked [`AfSubjectTracker`].
    #[must_use]
    pub const fn new() -> Self {
        let neutral = BoxState {
            cx: 0.5,
            cy: 0.5,
            w: DEFAULT_OBJECT_BOX_NORM,
            h: DEFAULT_OBJECT_BOX_NORM,
        };
        Self {
            mode: AfTrackingMode::ObjectTracking,
            initialized: false,
            locked: false,
            lost_frames: 0,
            last_ncc: 0.0,
            initial_template: TemplatePatch {
                values: [0.0; TEMPLATE_DESCRIPTOR_LEN],
                mean_core_edge: 0.0,
                valid: false,
            },
            ema_template: TemplatePatch {
                values: [0.0; TEMPLATE_DESCRIPTOR_LEN],
                mean_core_edge: 0.0,
                valid: false,
            },
            initial_box: neutral,
            initial_aspect_ratio: 1.0,
            smoothed_box: neutral,
            published_box: neutral,
            last_core_edge: 0.0,
        }
    }

    /// Clears all latched templates and returns the tracker to unlocked idle state.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Whether a subject is currently locked (including within `LOST_GRACE_FRAMES`).
    #[must_use]
    pub const fn is_locked(&self) -> bool {
        self.locked
    }

    /// Number of consecutive low-NCC frames accumulated since the last valid match.
    #[must_use]
    pub const fn lost_grace_frames(&self) -> u32 {
        self.lost_frames
    }

    /// Latest combined Normalized Cross-Correlation (`[-1.0, 1.0]`).
    #[must_use]
    pub const fn last_ncc(&self) -> f32 {
        self.last_ncc
    }

    /// Latches the immutable `initial_template` and initial bounding-box geometry at `center_norm`.
    pub fn lock_subject(
        &mut self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        mode: AfTrackingMode,
        (center_horiz_norm, center_vert_norm): (f32, f32),
        (width_norm, height_norm): (f32, f32),
    ) -> AfTrackingUpdate {
        let clamped = BoxState {
            cx: center_horiz_norm.clamp(0.05, 0.95),
            cy: center_vert_norm.clamp(0.05, 0.95),
            w: width_norm.clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM),
            h: height_norm.clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM),
        };
        let patch = extract_template_patch(rgb_bytes, width, height, clamped);
        self.mode = mode;
        self.initialized = patch.valid;
        self.locked = patch.valid;
        self.lost_frames = 0;
        self.last_ncc = if patch.valid { 1.0 } else { 0.0 };
        self.last_core_edge = patch.mean_core_edge;
        self.initial_template = patch.clone();
        self.ema_template = patch;
        self.initial_box = clamped;
        self.initial_aspect_ratio =
            (clamped.w / clamped.h.max(MIN_TRACKED_BOX_NORM)).clamp(0.25, 4.0);
        self.smoothed_box = clamped;
        self.published_box = clamped;
        self.build_current_update()
    }

    /// Tracks the latched subject onto the next `rgb_bytes` frame using coarse-to-fine NCC,
    /// Schmitt hysteresis (`ACQUIRE_NCC_THRESHOLD` / `RELEASE_NCC_THRESHOLD`), `LOST_GRACE_FRAMES`,
    /// output deadband (`AF_SPATIAL_DEADBAND_NORM`), and tight scale/aspect clamping.
    pub fn update_frame(&mut self, rgb_bytes: &[u8], width: u32, height: u32) -> AfTrackingUpdate {
        if !self.initialized || !has_valid_rgb_frame(rgb_bytes, width, height) {
            return AfTrackingUpdate::inactive(self.mode);
        }

        let search_origin = if self.locked {
            (self.smoothed_box.cx, self.smoothed_box.cy)
        } else {
            (self.published_box.cx, self.published_box.cy)
        };
        let base_size = (self.smoothed_box.w, self.smoothed_box.h);

        let frame = FrameSlice {
            rgb_bytes,
            width,
            height,
        };
        let (coarse_pt, _, _) = self.search_grid(
            frame,
            search_origin,
            base_size,
            (COARSE_SEARCH_RADIUS_NORM, COARSE_SEARCH_STEPS),
        );
        let (fine_pt, _, _) = self.search_grid(
            frame,
            coarse_pt,
            base_size,
            (FINE_SEARCH_RADIUS_NORM, FINE_SEARCH_STEPS),
        );

        let (best_box, best_patch, combined_ncc, ncc_initial) =
            self.evaluate_best_scale(rgb_bytes, width, height, fine_pt);
        self.last_ncc = combined_ncc;

        if self.locked {
            if combined_ncc >= RELEASE_NCC_THRESHOLD && ncc_initial >= RELEASE_NCC_THRESHOLD * 0.85
            {
                self.lost_frames = 0;
                self.advance_smoothed_and_published(
                    best_box,
                    &best_patch,
                    combined_ncc,
                    ncc_initial,
                );
            } else {
                self.lost_frames = self.lost_frames.saturating_add(1);
                if self.lost_frames > LOST_GRACE_FRAMES {
                    self.locked = false;
                }
            }
        } else if combined_ncc >= ACQUIRE_NCC_THRESHOLD && ncc_initial >= RELEASE_NCC_THRESHOLD {
            self.locked = true;
            self.lost_frames = 0;
            self.smoothed_box = best_box;
            self.published_box = best_box;
            self.last_core_edge = best_patch.mean_core_edge;
        }

        self.build_current_update()
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "bounded 9x9 and 5x5 search step indices fit losslessly in f32"
    )]
    fn search_grid(
        &self,
        frame: FrameSlice<'_>,
        (origin_x, origin_y): (f32, f32),
        (box_w, box_h): (f32, f32),
        (radius_norm, steps): (f32, usize),
    ) -> ((f32, f32), f32, f32) {
        let mut best_pt = (origin_x, origin_y);
        let mut best_score = f32::NEG_INFINITY;
        let mut best_ncc = -1.0_f32;
        let denom = (steps.saturating_sub(1)).max(1) as f32;
        for sy in 0..steps {
            let ty = (sy as f32 / denom) * 2.0 - 1.0;
            let cy = (origin_y + ty * radius_norm).clamp(0.04, 0.96);
            for sx in 0..steps {
                let tx = (sx as f32 / denom) * 2.0 - 1.0;
                let cx = (origin_x + tx * radius_norm).clamp(0.04, 0.96);
                let cand = BoxState {
                    cx,
                    cy,
                    w: box_w,
                    h: box_h,
                };
                let patch =
                    extract_template_patch(frame.rgb_bytes, frame.width, frame.height, cand);
                if !patch.valid {
                    continue;
                }
                let (combined, _) = self.score_patch(&patch);
                let motion_dist = (cx - origin_x).hypot(cy - origin_y);
                let penalized = combined - SPATIAL_MOTION_PENALTY_GAIN * motion_dist;
                if penalized > best_score {
                    best_score = penalized;
                    best_pt = (cx, cy);
                    best_ncc = combined;
                }
            }
        }
        (best_pt, best_ncc, best_score)
    }

    fn evaluate_best_scale(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        (cx, cy): (f32, f32),
    ) -> (BoxState, TemplatePatch, f32, f32) {
        let unit_box = self.clamp_box_scale_and_aspect(
            BoxState {
                cx,
                cy,
                w: self.smoothed_box.w,
                h: self.smoothed_box.h,
            },
            false,
        );
        let unit_patch = extract_template_patch(rgb_bytes, width, height, unit_box);
        let (mut best_combined, mut best_init_ncc) = self.score_patch(&unit_patch);
        let mut best_box = unit_box;
        let mut best_patch = unit_patch;

        let allow_wide_zoom = best_init_ncc >= HIGH_CONFIDENCE_ZOOM_NCC;
        for scale in CANDIDATE_SCALE_FACTORS {
            if (scale - 1.0).abs() <= f32::EPSILON {
                continue;
            }
            let scaled = self.clamp_box_scale_and_aspect(
                BoxState {
                    cx,
                    cy,
                    w: self.smoothed_box.w * scale,
                    h: self.smoothed_box.h * scale,
                },
                allow_wide_zoom,
            );
            let patch = extract_template_patch(rgb_bytes, width, height, scaled);
            if !patch.valid {
                continue;
            }
            let (combined, init_ncc) = self.score_patch(&patch);
            // Require strictly better NCC (+0.015 margin) before changing scale so flat borders cannot pump size.
            if combined > best_combined + 0.015
                && (!allow_wide_zoom || init_ncc >= HIGH_CONFIDENCE_ZOOM_NCC)
            {
                best_combined = combined;
                best_init_ncc = init_ncc;
                best_box = scaled;
                best_patch = patch;
            }
        }
        (best_box, best_patch, best_combined, best_init_ncc)
    }

    fn clamp_box_scale_and_aspect(&self, raw: BoxState, allow_wide_zoom: bool) -> BoxState {
        let (min_ratio, max_ratio) = if allow_wide_zoom {
            (
                CONFIRMED_ZOOM_SCALE_MIN_RATIO,
                CONFIRMED_ZOOM_SCALE_MAX_RATIO,
            )
        } else {
            (TIGHT_SCALE_MIN_RATIO, TIGHT_SCALE_MAX_RATIO)
        };
        let w = raw
            .w
            .clamp(
                self.initial_box.w * min_ratio,
                self.initial_box.w * max_ratio,
            )
            .clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);
        let raw_h = raw
            .h
            .clamp(
                self.initial_box.h * min_ratio,
                self.initial_box.h * max_ratio,
            )
            .clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);
        let min_aspect = self.initial_aspect_ratio * (1.0 - MAX_ASPECT_DRIFT_RATIO);
        let max_aspect = self.initial_aspect_ratio * (1.0 + MAX_ASPECT_DRIFT_RATIO);
        let clamped_aspect = (w / raw_h.max(MIN_TRACKED_BOX_NORM)).clamp(min_aspect, max_aspect);
        let h = (w / clamped_aspect).clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);
        BoxState {
            cx: raw.cx.clamp(0.04, 0.96),
            cy: raw.cy.clamp(0.04, 0.96),
            w,
            h,
        }
    }

    fn score_patch(&self, candidate: &TemplatePatch) -> (f32, f32) {
        if !candidate.valid || !self.initial_template.valid {
            return (-1.0, -1.0);
        }
        let ncc_initial = ncc_dot(&candidate.values, &self.initial_template.values);
        let ncc_ema = if self.ema_template.valid {
            ncc_dot(&candidate.values, &self.ema_template.values)
        } else {
            ncc_initial
        };
        let weighted =
            INITIAL_TEMPLATE_SCORE_WEIGHT * ncc_initial + EMA_TEMPLATE_SCORE_WEIGHT * ncc_ema;
        let combined = if ncc_initial < RELEASE_NCC_THRESHOLD {
            ncc_initial.min(weighted)
        } else {
            weighted
        };
        (combined, ncc_initial)
    }

    fn advance_smoothed_and_published(
        &mut self,
        best_box: BoxState,
        best_patch: &TemplatePatch,
        combined_ncc: f32,
        ncc_initial: f32,
    ) {
        let alpha = OBJECT_TRACKING_EMA_ALPHA;
        self.smoothed_box = BoxState {
            cx: self.smoothed_box.cx + alpha * (best_box.cx - self.smoothed_box.cx),
            cy: self.smoothed_box.cy + alpha * (best_box.cy - self.smoothed_box.cy),
            w: self.smoothed_box.w + alpha * (best_box.w - self.smoothed_box.w),
            h: self.smoothed_box.h + alpha * (best_box.h - self.smoothed_box.h),
        };
        self.last_core_edge = best_patch.mean_core_edge;

        let center_delta = (self.smoothed_box.cx - self.published_box.cx)
            .hypot(self.smoothed_box.cy - self.published_box.cy);
        if center_delta >= AF_SPATIAL_DEADBAND_NORM {
            self.published_box.cx = self.smoothed_box.cx;
            self.published_box.cy = self.smoothed_box.cy;
        }
        let size_delta = (self.smoothed_box.w - self.published_box.w)
            .abs()
            .max((self.smoothed_box.h - self.published_box.h).abs());
        if size_delta >= AF_SIZE_DEADBAND_NORM {
            self.published_box.w = self.smoothed_box.w;
            self.published_box.h = self.smoothed_box.h;
        }

        if combined_ncc >= HIGH_CONFIDENCE_ADAPT_NCC && ncc_initial >= HIGH_CONFIDENCE_INITIAL_NCC {
            let mut blended = [0.0_f32; TEMPLATE_DESCRIPTOR_LEN];
            for ((dst, &ema_v), (&cand_v, &init_v)) in
                blended.iter_mut().zip(self.ema_template.values.iter()).zip(
                    best_patch
                        .values
                        .iter()
                        .zip(self.initial_template.values.iter()),
                )
            {
                let ema_step =
                    (1.0 - MAX_TEMPLATE_EMA_ALPHA) * ema_v + MAX_TEMPLATE_EMA_ALPHA * cand_v;
                *dst = (1.0 - INITIAL_TEMPLATE_ANCHOR_WEIGHT) * ema_step
                    + INITIAL_TEMPLATE_ANCHOR_WEIGHT * init_v;
            }
            if normalize_zero_mean_unit_l2(&mut blended) {
                self.ema_template.values = blended;
            }
        }
    }

    fn build_current_update(&self) -> AfTrackingUpdate {
        if !self.locked {
            let mut unlocked = AfTrackingUpdate::inactive(self.mode);
            unlocked.center_x_norm = self.published_box.cx;
            unlocked.center_y_norm = self.published_box.cy;
            unlocked.confidence = self.last_ncc.clamp(0.0, 1.0);
            return unlocked;
        }
        let confidence = self.last_ncc.clamp(0.25, 0.98);
        let estimated_distance_m = estimate_object_distance_m(
            self.published_box.cx,
            self.published_box.cy,
            self.last_core_edge,
        );
        AfTrackingUpdate {
            mode: self.mode,
            subject_kind: TrackedSubjectKind::Object,
            tracking_locked: true,
            center_x_norm: self.published_box.cx,
            center_y_norm: self.published_box.cy,
            width_norm: self.published_box.w,
            height_norm: self.published_box.h,
            confidence,
            estimated_distance_m,
        }
    }
}

/// Applies spatial & size output deadbands (`AF_SPATIAL_DEADBAND_NORM`, `AF_SIZE_DEADBAND_NORM`)
/// and scale/aspect clamping between `prev` and `smoothed` bounding boxes.
pub(super) fn apply_deadband_and_scale_guard(
    prev_box: (f32, f32, f32, f32),
    smoothed_box: (f32, f32, f32, f32),
    confidence: f32,
) -> (f32, f32, f32, f32) {
    let (prev_horiz, prev_vert, prev_w, prev_h) = prev_box;
    let (smooth_horiz, smooth_vert, raw_sm_w, raw_sm_h) = smoothed_box;

    let (min_ratio, max_ratio) = if confidence >= HIGH_CONFIDENCE_ZOOM_NCC {
        (
            CONFIRMED_ZOOM_SCALE_MIN_RATIO,
            CONFIRMED_ZOOM_SCALE_MAX_RATIO,
        )
    } else {
        (TIGHT_SCALE_MIN_RATIO, TIGHT_SCALE_MAX_RATIO)
    };
    let clamped_w = raw_sm_w
        .clamp(prev_w * min_ratio, prev_w * max_ratio)
        .clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);
    let prev_aspect = (prev_w / prev_h.max(MIN_TRACKED_BOX_NORM)).clamp(0.25, 4.0);
    let raw_clamped_h = raw_sm_h
        .clamp(prev_h * min_ratio, prev_h * max_ratio)
        .clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);
    let aspect = (clamped_w / raw_clamped_h.max(MIN_TRACKED_BOX_NORM)).clamp(
        prev_aspect * (1.0 - MAX_ASPECT_DRIFT_RATIO),
        prev_aspect * (1.0 + MAX_ASPECT_DRIFT_RATIO),
    );
    let clamped_h = (clamped_w / aspect).clamp(MIN_TRACKED_BOX_NORM, MAX_TRACKED_BOX_NORM);

    let (out_horiz, out_vert) =
        if (smooth_horiz - prev_horiz).hypot(smooth_vert - prev_vert) >= AF_SPATIAL_DEADBAND_NORM {
            (smooth_horiz, smooth_vert)
        } else {
            (prev_horiz, prev_vert)
        };
    let (out_w, out_h) =
        if (clamped_w - prev_w).abs().max((clamped_h - prev_h).abs()) >= AF_SIZE_DEADBAND_NORM {
            (clamped_w, clamped_h)
        } else {
            (prev_w, prev_h)
        };
    (out_horiz, out_vert, out_w, out_h)
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "9x9 normalized template grid coordinates map safely within validated frame dimensions"
)]
fn extract_template_patch(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    region: BoxState,
) -> TemplatePatch {
    if !has_valid_rgb_frame(rgb_bytes, width, height) {
        return TemplatePatch::default();
    }
    let w_px = width as usize;
    let h_px = height as usize;
    let half_w = (region.w * 0.5).max(MIN_TRACKED_BOX_NORM * 0.5);
    let half_h = (region.h * 0.5).max(MIN_TRACKED_BOX_NORM * 0.5);
    let denom = (TEMPLATE_PATCH_GRID_DIM - 1) as f32;

    let mut values = [0.0_f32; TEMPLATE_DESCRIPTOR_LEN];
    let mut edge_sum = 0.0_f32;
    for gy in 0..TEMPLATE_PATCH_GRID_DIM {
        let ty = (gy as f32 / denom) * 2.0 - 1.0;
        let ny = (region.cy + ty * half_h).clamp(0.01, 0.99);
        let py = ((ny * (h_px - 1) as f32).round() as usize).clamp(1, h_px - 2);
        for gx in 0..TEMPLATE_PATCH_GRID_DIM {
            let tx = (gx as f32 / denom) * 2.0 - 1.0;
            let nx = (region.cx + tx * half_w).clamp(0.01, 0.99);
            let px = ((nx * (w_px - 1) as f32).round() as usize).clamp(1, w_px - 2);
            let rgb = sample_rgb_normalized(rgb_bytes, w_px, h_px, nx, ny);
            let edge = local_sobel_gradient(rgb_bytes, w_px, px, py);
            edge_sum += edge;
            let base = (gy * TEMPLATE_PATCH_GRID_DIM + gx) * TEMPLATE_CHANNELS;
            values[base] = rgb[0];
            values[base + 1] = rgb[1];
            values[base + 2] = rgb[2];
            values[base + 3] = edge;
        }
    }
    let valid = normalize_zero_mean_unit_l2(&mut values);
    let cell_count = (TEMPLATE_PATCH_GRID_DIM * TEMPLATE_PATCH_GRID_DIM) as f32;
    TemplatePatch {
        values,
        mean_core_edge: (edge_sum / cell_count).clamp(0.0, 1.0),
        valid,
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "descriptor length 324 fits losslessly in f32"
)]
fn normalize_zero_mean_unit_l2(values: &mut [f32; TEMPLATE_DESCRIPTOR_LEN]) -> bool {
    let mean = values.iter().sum::<f32>() / (values.len() as f32);
    let mut norm_sq = 0.0_f32;
    for v in values.iter_mut() {
        *v -= mean;
        norm_sq += (*v) * (*v);
    }
    if norm_sq <= MIN_NORM_VARIANCE_EPSILON {
        return false;
    }
    let inv_norm = 1.0 / norm_sq.sqrt();
    for v in values.iter_mut() {
        *v *= inv_norm;
    }
    true
}

#[inline]
fn ncc_dot(a: &[f32; TEMPLATE_DESCRIPTOR_LEN], b: &[f32; TEMPLATE_DESCRIPTOR_LEN]) -> f32 {
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| x * y)
        .sum::<f32>()
        .clamp(-1.0, 1.0)
}

static EXPLICIT_SUBJECT_TRACKER: Mutex<AfSubjectTracker> = Mutex::new(AfSubjectTracker::new());

/// Latches a subject in the shared live-viewfinder [`AfSubjectTracker`] (`AF-09`).
#[must_use]
pub fn lock_global_af_subject(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    mode: AfTrackingMode,
    center_norm: (f32, f32),
    size_norm: (f32, f32),
) -> AfTrackingUpdate {
    let mut guard = EXPLICIT_SUBJECT_TRACKER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.lock_subject(rgb_bytes, width, height, mode, center_norm, size_norm)
}

/// Advances the shared live-viewfinder [`AfSubjectTracker`] onto a new preview frame (`AF-09`).
#[must_use]
pub fn update_global_af_subject(rgb_bytes: &[u8], width: u32, height: u32) -> AfTrackingUpdate {
    let mut guard = EXPLICIT_SUBJECT_TRACKER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.update_frame(rgb_bytes, width, height)
}

/// Resets the shared live-viewfinder [`AfSubjectTracker`].
pub fn reset_global_af_subject() {
    let mut guard = EXPLICIT_SUBJECT_TRACKER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.reset();
}
