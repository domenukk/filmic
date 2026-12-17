//! Cached preview-resolution linear DNG session API for smooth interactive Film Lab scrubbing.
//!
//! Decodes and demosaics a DNG negative once into an upright, downscaled `SceneLinearRec2020`
//! (or `DisplaySrgb` fallback) float plane stored in a bounded LRU cache (`<= 4` sessions and
//! bounded memory footprint `< 32 MB`), allowing subsequent slider ticks to re-grade directly
//! from the cached plane with zero DNG re-decoding or re-demosaicing.
//!
//! NOTE: Never declare module-level `const` items inside `src/api/**` (`flutter_rust_bridge` 2.8
//! exports module-level `const` items in `src/api/**` as broken getters).

use std::{
    borrow::Cow,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use serde::{Deserialize, Serialize};

use super::{
    DevelopedPhotoResult, PhotoPackageTarget, compute_viewfinder_scopes_for_recipe,
    darkroom_develop::{
        grade_display_srgb_dng_preview_plane, grade_scene_linear_dng_preview_plane,
    },
    develop_helpers::package_developed_photo_with_delivery,
    sanitize_recipe,
    viewfinder::apply_preview_overlays_if_enabled,
};
use crate::{
    capture::{
        develop::{
            DevelopedImage, RawPreviewPlaneDomain, decode_raw_preview_plane,
            downsample::downsample_float_plane_to_size, render_ungraded_raw_preview_rgb,
        },
        finishing::fit_long_edge,
        image_ops::crop_float_plane_to_recipe_framing,
        transform::PixelSize,
    },
    color_science::photo_encoder::PhotoDeliveryFormat,
    constants::{
        LIVE_PREVIEW_GRADED_ONLY_QUALITY, LIVE_PREVIEW_NO_JPEG_QUALITY, LIVE_PREVIEW_SCOPE_MAX_DIM,
        RGB_CHANNELS, Stopwatch,
    },
    cpu_reference::rec2020_science::WorkingSpaceMode,
    cpu_reference_overlays::PreclipGamutSource,
    pipeline::{RgbBuffer, dng_opcode::DngNoiseModel, negative::extract_dng_tiff_orientation},
    presets::{FilmStockId, resolve_active_lut},
    recipe::{FilmRecipe, GamutWarningSpace},
    scopes::encode_rgb_to_bmp,
};

const fn max_cached_dng_preview_sessions() -> usize {
    4
}

const fn min_preview_long_edge_px() -> u32 {
    256
}

const fn min_scrub_long_edge_px() -> u32 {
    128
}

const fn max_preview_long_edge_px() -> u32 {
    1920
}

const fn max_cache_plane_budget_bytes() -> usize {
    30 * 1024 * 1024
}

const fn degrees_per_quarter_turn() -> u32 {
    90
}

/// Handle and resolved upright preview geometry returned by [`open_dng_preview_session`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DngPreviewSessionInfo {
    /// Opaque monotonic session identifier for [`grade_dng_preview_session`] and
    /// [`close_dng_preview_session`].
    pub session_id: u64,
    /// Upright preview width in pixels (clamped to `<= max_long_edge`).
    pub width: u32,
    /// Upright preview height in pixels (clamped to `<= max_long_edge`).
    pub height: u32,
    /// Embedded DNG TIFF orientation applied during decode, in clockwise degrees (`0`, `90`, `180`, `270`).
    pub orientation_degrees: u32,
}

struct CachedScrubPlane {
    max_long_edge: u32,
    width: u32,
    height: u32,
    plane: Vec<[f32; RGB_CHANNELS]>,
}

impl CachedScrubPlane {
    const fn plane_bytes(&self) -> usize {
        self.plane.len() * size_of::<[f32; RGB_CHANNELS]>()
    }
}

struct CachedDngPreviewSession {
    width: u32,
    height: u32,
    plane: Vec<[f32; RGB_CHANNELS]>,
    domain: RawPreviewPlaneDomain,
    dng_noise: Option<DngNoiseModel>,
    pre_ca_applied: bool,
    ungraded_full_bmp: OnceLock<Vec<u8>>,
    scrub_plane: Mutex<Option<Arc<CachedScrubPlane>>>,
}

impl CachedDngPreviewSession {
    fn plane_bytes(&self) -> usize {
        let base_bytes = self.plane.len() * size_of::<[f32; RGB_CHANNELS]>();
        let scrub_bytes = self
            .scrub_plane
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .map_or(0, |cached| cached.plane_bytes());
        base_bytes.saturating_add(scrub_bytes)
    }

    fn resolve_scrub_plane(&self, scrub_max_long_edge: u32) -> Option<Arc<CachedScrubPlane>> {
        let full_long_edge = self.width.max(self.height);
        if scrub_max_long_edge == 0 || scrub_max_long_edge >= full_long_edge {
            return None;
        }
        let clamped_edge = scrub_max_long_edge.max(min_scrub_long_edge_px());
        let src_size = PixelSize {
            width: self.width,
            height: self.height,
        };
        let dst_size = fit_long_edge(src_size, clamped_edge);
        if dst_size == src_size || dst_size.width == 0 || dst_size.height == 0 {
            return None;
        }
        let mut guard = self.scrub_plane.lock().unwrap_or_else(|poisoned| {
            log::warn!("DNG scrub plane mutex was poisoned; recovering");
            poisoned.into_inner()
        });
        if let Some(ref existing) = *guard
            && existing.max_long_edge == clamped_edge
            && existing.width == dst_size.width
            && existing.height == dst_size.height
        {
            return Some(Arc::clone(existing));
        }
        let downscaled = match downsample_float_plane_to_size(&self.plane, src_size, dst_size) {
            Ok(plane) => plane,
            Err(err) => {
                log::warn!(
                    "DNG scrub plane box downscale failed ({err}); using full session plane"
                );
                return None;
            }
        };
        let built = Arc::new(CachedScrubPlane {
            max_long_edge: clamped_edge,
            width: dst_size.width,
            height: dst_size.height,
            plane: downscaled,
        });
        *guard = Some(Arc::clone(&built));
        Some(built)
    }

    fn ungraded_full_bmp(&self) -> &[u8] {
        self.ungraded_full_bmp.get_or_init(|| {
            let ungraded_rgb = render_ungraded_raw_preview_rgb(
                &self.plane,
                PixelSize {
                    width: self.width,
                    height: self.height,
                },
                self.domain,
            );
            encode_rgb_to_bmp(&ungraded_rgb, self.width, self.height)
        })
    }
}

struct LruSessionEntry {
    session_id: u64,
    last_used_seq: u64,
    data: Arc<CachedDngPreviewSession>,
}

static NEXT_DNG_SESSION_ID: AtomicU64 = AtomicU64::new(1);
static ACCESS_SEQ_COUNTER: AtomicU64 = AtomicU64::new(1);
static DNG_PREVIEW_SESSIONS: OnceLock<Mutex<Vec<LruSessionEntry>>> = OnceLock::new();

fn session_cache() -> &'static Mutex<Vec<LruSessionEntry>> {
    DNG_PREVIEW_SESSIONS.get_or_init(|| Mutex::new(Vec::new()))
}

fn lock_sessions() -> std::sync::MutexGuard<'static, Vec<LruSessionEntry>> {
    session_cache().lock().unwrap_or_else(|poisoned| {
        log::warn!("DNG preview session cache mutex was poisoned; recovering");
        poisoned.into_inner()
    })
}

fn evict_lru_for_incoming(entries: &mut Vec<LruSessionEntry>, incoming_bytes: usize) {
    let max_count = max_cached_dng_preview_sessions();
    let max_bytes = max_cache_plane_budget_bytes();
    while !entries.is_empty() {
        let total_bytes: usize = entries.iter().map(|e| e.data.plane_bytes()).sum();
        let count_exceeded = entries.len() >= max_count;
        let budget_exceeded = total_bytes.saturating_add(incoming_bytes) > max_bytes;
        if !count_exceeded && !budget_exceeded {
            break;
        }
        if let Some((lru_idx, _)) = entries
            .iter()
            .enumerate()
            .min_by_key(|(_, entry)| entry.last_used_seq)
        {
            entries.swap_remove(lru_idx);
        } else {
            break;
        }
    }
}

/// Decodes a DNG negative once, applies demosaicing, Stage-3 opcodes, camera color matrix, and
/// embedded TIFF orientation, downscales to fit `max_long_edge` (clamped to `256..=1920`), and
/// caches the resulting `SceneLinearRec2020` preview plane inside a bounded LRU cache (`<= 4`
/// sessions, `< 32 MB`) for zero-redecode Film Lab scrubbing.
///
/// # Errors
///
/// Returns an error string if `dng_bytes` is empty or cannot be decoded/demosaiced.
#[flutter_rust_bridge::frb(sync)]
pub fn open_dng_preview_session(
    dng_bytes: Vec<u8>,
    max_long_edge: u32,
    recipe: FilmRecipe,
) -> Result<DngPreviewSessionInfo, String> {
    if dng_bytes.is_empty() {
        return Err("DNG buffer cannot be empty".to_string());
    }
    let clamped_long_edge =
        max_long_edge.clamp(min_preview_long_edge_px(), max_preview_long_edge_px());
    let sanitized = sanitize_recipe(recipe);
    let embedded_orientation = extract_dng_tiff_orientation(&dng_bytes);
    let orientation_degrees =
        u32::from(embedded_orientation.quarter_turns_cw()) * degrees_per_quarter_turn();

    let decoded = decode_raw_preview_plane(&dng_bytes, &sanitized, clamped_long_edge)
        .map_err(|err| err.to_string())?;
    let width = decoded.size.width;
    let height = decoded.size.height;
    let session_data = Arc::new(CachedDngPreviewSession {
        width,
        height,
        plane: decoded.plane,
        domain: decoded.domain,
        dng_noise: decoded.dng_noise,
        pre_ca_applied: decoded.pre_ca_applied,
        ungraded_full_bmp: OnceLock::new(),
        scrub_plane: Mutex::new(None),
    });
    let incoming_bytes = session_data.plane_bytes();
    let session_id = NEXT_DNG_SESSION_ID.fetch_add(1, Ordering::Relaxed);
    let last_used_seq = ACCESS_SEQ_COUNTER.fetch_add(1, Ordering::Relaxed);

    let mut entries = lock_sessions();
    evict_lru_for_incoming(&mut entries, incoming_bytes);
    entries.push(LruSessionEntry {
        session_id,
        last_used_seq,
        data: session_data,
    });
    drop(entries);

    Ok(DngPreviewSessionInfo {
        session_id,
        width,
        height,
        orientation_degrees,
    })
}

/// Re-grades a cached DNG preview session opened by [`open_dng_preview_session`] directly from
/// its cached linear float plane (GPU when available, CPU fallback otherwise) without re-decoding
/// or re-demosaicing the source DNG.
///
/// Pass `jpeg_quality == 0` for BMP preview + ungraded BMP (no JPEG), `jpeg_quality == 1` for
/// graded-only BMP preview (fastest scrubbing), or `jpeg_quality >= 2` to also encode JPEG bytes.
///
/// # Errors
///
/// Returns an error string if `session_id` is unknown/evicted or JPEG packaging fails.
#[flutter_rust_bridge::frb(sync)]
pub fn grade_dng_preview_session(
    session_id: u64,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    jpeg_quality: u8,
) -> Result<DevelopedPhotoResult, String> {
    grade_dng_preview_session_with_lod(session_id, recipe, stock_id, jpeg_quality, 0)
}

/// Re-grades a cached DNG preview session opened by [`open_dng_preview_session`], optionally
/// grading from a cached downscaled linear scrub plane when `scrub_max_long_edge > 0` and
/// `scrub_max_long_edge < max(session.width, session.height)` so slider pointer-down and
/// pointer-up incur zero DNG re-decode or re-demosaic.
///
/// Pass `scrub_max_long_edge == 0` to grade at full session resolution. Non-preview JPEG exports
/// (`jpeg_quality >= 2`) always grade at full session resolution.
///
/// # Errors
///
/// Returns an error string if `session_id` is unknown/evicted or JPEG packaging fails.
#[flutter_rust_bridge::frb(sync)]
pub fn grade_dng_preview_session_with_lod(
    session_id: u64,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    jpeg_quality: u8,
    scrub_max_long_edge: u32,
) -> Result<DevelopedPhotoResult, String> {
    let start = Stopwatch::start();
    let session = {
        let mut entries = lock_sessions();
        let entry = entries
            .iter_mut()
            .find(|e| e.session_id == session_id)
            .ok_or_else(|| format!("DNG preview session {session_id} not found or evicted"))?;
        entry.last_used_seq = ACCESS_SEQ_COUNTER.fetch_add(1, Ordering::Relaxed);
        Arc::clone(&entry.data)
    };

    let sanitized = sanitize_recipe(recipe);
    let edit_crop = crate::preview_buffer::active_edit_crop_factor();
    let is_live_preview = jpeg_quality == LIVE_PREVIEW_NO_JPEG_QUALITY
        || jpeg_quality == LIVE_PREVIEW_GRADED_ONLY_QUALITY;
    let skip_ungraded_bmp = jpeg_quality == LIVE_PREVIEW_GRADED_ONLY_QUALITY;
    let grading_recipe = if is_live_preview {
        sanitized.for_live_preview()
    } else {
        sanitized.without_framing_matte()
    };

    if is_live_preview {
        crate::workload_priority::note_live_preview_frame();
    }
    let scrub_arc = if is_live_preview {
        session.resolve_scrub_plane(scrub_max_long_edge)
    } else {
        None
    };
    let (base_plane, base_w, base_h, using_scrub_plane) = match scrub_arc.as_deref() {
        Some(scrub) => (scrub.plane.as_slice(), scrub.width, scrub.height, true),
        None => (
            session.plane.as_slice(),
            session.width,
            session.height,
            false,
        ),
    };
    let (framed_w, framed_h, framed_plane_cow) =
        crop_float_plane_to_recipe_framing(base_plane, base_w, base_h, &sanitized, edit_crop);

    let lut_arc = resolve_active_lut(stock_id).map(|l| l.floats);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);

    let ungraded_for_export = if is_live_preview {
        None
    } else {
        Some(RgbBuffer {
            width: framed_w,
            height: framed_h,
            pixels: render_ungraded_raw_preview_rgb(
                &framed_plane_cow,
                PixelSize {
                    width: framed_w,
                    height: framed_h,
                },
                session.domain,
            ),
        })
    };
    let ungraded_bmp_bytes = if !is_live_preview || skip_ungraded_bmp {
        Vec::new()
    } else if !using_scrub_plane && framed_w == session.width && framed_h == session.height {
        session.ungraded_full_bmp().to_vec()
    } else {
        let ungraded_pixels = render_ungraded_raw_preview_rgb(
            &framed_plane_cow,
            PixelSize {
                width: framed_w,
                height: framed_h,
            },
            session.domain,
        );
        encode_rgb_to_bmp(&ungraded_pixels, framed_w, framed_h)
    };

    let needs_preclip_gamut = is_live_preview
        && sanitized.has_any_monitoring_overlay()
        && sanitized.gamut_warning_space != GamutWarningSpace::Off;
    let (mut graded_pixels, execution_backend, retained_plane) = match session.domain {
        RawPreviewPlaneDomain::SceneLinearRec2020 => {
            let (px, backend) = grade_scene_linear_dng_preview_plane(
                &framed_plane_cow,
                (framed_w, framed_h),
                &grading_recipe,
                lut_slice,
                stock_id,
                session.dng_noise,
                session.pre_ca_applied,
            );
            (px, backend, needs_preclip_gamut.then_some(framed_plane_cow))
        }
        RawPreviewPlaneDomain::DisplaySrgb if needs_preclip_gamut => {
            let (px, backend) = grade_display_srgb_dng_preview_plane(
                Cow::Borrowed(framed_plane_cow.as_ref()),
                (framed_w, framed_h),
                &grading_recipe,
                lut_slice,
                stock_id,
                session.dng_noise,
                session.pre_ca_applied,
            );
            (px, backend, Some(framed_plane_cow))
        }
        RawPreviewPlaneDomain::DisplaySrgb => {
            let (px, backend) = grade_display_srgb_dng_preview_plane(
                framed_plane_cow,
                (framed_w, framed_h),
                &grading_recipe,
                lut_slice,
                stock_id,
                session.dng_noise,
                session.pre_ca_applied,
            );
            (px, backend, None)
        }
    };

    if !is_live_preview {
        let developed = DevelopedImage::from_full(
            RgbBuffer {
                width: framed_w,
                height: framed_h,
                pixels: graded_pixels,
            },
            ungraded_for_export.unwrap_or_else(|| RgbBuffer {
                width: 0,
                height: 0,
                pixels: Vec::new(),
            }),
            execution_backend,
        );
        return package_developed_photo_with_delivery(
            developed,
            PhotoPackageTarget {
                recipe: &sanitized,
                stock_id,
                format: PhotoDeliveryFormat::Jpeg,
                quality: jpeg_quality,
                dng_bytes: None,
                capture_time: None,
                user_caption: None,
                crop_factor: edit_crop,
            },
            start,
        );
    }

    let scopes = compute_viewfinder_scopes_for_recipe(
        &graded_pixels,
        framed_w,
        framed_h,
        &sanitized,
        LIVE_PREVIEW_SCOPE_MAX_DIM,
    );
    let working_space = match session.domain {
        RawPreviewPlaneDomain::SceneLinearRec2020 => WorkingSpaceMode::SceneLinearRec2020,
        RawPreviewPlaneDomain::DisplaySrgb => WorkingSpaceMode::LegacySrgb,
    };
    let preclip_source = match retained_plane.as_deref() {
        Some(plane) => PreclipGamutSource::FloatPlane {
            plane,
            working_space,
        },
        None => PreclipGamutSource::None,
    };
    apply_preview_overlays_if_enabled(
        &mut graded_pixels,
        preclip_source,
        None,
        framed_w,
        framed_h,
        &sanitized,
    );
    let preview_bmp_bytes = encode_rgb_to_bmp(&graded_pixels, framed_w, framed_h);

    Ok(DevelopedPhotoResult {
        width: framed_w,
        height: framed_h,
        jpeg_bytes: Vec::new(),
        preview_bmp_bytes,
        ungraded_bmp_bytes,
        dng_bytes: None,
        scopes,
        execution_backend,
        processing_time_ms: start.elapsed_ms(),
    })
}

/// Closes and evicts a cached DNG preview session, freeing its float plane immediately.
///
/// Returns `true` if `session_id` was active and removed, or `false` if already closed/evicted.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn close_dng_preview_session(session_id: u64) -> bool {
    let mut entries = lock_sessions();
    if let Some(pos) = entries.iter().position(|e| e.session_id == session_id) {
        entries.swap_remove(pos);
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{api::export_synthetic_raw_dng, scopes::SyntheticScenePreset};

    static TEST_CACHE_LOCK: Mutex<()> = Mutex::new(());

    fn make_test_dng(width: u32, height: u32) -> Vec<u8> {
        export_synthetic_raw_dng(
            SyntheticScenePreset::ColorCheckerStudio,
            width,
            height,
            200,
            1.0 / 125.0,
            1.2,
        )
        .expect("synthetic DNG")
    }

    #[test]
    fn open_grade_and_close_dng_preview_session_reuses_plane_across_recipes() {
        let _guard = TEST_CACHE_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dng = make_test_dng(64, 48);
        let base_recipe = FilmRecipe::default();
        let info = open_dng_preview_session(dng, 512, base_recipe.clone()).expect("open session");
        assert!(info.session_id > 0);
        assert_eq!((info.width, info.height), (64, 48));
        assert_eq!(info.orientation_degrees, 0);

        let neutral = grade_dng_preview_session(
            info.session_id,
            base_recipe.clone(),
            Some(FilmStockId::Standard),
            LIVE_PREVIEW_NO_JPEG_QUALITY,
        )
        .expect("grade neutral");
        assert_eq!((neutral.width, neutral.height), (64, 48));
        assert_eq!(neutral.jpeg_bytes, Vec::<u8>::new());
        assert!(neutral.preview_bmp_bytes.starts_with(b"BM"));
        assert!(neutral.ungraded_bmp_bytes.starts_with(b"BM"));

        let warm = FilmRecipe {
            exposure_compensation: 1.2,
            saturation: 0.0,
            ..base_recipe
        };
        let mono_scrub = grade_dng_preview_session(
            info.session_id,
            warm,
            Some(FilmStockId::ClassicBw),
            LIVE_PREVIEW_GRADED_ONLY_QUALITY,
        )
        .expect("grade mono scrub");
        assert_eq!(mono_scrub.ungraded_bmp_bytes, Vec::<u8>::new());
        assert!(mono_scrub.preview_bmp_bytes.starts_with(b"BM"));
        assert_ne!(neutral.preview_bmp_bytes, mono_scrub.preview_bmp_bytes);

        let jpeg_out = grade_dng_preview_session(info.session_id, FilmRecipe::default(), None, 88)
            .expect("grade jpeg");
        assert!(jpeg_out.jpeg_bytes.starts_with(&[0xFF, 0xD8]));

        assert!(close_dng_preview_session(info.session_id));
        assert!(!close_dng_preview_session(info.session_id));
        assert!(
            grade_dng_preview_session(
                info.session_id,
                FilmRecipe::default(),
                None,
                LIVE_PREVIEW_GRADED_ONLY_QUALITY
            )
            .is_err()
        );
    }

    #[test]
    fn dng_preview_session_lru_evicts_least_recently_used_beyond_four_sessions() {
        let _guard = TEST_CACHE_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        lock_sessions().clear();
        let dng = make_test_dng(32, 24);
        let recipe = FilmRecipe::default();
        let mut ids = Vec::new();
        for _ in 0..4 {
            let info = open_dng_preview_session(dng.clone(), 256, recipe.clone()).expect("open");
            ids.push(info.session_id);
        }
        // Touch ids[0] so ids[1] becomes the least-recently-used session.
        let _touched = grade_dng_preview_session(
            ids[0],
            recipe.clone(),
            None,
            LIVE_PREVIEW_GRADED_ONLY_QUALITY,
        )
        .expect("touch id 0");
        let fifth = open_dng_preview_session(dng, 256, recipe.clone()).expect("open 5th");

        // ids[1] should have been evicted while ids[0] and fifth remain alive.
        assert!(
            grade_dng_preview_session(
                ids[1],
                recipe.clone(),
                None,
                LIVE_PREVIEW_GRADED_ONLY_QUALITY
            )
            .is_err()
        );
        assert!(
            grade_dng_preview_session(
                ids[0],
                recipe.clone(),
                None,
                LIVE_PREVIEW_GRADED_ONLY_QUALITY
            )
            .is_ok()
        );
        assert!(
            grade_dng_preview_session(
                fifth.session_id,
                recipe,
                None,
                LIVE_PREVIEW_GRADED_ONLY_QUALITY
            )
            .is_ok()
        );

        for id in [ids[0], ids[2], ids[3], fifth.session_id] {
            assert!(close_dng_preview_session(id));
        }
    }

    #[test]
    fn grade_dng_preview_session_with_lod_caches_half_res_scrub_plane_without_reopen() {
        let _guard = TEST_CACHE_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dng = make_test_dng(320, 240);
        let base_recipe = FilmRecipe::default();
        let info = open_dng_preview_session(dng, 512, base_recipe.clone()).expect("open 320x240");
        assert_eq!((info.width, info.height), (320, 240));

        let scrub1 = grade_dng_preview_session_with_lod(
            info.session_id,
            base_recipe.clone(),
            Some(FilmStockId::Golden200),
            LIVE_PREVIEW_GRADED_ONLY_QUALITY,
            160,
        )
        .expect("grade scrub tick 1");
        assert_eq!((scrub1.width, scrub1.height), (160, 120));

        let scrub_ptr_1 = {
            let entries = lock_sessions();
            let entry = entries
                .iter()
                .find(|e| e.session_id == info.session_id)
                .expect("session cached");
            let cached = entry
                .data
                .scrub_plane
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            Arc::as_ptr(cached.as_ref().expect("scrub plane cached")) as usize
        };

        let scrub2 = grade_dng_preview_session_with_lod(
            info.session_id,
            FilmRecipe {
                exposure_compensation: 0.75,
                ..base_recipe.clone()
            },
            Some(FilmStockId::Golden200),
            LIVE_PREVIEW_GRADED_ONLY_QUALITY,
            160,
        )
        .expect("grade scrub tick 2");
        assert_eq!((scrub2.width, scrub2.height), (160, 120));
        assert_ne!(scrub1.preview_bmp_bytes, scrub2.preview_bmp_bytes);

        let scrub_ptr_2 = {
            let entries = lock_sessions();
            let entry = entries
                .iter()
                .find(|e| e.session_id == info.session_id)
                .expect("session cached");
            let cached = entry
                .data
                .scrub_plane
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            Arc::as_ptr(cached.as_ref().expect("scrub plane reused")) as usize
        };
        assert_eq!(
            scrub_ptr_1, scrub_ptr_2,
            "second scrub tick at identical scrub_max_long_edge must reuse cached plane Arc"
        );

        let released = grade_dng_preview_session_with_lod(
            info.session_id,
            base_recipe,
            Some(FilmStockId::Golden200),
            LIVE_PREVIEW_NO_JPEG_QUALITY,
            0,
        )
        .expect("pointer-up full session grade without reopen");
        assert_eq!((released.width, released.height), (320, 240));
        assert!(released.ungraded_bmp_bytes.starts_with(b"BM"));
        assert!(close_dng_preview_session(info.session_id));
    }

    #[test]
    fn open_dng_preview_session_rejects_empty_buffer() {
        assert!(open_dng_preview_session(Vec::new(), 512, FilmRecipe::default()).is_err());
    }
}
