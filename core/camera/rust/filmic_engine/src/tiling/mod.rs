//! Tiled GPU & CPU compute planner, `spatial_scale`-aware halo sizing, and ROI tile extraction
//! for high-resolution 48 MP–200 MP RAW/RGB frames (`F-7.1`).
//!
//! Splits frames whose `RGBA_F32` (`16` bytes/pixel) intermediate storage buffers would exceed
//! `max_storage_buffer_binding_size` into overlapping padded output tiles with even-aligned
//! origins (`padded_x % 2 == 0`, `padded_y % 2 == 0`), pairing each output tile with its
//! backprojected source ROI window (`backproject_tile_source_roi`).

mod cpu_stitch;
mod gpu_stitch;

pub use cpu_stitch::{
    cpu_grade_display_rec2020_plane_tiled_with_limit_reference,
    cpu_grade_float_plane_tiled_with_limit_reference, cpu_grade_rgb_tiled_with_limit_reference,
    cpu_grade_scene_rec2020_plane_tiled_with_limit_reference,
};

use crate::{
    color_science::MultiscalePyramidConfig,
    constants::{
        BYTES_PER_U16, DEMOSAIC_HALO_RADIUS, DENOISE_HALO_RADIUS,
        DESKTOP_MAX_STORAGE_BUFFER_BINDING_SIZE, MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
        PYRAMID_6_OCTAVES, PYRAMID_L5_FIR_HALO_PX, PYRAMID_L6_FIR_HALO_PX, PYRAMID_MAX_OCTAVES,
        RGB_CHANNELS, RGBA_CHANNELS, RGBA_F32_BYTES_PER_PIXEL, TILE_WORKGROUP_ALIGNMENT,
        TOTAL_PIPELINE_HALO_RADIUS,
    },
    optics::{BackprojectedSourceRoi, required_source_blur_halo_px, required_spatial_halo_px},
    recipe::FilmRecipe,
};

const PYRAMID_DECIMATION_ALIGN_L4: u32 = 16;
const PYRAMID_DECIMATION_ALIGN_L5: u32 = 32;
const PYRAMID_DECIMATION_ALIGN_L6: u32 = 64;
const PYRAMID_BAYER_EXTRA_PAD_PX: u32 = DEMOSAIC_HALO_RADIUS + DENOISE_HALO_RADIUS + 2;
const MIN_PYRAMID_INTERIOR_AFTER_RESERVE_PX: u32 = 128;
const FALLBACK_MIN_ALIGN_PX: u32 = 2;

const MIN_INTERIOR_STEP: u32 = 2;
const SMALL_TILE_TEST_SIDE_CUTOFF: u32 = 256;
const DISTORTION_ACTIVE_EPS: f32 = 1.0e-6;
const DESQUEEZE_ACTIVE_EPS: f32 = 1.000_1;

/// Computes an 11-point strided FNV-1a hash over host LUT slice data to detect content mutation.
#[must_use]
pub(crate) fn compute_lut_sample_hash(data: &[f32]) -> u64 {
    const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = FNV_OFFSET_BASIS;
    if data.is_empty() {
        return hash;
    }
    let len = data.len();
    let dim_entries = len / RGBA_CHANNELS;
    let mut dim = 1_usize;
    while (dim + 1).saturating_pow(3) <= dim_entries {
        dim += 1;
    }
    let indices: [usize; 11] = if dim >= 2 && dim * dim * dim * RGBA_CHANNELS <= len {
        let max_c = dim - 1;
        let corner_idx = |r: usize, g: usize, b: usize| ((b * dim + g) * dim + r) * RGBA_CHANNELS;
        let mid = dim / 2;
        [
            corner_idx(0, 0, 0),
            corner_idx(max_c, 0, 0),
            corner_idx(0, max_c, 0),
            corner_idx(max_c, max_c, 0),
            corner_idx(0, 0, max_c),
            corner_idx(max_c, 0, max_c),
            corner_idx(0, max_c, max_c),
            corner_idx(max_c, max_c, max_c),
            corner_idx(mid, mid, mid),
            len / RGBA_CHANNELS,
            len.saturating_sub(1),
        ]
    } else {
        [
            0,
            len / 10,
            len / 5,
            (len * 3) / 10,
            (len * 2) / 5,
            len / 2,
            (len * 3) / 5,
            (len * 7) / 10,
            (len * 4) / 5,
            (len * 9) / 10,
            len.saturating_sub(1),
        ]
    };
    for idx in indices {
        if idx < len {
            let bits = u64::from(data[idx].to_bits());
            hash = (hash ^ bits).wrapping_mul(FNV_PRIME);
        }
    }
    hash
}

/// Identity of a host LUT slice (start address, element count, and sample hash) used to reuse its GPU upload safely.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct LutSliceKey {
    pub(crate) address: usize,
    pub(crate) len: usize,
    pub(crate) sample_hash: u64,
}

impl LutSliceKey {
    #[must_use]
    pub(crate) fn of(data: &[f32]) -> Self {
        let sample_hash = compute_lut_sample_hash(data);
        Self {
            address: data.as_ptr() as usize,
            len: data.len(),
            sample_hash,
        }
    }
}

/// Geometry of a single tile within a [`TileGridPlan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileRect {
    /// Full-frame X origin of the valid non-overlapping interior region.
    pub interior_x: u32,
    /// Full-frame Y origin of the valid non-overlapping interior region.
    pub interior_y: u32,
    /// Width of the valid non-overlapping interior region.
    pub interior_w: u32,
    /// Height of the valid non-overlapping interior region.
    pub interior_h: u32,
    /// Full-frame X origin of the halo-padded output tile (always even: `padded_x % 2 == 0`).
    pub padded_x: u32,
    /// Full-frame Y origin of the halo-padded output tile (always even: `padded_y % 2 == 0`).
    pub padded_y: u32,
    /// Width of the halo-padded tile dispatched to the GPU/CPU grader.
    pub padded_w: u32,
    /// Height of the halo-padded tile dispatched to the GPU/CPU grader.
    pub padded_h: u32,
}

impl TileRect {
    /// Returns the byte size of this tile's `RGBA_F32` (`16` bytes/pixel) GPU storage buffer.
    #[must_use]
    pub const fn rgba_f32_buffer_bytes(&self) -> u64 {
        (self.padded_w as u64)
            .saturating_mul(self.padded_h as u64)
            .saturating_mul(RGBA_F32_BYTES_PER_PIXEL)
    }
}

/// Complete tiling partition of a `frame_width × frame_height` frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileGridPlan {
    /// Full-frame width in pixels.
    pub frame_width: u32,
    /// Full-frame height in pixels.
    pub frame_height: u32,
    /// Maximum padded tile dimension (`padded_w <= max_tile_side` and `padded_h <= max_tile_side`).
    pub max_tile_side: u32,
    /// Even-rounded spatial halo radius (`(halo_radius + 1) & !1`).
    pub halo_radius: u32,
    /// Row-major list of tiles partitioning `frame_width × frame_height`.
    pub tiles: Vec<TileRect>,
}

/// Target device class controlling single-submission GPU compute dispatch budgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComputeTargetPlatform {
    /// Mobile `SoC` GPUs (`Android` Mali/Adreno, `iOS` Apple GPU) subject to ~2 s GPU hang
    /// watchdogs and unified-memory pressure.
    Mobile,
    /// Desktop / workstation GPUs (`Linux`, `macOS`, `Windows`, `wasm32`).
    Desktop,
}

impl ComputeTargetPlatform {
    /// Returns the compile-time target platform for the running binary.
    #[must_use]
    pub const fn current() -> Self {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            Self::Mobile
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            Self::Desktop
        }
    }

    /// Returns the platform single-dispatch `RGBA_F32` storage binding ceiling in bytes.
    #[must_use]
    pub const fn max_single_dispatch_binding_bytes(self) -> u64 {
        match self {
            Self::Mobile => MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
            Self::Desktop => DESKTOP_MAX_STORAGE_BUFFER_BINDING_SIZE,
        }
    }
}

/// Computes the effective per-dispatch `RGBA_F32` storage binding limit in bytes for a given
/// adapter capability pair `(max_storage_buffer_range, max_buffer_size)` and
/// [`ComputeTargetPlatform`].
///
/// Enforces [`MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES`] (`128 MiB` = `8,388,608` pixels) on
/// [`ComputeTargetPlatform::Mobile`] (bounded by device limits) so 12 MP (`4000×3000`) and 50 MP
/// captures split into `4–6` balanced watchdog-safe multi-submission tiles while `1080p`/`3000×1107`
/// stay untiled and [`ComputeTargetPlatform::Desktop`] scales up to
/// [`DESKTOP_MAX_STORAGE_BUFFER_BINDING_SIZE`] (`256 MiB`) bounded by adapter hardware limits.
#[must_use]
pub const fn effective_storage_binding_limit_for_platform(
    max_storage_buffer_range: u64,
    max_buffer_size: u64,
    platform: ComputeTargetPlatform,
) -> u64 {
    let platform_cap = platform.max_single_dispatch_binding_bytes();
    let device_cap = if max_storage_buffer_range < max_buffer_size {
        max_storage_buffer_range
    } else {
        max_buffer_size
    };
    let bounded = if device_cap < platform_cap {
        device_cap
    } else {
        platform_cap
    };
    if bounded < 1 { 1 } else { bounded }
}

/// Bounds a mobile per-dispatch `RGBA_F32` storage binding ceiling to
/// [`crate::constants::MOBILE_LIVE_VIEWFINDER_MAX_DISPATCH_BINDING_BYTES`] (`48 MiB`) while the
/// live camera viewfinder is actively rendering so capture submissions interleave without hitting
/// `500 ms` preview fence timeouts. Preserves the full `base_limit` (`128 MiB` mobile / `256 MiB`
/// desktop) whenever the viewfinder is idle (Darkroom or backgrounded) or on desktop.
#[must_use]
pub const fn cap_binding_limit_for_live_viewfinder(
    base_limit: u64,
    platform: ComputeTargetPlatform,
    live_viewfinder_active: bool,
) -> u64 {
    let live_cap = crate::constants::MOBILE_LIVE_VIEWFINDER_MAX_DISPATCH_BINDING_BYTES;
    if matches!(platform, ComputeTargetPlatform::Mobile)
        && live_viewfinder_active
        && base_limit > live_cap
    {
        live_cap
    } else {
        base_limit
    }
}

/// Returns `true` when a full-frame `RGBA_F32` storage buffer exceeds `max_storage_buffer_binding_size`.
#[must_use]
pub const fn requires_tiling(
    width: u32,
    height: u32,
    max_storage_buffer_binding_size: u64,
) -> bool {
    let total_bytes = (width as u64)
        .saturating_mul(height as u64)
        .saturating_mul(RGBA_F32_BYTES_PER_PIXEL);
    total_bytes > max_storage_buffer_binding_size
}

/// Pure policy helper deciding whether a `width × height` dispatch must be tiled for the given
/// adapter hardware limits and [`ComputeTargetPlatform`].
#[must_use]
pub const fn requires_tiling_for_platform(
    width: u32,
    height: u32,
    max_storage_buffer_range: u64,
    max_buffer_size: u64,
    platform: ComputeTargetPlatform,
) -> bool {
    let limit = effective_storage_binding_limit_for_platform(
        max_storage_buffer_range,
        max_buffer_size,
        platform,
    );
    requires_tiling(width, height, limit)
}

pub(crate) fn has_warped_uv_budget_expansion(recipe: &FilmRecipe) -> bool {
    let desqueeze = recipe.desqueeze_ratio;
    desqueeze.factor() > DESQUEEZE_ACTIVE_EPS
        || !recipe.horizon_keystone_config().is_identity()
        || recipe.lens_distortion_amount.abs() > DISTORTION_ACTIVE_EPS
        || recipe.lens_distortion_k2.abs() > DISTORTION_ACTIVE_EPS
        || recipe.chromatic_aberration_amount.abs() > DISTORTION_ACTIVE_EPS
        || recipe.spectral_dispersion_amount > DISTORTION_ACTIVE_EPS
        || recipe.flare_anamorphic_streak > 0.0
        || recipe.flare_ghost_intensity > 0.0
        || recipe.aperture_blades.starburst_ray_count() > 0
}

/// Computes a [`TileGridPlan`] whose padded tiles each fit within `max_storage_buffer_binding_size`
/// at `RGBA_F32` (`16` bytes/pixel), rounding `max_tile_side` down to a multiple of `32` and
/// rounding `halo_radius` up to an even integer so 2×2 RGGB Bayer phase parity is preserved.
#[must_use]
pub fn plan_tiles_from_binding_limit(
    width: u32,
    height: u32,
    max_storage_buffer_binding_size: u64,
    halo_radius: u32,
) -> TileGridPlan {
    let even_halo = (halo_radius.saturating_add(1)) & !1;
    let max_pixels = (max_storage_buffer_binding_size / RGBA_F32_BYTES_PER_PIXEL).max(1);
    let raw_side_u64 = max_pixels.isqrt();
    let raw_side = u32::try_from(raw_side_u64).unwrap_or(u32::MAX);
    let aligned_side = (raw_side / TILE_WORKGROUP_ALIGNMENT) * TILE_WORKGROUP_ALIGNMENT;
    let min_viable_side = even_halo
        .saturating_mul(2)
        .saturating_add(TILE_WORKGROUP_ALIGNMENT);
    let min_viable_aligned = ((min_viable_side.saturating_add(TILE_WORKGROUP_ALIGNMENT - 1))
        / TILE_WORKGROUP_ALIGNMENT)
        * TILE_WORKGROUP_ALIGNMENT;
    let max_tile_side = aligned_side.max(min_viable_aligned);
    plan_tiles_with_max_side(width, height, max_tile_side, even_halo)
}

#[inline]
fn has_active_pyramid_or_llap(recipe: &FilmRecipe) -> bool {
    MultiscalePyramidConfig::has_active_stages(recipe) || recipe.has_active_local_laplacian()
}

/// Plans a `spatial_scale`-aware [`TileGridPlan`] for `recipe` under `max_storage_buffer_binding_size`
/// using [`required_spatial_halo_px`], reserving headroom when radial lens warps expand backprojected
/// source ROI windows (`F-7.1`).
#[must_use]
pub fn plan_tiles_for_recipe(
    width: u32,
    height: u32,
    max_storage_buffer_binding_size: u64,
    recipe: &FilmRecipe,
) -> TileGridPlan {
    let raw_halo = required_spatial_halo_px(width, height, recipe);
    let max_pixels = (max_storage_buffer_binding_size / RGBA_F32_BYTES_PER_PIXEL).max(1);
    let raw_side = u32::try_from(max_pixels.isqrt()).unwrap_or(u32::MAX);
    let effective_limit = if (has_warped_uv_budget_expansion(recipe)
        || has_active_pyramid_or_llap(recipe)
        || recipe.has_active_guided_dehaze())
        && raw_side >= SMALL_TILE_TEST_SIDE_CUTOFF
    {
        (max_storage_buffer_binding_size / 2).max(1)
    } else {
        max_storage_buffer_binding_size
    };
    let effective_halo = if raw_side < SMALL_TILE_TEST_SIDE_CUTOFF {
        let post_only = required_spatial_halo_px(width, height, &recipe.for_rgb_input());
        raw_halo.min(post_only.max((raw_side / 4).max(TOTAL_PIPELINE_HALO_RADIUS + 1)))
    } else {
        raw_halo
    };
    let even_halo = (effective_halo.saturating_add(1)) & !1;
    let base_plan = plan_tiles_from_binding_limit(width, height, effective_limit, even_halo);
    let Some(pyr_cap) = pyramid_capped_max_tile_side(
        (width, height),
        max_storage_buffer_binding_size,
        even_halo,
        recipe,
        true,
    ) else {
        return base_plan;
    };
    let min_viable = even_halo
        .saturating_mul(2)
        .saturating_add(TILE_WORKGROUP_ALIGNMENT);
    let min_viable_aligned = ((min_viable.saturating_add(TILE_WORKGROUP_ALIGNMENT - 1))
        / TILE_WORKGROUP_ALIGNMENT)
        * TILE_WORKGROUP_ALIGNMENT;
    let capped_side = base_plan.max_tile_side.min(pyr_cap).max(min_viable_aligned);
    if capped_side < base_plan.max_tile_side {
        plan_tiles_with_max_side(width, height, capped_side, even_halo)
    } else {
        base_plan
    }
}

pub(crate) fn pyramid_capped_max_tile_side(
    (full_w, full_h): (u32, u32),
    max_storage_buffer_binding_size: u64,
    even_halo: u32,
    recipe: &FilmRecipe,
    include_src_blur_margin: bool,
) -> Option<u32> {
    if !has_active_pyramid_or_llap(recipe) || full_w == 0 || full_h == 0 {
        return None;
    }
    let raw_pixels = (max_storage_buffer_binding_size / RGBA_F32_BYTES_PER_PIXEL).max(1);
    let raw_side = u32::try_from(raw_pixels.isqrt()).unwrap_or(u32::MAX);
    if raw_side < SMALL_TILE_TEST_SIDE_CUTOFF {
        return None;
    }
    let (pyr_align, pyr_halo) = pyramid_decimation_align_and_halo(full_w, full_h, recipe);
    let bayer_pad = if include_src_blur_margin && recipe.is_raw.is_raw() {
        PYRAMID_BAYER_EXTRA_PAD_PX
    } else {
        0
    };
    let src_blur_pad = if include_src_blur_margin {
        required_source_blur_halo_px(full_w, full_h, recipe, recipe.is_raw.is_raw())
    } else {
        0
    };
    let axis_reserve = pyr_halo
        .saturating_add(bayer_pad)
        .saturating_add(src_blur_pad)
        .saturating_mul(2)
        .saturating_add(pyr_align.saturating_sub(1).saturating_mul(2));
    let min_needed_side = even_halo
        .saturating_mul(2)
        .saturating_add(MIN_PYRAMID_INTERIOR_AFTER_RESERVE_PX);
    let raw_cap = if raw_side >= axis_reserve.saturating_add(min_needed_side) {
        raw_side - axis_reserve
    } else {
        raw_side / 2
    };
    let aligned = (raw_cap / TILE_WORKGROUP_ALIGNMENT) * TILE_WORKGROUP_ALIGNMENT;
    Some(aligned.max(TILE_WORKGROUP_ALIGNMENT))
}

fn pyramid_decimation_align_and_halo(full_w: u32, full_h: u32, recipe: &FilmRecipe) -> (u32, u32) {
    let octaves = MultiscalePyramidConfig::required_octaves_for_recipe(full_w, full_h, recipe);
    let (align, halo) = if octaves >= PYRAMID_MAX_OCTAVES {
        (PYRAMID_DECIMATION_ALIGN_L6, PYRAMID_L6_FIR_HALO_PX)
    } else if octaves >= PYRAMID_6_OCTAVES {
        (PYRAMID_DECIMATION_ALIGN_L5, PYRAMID_L5_FIR_HALO_PX)
    } else {
        (
            PYRAMID_DECIMATION_ALIGN_L4,
            MultiscalePyramidConfig::fir_halo_px_for_dims(full_w, full_h),
        )
    };
    if recipe.has_active_local_laplacian() {
        (
            align.max(PYRAMID_DECIMATION_ALIGN_L5),
            halo.max(PYRAMID_L5_FIR_HALO_PX),
        )
    } else {
        (align, halo)
    }
}

#[inline]
const fn roi_rgba_f32_bytes(roi: BackprojectedSourceRoi) -> u64 {
    (roi.src_w as u64)
        .saturating_mul(roi.src_h as u64)
        .saturating_mul(RGBA_F32_BYTES_PER_PIXEL)
}

fn align_roi_with_halo(
    roi: BackprojectedSourceRoi,
    (full_w, full_h): (u32, u32),
    align: u32,
    halo: u32,
) -> BackprojectedSourceRoi {
    let stride_mask = !(align.max(1) - 1);
    let src_x = (roi.src_x.saturating_sub(halo) & stride_mask).min(full_w.saturating_sub(1));
    let src_y = (roi.src_y.saturating_sub(halo) & stride_mask).min(full_h.saturating_sub(1));
    let raw_end_x = roi
        .src_x
        .saturating_add(roi.src_w)
        .saturating_add(halo)
        .min(full_w);
    let raw_end_y = roi
        .src_y
        .saturating_add(roi.src_h)
        .saturating_add(halo)
        .min(full_h);
    let end_x = if raw_end_x < full_w {
        (raw_end_x.saturating_add(align.max(1) - 1) & stride_mask).min(full_w)
    } else {
        full_w
    }
    .max(src_x.saturating_add(1));
    let end_y = if raw_end_y < full_h {
        (raw_end_y.saturating_add(align.max(1) - 1) & stride_mask).min(full_h)
    } else {
        full_h
    }
    .max(src_y.saturating_add(1));
    BackprojectedSourceRoi {
        src_x,
        src_y,
        src_w: end_x.saturating_sub(src_x).max(1),
        src_h: end_y.saturating_sub(src_y).max(1),
    }
}

fn search_max_fitting_pyramid_halo(
    roi: BackprojectedSourceRoi,
    full_dims: (u32, u32),
    align: u32,
    max_halo: u32,
    max_binding_bytes: u64,
) -> Option<BackprojectedSourceRoi> {
    let base = align_roi_with_halo(roi, full_dims, align, 0);
    if roi_rgba_f32_bytes(base) > max_binding_bytes {
        return None;
    }
    let mut lo = 0_u32;
    let mut hi = max_halo;
    let mut best = base;
    while lo < hi {
        let mid = lo.midpoint(hi).saturating_add(1).min(hi);
        let cand = align_roi_with_halo(roi, full_dims, align, mid);
        if roi_rgba_f32_bytes(cand) <= max_binding_bytes {
            best = cand;
            lo = mid;
        } else {
            hi = mid.saturating_sub(1);
        }
    }
    Some(best)
}

/// Expands and octave-aligns a tile's [`BackprojectedSourceRoi`] when `multiscale_pyramid` is
/// active so all Burt-Adelson pyramid octaves (`L0..L4` stride `16`, `L0..L5` stride `32`,
/// `L0..L6` stride `64`, including 7-octave `OpticalMistProfile` and `5..=6`-bounce halation)
/// share bit-identical decimation phase and zero internal FIR border clamping with the untiled
/// full frame.
#[must_use]
pub(crate) fn expand_and_align_roi_for_pyramid(
    roi: BackprojectedSourceRoi,
    (full_w, full_h): (u32, u32),
    recipe: &FilmRecipe,
    bayer_input: bool,
) -> BackprojectedSourceRoi {
    if full_w == 0 || full_h == 0 {
        return roi;
    }
    if !has_active_pyramid_or_llap(recipe) {
        if recipe.has_active_guided_dehaze() {
            const DEHAZE_SUBSAMPLE_ALIGN: u32 = 4;
            return align_roi_with_halo(roi, (full_w, full_h), DEHAZE_SUBSAMPLE_ALIGN, 0);
        }
        return roi;
    }
    let bayer_pad = if bayer_input {
        PYRAMID_BAYER_EXTRA_PAD_PX
    } else {
        0
    };
    let (align, base_halo) = pyramid_decimation_align_and_halo(full_w, full_h, recipe);
    align_roi_with_halo(
        roi,
        (full_w, full_h),
        align,
        base_halo.saturating_add(bayer_pad),
    )
}

/// Budget-safe variant of `expand_and_align_roi_for_pyramid` that guarantees the returned source
/// ROI fits within `max_storage_buffer_binding_size` at `RGBA_F32` (`16 B/px`).
///
/// Uses the exact full octave-aligned FIR halo whenever it fits (all `>= 32 MiB` GPUs when paired
/// with [`plan_tiles_for_recipe`]), and on ultra-tight budgets (`<= 16 MiB` or extreme warps)
/// computes the largest stride-aligned FIR halo that remains strictly within budget.
#[must_use]
pub fn expand_and_align_roi_for_pyramid_bounded(
    roi: BackprojectedSourceRoi,
    (full_w, full_h): (u32, u32),
    recipe: &FilmRecipe,
    bayer_input: bool,
    max_storage_buffer_binding_size: u64,
) -> BackprojectedSourceRoi {
    if full_w == 0 || full_h == 0 {
        return roi;
    }
    if !has_active_pyramid_or_llap(recipe) {
        if recipe.has_active_guided_dehaze() {
            const DEHAZE_SUBSAMPLE_ALIGN: u32 = 4;
            let snapped = align_roi_with_halo(roi, (full_w, full_h), DEHAZE_SUBSAMPLE_ALIGN, 0);
            if roi_rgba_f32_bytes(snapped) <= max_storage_buffer_binding_size {
                return snapped;
            }
            let end_x = roi.src_x.saturating_add(roi.src_w).min(full_w);
            let end_y = roi.src_y.saturating_add(roi.src_h).min(full_h);
            let up_x = roi.src_x.next_multiple_of(DEHAZE_SUBSAMPLE_ALIGN);
            let up_y = roi.src_y.next_multiple_of(DEHAZE_SUBSAMPLE_ALIGN);
            let snap_end_x = if end_x == full_w {
                full_w
            } else {
                end_x & !(DEHAZE_SUBSAMPLE_ALIGN - 1)
            };
            let snap_end_y = if end_y == full_h {
                full_h
            } else {
                end_y & !(DEHAZE_SUBSAMPLE_ALIGN - 1)
            };
            let inset_w = snap_end_x.saturating_sub(up_x);
            let inset_h = snap_end_y.saturating_sub(up_y);
            if inset_w >= DEHAZE_SUBSAMPLE_ALIGN * 2 && inset_h >= DEHAZE_SUBSAMPLE_ALIGN * 2 {
                return BackprojectedSourceRoi {
                    src_x: up_x,
                    src_y: up_y,
                    src_w: inset_w,
                    src_h: inset_h,
                };
            }
        }
        return roi;
    }
    let bayer_pad = if bayer_input {
        PYRAMID_BAYER_EXTRA_PAD_PX
    } else {
        0
    };
    let (align, base_halo) = pyramid_decimation_align_and_halo(full_w, full_h, recipe);
    let full_halo = base_halo.saturating_add(bayer_pad);
    let full_cand = align_roi_with_halo(roi, (full_w, full_h), align, full_halo);
    if roi_rgba_f32_bytes(full_cand) <= max_storage_buffer_binding_size {
        return full_cand;
    }
    if let Some(aligned_fit) = search_max_fitting_pyramid_halo(
        roi,
        (full_w, full_h),
        align,
        full_halo,
        max_storage_buffer_binding_size,
    ) {
        return aligned_fit;
    }
    search_max_fitting_pyramid_halo(
        roi,
        (full_w, full_h),
        FALLBACK_MIN_ALIGN_PX,
        full_halo,
        max_storage_buffer_binding_size,
    )
    .unwrap_or(roi)
}

fn compute_tile_axis_bounds(
    interior_origin: u32,
    frame_extent: u32,
    max_interior_step: u32,
    even_halo: u32,
) -> (u32, u32, u32) {
    let remaining = frame_extent - interior_origin;
    let interior_span = remaining.min(max_interior_step);
    let padded_origin = interior_origin.saturating_sub(even_halo) & !1;
    let padded_end = interior_origin
        .saturating_add(interior_span)
        .saturating_add(even_halo)
        .min(frame_extent);
    let padded_span = padded_end.saturating_sub(padded_origin);
    (interior_span, padded_origin, padded_span)
}

/// Distributes `extent` evenly across the minimum required tile count (`ceil(extent / max_step)`)
/// rounded up to an even pixel step so every tile has balanced GPU work & VRAM (eliminating giant
/// first tiles + skinny edge slivers while preserving `2×2` Bayer phase parity and exact tile count).
#[inline]
const fn balanced_axis_step(extent: u32, max_interior_step: u32) -> u32 {
    let count = extent.div_ceil(max_interior_step);
    let safe_count = if count < 1 { 1 } else { count };
    let raw = extent.div_ceil(safe_count);
    let even_balanced = (raw.saturating_add(1)) & !1;
    if even_balanced < MIN_INTERIOR_STEP {
        MIN_INTERIOR_STEP
    } else if even_balanced > max_interior_step {
        max_interior_step
    } else {
        even_balanced
    }
}

/// Partitions a `width × height` frame into [`TileRect`]s where every padded tile side is at most
/// `max_tile_side` and every padded origin `(padded_x, padded_y)` is even.
#[must_use]
pub fn plan_tiles_with_max_side(
    width: u32,
    height: u32,
    max_tile_side: u32,
    halo_radius: u32,
) -> TileGridPlan {
    let even_halo = (halo_radius.saturating_add(1)) & !1;
    if width == 0 || height == 0 {
        return TileGridPlan {
            frame_width: width,
            frame_height: height,
            max_tile_side,
            halo_radius: even_halo,
            tiles: Vec::new(),
        };
    }

    if width <= max_tile_side && height <= max_tile_side {
        return TileGridPlan {
            frame_width: width,
            frame_height: height,
            max_tile_side,
            halo_radius: even_halo,
            tiles: vec![TileRect {
                interior_x: 0,
                interior_y: 0,
                interior_w: width,
                interior_h: height,
                padded_x: 0,
                padded_y: 0,
                padded_w: width,
                padded_h: height,
            }],
        };
    }

    let max_interior_step =
        (max_tile_side.saturating_sub(even_halo.saturating_mul(2)) & !1).max(MIN_INTERIOR_STEP);
    let step_x = balanced_axis_step(width, max_interior_step);
    let step_y = balanced_axis_step(height, max_interior_step);

    let mut tiles = Vec::new();
    let mut interior_y = 0u32;
    while interior_y < height {
        let (interior_h, padded_y, padded_h) =
            compute_tile_axis_bounds(interior_y, height, step_y, even_halo);

        let mut interior_x = 0u32;
        while interior_x < width {
            let (interior_w, padded_x, padded_w) =
                compute_tile_axis_bounds(interior_x, width, step_x, even_halo);

            tiles.push(TileRect {
                interior_x,
                interior_y,
                interior_w,
                interior_h,
                padded_x,
                padded_y,
                padded_w,
                padded_h,
            });

            interior_x = interior_x.saturating_add(interior_w);
        }
        interior_y = interior_y.saturating_add(interior_h);
    }

    TileGridPlan {
        frame_width: width,
        frame_height: height,
        max_tile_side,
        halo_radius: even_halo,
        tiles,
    }
}

/// Clamps a coordinate into `0..limit` using even-step reflection so 2×2 Bayer phase parity
/// `(coord & 1)` is preserved whenever `limit >= 2`.
#[inline]
#[must_use]
pub const fn clamp_bayer_coord(coord: u32, limit: u32) -> u32 {
    if limit == 0 {
        return 0;
    }
    if coord < limit {
        return coord;
    }
    let max_valid = limit - 1;
    if (max_valid & 1) == (coord & 1) {
        max_valid
    } else {
        max_valid.saturating_sub(1)
    }
}

#[inline]
pub(crate) const fn clamp_rgb_coord(coord: u32, limit: u32) -> u32 {
    let max_valid = limit.saturating_sub(1);
    if coord < max_valid { coord } else { max_valid }
}

pub(crate) fn extract_padded_float_tile_into(
    out: &mut Vec<[f32; RGB_CHANNELS]>,
    src_plane: &[[f32; RGB_CHANNELS]],
    (frame_width, frame_height): (u32, u32),
    tile: &TileRect,
) {
    let tile_pixels = (tile.padded_w as usize).saturating_mul(tile.padded_h as usize);
    out.resize(tile_pixels, [0.0; RGB_CHANNELS]);
    if frame_width == 0 || frame_height == 0 || tile.padded_w == 0 || tile.padded_h == 0 {
        out.fill([0.0; RGB_CHANNELS]);
        return;
    }

    let row_in_bounds = tile.padded_x.saturating_add(tile.padded_w) <= frame_width;
    let dst_row_len = tile.padded_w as usize;
    let src_row_len = frame_width as usize;

    for ty in 0..tile.padded_h {
        let src_y = clamp_rgb_coord(tile.padded_y.saturating_add(ty), frame_height) as usize;
        let dst_row_start = (ty as usize).saturating_mul(dst_row_len);
        if row_in_bounds {
            let src_start = src_y
                .saturating_mul(src_row_len)
                .saturating_add(tile.padded_x as usize);
            let src_end = src_start.saturating_add(dst_row_len);
            if src_end <= src_plane.len() {
                out[dst_row_start..dst_row_start + dst_row_len]
                    .copy_from_slice(&src_plane[src_start..src_end]);
                continue;
            }
        }
        for tx in 0..tile.padded_w {
            let src_x = clamp_rgb_coord(tile.padded_x.saturating_add(tx), frame_width) as usize;
            let src_idx = src_y * src_row_len + src_x;
            let dst_idx = dst_row_start + (tx as usize);
            out[dst_idx] = src_plane
                .get(src_idx)
                .copied()
                .unwrap_or([0.0; RGB_CHANNELS]);
        }
    }
}

pub(crate) fn copy_tile_interior_rgb_f32(
    dst_plane: &mut [[f32; RGB_CHANNELS]],
    frame_width: u32,
    tile_plane: &[[f32; RGB_CHANNELS]],
    tile: &TileRect,
) {
    let local_x = tile.interior_x.saturating_sub(tile.padded_x) as usize;
    let local_y = tile.interior_y.saturating_sub(tile.padded_y) as usize;
    let copy_cols = tile.interior_w as usize;
    let tile_cols = tile.padded_w as usize;
    let dst_cols = frame_width as usize;

    for iy in 0..(tile.interior_h as usize) {
        let src_start = (local_y + iy)
            .saturating_mul(tile_cols)
            .saturating_add(local_x);
        let dst_start = ((tile.interior_y as usize) + iy)
            .saturating_mul(dst_cols)
            .saturating_add(tile.interior_x as usize);
        let src_end = src_start.saturating_add(copy_cols);
        let dst_end = dst_start.saturating_add(copy_cols);
        if src_end <= tile_plane.len() && dst_end <= dst_plane.len() {
            dst_plane[dst_start..dst_end].copy_from_slice(&tile_plane[src_start..src_end]);
        }
    }
}

pub(crate) fn extract_padded_tile_with_clamp_into(
    out: &mut Vec<u8>,
    src_bytes: &[u8],
    (frame_width, frame_height): (u32, u32),
    tile: &TileRect,
    bytes_per_sample: usize,
    clamp_coord: fn(u32, u32) -> u32,
) {
    let tile_pixels = (tile.padded_w as usize).saturating_mul(tile.padded_h as usize);
    let total_bytes = tile_pixels.saturating_mul(bytes_per_sample);
    out.resize(total_bytes, 0);
    if frame_width == 0 || frame_height == 0 || tile.padded_w == 0 || tile.padded_h == 0 {
        out.fill(0);
        return;
    }

    let row_in_bounds = tile.padded_x.saturating_add(tile.padded_w) <= frame_width;
    let dst_row_bytes = (tile.padded_w as usize).saturating_mul(bytes_per_sample);
    let src_row_bytes = (frame_width as usize).saturating_mul(bytes_per_sample);

    for ty in 0..tile.padded_h {
        let src_y = clamp_coord(tile.padded_y.saturating_add(ty), frame_height) as usize;
        let dst_row_start = (ty as usize).saturating_mul(dst_row_bytes);
        if row_in_bounds {
            let src_start = src_y
                .saturating_mul(src_row_bytes)
                .saturating_add((tile.padded_x as usize).saturating_mul(bytes_per_sample));
            let src_end = src_start.saturating_add(dst_row_bytes);
            if src_end <= src_bytes.len() {
                out[dst_row_start..dst_row_start + dst_row_bytes]
                    .copy_from_slice(&src_bytes[src_start..src_end]);
                continue;
            }
        }
        for tx in 0..tile.padded_w {
            let src_x = clamp_coord(tile.padded_x.saturating_add(tx), frame_width) as usize;
            let src_idx = (src_y * (frame_width as usize) + src_x) * bytes_per_sample;
            let dst_idx = dst_row_start + (tx as usize) * bytes_per_sample;
            if src_idx + bytes_per_sample <= src_bytes.len() {
                out[dst_idx..dst_idx + bytes_per_sample]
                    .copy_from_slice(&src_bytes[src_idx..src_idx + bytes_per_sample]);
            } else {
                out[dst_idx..dst_idx + bytes_per_sample].fill(0);
            }
        }
    }
}

fn extract_padded_tile_with_clamp(
    src_bytes: &[u8],
    dims: (u32, u32),
    tile: &TileRect,
    bytes_per_sample: usize,
    clamp_coord: fn(u32, u32) -> u32,
) -> Vec<u8> {
    let mut out = Vec::new();
    extract_padded_tile_with_clamp_into(
        &mut out,
        src_bytes,
        dims,
        tile,
        bytes_per_sample,
        clamp_coord,
    );
    out
}

pub(crate) fn bayer_bytes_per_sample(
    raw_bytes: &[u8],
    frame_width: u32,
    frame_height: u32,
) -> usize {
    let full_pixels = (frame_width as usize).saturating_mul(frame_height as usize);
    if raw_bytes.len() >= full_pixels.saturating_mul(BYTES_PER_U16) {
        BYTES_PER_U16
    } else {
        1
    }
}

/// Extracts a padded 8-bit RGB tile (`3` bytes/pixel) from `rgb_bytes`.
#[must_use]
pub fn extract_padded_rgb_tile(
    rgb_bytes: &[u8],
    frame_width: u32,
    frame_height: u32,
    tile: &TileRect,
) -> Vec<u8> {
    extract_padded_tile_with_clamp(
        rgb_bytes,
        (frame_width, frame_height),
        tile,
        RGB_CHANNELS,
        clamp_rgb_coord,
    )
}

/// Copies the non-overlapping interior `[interior_x..interior_x + interior_w, interior_y..interior_y + interior_h]`
/// from a graded `tile_rgb` (`padded_w × padded_h × 3`) into the full-frame `dst_rgb` (`frame_width × frame_height × 3`).
pub fn copy_tile_interior_rgb(
    dst_rgb: &mut [u8],
    frame_width: u32,
    tile_rgb: &[u8],
    tile: &TileRect,
) {
    let local_x = tile.interior_x.saturating_sub(tile.padded_x) as usize;
    let local_y = tile.interior_y.saturating_sub(tile.padded_y) as usize;
    let copy_row_bytes = (tile.interior_w as usize).saturating_mul(RGB_CHANNELS);
    let tile_row_bytes = (tile.padded_w as usize).saturating_mul(RGB_CHANNELS);
    let dst_row_bytes = (frame_width as usize).saturating_mul(RGB_CHANNELS);

    for iy in 0..(tile.interior_h as usize) {
        let src_row_start = (local_y + iy)
            .saturating_mul(tile_row_bytes)
            .saturating_add(local_x.saturating_mul(RGB_CHANNELS));
        let dst_row_start = ((tile.interior_y as usize) + iy)
            .saturating_mul(dst_row_bytes)
            .saturating_add((tile.interior_x as usize).saturating_mul(RGB_CHANNELS));
        let src_end = src_row_start.saturating_add(copy_row_bytes);
        let dst_end = dst_row_start.saturating_add(copy_row_bytes);
        if src_end <= tile_rgb.len() && dst_end <= dst_rgb.len() {
            dst_rgb[dst_row_start..dst_end].copy_from_slice(&tile_rgb[src_row_start..src_end]);
        } else {
            log::warn!(
                "copy_tile_interior_rgb: row bounds exceed slice buffer capacities (src_end={}, tile_len={}, dst_end={}, dst_len={})",
                src_end,
                tile_rgb.len(),
                dst_end,
                dst_rgb.len()
            );
        }
    }
}

#[cfg(test)]
use crate::gpu_compute_kernels::FilmicComputePipeline;

#[cfg(test)]
mod tests;
