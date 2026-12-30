//! Shared native preview RGB buffer pool and decoded photo cache (`S20.12`).
//!
//! Eliminates per-frame buffer allocations and cross-language copies between
//! Android Camera2 (`YuvPreviewConverter` / JNI) and the Rust grading / scope /
//! AF tracking pipeline, as well as repeated image decoding during interactive
//! Darkroom / Film Lab slider scrubbing.

use std::{
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread::ThreadId,
};

use crate::{
    capture::{
        develop::{
            RawPreviewPlaneDomain, decode_raw_preview_plane,
            downsample::downsample_float_plane_to_size, downsample_rgb_buffer,
            encode_preview_thumbnail, render_ungraded_raw_preview_rgb,
        },
        error::CaptureError,
        exif_xmp::{
            CaptureTimestamp, PhotoExifMetadata, extract_capture_timestamp_from_photo,
            extract_gps_from_photo_xmp, extract_user_caption_from_photo_xmp,
            overlay_source_bytes_capture_exif,
        },
        finishing::{PREVIEW_LONG_EDGE_PX, fit_long_edge},
        image_ops::{
            convert_display_p3_rgb8_to_srgb_in_place, decode_display_p3_rgb8_to_display_rec2020,
            decode_encoded_image_raw_rgb8, extract_exif_orientation, rgb_size,
        },
        transform::{PixelRect, PixelSize},
    },
    constants::RGB_CHANNELS,
    pipeline::dng_opcode::DngNoiseModel,
    recipe::FilmRecipe,
};

const MAX_POOL_BUFFERS: usize = 4;

/// Maximum digital crop factor supported by Darkroom / Film Lab non-destructive crop editing.
pub const MAX_EDIT_CROP_FACTOR: f32 = 8.0;

static HAS_CUSTOM_EDIT_CROP: AtomicBool = AtomicBool::new(false);
static EDIT_CROP_FACTORS: OnceLock<Mutex<Vec<(ThreadId, f32)>>> = OnceLock::new();

fn edit_crop_factors() -> &'static Mutex<Vec<(ThreadId, f32)>> {
    EDIT_CROP_FACTORS.get_or_init(|| Mutex::new(Vec::new()))
}

fn apply_active_edit_crop_factor(crop_factor: f32) -> f32 {
    let min_crop = crate::capture::finishing::MIN_CROP_FACTOR;
    let clamped = if crop_factor.is_finite() {
        crop_factor.clamp(min_crop, MAX_EDIT_CROP_FACTOR)
    } else {
        min_crop
    };
    let tid = std::thread::current().id();
    let mut table = edit_crop_factors()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if (clamped - min_crop).abs() <= f32::EPSILON {
        table.retain(|(entry_tid, _)| *entry_tid != tid);
        if table.is_empty() {
            HAS_CUSTOM_EDIT_CROP.store(false, Ordering::Release);
        }
    } else {
        if let Some((_, value)) = table.iter_mut().find(|(entry_tid, _)| *entry_tid == tid) {
            *value = clamped;
        } else {
            table.push((tid, clamped));
        }
        HAS_CUSTOM_EDIT_CROP.store(true, Ordering::Release);
    }
    clamped
}

/// Sets the active Darkroom / Film Lab non-destructive digital crop factor (`1.0..=8.0`) on the
/// current isolate/worker thread and returns the sanitized value.
#[must_use]
pub fn set_active_edit_crop_factor(crop_factor: f32) -> f32 {
    apply_active_edit_crop_factor(crop_factor)
}

/// RAII scope guard that sets the calling thread's Darkroom / Film Lab digital crop factor on
/// entry and restores the prior thread-local crop factor when dropped (including on early `Err`).
#[derive(Debug)]
pub struct ActiveEditCropGuard {
    previous: f32,
    applied: f32,
}

impl ActiveEditCropGuard {
    /// Enters a scoped digital crop factor (`1.0..=8.0`) on the calling thread and restores the
    /// prior crop factor on [`Drop`].
    #[must_use = "dropping ActiveEditCropGuard immediately restores the previous edit crop factor"]
    pub fn enter(crop_factor: f32) -> Self {
        let previous = active_edit_crop_factor();
        let applied = apply_active_edit_crop_factor(crop_factor);
        Self { previous, applied }
    }

    /// Returns the sanitized crop factor applied when this guard entered scope.
    #[must_use]
    pub const fn applied(&self) -> f32 {
        self.applied
    }
}

impl Drop for ActiveEditCropGuard {
    fn drop(&mut self) {
        let restored = apply_active_edit_crop_factor(self.previous);
        debug_assert!((restored - self.previous).abs() <= f32::EPSILON);
    }
}

/// Reads the active Darkroom / Film Lab digital crop factor (`1.0..=8.0`).
#[must_use]
pub fn active_edit_crop_factor() -> f32 {
    let min_crop = crate::capture::finishing::MIN_CROP_FACTOR;
    if !HAS_CUSTOM_EDIT_CROP.load(Ordering::Acquire) {
        return min_crop;
    }
    let tid = std::thread::current().id();
    let table = edit_crop_factors()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    table
        .iter()
        .find_map(|(entry_tid, value)| (*entry_tid == tid).then_some(*value))
        .unwrap_or(min_crop)
}

#[derive(Default)]
struct NativePreviewPool {
    latest: Option<(u32, u32, Arc<Vec<u8>>)>,
    pool: Vec<Arc<Vec<u8>>>,
}

static NATIVE_PREVIEW_POOL: OnceLock<Mutex<NativePreviewPool>> = OnceLock::new();

#[cfg(test)]
pub(crate) static NATIVE_PREVIEW_TEST_LOCK: Mutex<()> = Mutex::new(());

fn preview_pool() -> &'static Mutex<NativePreviewPool> {
    NATIVE_PREVIEW_POOL.get_or_init(|| Mutex::new(NativePreviewPool::default()))
}

/// Publishes the latest converted camera preview RGB8 frame directly into Rust native memory,
/// reusing pooled `Vec<u8>` allocations whenever `Arc::strong_count == 1`.
pub fn update_native_preview_rgb(src: &[u8], width: u32, height: u32) {
    let Some(expected_len) = rgb_len(width, height) else {
        return;
    };
    if src.len() < expected_len {
        return;
    }
    update_native_preview_with(width, height, |dst| {
        dst.copy_from_slice(&src[..expected_len]);
    });
}

fn rgb_len(width: u32, height: u32) -> Option<usize> {
    if width == 0 || height == 0 {
        return None;
    }
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
}

/// Publishes a new preview frame by letting `fill` write `width * height * 3` RGB8 bytes
/// straight into a pooled buffer (no intermediate copy). Returns `false` for invalid sizes.
pub fn update_native_preview_with(width: u32, height: u32, fill: impl FnOnce(&mut [u8])) -> bool {
    let Some(expected_len) = rgb_len(width, height) else {
        return false;
    };
    // Grab (or allocate) an exclusively-owned buffer without holding the lock while filling.
    // Keep `guard.latest` intact while `fill` runs so concurrent live-preview readers never see
    // a transient empty slot across a preview resolution step change.
    let mut buffer: Arc<Vec<u8>> = {
        let mut guard = match preview_pool().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        match guard
            .pool
            .iter()
            .position(|buf| Arc::strong_count(buf) == 1)
        {
            Some(idx) => guard.pool.swap_remove(idx),
            None => Arc::new(Vec::with_capacity(expected_len)),
        }
    };
    {
        let vec = Arc::make_mut(&mut buffer);
        vec.resize(expected_len, 0);
        fill(vec.as_mut_slice());
    }
    let mut guard = match preview_pool().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    if guard.pool.len() < MAX_POOL_BUFFERS {
        guard.pool.push(Arc::clone(&buffer));
    }
    guard.latest = Some((width, height, buffer));
    true
}

/// Returns a zero-copy [`Arc`] reference to the latest native camera preview RGB8 buffer
/// if its dimensions match `(width, height)`.
#[must_use]
pub fn latest_native_preview_rgb(width: u32, height: u32) -> Option<Arc<Vec<u8>>> {
    let guard = match preview_pool().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    let (lw, lh, buf) = guard.latest.as_ref()?;
    if *lw == width && *lh == height {
        Some(Arc::clone(buf))
    } else {
        None
    }
}

/// Returns a zero-copy [`Arc`] reference to the most recently published native camera preview
/// RGB8 buffer regardless of its dimensions, together with its actual `(width, height)`.
///
/// Used as a race-free fallback when an empty-byte sentinel request arrives with slightly stale
/// dimensions right after the native preview producer stepped resolution (e.g. thermal/adaptive
/// scale transitions), avoiding `RGB buffer size 0` errors.
#[must_use]
pub fn latest_native_preview_rgb_any() -> Option<(u32, u32, Arc<Vec<u8>>)> {
    let guard = match preview_pool().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    let (lw, lh, buf) = guard.latest.as_ref()?;
    Some((*lw, *lh, Arc::clone(buf)))
}

/// Resolves an empty-byte sentinel viewfinder request from the native preview pool, preferring an
/// exact `(width, height)` match and falling back to [`latest_native_preview_rgb_any`] with its
/// true `(width, height)` if the producer stepped resolution mid-flight.
#[must_use]
pub fn resolve_native_preview_or_dims(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
) -> (u32, u32, Option<Arc<Vec<u8>>>) {
    if !rgb_bytes.is_empty() {
        return (width, height, None);
    }
    if let Some(exact) = latest_native_preview_rgb(width, height) {
        return (width, height, Some(exact));
    }
    if let Some((latest_w, latest_h, latest)) = latest_native_preview_rgb_any() {
        return (latest_w, latest_h, Some(latest));
    }
    (width, height, None)
}

type EncodedBytesHash = [u8; blake3::OUT_LEN];

/// Cached upright decoded photo buffers (`sRGB` 8-bit + optional wide-gamut `Display Rec.2020`
/// float plane when the input container embeds a `Display P3` ICC profile), plus precomputed
/// `PREVIEW_LONG_EDGE_PX`-bounded interactive scrub planes so Darkroom slider ticks perform zero
/// full-resolution clones, downsamples, or full-res wide-gamut grades.
#[derive(Debug, Clone)]
pub struct CachedPhotoBuffers {
    pub width: u32,
    pub height: u32,
    pub srgb_pixels: Arc<Vec<u8>>,
    pub wide_gamut_display_rec2020: Option<Arc<Vec<[f32; RGB_CHANNELS]>>>,
    pub preview_width: u32,
    pub preview_height: u32,
    pub srgb_preview: Arc<Vec<u8>>,
    pub wide_gamut_preview_rec2020: Option<Arc<Vec<[f32; RGB_CHANNELS]>>>,
    pub source_exif: Option<PhotoExifMetadata>,
    pub capture_time: Option<CaptureTimestamp>,
    pub user_caption: Option<String>,
    pub is_plain_8bit_p3: bool,
}

struct CachedDecodedPhoto {
    byte_len: usize,
    sample_hash: EncodedBytesHash,
    buffers: CachedPhotoBuffers,
}

static CACHED_DECODED_PHOTO: OnceLock<Mutex<Option<CachedDecodedPhoto>>> = OnceLock::new();

#[cfg(test)]
pub(crate) static CACHED_PHOTO_TEST_LOCK: Mutex<()> = Mutex::new(());

fn decoded_photo_cache() -> &'static Mutex<Option<CachedDecodedPhoto>> {
    CACHED_DECODED_PHOTO.get_or_init(|| Mutex::new(None))
}

fn compute_encoded_bytes_hash(encoded_bytes: &[u8]) -> EncodedBytesHash {
    *blake3::hash(encoded_bytes).as_bytes()
}

fn decode_upright_photo_buffers(encoded_bytes: &[u8]) -> Result<CachedPhotoBuffers, CaptureError> {
    let (raw_buffer, p3_trc) = decode_encoded_image_raw_rgb8(encoded_bytes)?;
    let is_plain_8bit_p3 = p3_trc.is_some() && {
        let header = img_meta::inspect_container(encoded_bytes);
        match header.kind {
            img_meta::ContainerKind::Webp => true,
            img_meta::ContainerKind::Jpeg => {
                !crate::color_science::filmic_hdr::jpeg_has_iso21496_gain_map(encoded_bytes)
            }
            _ => false,
        }
    };
    let mut parsed_exif = PhotoExifMetadata::default();
    let overlaid_exif = overlay_source_bytes_capture_exif(encoded_bytes, &mut parsed_exif);
    if parsed_exif.gps.is_none() {
        parsed_exif.gps = extract_gps_from_photo_xmp(encoded_bytes);
    }
    let source_exif = (overlaid_exif || parsed_exif.gps.is_some()).then_some(parsed_exif);
    let capture_time = extract_capture_timestamp_from_photo(encoded_bytes);
    let user_caption = extract_user_caption_from_photo_xmp(encoded_bytes);

    let orientation = extract_exif_orientation(encoded_bytes);
    let full_region = PixelRect::full(rgb_size(&raw_buffer));
    let mut upright =
        crate::capture::image_ops::crop_and_orient(raw_buffer, full_region, orientation)?;
    let full_size = PixelSize {
        width: upright.width,
        height: upright.height,
    };
    let preview_size = fit_long_edge(full_size, PREVIEW_LONG_EDGE_PX);
    let wide_gamut_display_rec2020 = p3_trc.map(|trc| {
        let plane = decode_display_p3_rgb8_to_display_rec2020(&upright.pixels, trc);
        convert_display_p3_rgb8_to_srgb_in_place(&mut upright.pixels, trc);
        Arc::new(plane)
    });
    let (precomputed_srgb_preview, wide_gamut_preview_rec2020) = if preview_size == full_size {
        (None, wide_gamut_display_rec2020.as_ref().map(Arc::clone))
    } else {
        let preview_rgb = downsample_rgb_buffer(&upright, preview_size)?;
        let preview_wide = match wide_gamut_display_rec2020.as_ref() {
            Some(full_plane) => Some(Arc::new(downsample_float_plane_to_size(
                full_plane.as_slice(),
                full_size,
                preview_size,
            )?)),
            None => None,
        };
        (Some(Arc::new(preview_rgb.pixels)), preview_wide)
    };
    let srgb_pixels = Arc::new(upright.pixels);
    let srgb_preview = precomputed_srgb_preview.unwrap_or_else(|| Arc::clone(&srgb_pixels));
    Ok(CachedPhotoBuffers {
        width: full_size.width,
        height: full_size.height,
        srgb_pixels,
        wide_gamut_display_rec2020,
        preview_width: preview_size.width,
        preview_height: preview_size.height,
        srgb_preview,
        wide_gamut_preview_rec2020,
        source_exif,
        capture_time,
        user_caption,
        is_plain_8bit_p3,
    })
}

/// Decodes `encoded_bytes` to upright `sRGB` 8-bit pixels AND an optional wide-gamut `Display Rec.2020`
/// float plane (when an embedded `Display P3` ICC profile is present), reusing cached [`Arc`]s
/// when `encoded_bytes` matches or is empty (`&[]` slider-scrubbing sentinel).
///
/// # Errors
///
/// Returns a [`CaptureError`] if `encoded_bytes` is empty with no cached photo, or if decoding fails.
pub fn decode_or_reuse_cached_photo(
    encoded_bytes: &[u8],
) -> Result<CachedPhotoBuffers, CaptureError> {
    if encoded_bytes.is_empty() {
        let guard = match decoded_photo_cache().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(cached) = guard.as_ref() {
            return Ok(cached.buffers.clone());
        }
        return decode_upright_photo_buffers(encoded_bytes);
    }

    let sample_hash = compute_encoded_bytes_hash(encoded_bytes);
    {
        let guard = match decoded_photo_cache().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(cached) = guard.as_ref()
            && cached.byte_len == encoded_bytes.len()
            && cached.sample_hash == sample_hash
        {
            return Ok(cached.buffers.clone());
        }
    }
    let buffers = decode_upright_photo_buffers(encoded_bytes)?;
    if let Ok(mut guard) = decoded_photo_cache().lock() {
        *guard = Some(CachedDecodedPhoto {
            byte_len: encoded_bytes.len(),
            sample_hash,
            buffers: buffers.clone(),
        });
    }
    Ok(buffers)
}

/// Decodes `encoded_bytes` to an upright RGB8 buffer, or returns a cached [`Arc<Vec<u8>>`]
/// when `encoded_bytes` matches the previously decoded image (or when `encoded_bytes` is empty,
/// signaling reuse of the active cached photo during interactive slider scrubbing).
///
/// # Errors
///
/// Returns a [`CaptureError`] if `encoded_bytes` is empty with no cached photo, or if image
/// decoding fails.
pub fn decode_or_reuse_cached_rgb(
    encoded_bytes: &[u8],
) -> Result<(u32, u32, Arc<Vec<u8>>), CaptureError> {
    decode_or_reuse_cached_photo(encoded_bytes).map(|b| (b.width, b.height, b.srgb_pixels))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PreDemosaicCacheKey {
    black_level: u32,
    dpc_threshold: u32,
    gic_threshold: u32,
    hlrecon_key: (u8, u32, u32, u32),
    lens_shading_r: u32,
    lens_shading_g: u32,
    lens_shading_b: u32,
    capture_sharpening: u32,
    chromatic_aberration_amount: u32,
    auto_lens_correction: bool,
}

#[inline]
fn canonical_f32_bits(value: f32) -> u32 {
    (value + 0.0).to_bits()
}

impl PreDemosaicCacheKey {
    fn from_recipe(recipe: &FilmRecipe) -> Self {
        let sanitized = crate::recipe::sanitize_recipe(recipe.clone());
        Self {
            black_level: canonical_f32_bits(sanitized.black_level),
            dpc_threshold: canonical_f32_bits(sanitized.dpc_threshold),
            gic_threshold: canonical_f32_bits(sanitized.gic_threshold),
            hlrecon_key: sanitized.highlight_reconstruct.cache_key_tuple(),
            lens_shading_r: canonical_f32_bits(sanitized.lens_shading_r),
            lens_shading_g: canonical_f32_bits(sanitized.lens_shading_g),
            lens_shading_b: canonical_f32_bits(sanitized.lens_shading_b),
            capture_sharpening: canonical_f32_bits(sanitized.capture_sharpening),
            chromatic_aberration_amount: canonical_f32_bits(sanitized.chromatic_aberration_amount),
            auto_lens_correction: sanitized.lens_correction.is_auto(),
        }
    }
}

struct CachedDecodedDngFloatPlane {
    byte_len: usize,
    sample_hash: EncodedBytesHash,
    pre_demosaic_key: PreDemosaicCacheKey,
    raw_dng_bytes: Arc<[u8]>,
    width: u32,
    height: u32,
    plane: Arc<Vec<[f32; RGB_CHANNELS]>>,
    domain: RawPreviewPlaneDomain,
    dng_noise: Option<DngNoiseModel>,
    pre_ca_applied: bool,
    ungraded_thumbnail_bytes: Vec<u8>,
}

static CACHED_DECODED_DNG_FLOAT_PLANE: OnceLock<Mutex<Option<CachedDecodedDngFloatPlane>>> =
    OnceLock::new();

#[cfg(test)]
pub(crate) static CACHED_DNG_TEST_LOCK: Mutex<()> = Mutex::new(());

fn decoded_dng_float_plane_cache() -> &'static Mutex<Option<CachedDecodedDngFloatPlane>> {
    CACHED_DECODED_DNG_FLOAT_PLANE.get_or_init(|| Mutex::new(None))
}

/// Dimensions `(width, height)` and shared 32-bit float RGB preview plane for a cached DNG.
pub type CachedDngFloatPreview = (u32, u32, Arc<Vec<[f32; RGB_CHANNELS]>>);

/// Dimensions `(width, height)`, shared 32-bit float RGB preview plane, and the cached compact
/// ungraded JPEG thumbnail bytes.
pub type CachedDngFloatPreviewWithThumbnail = (u32, u32, Arc<Vec<[f32; RGB_CHANNELS]>>, Vec<u8>);

/// Cached DNG preview plane tagged with its [`RawPreviewPlaneDomain`], [`DngNoiseModel`], and
/// optional compact ungraded JPEG thumbnail bytes.
#[derive(Debug, Clone)]
pub struct CachedDngPreview {
    pub width: u32,
    pub height: u32,
    pub plane: Arc<Vec<[f32; RGB_CHANNELS]>>,
    pub domain: RawPreviewPlaneDomain,
    pub dng_noise: Option<DngNoiseModel>,
    pub pre_ca_applied: bool,
    pub ungraded_thumbnail_bytes: Vec<u8>,
}

fn decode_and_cache_dng_preview(
    dng_bytes: &[u8],
    reused_raw_arc: Option<Arc<[u8]>>,
    sample_hash: EncodedBytesHash,
    pre_demosaic_key: PreDemosaicCacheKey,
    recipe: &FilmRecipe,
    include_ungraded_thumbnail: bool,
) -> Result<CachedDngPreview, CaptureError> {
    let decoded = decode_raw_preview_plane(dng_bytes, recipe, PREVIEW_LONG_EDGE_PX)?;
    let ungraded_rgb =
        render_ungraded_raw_preview_rgb(&decoded.plane, decoded.size, decoded.domain);
    let ungraded_thumbnail_bytes =
        encode_preview_thumbnail(&ungraded_rgb, decoded.size.width, decoded.size.height)?;
    let plane = Arc::new(decoded.plane);
    let returned_thumbnail = if !dng_bytes.is_empty()
        && let Ok(mut guard) = decoded_dng_float_plane_cache().lock()
    {
        let out_thumbnail = if include_ungraded_thumbnail {
            ungraded_thumbnail_bytes.clone()
        } else {
            Vec::new()
        };
        let raw_dng_bytes = reused_raw_arc.unwrap_or_else(|| Arc::from(dng_bytes));
        *guard = Some(CachedDecodedDngFloatPlane {
            byte_len: dng_bytes.len(),
            sample_hash,
            pre_demosaic_key,
            raw_dng_bytes,
            width: decoded.size.width,
            height: decoded.size.height,
            plane: Arc::clone(&plane),
            domain: decoded.domain,
            dng_noise: decoded.dng_noise,
            pre_ca_applied: decoded.pre_ca_applied,
            ungraded_thumbnail_bytes,
        });
        out_thumbnail
    } else if include_ungraded_thumbnail {
        ungraded_thumbnail_bytes
    } else {
        Vec::new()
    };
    Ok(CachedDngPreview {
        width: decoded.size.width,
        height: decoded.size.height,
        plane,
        domain: decoded.domain,
        dng_noise: decoded.dng_noise,
        pre_ca_applied: decoded.pre_ca_applied,
        ungraded_thumbnail_bytes: returned_thumbnail,
    })
}

/// Decodes and demosaics `dng_bytes` into a domain-tagged [`CachedDngPreview`] (`SceneLinearRec2020`
/// for calibrated camera & `LinearRaw` DNGs, `DisplaySrgb` for uncalibrated mosaics), reusing the
/// cached plane when `dng_bytes` (or `&[]`) and all 6 pre-demosaic sensor parameters match.
///
/// # Errors
///
/// Returns a [`CaptureError`] if decoding or demosaicing fails.
pub fn decode_or_reuse_cached_dng_preview(
    dng_bytes: &[u8],
    recipe: &FilmRecipe,
    include_ungraded_thumbnail: bool,
) -> Result<CachedDngPreview, CaptureError> {
    let pre_demosaic_key = PreDemosaicCacheKey::from_recipe(recipe);
    if dng_bytes.is_empty() {
        let cached_raw = {
            let guard = match decoded_dng_float_plane_cache().lock() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            if let Some(cached) = guard.as_ref() {
                if cached.pre_demosaic_key == pre_demosaic_key {
                    let ungraded_thumbnail_bytes = if include_ungraded_thumbnail {
                        cached.ungraded_thumbnail_bytes.clone()
                    } else {
                        Vec::new()
                    };
                    return Ok(CachedDngPreview {
                        width: cached.width,
                        height: cached.height,
                        plane: Arc::clone(&cached.plane),
                        domain: cached.domain,
                        dng_noise: cached.dng_noise,
                        pre_ca_applied: cached.pre_ca_applied,
                        ungraded_thumbnail_bytes,
                    });
                }
                Some((Arc::clone(&cached.raw_dng_bytes), cached.sample_hash))
            } else {
                None
            }
        };
        if let Some((raw_arc, sample_hash)) = cached_raw {
            return decode_and_cache_dng_preview(
                &raw_arc,
                Some(Arc::clone(&raw_arc)),
                sample_hash,
                pre_demosaic_key,
                recipe,
                include_ungraded_thumbnail,
            );
        }
        return decode_and_cache_dng_preview(
            dng_bytes,
            None,
            [0_u8; blake3::OUT_LEN],
            pre_demosaic_key,
            recipe,
            include_ungraded_thumbnail,
        );
    }

    let sample_hash = compute_encoded_bytes_hash(dng_bytes);
    let reused_raw_arc = {
        let guard = match decoded_dng_float_plane_cache().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(cached) = guard.as_ref()
            && cached.byte_len == dng_bytes.len()
            && cached.sample_hash == sample_hash
        {
            if cached.pre_demosaic_key == pre_demosaic_key {
                let ungraded_thumbnail_bytes = if include_ungraded_thumbnail {
                    cached.ungraded_thumbnail_bytes.clone()
                } else {
                    Vec::new()
                };
                return Ok(CachedDngPreview {
                    width: cached.width,
                    height: cached.height,
                    plane: Arc::clone(&cached.plane),
                    domain: cached.domain,
                    dng_noise: cached.dng_noise,
                    pre_ca_applied: cached.pre_ca_applied,
                    ungraded_thumbnail_bytes,
                });
            }
            Some(Arc::clone(&cached.raw_dng_bytes))
        } else {
            None
        }
    };
    decode_and_cache_dng_preview(
        dng_bytes,
        reused_raw_arc,
        sample_hash,
        pre_demosaic_key,
        recipe,
        include_ungraded_thumbnail,
    )
}

/// Decodes and demosaics `dng_bytes` to an upright `<= PREVIEW_LONG_EDGE_PX` 32-bit float RGB
/// plane along with the cached ungraded JPEG thumbnail (when `include_ungraded_thumbnail` is `true`, or an
/// empty `Vec` otherwise), reusing the cached plane and thumbnail when `dng_bytes` (or the empty
/// sentinel `&[]`) and all 8 pre-demosaic parameters match.
///
/// # Errors
///
/// Returns a [`CaptureError`] if decoding or demosaicing fails.
pub fn decode_or_reuse_cached_dng_float_plane_with_thumbnail(
    dng_bytes: &[u8],
    recipe: &FilmRecipe,
    include_ungraded_thumbnail: bool,
) -> Result<CachedDngFloatPreviewWithThumbnail, CaptureError> {
    decode_or_reuse_cached_dng_preview(dng_bytes, recipe, include_ungraded_thumbnail)
        .map(|c| (c.width, c.height, c.plane, c.ungraded_thumbnail_bytes))
}

/// Decodes and demosaics `dng_bytes` to an upright `<= PREVIEW_LONG_EDGE_PX` 32-bit float RGB
/// plane, or returns a cached [`Arc<Vec<[f32; RGB_CHANNELS]>>`] when `dng_bytes` and all 8
/// pre-demosaic parameters match the previously decoded DNG during interactive Film Lab scrubbing.
///
/// # Errors
///
/// Returns a [`CaptureError`] if decoding or demosaicing fails.
pub fn decode_or_reuse_cached_dng_float_plane(
    dng_bytes: &[u8],
    recipe: &FilmRecipe,
) -> Result<CachedDngFloatPreview, CaptureError> {
    decode_or_reuse_cached_dng_float_plane_with_thumbnail(dng_bytes, recipe, false)
        .map(|(w, h, plane, _thumbnail)| (w, h, plane))
}

#[cfg(test)]
mod tests;
