//! Cached `17³` (`4,913`-vertex) fused point-grade 3D LUT for `< 2 ms` CPU live-scope thumbnails.
//!
//! Live viewfinder scope ticks (`<= 160 px`) strip film grain, spatial convolutions, local masks,
//! spot heals, and framing mattes, reducing the entire per-pixel film pipeline (exposure, WB,
//! spectral glass/narrowband, 4×4 matrix, tonemap/spectral cascade, H&D & freeform PCHIP curves,
//! darkroom chemistry, 8-band `OKLCH` HSL, Color Chrome, saturation, split toning, 3D LUT, skin
//! fidelity, 3-way color wheels, and targeted color slices) to a pure 3D point function `RGB -> RGB`
//! plus optional radial `cos^4` optical vignette. Baking `17³` lattice vertices once on recipe or
//! LUT change turns steady-state `120×160` scope grading into a single-threaded 4-tap tetrahedral
//! lookup (`< 0.5 ms` on mobile LITTLE cores with `<= 1–2 LSB` mean difference vs full evaluation).

use std::{
    hash::{Hash, Hasher},
    sync::{Arc, Mutex},
};

use super::{
    PixelGradeContext, TransferLutRefs, grade_pixel_rgb_floats_with_guided,
    rec2020_science::{WorkingSpaceMode, grade_pixel_block_8_floats_with_guided},
};
use crate::{
    color_science::{
        LutInterpolationMode, NegativeScanConfig, SpectralCustomFilter, SpectralEnlargerConfig,
        advanced_color::AdvancedColorContext, working_space::srgb_u8_to_linear_lut,
    },
    constants::{
        LIVE_PREVIEW_LUT_FALLBACK_MAX_DIM, LIVE_PREVIEW_TEXTURE_THUMB_MAX_DIM, RGB_CHANNELS,
        U8_MAX_F32,
    },
    cpu_reference_spatial::GrainRowCache,
    optics::{FramingAspectRatio, FramingMaskOpacity},
    presets::{
        FilmStockId, active_custom_lut_generation, get_active_custom_lut, get_preset_lut_33,
        resolve_active_lut, resolve_recipe_active_lut,
    },
    recipe::{
        ColorBalanceThreeWay, ColorCurvesConfig, FilmRecipe, FreeformSplineCurve, SensorLogMode,
        TargetedColorSlice,
    },
    tone_curves::compute_optical_vignette_cos4_gain_shaped_cpu,
};

/// Lattice edge resolution (`17`) of each cached live-scope point-grade LUT.
const SCOPE_LUT_DIM: usize = 17;
/// Highest cell base index (`15`) so `idx + 1` stays strictly in `0..=16` without per-tap branches.
const SCOPE_LUT_MAX_CELL: usize = SCOPE_LUT_DIM - 2;
/// Float lattice span (`16.0`) mapping normalized `[0.0, 1.0]` RGB onto `[0.0, 16.0]`.
const SCOPE_LUT_SPAN_F32: f32 = 16.0;
/// Inverse lattice span (`1.0 / 16.0`) for enumerating vertex input coordinates.
const SCOPE_LUT_INV_SPAN_F32: f32 = 1.0 / SCOPE_LUT_SPAN_F32;
/// Total vertex count (`17 * 17 * 17 = 4,913`, `57.6 KiB` in `[f32; 3]`).
const SCOPE_LUT_VERTICES: usize = SCOPE_LUT_DIM * SCOPE_LUT_DIM * SCOPE_LUT_DIM;
/// Maximum number of cached `17³` scope LUTs retained in the bounded LRU slot table.
const SCOPE_LUT_CACHE_CAPACITY: usize = 4;

// Compile-time flat `[r + 17 * (g + 17 * b)]` cube corner offsets for branchless tetrahedral taps.
const STRIDE_R: usize = 1;
const STRIDE_G: usize = SCOPE_LUT_DIM;
const STRIDE_B: usize = SCOPE_LUT_DIM * SCOPE_LUT_DIM;
const OFF_110: usize = STRIDE_R + STRIDE_G;
const OFF_101: usize = STRIDE_R + STRIDE_B;
const OFF_011: usize = STRIDE_G + STRIDE_B;
const OFF_111: usize = STRIDE_R + STRIDE_G + STRIDE_B;

const SIMD_BAKE_LANES: usize = 8;
const ACTIVE_PARAM_EPS: f32 = 1.0e-4;
const PIXEL_CENTER_OFFSET: f32 = 0.5;
const ROUND_HALF: f32 = 0.5;
const NEUTRAL_UV: (f32, f32) = (0.5, 0.5);

const FNV64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV64_PRIME: u64 = 0x0000_0100_0000_01b3;
const U64_CHUNK_BYTES: usize = 8;

/// Precomputed `[0..=255] -> [0.0..=16.0]` grid scaling table avoiding per-channel float multiplies.
const U8_TO_SCOPE_GRID: [f32; 256] = {
    let mut table = [0.0_f32; 256];
    let mut i: u8 = 0;
    loop {
        table[i as usize] = (i as f32) * (SCOPE_LUT_SPAN_F32 / U8_MAX_F32);
        if i == u8::MAX {
            break;
        }
        i += 1;
    }
    table
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BorrowedLutIdentity {
    NoLut,
    GlobalCustom {
        len: usize,
    },
    BuiltinStock {
        len: usize,
    },
    CustomSlice {
        len: usize,
        space_code: u32,
        content_hash: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ScopeLutCacheKey {
    point_recipe_hash: u64,
    resolved_stock_id: Option<FilmStockId>,
    custom_lut_generation: u64,
    lut_identity: BorrowedLutIdentity,
}

type ScopeLutArc = Arc<[[f32; RGB_CHANNELS]]>;

struct CachedScopeLutSlot {
    key: ScopeLutCacheKey,
    last_used_tick: u64,
    table: ScopeLutArc,
}

struct ScopeLutLruCache {
    tick: u64,
    slots: [Option<CachedScopeLutSlot>; SCOPE_LUT_CACHE_CAPACITY],
}

impl ScopeLutLruCache {
    const fn new() -> Self {
        Self {
            tick: 0,
            slots: [None, None, None, None],
        }
    }

    fn lookup(&mut self, key: &ScopeLutCacheKey) -> Option<ScopeLutArc> {
        for slot in self.slots.iter_mut().flatten() {
            if slot.key == *key {
                self.tick = self.tick.wrapping_add(1);
                slot.last_used_tick = self.tick;
                return Some(Arc::clone(&slot.table));
            }
        }
        None
    }

    fn insert(&mut self, key: ScopeLutCacheKey, table: ScopeLutArc) {
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        for slot in self.slots.iter_mut().flatten() {
            if slot.key == key {
                slot.last_used_tick = tick;
                slot.table = table;
                return;
            }
        }
        if let Some(empty) = self.slots.iter_mut().find(|s| s.is_none()) {
            *empty = Some(CachedScopeLutSlot {
                key,
                last_used_tick: tick,
                table,
            });
            return;
        }
        let mut lru_idx = 0_usize;
        let mut oldest_age = 0_u64;
        for (idx, slot_opt) in self.slots.iter().enumerate() {
            if let Some(slot) = slot_opt {
                let age = tick.wrapping_sub(slot.last_used_tick);
                if age >= oldest_age {
                    oldest_age = age;
                    lru_idx = idx;
                }
            }
        }
        self.slots[lru_idx] = Some(CachedScopeLutSlot {
            key,
            last_used_tick: tick,
            table,
        });
    }
}

static SCOPE_LUT_CACHE: Mutex<ScopeLutLruCache> = Mutex::new(ScopeLutLruCache::new());

struct FnvPointHasher(u64);

impl FnvPointHasher {
    #[inline]
    const fn new() -> Self {
        Self(FNV64_OFFSET_BASIS)
    }

    #[inline]
    fn mix_u64(&mut self, word: u64) {
        self.0 = (self.0 ^ word).wrapping_mul(FNV64_PRIME);
    }

    #[inline]
    fn put_bool(&mut self, flag: bool) {
        self.mix_u64(u64::from(flag));
    }

    #[inline]
    fn put_f32(&mut self, val: f32) {
        let canonical_bits = if val == 0.0 { 0_u32 } else { val.to_bits() };
        self.mix_u64(u64::from(canonical_bits));
    }

    #[inline]
    fn put_f32_slice(&mut self, vals: &[f32]) {
        self.mix_u64(vals.len() as u64);
        for &v in vals {
            self.put_f32(v);
        }
    }

    #[inline]
    fn put_discriminant<T>(&mut self, val: &T) {
        std::mem::discriminant(val).hash(self);
    }

    #[inline]
    const fn finish_u64(self) -> u64 {
        self.0
    }
}

impl Hasher for FnvPointHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let (chunks, rem) = bytes.as_chunks::<U64_CHUNK_BYTES>();
        for chunk in chunks {
            self.mix_u64(u64::from_le_bytes(*chunk));
        }
        for &b in rem {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(FNV64_PRIME);
        }
    }
}

fn hash_spline_opt(h: &mut FnvPointHasher, opt: Option<&FreeformSplineCurve>) {
    match opt {
        None => h.put_bool(false),
        Some(curve) => {
            h.put_bool(true);
            h.mix_u64(curve.points.len() as u64);
            for pt in &curve.points {
                h.put_f32(pt.x);
                h.put_f32(pt.y);
            }
        }
    }
}

fn hash_color_curves_opt(h: &mut FnvPointHasher, opt: Option<&ColorCurvesConfig>) {
    match opt {
        None => h.put_bool(false),
        Some(cfg) => {
            h.put_bool(true);
            hash_spline_opt(h, cfg.master_luma.as_ref());
            hash_spline_opt(h, cfg.red.as_ref());
            hash_spline_opt(h, cfg.green.as_ref());
            hash_spline_opt(h, cfg.blue.as_ref());
            match cfg.chroma_by_luma {
                None => h.put_bool(false),
                Some(ref knots) => {
                    h.put_bool(true);
                    h.put_f32_slice(knots);
                }
            }
            match cfg.chroma_by_chroma {
                None => h.put_bool(false),
                Some(ref knots) => {
                    h.put_bool(true);
                    h.put_f32_slice(knots);
                }
            }
        }
    }
}

fn hash_spectral_extensions(
    h: &mut FnvPointHasher,
    custom_filter: Option<&SpectralCustomFilter>,
    enlarger: Option<&SpectralEnlargerConfig>,
    neg_scan: Option<&NegativeScanConfig>,
) {
    match custom_filter {
        None => h.put_bool(false),
        Some(f) => {
            h.put_bool(true);
            h.put_discriminant(&f.shape);
            h.put_f32_slice(&[
                f.lo_nm,
                f.hi_nm,
                f.lo_roll_nm,
                f.hi_roll_nm,
                f.floor,
                f.strength,
            ]);
            h.put_bool(f.compensate_exposure);
        }
    }
    match enlarger {
        None => h.put_bool(false),
        Some(e) => {
            h.put_bool(true);
            h.put_f32_slice(&[
                e.filter_c,
                e.filter_m,
                e.filter_y,
                e.preflash_ev,
                e.print_exposure_ev,
                e.developer_exhaustion,
            ]);
        }
    }
    match neg_scan {
        None => h.put_bool(false),
        Some(n) => {
            h.put_bool(true);
            h.put_bool(n.enabled);
            h.put_f32_slice(&n.dmin_rgb);
            h.put_f32_slice(&[
                n.density_offset,
                n.d_max,
                n.paper_gamma,
                n.print_exposure,
                n.paper_toe,
                n.paper_shoulder,
            ]);
        }
    }
}

fn hash_advanced_color(
    h: &mut FnvPointHasher,
    tw: &ColorBalanceThreeWay,
    slices: &[TargetedColorSlice],
) {
    h.put_f32_slice(&[
        tw.shadow_luma,
        tw.midtone_hue_deg,
        tw.midtone_saturation,
        tw.midtone_luma,
        tw.highlight_luma,
    ]);
    h.mix_u64(slices.len() as u64);
    for s in slices {
        h.put_f32_slice(&[
            s.target_hue_deg,
            s.target_chroma,
            s.target_lightness,
            s.smoothness_deg,
            s.hue_shift_deg,
            s.saturation_delta,
            s.lightness_delta,
            s.uniformity,
        ]);
        h.put_bool(s.isolate_range_preview);
    }
}

/// Hashes strictly the point-grade fields of `recipe`, intentionally excluding spatial/geometry
/// fields (`vignette_amount`, `light_leak_intensity`, `horizon_roll_deg`, `keystone_pitch`,
/// `keystone_yaw`), live AE/grain seeds (`time`, `iso`, `exposure_time_ns`), and UI monitoring
/// overlays so live viewfinder telemetry never invalidates the baked `17³` cache.
fn compute_point_recipe_hash(recipe: &FilmRecipe) -> u64 {
    let mut h = FnvPointHasher::new();
    h.put_bool(recipe.smart_awb);
    h.put_bool(recipe.smart_exposure);
    h.put_f32_slice(&[
        recipe.effective_temperature_k(),
        recipe.effective_tint(),
        recipe.exposure_compensation,
        recipe.default_exposure_ev,
        recipe.shadow_lift,
        recipe.highlight_rolloff,
        recipe.saturation,
        recipe.contrast,
        recipe.hdr_intensity,
        recipe.hdr_headroom,
        recipe.curves_midpoint,
        recipe.black_level,
        recipe.local_tonemap_strength,
        recipe.stock_intensity,
        recipe.curves_toe_r,
        recipe.curves_toe_g,
        recipe.curves_toe_b,
        recipe.curves_shoulder_r,
        recipe.curves_shoulder_g,
        recipe.curves_shoulder_b,
    ]);
    h.put_f32_slice(&recipe.color_matrix_array());
    h.put_f32_slice(&[
        recipe.hsl_sat_reds,
        recipe.hsl_sat_oranges,
        recipe.hsl_sat_yellows,
        recipe.hsl_sat_greens,
        recipe.hsl_sat_cyans,
        recipe.hsl_sat_blues,
        recipe.hsl_sat_purples,
        recipe.hsl_sat_magentas,
        recipe.hsl_lum_reds,
        recipe.hsl_lum_oranges,
        recipe.hsl_lum_yellows,
        recipe.hsl_lum_greens,
        recipe.hsl_lum_cyans,
        recipe.hsl_lum_blues,
        recipe.hsl_lum_purples,
        recipe.hsl_lum_magentas,
    ]);
    h.put_f32_slice(&recipe.hsl_hue_shifts_deg());
    h.put_f32_slice(&[
        recipe.split_shadow_hue,
        recipe.split_shadow_saturation,
        recipe.split_highlight_hue,
        recipe.split_highlight_saturation,
        recipe.split_balance,
        recipe.toner_intensity,
        recipe.toner_balance,
        recipe.hd_gamma,
        recipe.hd_toe,
        recipe.hd_shoulder,
        recipe.solarization_intensity,
        recipe.solarization_threshold,
        recipe.bleach_bypass_intensity,
        recipe.infrared_intensity,
    ]);
    h.put_discriminant(&recipe.film_stock);
    if let Some(stock) = recipe.film_stock {
        h.put_discriminant(&stock);
    }
    h.put_discriminant(&recipe.tonemap_mode);
    h.put_discriminant(&recipe.color_space);
    h.put_discriminant(&recipe.mono_contrast_filter);
    h.put_discriminant(&recipe.darkroom_toner);
    h.put_discriminant(&recipe.cross_process_mode);
    h.put_discriminant(&recipe.solarization_mode);
    h.put_discriminant(&recipe.bleach_bypass_mode);
    h.put_discriminant(&recipe.infrared_mode);
    h.put_discriminant(&recipe.spectral_glass_filter);
    h.put_discriminant(&recipe.spectral_emulsion_mode);
    h.put_bool(recipe.negative_scan_inversion);
    hash_spectral_extensions(
        &mut h,
        recipe.spectral_custom_filter.as_ref(),
        recipe.spectral_enlarger_config.as_ref(),
        recipe.negative_scan_config.as_ref(),
    );
    hash_color_curves_opt(&mut h, recipe.color_curves.as_ref());
    hash_advanced_color(
        &mut h,
        &recipe.color_balance_three_way,
        &recipe.color_slices,
    );
    h.finish_u64()
}

fn hash_lut_floats(slice: &[f32]) -> u64 {
    let mut h = FnvPointHasher::new();
    h.write(bytemuck::cast_slice::<f32, u8>(slice));
    h.finish_u64()
}

fn classify_lut_slice(
    slice: &[f32],
    space_code: u32,
    resolved_stock_id: Option<FilmStockId>,
) -> BorrowedLutIdentity {
    if let Some(global) = get_active_custom_lut()
        && std::ptr::eq(slice.as_ptr(), global.floats.as_ptr())
        && slice.len() == global.floats.len()
    {
        return BorrowedLutIdentity::GlobalCustom { len: slice.len() };
    }
    if let Some(builtin) = resolved_stock_id.and_then(get_preset_lut_33)
        && std::ptr::eq(slice.as_ptr(), builtin.as_ptr())
        && slice.len() == builtin.len()
    {
        return BorrowedLutIdentity::BuiltinStock { len: slice.len() };
    }
    BorrowedLutIdentity::CustomSlice {
        len: slice.len(),
        space_code,
        content_hash: hash_lut_floats(slice),
    }
}

fn identify_borrowed_lut(
    lut_slice: Option<&[f32]>,
    resolved_stock_id: Option<FilmStockId>,
) -> BorrowedLutIdentity {
    if let Some(slice) = lut_slice {
        return classify_lut_slice(slice, 0, resolved_stock_id);
    }
    let Some(active) = resolve_active_lut(resolved_stock_id) else {
        return BorrowedLutIdentity::NoLut;
    };
    classify_lut_slice(
        active.floats.as_slice(),
        active.color_space as u32,
        resolved_stock_id,
    )
}

#[cfg(test)]
pub(super) fn is_scope_lut_cached_for_test(
    recipe: &FilmRecipe,
    lut_slice: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> bool {
    let resolved_stock_id = stock_id.or(recipe.film_stock);
    let key = ScopeLutCacheKey {
        point_recipe_hash: compute_point_recipe_hash(recipe),
        resolved_stock_id,
        custom_lut_generation: active_custom_lut_generation(),
        lut_identity: identify_borrowed_lut(lut_slice, resolved_stock_id),
    };
    let cache = SCOPE_LUT_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    cache.slots.iter().flatten().any(|slot| slot.key == key)
}

fn build_point_only_bake_recipe(recipe: &FilmRecipe) -> FilmRecipe {
    let mut clean = recipe.without_preview_overlays();
    clean.vignette_amount = 0.0;
    clean.vignette_midpoint = crate::recipe::DEFAULT_VIGNETTE_MIDPOINT;
    clean.vignette_feather = crate::recipe::DEFAULT_VIGNETTE_FEATHER;
    clean.light_leak_intensity = 0.0;
    clean.grain_amount = 0.0;
    clean.horizon_roll_deg = 0.0;
    clean.keystone_pitch = 0.0;
    clean.keystone_yaw = 0.0;
    clean.framing_mask = FramingAspectRatio::OpenGate;
    clean.framing_mask_mode = FramingMaskOpacity::LinesOnly;
    clean
}

#[expect(
    clippy::cast_precision_loss,
    reason = "lattice coordinate indices 0..=16 fit losslessly in f32"
)]
fn lattice_vertex_rgb(flat_idx: usize) -> [f32; RGB_CHANNELS] {
    let r = flat_idx % SCOPE_LUT_DIM;
    let g = (flat_idx / STRIDE_G) % SCOPE_LUT_DIM;
    let b = flat_idx / STRIDE_B;
    [
        (r as f32) * SCOPE_LUT_INV_SPAN_F32,
        (g as f32) * SCOPE_LUT_INV_SPAN_F32,
        (b as f32) * SCOPE_LUT_INV_SPAN_F32,
    ]
}

fn bake_scope_point_lut(
    recipe: &FilmRecipe,
    lut_slice: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> ScopeLutArc {
    let point_recipe = build_point_only_bake_recipe(recipe);
    let cm = point_recipe.color_matrix_array();
    let fallback_lut = lut_slice
        .is_none()
        .then(|| resolve_recipe_active_lut(&point_recipe, stock_id).map(|l| l.floats))
        .flatten();
    let effective_lut = lut_slice.or(fallback_lut.as_deref().map(Vec::as_slice));
    let mut ctx = PixelGradeContext::from_recipe_with_working_space(
        &point_recipe,
        &cm,
        effective_lut,
        stock_id,
        0.0,
        None,
        WorkingSpaceMode::LegacySrgb,
    );
    ctx.lut_interp = LutInterpolationMode::Tetrahedral;
    let mut grain_cache = GrainRowCache::default();
    let uvs = [NEUTRAL_UV; SIMD_BAKE_LANES];
    let no_guided = [None; SIMD_BAKE_LANES];

    let mut table = vec![[0.0_f32; RGB_CHANNELS]; SCOPE_LUT_VERTICES];
    let mut idx = 0_usize;
    while idx + SIMD_BAKE_LANES <= SCOPE_LUT_VERTICES {
        let src_8 = std::array::from_fn(|lane| lattice_vertex_rgb(idx + lane));
        let graded_8 = grade_pixel_block_8_floats_with_guided(
            src_8,
            no_guided,
            (idx, 0),
            uvs,
            &ctx,
            &mut grain_cache,
        );
        table[idx..idx + SIMD_BAKE_LANES].copy_from_slice(&graded_8);
        idx += SIMD_BAKE_LANES;
    }
    while idx < SCOPE_LUT_VERTICES {
        table[idx] = grade_pixel_rgb_floats_with_guided(
            lattice_vertex_rgb(idx),
            None,
            (idx, 0),
            NEUTRAL_UV,
            &ctx,
            &mut grain_cache,
        );
        idx += 1;
    }
    if let Some(adv) = AdvancedColorContext::from_recipe_if_active(&point_recipe) {
        adv.process_rgb_f32_chunk(&mut table);
    }
    ScopeLutArc::from(table)
}

fn resolve_or_bake_scope_lut(
    recipe: &FilmRecipe,
    lut_slice: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> ScopeLutArc {
    let resolved_stock_id = stock_id.or(recipe.film_stock);
    let key = ScopeLutCacheKey {
        point_recipe_hash: compute_point_recipe_hash(recipe),
        resolved_stock_id,
        custom_lut_generation: active_custom_lut_generation(),
        lut_identity: identify_borrowed_lut(lut_slice, resolved_stock_id),
    };
    {
        let mut cache = SCOPE_LUT_CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(hit) = cache.lookup(&key) {
            return hit;
        }
    }
    let baked = bake_scope_point_lut(recipe, lut_slice, stock_id);
    let mut cache = SCOPE_LUT_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    cache.insert(key, Arc::clone(&baked));
    baked
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "grid coordinates are in [0.0, 16.0] so cell indices are strictly in 0..=15"
)]
fn sample_scope_lut_tetrahedral_grid(
    lut: &[[f32; RGB_CHANNELS]; SCOPE_LUT_VERTICES],
    grid_rgb: [f32; RGB_CHANNELS],
) -> [f32; RGB_CHANNELS] {
    let r0 = (grid_rgb[0] as usize).min(SCOPE_LUT_MAX_CELL);
    let g0 = (grid_rgb[1] as usize).min(SCOPE_LUT_MAX_CELL);
    let b0 = (grid_rgb[2] as usize).min(SCOPE_LUT_MAX_CELL);
    let fr = grid_rgb[0] - (r0 as f32);
    let fg = grid_rgb[1] - (g0 as f32);
    let fb = grid_rgb[2] - (b0 as f32);
    let base = r0 + g0 * STRIDE_G + b0 * STRIDE_B;
    let c000 = lut[base];
    let c111 = lut[base + OFF_111];
    let (w1, c1, w2, c2, w3) = if fr >= fg {
        if fg >= fb {
            (fr, lut[base + STRIDE_R], fg, lut[base + OFF_110], fb)
        } else if fr >= fb {
            (fr, lut[base + STRIDE_R], fb, lut[base + OFF_101], fg)
        } else {
            (fb, lut[base + STRIDE_B], fr, lut[base + OFF_101], fg)
        }
    } else if fb > fg {
        (fb, lut[base + STRIDE_B], fg, lut[base + OFF_011], fr)
    } else if fb > fr {
        (fg, lut[base + STRIDE_G], fb, lut[base + OFF_011], fr)
    } else {
        (fg, lut[base + STRIDE_G], fr, lut[base + OFF_110], fb)
    };
    [
        c000[0] + w1 * (c1[0] - c000[0]) + w2 * (c2[0] - c1[0]) + w3 * (c111[0] - c2[0]),
        c000[1] + w1 * (c1[1] - c000[1]) + w2 * (c2[1] - c1[1]) + w3 * (c111[1] - c2[1]),
        c000[2] + w1 * (c1[2] - c000[2]) + w2 * (c2[2] - c1[2]) + w3 * (c111[2] - c2[2]),
    ]
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] + 0.5 fits losslessly in u8"
)]
fn quantize_unit_rgb_to_u8(rgb: [f32; RGB_CHANNELS]) -> [u8; RGB_CHANNELS] {
    [
        (rgb[0].clamp(0.0, 1.0) * U8_MAX_F32 + ROUND_HALF) as u8,
        (rgb[1].clamp(0.0, 1.0) * U8_MAX_F32 + ROUND_HALF) as u8,
        (rgb[2].clamp(0.0, 1.0) * U8_MAX_F32 + ROUND_HALF) as u8,
    ]
}

fn can_use_scope_lut(width: u32, height: u32, max_dim: u32, recipe: &FilmRecipe) -> bool {
    width > 0
        && height > 0
        && width <= max_dim
        && height <= max_dim
        && !recipe.is_raw.is_raw()
        && recipe.log_mode == SensorLogMode::LinearScene
        && recipe.grain_amount <= ACTIVE_PARAM_EPS
        && recipe.light_leak_intensity <= ACTIVE_PARAM_EPS
        && (recipe.framing_mask == FramingAspectRatio::OpenGate
            || recipe.framing_mask_mode == FramingMaskOpacity::LinesOnly)
}

/// Evaluates a `<= 160 px` `LinearScene` RGB8 live-scope thumbnail via the cached `17³` point-grade
/// LUT + optional fast radial vignette. Returns `false` when caller parameters require the full
/// per-pixel fallback path (oversized buffer, RAW/Log input, active grain, light leak, or matte).
pub(super) fn try_grade_rgb_scope_lut_into(
    rgb_bytes: &[u8],
    dst_rgb: &mut [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_slice: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> bool {
    try_grade_rgb_point_lut_into_with_max_dim(
        rgb_bytes,
        dst_rgb,
        (width, height),
        LIVE_PREVIEW_TEXTURE_THUMB_MAX_DIM,
        recipe,
        lut_slice,
        stock_id,
    )
}

/// Evaluates a live viewfinder RGB8 frame (up to [`LIVE_PREVIEW_LUT_FALLBACK_MAX_DIM`]) via the
/// cached `17³` point-grade tetrahedral LUT on the calling thread — zero full-frame `f32` scratch
/// allocations and zero `rayon` thread contention while a still capture holds the GPU/CPU pool.
pub(crate) fn try_grade_rgb_live_preview_lut_into(
    rgb_bytes: &[u8],
    dst_rgb: &mut [u8],
    (width, height): (u32, u32),
    recipe: &FilmRecipe,
    lut_slice: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> bool {
    try_grade_rgb_point_lut_into_with_max_dim(
        rgb_bytes,
        dst_rgb,
        (width, height),
        LIVE_PREVIEW_LUT_FALLBACK_MAX_DIM,
        recipe,
        lut_slice,
        stock_id,
    )
}

#[expect(
    clippy::cast_precision_loss,
    reason = "bounded preview dimensions (<= 2048) fit losslessly in f32"
)]
fn try_grade_rgb_point_lut_into_with_max_dim(
    rgb_bytes: &[u8],
    dst_rgb: &mut [u8],
    (width, height): (u32, u32),
    max_dim: u32,
    recipe: &FilmRecipe,
    lut_slice: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> bool {
    if !can_use_scope_lut(width, height, max_dim, recipe) {
        return false;
    }
    let (img_w, img_h) = (width as usize, height as usize);
    let Some(pixel_count) = img_w.checked_mul(img_h) else {
        return false;
    };
    let Some(expected_bytes) = pixel_count.checked_mul(RGB_CHANNELS) else {
        return false;
    };
    if rgb_bytes.len() < expected_bytes || dst_rgb.len() < expected_bytes {
        return false;
    }
    let lut_arc = resolve_or_bake_scope_lut(recipe, lut_slice, stock_id);
    let Some(lut) = lut_arc.first_chunk::<SCOPE_LUT_VERTICES>() else {
        return false;
    };
    let src_px = &rgb_bytes[..expected_bytes].as_chunks::<RGB_CHANNELS>().0[..pixel_count];
    let dst_px = &mut dst_rgb[..expected_bytes].as_chunks_mut::<RGB_CHANNELS>().0[..pixel_count];

    let vignette = recipe.vignette_amount;
    if !(vignette.is_finite() && vignette.abs() > ACTIVE_PARAM_EPS && vignette > 0.0) {
        for (inp, out) in src_px.iter().zip(dst_px.iter_mut()) {
            let grid = [
                U8_TO_SCOPE_GRID[usize::from(inp[0])],
                U8_TO_SCOPE_GRID[usize::from(inp[1])],
                U8_TO_SCOPE_GRID[usize::from(inp[2])],
            ];
            *out = quantize_unit_rgb_to_u8(sample_scope_lut_tetrahedral_grid(lut, grid));
        }
        return true;
    }

    let u8_to_lin = srgb_u8_to_linear_lut();
    let transfer_luts = TransferLutRefs::resolve();
    let w_f = width.max(1) as f32;
    let h_f = height.max(1) as f32;
    let inv_w = 1.0 / w_f;
    let inv_h = 1.0 / h_f;
    let aspect = w_f / h_f;
    for py in 0..img_h {
        let v_coord = ((py as f32) + PIXEL_CENTER_OFFSET) * inv_h;
        let row_off = py * img_w;
        let row_src = &src_px[row_off..row_off + img_w];
        let row_dst = &mut dst_px[row_off..row_off + img_w];
        let mut x_center = PIXEL_CENTER_OFFSET;
        for (inp, out) in row_src.iter().zip(row_dst.iter_mut()) {
            let vig_lin = compute_optical_vignette_cos4_gain_shaped_cpu(
                [x_center * inv_w, v_coord],
                aspect,
                vignette,
                recipe.vignette_midpoint,
                recipe.vignette_feather,
            );
            x_center += 1.0;
            let grid = if (1.0 - vig_lin) <= ACTIVE_PARAM_EPS {
                [
                    U8_TO_SCOPE_GRID[usize::from(inp[0])],
                    U8_TO_SCOPE_GRID[usize::from(inp[1])],
                    U8_TO_SCOPE_GRID[usize::from(inp[2])],
                ]
            } else {
                [
                    transfer_luts.srgb_oetf_unit_f32(u8_to_lin[usize::from(inp[0])] * vig_lin)
                        * SCOPE_LUT_SPAN_F32,
                    transfer_luts.srgb_oetf_unit_f32(u8_to_lin[usize::from(inp[1])] * vig_lin)
                        * SCOPE_LUT_SPAN_F32,
                    transfer_luts.srgb_oetf_unit_f32(u8_to_lin[usize::from(inp[2])] * vig_lin)
                        * SCOPE_LUT_SPAN_F32,
                ]
            };
            *out = quantize_unit_rgb_to_u8(sample_scope_lut_tetrahedral_grid(lut, grid));
        }
    }
    true
}
