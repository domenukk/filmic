//! Per-frame timeline evaluation, dihedral `D4` upright pixel transforms, and direct-`P010` GPU
//! eligibility helpers for [`super::VideoDevelopSession`].

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    presets::FilmStockId,
    recipe::FilmRecipe,
    video_pipeline::{
        VideoFrameReframe, VideoGradeTimelineEnvelope, evaluate_video_reframe_for_frame,
        evaluate_video_timeline_for_frame, prepare_log_video_frame_recipe,
    },
};

const TRANSPOSE_TILE_EDGE: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AxisOrder {
    Forward,
    Reverse,
}

/// Dihedral `D4` pixel orientation matching an `AVFoundation` row-vector
/// `CGAffineTransform(a, b, c, d)` (`[xd, yd, 1] = [xs, ys, 1] · [[a, b, 0], [c, d, 0], [tx, ty, 1]]`).
///
/// Exact integer bijection mapping sensor pixel `(xs, ys)` in `0..sw × 0..sh` to upright display
/// pixel `(xd, yd)` in `0..dw × 0..dh`:
/// - [`Self::R0`] `(1, 0, 0, 1)`: `dw = sw, dh = sh`, `(xd, yd) = (xs, ys)`
/// - [`Self::R90`] `(0, 1, -1, 0)`: `dw = sh, dh = sw`, `(xd, yd) = (sh - 1 - ys, xs)`
/// - [`Self::R180`] `(-1, 0, 0, -1)`: `dw = sw, dh = sh`, `(xd, yd) = (sw - 1 - xs, sh - 1 - ys)`
/// - [`Self::R270`] `(0, -1, 1, 0)`: `dw = sh, dh = sw`, `(xd, yd) = (ys, sw - 1 - xs)`
/// - [`Self::FlipR0`] `(-1, 0, 0, 1)`: `dw = sw, dh = sh`, `(xd, yd) = (sw - 1 - xs, ys)`
/// - [`Self::FlipR90`] `(0, -1, -1, 0)`: `dw = sh, dh = sw`, `(xd, yd) = (sh - 1 - ys, sw - 1 - xs)`
/// - [`Self::FlipR180`] `(1, 0, 0, -1)`: `dw = sw, dh = sh`, `(xd, yd) = (xs, sh - 1 - ys)`
/// - [`Self::FlipR270`] `(0, 1, 1, 0)`: `dw = sh, dh = sw`, `(xd, yd) = (ys, xs)`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoTrackTransform {
    /// Identity orientation `(1, 0, 0, 1)`.
    #[default]
    R0,
    /// 90° clockwise rotation `(0, 1, -1, 0)`.
    R90,
    /// 180° rotation `(-1, 0, 0, -1)`.
    R180,
    /// 270° clockwise rotation `(0, -1, 1, 0)`.
    R270,
    /// Horizontal mirror `(-1, 0, 0, 1)`.
    FlipR0,
    /// Horizontal mirror followed by 90° clockwise rotation `(0, -1, -1, 0)`.
    FlipR90,
    /// Horizontal mirror followed by 180° rotation (vertical flip) `(1, 0, 0, -1)`.
    FlipR180,
    /// Horizontal mirror followed by 270° clockwise rotation (transpose) `(0, 1, 1, 0)`.
    FlipR270,
}

impl VideoTrackTransform {
    /// Returns `true` when `self` is the identity transform [`Self::R0`].
    #[must_use]
    pub const fn is_identity(self) -> bool {
        matches!(self, Self::R0)
    }

    /// Returns the exact group inverse in `D4` (`R90 <-> R270`; the other 6 are involutions).
    #[must_use]
    pub const fn inverse(self) -> Self {
        match self {
            Self::R90 => Self::R270,
            Self::R270 => Self::R90,
            other => other,
        }
    }

    /// Returns display dimensions `(dw, dh)` produced when transforming a `width × height` buffer.
    #[must_use]
    pub(crate) const fn oriented_dimensions(self, width: u32, height: u32) -> (u32, u32) {
        match self {
            Self::R90 | Self::R270 | Self::FlipR90 | Self::FlipR270 => (height, width),
            Self::R0 | Self::R180 | Self::FlipR0 | Self::FlipR180 => (width, height),
        }
    }

    /// Applies the exact lossless pixel bijection `self` from `src` (`src_w × src_h`) into `dst`
    /// (`dst_w × dst_h`), gathering via `self.inverse()` across parallel destination chunks with
    /// cache-tiled transpose bands and zero interpolation loss.
    pub(crate) fn transform_pixels<T: Copy + Send + Sync>(
        self,
        src: &[T],
        src_w: usize,
        src_h: usize,
        dst: &mut [T],
    ) {
        let Some(total) = src_w.checked_mul(src_h) else {
            return;
        };
        if total == 0 || src.len() < total || dst.len() < total {
            return;
        }
        let src = &src[..total];
        let dst = &mut dst[..total];
        match self {
            Self::R0 => dst.copy_from_slice(src),
            Self::FlipR0 => for_each_chunk_mut(dst, src_w, |(yd, dst_row)| {
                let src_row = &src[yd * src_w..(yd + 1) * src_w];
                copy_row_reversed(src_row, dst_row);
            }),
            Self::FlipR180 => for_each_chunk_mut(dst, src_w, |(yd, dst_row)| {
                let ys = src_h - 1 - yd;
                dst_row.copy_from_slice(&src[ys * src_w..(ys + 1) * src_w]);
            }),
            Self::R180 => for_each_chunk_mut(dst, src_w, |(yd, dst_row)| {
                let ys = src_h - 1 - yd;
                copy_row_reversed(&src[ys * src_w..(ys + 1) * src_w], dst_row);
            }),
            Self::R90 => {
                transform_transposed(
                    src,
                    (src_w, src_h),
                    dst,
                    AxisOrder::Forward,
                    AxisOrder::Reverse,
                );
            }
            Self::R270 => {
                transform_transposed(
                    src,
                    (src_w, src_h),
                    dst,
                    AxisOrder::Reverse,
                    AxisOrder::Forward,
                );
            }
            Self::FlipR90 => {
                transform_transposed(
                    src,
                    (src_w, src_h),
                    dst,
                    AxisOrder::Reverse,
                    AxisOrder::Reverse,
                );
            }
            Self::FlipR270 => {
                transform_transposed(
                    src,
                    (src_w, src_h),
                    dst,
                    AxisOrder::Forward,
                    AxisOrder::Forward,
                );
            }
        }
    }
}

#[inline]
fn copy_row_reversed<T: Copy>(src_row: &[T], dst_row: &mut [T]) {
    for (out_px, &in_px) in dst_row.iter_mut().zip(src_row.iter().rev()) {
        *out_px = in_px;
    }
}

#[inline]
fn for_each_chunk_mut<T, F>(slice: &mut [T], chunk_len: usize, f: F)
where
    T: Send,
    F: Fn((usize, &mut [T])) + Sync + Send,
{
    #[cfg(not(target_arch = "wasm32"))]
    {
        slice.par_chunks_mut(chunk_len).enumerate().for_each(f);
    }
    #[cfg(target_arch = "wasm32")]
    {
        slice.chunks_mut(chunk_len).enumerate().for_each(f);
    }
}

fn transform_transposed<T: Copy + Send + Sync>(
    src: &[T],
    (src_w, src_h): (usize, usize),
    dst: &mut [T],
    xs_order: AxisOrder,
    ys_order: AxisOrder,
) {
    let dst_w = src_h;
    let band_len = dst_w.saturating_mul(TRANSPOSE_TILE_EDGE).min(dst.len());
    for_each_chunk_mut(dst, band_len, |(band_idx, dst_band)| {
        let yd0 = band_idx * TRANSPOSE_TILE_EDGE;
        let band_rows = dst_band.len() / dst_w;
        for xd0 in (0..dst_w).step_by(TRANSPOSE_TILE_EDGE) {
            let xd1 = (xd0 + TRANSPOSE_TILE_EDGE).min(dst_w);
            for xd in xd0..xd1 {
                let ys = match ys_order {
                    AxisOrder::Forward => xd,
                    AxisOrder::Reverse => src_h - 1 - xd,
                };
                let src_row_off = ys * src_w;
                for local_yd in 0..band_rows {
                    let yd = yd0 + local_yd;
                    let xs = match xs_order {
                        AxisOrder::Forward => yd,
                        AxisOrder::Reverse => src_w - 1 - yd,
                    };
                    dst_band[local_yd * dst_w + xd] = src[src_row_off + xs];
                }
            }
        }
    });
}

fn recipe_has_orientation_sensitive_edits(recipe: &FilmRecipe) -> bool {
    !recipe.is_orientation_invariant()
}

/// Returns `true` when `recipe` or `reframe` depends on upright display coordinates or aspect ratio
/// (pre-grain crop/pan, horizon/keystone homography, spot heals, or local adjustment masks).
#[must_use]
pub(super) fn frame_has_orientation_sensitive_edits(
    recipe: &FilmRecipe,
    reframe: VideoFrameReframe,
) -> bool {
    !reframe.is_identity() || recipe_has_orientation_sensitive_edits(recipe)
}

/// Returns `true` when a rotated/mirrored session has at least one frame requiring the reusable
/// upright scratch buffers so rotated color-only sessions allocate zero extra memory.
#[must_use]
pub(super) fn session_requires_upright_scratch(
    base_recipe: &FilmRecipe,
    timeline: Option<&VideoGradeTimelineEnvelope>,
) -> bool {
    let Some(env) = timeline else {
        return false;
    };
    if env.video_track_transform.is_identity() {
        return false;
    }
    env.has_any_reframe()
        || env.has_any_keystone(base_recipe)
        || (env.video_grade_keyframes.is_empty()
            && recipe_has_orientation_sensitive_edits(base_recipe))
        || env
            .video_grade_keyframes
            .iter()
            .any(|kf| recipe_has_orientation_sensitive_edits(&kf.recipe))
}

/// Returns `true` when any frame of a `P010` Log session will bypass the direct `P010` GPU kernel
/// and therefore needs the reusable CPU-decoded `linear_rec2020`, `rgb8`, and `LogDecodeLut`
/// buffers allocated upfront.
#[must_use]
pub(super) fn session_requires_cpu_p010_buffers(
    base_recipe: &FilmRecipe,
    timeline: Option<&VideoGradeTimelineEnvelope>,
) -> bool {
    match timeline {
        Some(env) => {
            env.has_any_reframe()
                || env.has_any_keystone(base_recipe)
                || (env.video_grade_keyframes.is_empty()
                    && recipe_needs_rec2020_plane_path(base_recipe))
                || env
                    .video_grade_keyframes
                    .iter()
                    .any(|kf| recipe_needs_rec2020_plane_path(&kf.recipe))
        }
        None => recipe_needs_rec2020_plane_path(base_recipe),
    }
}

/// Returns `true` when `frame_recipe` and `reframe` can execute on the fused direct-`P010` GPU
/// kernel without losing pre-grain crop/pan, horizon/keystone homography, spot heals, or local
/// adjustment mask layers (`p010_video` runs 3-way color-balance and targeted `OKLCH` slices
/// natively on GPU via `advanced_color_apply.tmpl.wgsl`).
#[must_use]
pub(super) fn can_use_direct_p010_gpu(
    frame_recipe: &FilmRecipe,
    reframe: VideoFrameReframe,
) -> bool {
    !frame_has_orientation_sensitive_edits(frame_recipe, reframe)
}

fn recipe_needs_rec2020_plane_path(recipe: &FilmRecipe) -> bool {
    recipe_has_orientation_sensitive_edits(recipe)
}

/// Resolves per-frame SDR `(optional_interpolated_recipe_and_stock, pre_grain_reframe)` for
/// `frame_index`, avoiding cloning the session's base recipe when no keyframes are active.
#[must_use]
pub(super) fn resolve_sdr_timeline_frame(
    timeline: Option<&VideoGradeTimelineEnvelope>,
    frame_index: u64,
) -> (Option<(FilmRecipe, Option<FilmStockId>)>, VideoFrameReframe) {
    let Some(env) = timeline else {
        return (None, VideoFrameReframe::IDENTITY);
    };
    let reframe = evaluate_video_reframe_for_frame(env, frame_index);
    let interpolated = evaluate_video_timeline_for_frame(env, frame_index)
        .map(|(recipe, stock)| (recipe.for_rgb_input(), stock));
    (interpolated, reframe)
}

/// Resolves per-frame 10-bit Log `(prepared_raw_recipe, stock_id, pre_grain_reframe)` for
/// `frame_index` against `timeline`, falling back to `(base_recipe, base_stock_id)`.
#[must_use]
pub(super) fn resolve_log_timeline_frame(
    base_recipe: &FilmRecipe,
    base_stock_id: Option<FilmStockId>,
    timeline: Option<&VideoGradeTimelineEnvelope>,
    frame_index: u64,
) -> (FilmRecipe, Option<FilmStockId>, VideoFrameReframe) {
    let Some(env) = timeline else {
        return (
            prepare_log_video_frame_recipe(base_recipe, frame_index),
            base_stock_id,
            VideoFrameReframe::IDENTITY,
        );
    };
    let reframe = evaluate_video_reframe_for_frame(env, frame_index);
    if let Some((interp_recipe, interp_stock)) = evaluate_video_timeline_for_frame(env, frame_index)
    {
        (
            prepare_log_video_frame_recipe(&interp_recipe, frame_index),
            interp_stock,
            reframe,
        )
    } else {
        (
            prepare_log_video_frame_recipe(base_recipe, frame_index),
            base_stock_id,
            reframe,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        recipe::{LocalAdjustmentLayer, LocalMaskKind, SpotHealStroke},
        video_pipeline::parse_video_timeline_from_json,
    };

    const NON_SQUARE_W: usize = 67;
    const NON_SQUARE_H: usize = 39;
    const TEST_ZOOM: f32 = 1.4;
    const TEST_PAN_X: f32 = 0.25;
    const TEST_PAN_Y: f32 = -0.35;
    const TEST_ROLL_DEG: f32 = 6.0;
    const TEST_KEYSTONE_PITCH: f32 = 0.25;
    const TEST_LOCAL_EXPOSURE_EV: f32 = 1.25;
    const TEST_SHADOW_LUMA: f32 = 0.2;
    const TEST_SPOT_OFFSET: f32 = 0.1;

    fn forward_coords(
        transform: VideoTrackTransform,
        xs: usize,
        ys: usize,
        sw: usize,
        sh: usize,
    ) -> (usize, usize) {
        match transform {
            VideoTrackTransform::R0 => (xs, ys),
            VideoTrackTransform::R90 => (sh - 1 - ys, xs),
            VideoTrackTransform::R180 => (sw - 1 - xs, sh - 1 - ys),
            VideoTrackTransform::R270 => (ys, sw - 1 - xs),
            VideoTrackTransform::FlipR0 => (sw - 1 - xs, ys),
            VideoTrackTransform::FlipR90 => (sh - 1 - ys, sw - 1 - xs),
            VideoTrackTransform::FlipR180 => (xs, sh - 1 - ys),
            VideoTrackTransform::FlipR270 => (ys, xs),
        }
    }

    #[test]
    fn direct_p010_gpu_and_upright_scratch_gates_honor_all_edit_classes() {
        let plain = FilmRecipe::default();
        assert!(can_use_direct_p010_gpu(&plain, VideoFrameReframe::IDENTITY));
        assert!(!session_requires_cpu_p010_buffers(&plain, None));
        let rotated_env = VideoGradeTimelineEnvelope {
            video_track_transform: VideoTrackTransform::R90,
            ..VideoGradeTimelineEnvelope::default()
        };
        assert!(!session_requires_cpu_p010_buffers(
            &plain,
            Some(&rotated_env)
        ));
        assert!(!session_requires_upright_scratch(
            &plain,
            Some(&rotated_env)
        ));

        let zoomed = VideoFrameReframe {
            crop_zoom: TEST_ZOOM,
            pan_x: TEST_PAN_X,
            pan_y: TEST_PAN_Y,
        };
        assert!(!can_use_direct_p010_gpu(&plain, zoomed));
        let zoomed_rotated = VideoGradeTimelineEnvelope {
            video_crop_zoom: Some(TEST_ZOOM),
            video_track_transform: VideoTrackTransform::R90,
            ..VideoGradeTimelineEnvelope::default()
        };
        assert!(session_requires_cpu_p010_buffers(
            &plain,
            Some(&zoomed_rotated)
        ));
        assert!(session_requires_upright_scratch(
            &plain,
            Some(&zoomed_rotated)
        ));

        let rolled = FilmRecipe {
            horizon_roll_deg: TEST_ROLL_DEG,
            ..FilmRecipe::default()
        };
        assert!(!can_use_direct_p010_gpu(
            &rolled,
            VideoFrameReframe::IDENTITY
        ));
        assert!(session_requires_cpu_p010_buffers(
            &rolled,
            Some(&rotated_env)
        ));
        assert!(session_requires_upright_scratch(
            &rolled,
            Some(&rotated_env)
        ));

        let pitched = FilmRecipe {
            keystone_pitch: TEST_KEYSTONE_PITCH,
            ..FilmRecipe::default()
        };
        assert!(!can_use_direct_p010_gpu(
            &pitched,
            VideoFrameReframe::IDENTITY
        ));

        let mut local = FilmRecipe::default();
        local.local_layers.push(LocalAdjustmentLayer {
            kind: LocalMaskKind::LinearGradient,
            exposure_ev: TEST_LOCAL_EXPOSURE_EV,
            ..LocalAdjustmentLayer::default()
        });
        assert!(local.has_active_local_adjustments());
        assert!(!can_use_direct_p010_gpu(
            &local,
            VideoFrameReframe::IDENTITY
        ));
        assert!(session_requires_cpu_p010_buffers(
            &local,
            Some(&rotated_env)
        ));
        assert!(session_requires_upright_scratch(&local, Some(&rotated_env)));
        assert!(!session_requires_upright_scratch(&local, None));
        assert_spot_heal_and_color_only_gates(&rotated_env);
    }

    fn assert_spot_heal_and_color_only_gates(rotated_env: &VideoGradeTimelineEnvelope) {
        let mut healed = FilmRecipe::default();
        healed.spot_heals.push(SpotHealStroke {
            source_dx: TEST_SPOT_OFFSET,
            ..SpotHealStroke::default()
        });
        assert!(healed.has_active_spot_heals());
        assert!(!can_use_direct_p010_gpu(
            &healed,
            VideoFrameReframe::IDENTITY
        ));
        assert!(session_requires_upright_scratch(&healed, Some(rotated_env)));

        let mut color_only = FilmRecipe::default();
        color_only.color_balance_three_way.shadow_luma = TEST_SHADOW_LUMA;
        assert!(can_use_direct_p010_gpu(
            &color_only,
            VideoFrameReframe::IDENTITY
        ));
        assert!(!session_requires_cpu_p010_buffers(
            &color_only,
            Some(rotated_env)
        ));
        assert!(!session_requires_upright_scratch(
            &color_only,
            Some(rotated_env)
        ));

        let grad_nd = FilmRecipe {
            graduated_nd: Some(crate::recipe::GraduatedNdRecipe {
                density_stops: 1.5,
                ..crate::recipe::GraduatedNdRecipe::default()
            }),
            ..FilmRecipe::default()
        };
        assert!(!grad_nd.is_orientation_invariant());
        assert!(!can_use_direct_p010_gpu(
            &grad_nd,
            VideoFrameReframe::IDENTITY
        ));
        assert!(session_requires_upright_scratch(
            &grad_nd,
            Some(rotated_env)
        ));
    }

    #[test]
    fn d4_track_transforms_roundtrip_wire_names_and_tiled_pixel_bijections() {
        let cases: [(VideoTrackTransform, &str, VideoTrackTransform); 8] = [
            (VideoTrackTransform::R0, "r0", VideoTrackTransform::R0),
            (VideoTrackTransform::R90, "r90", VideoTrackTransform::R270),
            (VideoTrackTransform::R180, "r180", VideoTrackTransform::R180),
            (VideoTrackTransform::R270, "r270", VideoTrackTransform::R90),
            (
                VideoTrackTransform::FlipR0,
                "flip_r0",
                VideoTrackTransform::FlipR0,
            ),
            (
                VideoTrackTransform::FlipR90,
                "flip_r90",
                VideoTrackTransform::FlipR90,
            ),
            (
                VideoTrackTransform::FlipR180,
                "flip_r180",
                VideoTrackTransform::FlipR180,
            ),
            (
                VideoTrackTransform::FlipR270,
                "flip_r270",
                VideoTrackTransform::FlipR270,
            ),
        ];
        let src: Vec<usize> = (0..(NON_SQUARE_W * NON_SQUARE_H)).collect();
        let src_width_u32 = u32::try_from(NON_SQUARE_W).expect("test width fits u32");
        let src_height_u32 = u32::try_from(NON_SQUARE_H).expect("test height fits u32");

        for (transform, wire, expected_inv) in cases {
            assert_eq!(transform.inverse(), expected_inv);
            let encoded = serde_json::to_string(&transform).expect("serialize transform");
            assert_eq!(encoded, format!("\"{wire}\""));
            let decoded: VideoTrackTransform =
                serde_json::from_str(&encoded).expect("deserialize transform");
            assert_eq!(decoded, transform);

            let static_json = format!("{{\"video_track_transform\":\"{wire}\"}}");
            let parsed_env = parse_video_timeline_from_json(&static_json);
            if transform.is_identity() {
                assert!(parsed_env.is_none());
            } else {
                assert_eq!(
                    parsed_env
                        .expect("static transform envelope")
                        .video_track_transform,
                    transform
                );
            }

            let (dst_width_u32, dst_height_u32) =
                transform.oriented_dimensions(src_width_u32, src_height_u32);
            let (dw, dh) = (dst_width_u32 as usize, dst_height_u32 as usize);
            let mut oriented = vec![usize::MAX; src.len()];
            transform.transform_pixels(&src, NON_SQUARE_W, NON_SQUARE_H, &mut oriented);
            for ys in 0..NON_SQUARE_H {
                for xs in 0..NON_SQUARE_W {
                    let (xd, yd) = forward_coords(transform, xs, ys, NON_SQUARE_W, NON_SQUARE_H);
                    assert_eq!(
                        oriented[yd * dw + xd],
                        src[ys * NON_SQUARE_W + xs],
                        "forward bijection mismatch for {wire} at ({xs}, {ys})"
                    );
                }
            }
            let mut roundtrip = vec![usize::MAX; src.len()];
            transform
                .inverse()
                .transform_pixels(&oriented, dw, dh, &mut roundtrip);
            assert_eq!(roundtrip, src, "inverse roundtrip mismatch for {wire}");
        }
    }
}
