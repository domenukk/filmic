//! CPU reference pre-grade optical warp, lateral chromatic aberration, 5-band Cauchy dispersion,
//! log decode (`invert_log_curve`), radial lens shading, separable source-window blur, and flares,
//! matching `src/shaders/include/{pregrade_optics,optical_flares}.tmpl.wgsl` and
//! `src/shaders/film_grade_image.tmpl.wgsl` 1:1 (including backprojected ROI tile windows).

use std::borrow::Cow;

use crate::{
    color_science::{
        DirNeutralWarpLut, LENS_OPTICS_EPSILON, MultiscalePyramidConfig, NegativeScanConfig,
        apply_axial_defringe_12tap, apply_dir_coupler_pixel_with_mode,
        apply_dir_coupler_plane_scaled_with_mode_cpu, apply_moire_suppression_3x3,
        apply_negative_scan_inversion_scalar_rgb, apply_negative_scan_stage_plane_simd,
        apply_optical_dehaze_pixel, apply_physical_diffusion_and_dehaze_pixel,
        apply_pregrade_scene_linear_stages_cpu, compute_diffusion_core_radius_px,
        compute_dir_coupler_radius_px, iec_61966_2_1_eotf, iec_61966_2_1_oetf,
    },
    constants::{
        BLUR_MAX_SCALE, BLUR_MIN_SCALE, CCD_SPECULAR_BLOOM_RAW_FULL, CCD_SPECULAR_BLOOM_RAW_GAIN,
        CCD_SPECULAR_BLOOM_RAW_ONSET, CCD_SPECULAR_BLOOM_SRGB_FULL, CCD_SPECULAR_BLOOM_SRGB_GAIN,
        CCD_SPECULAR_BLOOM_SRGB_ONSET, DIFFUSION_CORE_TAP_AXIAL, DIFFUSION_CORE_TAP_CENTER,
        DIFFUSION_CORE_TAP_CORNER, DIR_GAUSS_AXIAL_WEIGHT, DIR_GAUSS_CENTER_WEIGHT,
        DIR_GAUSS_CORNER_WEIGHT, RGB_CHANNELS, U8_MAX_F32,
    },
    cpu_reference::luma_of,
    cpu_reference_spatial::{SpatialContext, eval_cas_and_eberhard_from_taps},
    gpu_compute_kernels::{PushConstants, create_push_constants},
    optics::{
        AnamorphicDesqueeze, apply_anamorphic_desqueeze_uv, apply_brown_conrady_uv_auto_crop,
        apply_homography_uv, aspect_normalized_half_diag_r2, is_identity_homography,
        sample_lanczos3_rgb_f32,
    },
    presets::{SensorEmulsionModel, StockSensitometry},
    recipe::FilmRecipe,
    tone_curves::smoothstep_scalar,
};

const IDENTITY_DESQUEEZE_EPSILON: f32 = 1.000_1;
const DISTORTION_COEFF_EPSILON: f32 = 1.0e-6;
const UV_CENTER: f32 = 0.5;
const CA_SHIFT_SCALE: f32 = 0.01;
const CAUCHY_DISPERSION_SCALE: f32 = 0.025;
const CAUCHY_SHIFTS: [f32; 4] = [-1.000, -0.450, 0.650, 1.738];
const CAUCHY_BLEND_R: [f32; 2] = [0.70, 0.30];
const CAUCHY_BLEND_G: [f32; 3] = [0.35, 0.50, 0.15];
const CAUCHY_BLEND_B: [f32; 2] = [0.30, 0.70];

const K_W0: f32 = 0.282_095;
const K_W1: f32 = 0.221_841;
const K_W2: f32 = 0.104_618;
const K_W3: f32 = 0.032_493_5;
const BLUR_STEPS: [f32; 3] = [1.0, 2.2, 3.8];

const ANAMORPHIC_LUMA_THRESH: f32 = 0.65;
const ANAMORPHIC_GAIN: f32 = 1.50;
const STREAK_OFFSETS_X: [f32; 4] = [0.008, 0.022, 0.055, 0.120];
const STREAK_WEIGHTS_X: [f32; 4] = [0.38, 0.28, 0.20, 0.14];
const STREAK_WEIGHT_BLUR: f32 = 0.25;

const GHOST_LUMA_THRESH: f32 = 0.70;
const GHOST_GAIN_SCALE: f32 = 1.80;
const GHOST_OFFSETS: [f32; 5] = [-0.80, -0.40, 0.30, 0.70, 1.20];
const GHOST_WEIGHTS: [f32; 5] = [0.18, 0.24, 0.12, 0.28, 0.15];
const GHOST_TINT: [f32; 3] = [0.45, 0.75, 1.00];

const STARBURST_LUMA_THRESH: f32 = 0.75;
const STARBURST_REACH: f32 = 0.040;
const STARBURST_STEPS: [f32; 3] = [0.33, 0.66, 1.00];
const STARBURST_WEIGHTS: [f32; 3] = [0.50, 0.30, 0.20];
const STARBURST_BASE_GAIN: f32 = 0.85;
const STARBURST_CHANNEL_SCALES: [f32; 3] = [1.0, 0.95, 0.85];
const SHARED_FAST_APRON_LIMIT: f32 = 2.0;

#[inline]
fn unpack_q3_13_low(packed: u32) -> f32 {
    let raw = u16::try_from(packed & 0xFFFF).unwrap_or(0).cast_signed();
    f32::from(raw) / PushConstants::LENS_DISTORTION_SCALE
}

#[inline]
fn unpack_q3_13_high(packed: u32) -> f32 {
    let raw = u16::try_from((packed >> 16) & 0xFFFF)
        .unwrap_or(0)
        .cast_signed();
    f32::from(raw) / PushConstants::LENS_DISTORTION_SCALE
}

/// Coordinate geometry mapping an output tile `(out_dims` at `tile_offset)` inside `full_dims`
/// to an extracted source ROI window `(src_dims` at `src_origin)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuTileWindow {
    pub out_dims: (u32, u32),
    pub tile_offset: (u32, u32),
    pub full_dims: (u32, u32),
    pub src_origin: (u32, u32),
    pub src_dims: (u32, u32),
}

impl CpuTileWindow {
    /// Identity full-frame window where source, output, and full-frame dimensions coincide.
    #[must_use]
    pub const fn full_frame(width: u32, height: u32) -> Self {
        Self {
            out_dims: (width, height),
            tile_offset: (0, 0),
            full_dims: (width, height),
            src_origin: (0, 0),
            src_dims: (width, height),
        }
    }

    /// Returns `true` when this window represents a sub-tile or distinct ROI source window.
    #[must_use]
    pub const fn is_tiled_or_roi(&self) -> bool {
        self.tile_offset.0 != 0
            || self.tile_offset.1 != 0
            || self.src_origin.0 != 0
            || self.src_origin.1 != 0
            || self.out_dims.0 != self.full_dims.0
            || self.out_dims.1 != self.full_dims.1
            || self.src_dims.0 != self.out_dims.0
            || self.src_dims.1 != self.out_dims.1
    }
}

/// Decodes packed `RGB8` bytes into raw normalized `[0.0, 1.0]` floats without log-curve inversion.
#[must_use]
pub fn unpack_raw_rgb8_plane(rgb_bytes: &[u8], pixel_count: usize) -> Vec<[f32; RGB_CHANNELS]> {
    let chunks = &rgb_bytes.as_chunks::<RGB_CHANNELS>().0[..pixel_count];
    chunks
        .iter()
        .map(|&[r, g, b]| {
            [
                f32::from(r) / U8_MAX_F32,
                f32::from(g) / U8_MAX_F32,
                f32::from(b) / U8_MAX_F32,
            ]
        })
        .collect()
}

/// Returns `true` when pre-grade optical warps, CA, dispersion, lens shading, log decode, flares,
/// or a non-identity [`CpuTileWindow`] require `pregrade_optics` evaluation.
#[must_use]
pub fn needs_pregrade_optics_eval(recipe: &FilmRecipe, window: &CpuTileWindow) -> bool {
    let is_raw = recipe.is_raw.is_raw();
    let desq = recipe.desqueeze_ratio.factor();
    window.is_tiled_or_roi()
        || (!is_raw && recipe.log_mode == crate::recipe::SensorLogMode::AcesCct)
        || !recipe.horizon_keystone_config().is_identity()
        || desq > IDENTITY_DESQUEEZE_EPSILON
        || recipe.lens_distortion_amount.abs() > DISTORTION_COEFF_EPSILON
        || recipe.lens_distortion_k2.abs() > DISTORTION_COEFF_EPSILON
        || recipe.chromatic_aberration_amount.abs() > DISTORTION_COEFF_EPSILON
        || recipe.spectral_dispersion_amount > DISTORTION_COEFF_EPSILON
        || recipe.lens_shading_r.abs() > DISTORTION_COEFF_EPSILON
        || recipe.lens_shading_g.abs() > DISTORTION_COEFF_EPSILON
        || recipe.lens_shading_b.abs() > DISTORTION_COEFF_EPSILON
        || recipe.flare_anamorphic_streak > 0.0
        || recipe.flare_ghost_intensity > 0.0
        || recipe.aperture_blades.blade_count() >= 5
        || recipe.diffusion_amount > LENS_OPTICS_EPSILON
        || recipe.dehaze_amount.abs() > LENS_OPTICS_EPSILON
        || recipe.defringe_amount > LENS_OPTICS_EPSILON
        || recipe.moire_suppression > LENS_OPTICS_EPSILON
        || recipe.has_active_pregrade_s79_5b2_stages()
}

#[inline]
fn read_clamped(plane: &[[f32; 3]], (w, h): (usize, usize), x: isize, y: isize) -> [f32; 3] {
    let cx = x
        .clamp(0, w.saturating_sub(1).cast_signed())
        .cast_unsigned();
    let cy = y
        .clamp(0, h.saturating_sub(1).cast_signed())
        .cast_unsigned();
    plane[cy * w + cx]
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "floored f32 pixel coordinates fit in isize"
)]
fn sample_bilinear(plane: &[[f32; 3]], dims: (usize, usize), fx: f32, fy: f32) -> [f32; 3] {
    let (bx, by) = (fx.floor(), fy.floor());
    let (ix, iy) = (bx as isize, by as isize);
    let (tx, ty) = (fx - bx, fy - by);
    let c00 = read_clamped(plane, dims, ix, iy);
    let c10 = read_clamped(plane, dims, ix + 1, iy);
    let c01 = read_clamped(plane, dims, ix, iy + 1);
    let c11 = read_clamped(plane, dims, ix + 1, iy + 1);
    std::array::from_fn(|ch| {
        let top = c00[ch] + (c10[ch] - c00[ch]) * tx;
        let bot = c01[ch] + (c11[ch] - c01[ch]) * tx;
        top + (bot - top) * ty
    })
}

fn blur_source_plane_separable(
    src_plane: &[[f32; 3]],
    (src_w, src_h): (usize, usize),
    scale: f32,
) -> Vec<[f32; 3]> {
    let clamped_scale = scale.clamp(BLUR_MIN_SCALE, BLUR_MAX_SCALE);
    let steps = BLUR_STEPS.map(|t| t * clamped_scale);
    let mut temp = vec![[0.0_f32; 3]; src_w * src_h];
    let horiz_row = |(py, dst_row): (usize, &mut [[f32; 3]])| {
        let fy = f32::from(u16::try_from(py).unwrap_or(u16::MAX));
        for (px, slot) in dst_row.iter_mut().enumerate() {
            let fx = f32::from(u16::try_from(px).unwrap_or(u16::MAX));
            let c0 = src_plane[py * src_w + px];
            let p1 = sample_bilinear(src_plane, (src_w, src_h), fx + steps[0], fy);
            let m1 = sample_bilinear(src_plane, (src_w, src_h), fx - steps[0], fy);
            let p2 = sample_bilinear(src_plane, (src_w, src_h), fx + steps[1], fy);
            let m2 = sample_bilinear(src_plane, (src_w, src_h), fx - steps[1], fy);
            let p3 = sample_bilinear(src_plane, (src_w, src_h), fx + steps[2], fy);
            let m3 = sample_bilinear(src_plane, (src_w, src_h), fx - steps[2], fy);
            *slot = std::array::from_fn(|c| {
                c0[c] * K_W0
                    + (p1[c] + m1[c]) * K_W1
                    + (p2[c] + m2[c]) * K_W2
                    + (p3[c] + m3[c]) * K_W3
            });
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if src_w.saturating_mul(src_h) >= super::MIN_CPU_PARALLEL_PIXELS {
        use rayon::prelude::*;
        temp.par_chunks_exact_mut(src_w)
            .enumerate()
            .for_each(horiz_row);
    } else {
        temp.chunks_exact_mut(src_w).enumerate().for_each(horiz_row);
    }
    #[cfg(target_arch = "wasm32")]
    {
        temp.chunks_exact_mut(src_w).enumerate().for_each(horiz_row);
    }
    let mut out = vec![[0.0_f32; 3]; src_w * src_h];
    let vert_row = |(py, dst_row): (usize, &mut [[f32; 3]])| {
        let fy = f32::from(u16::try_from(py).unwrap_or(u16::MAX));
        for (px, slot) in dst_row.iter_mut().enumerate() {
            let fx = f32::from(u16::try_from(px).unwrap_or(u16::MAX));
            let c0 = temp[py * src_w + px];
            let p1 = sample_bilinear(&temp, (src_w, src_h), fx, fy + steps[0]);
            let m1 = sample_bilinear(&temp, (src_w, src_h), fx, fy - steps[0]);
            let p2 = sample_bilinear(&temp, (src_w, src_h), fx, fy + steps[1]);
            let m2 = sample_bilinear(&temp, (src_w, src_h), fx, fy - steps[1]);
            let p3 = sample_bilinear(&temp, (src_w, src_h), fx, fy + steps[2]);
            let m3 = sample_bilinear(&temp, (src_w, src_h), fx, fy - steps[2]);
            *slot = std::array::from_fn(|c| {
                c0[c] * K_W0
                    + (p1[c] + m1[c]) * K_W1
                    + (p2[c] + m2[c]) * K_W2
                    + (p3[c] + m3[c]) * K_W3
            });
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if src_w.saturating_mul(src_h) >= super::MIN_CPU_PARALLEL_PIXELS {
        use rayon::prelude::*;
        out.par_chunks_exact_mut(src_w)
            .enumerate()
            .for_each(vert_row);
        return out;
    }
    out.chunks_exact_mut(src_w).enumerate().for_each(vert_row);
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SamplerDomain {
    RawLinear,
    SrgbEncoded,
    LogDecode,
}

struct OpticsSampler<'a> {
    src_plane: &'a [[f32; 3]],
    raw_blurred: &'a [[f32; 3]],
    src_dims: (usize, usize),
    src_origin: [f32; 2],
    tile_offset: [f32; 2],
    full_dims: [f32; 2],
    aspect: f32,
    keystone_inv: Option<[[f32; 3]; 3]>,
    desqueeze: AnamorphicDesqueeze,
    k1: f32,
    k2: f32,
    auto_lens_crop: bool,
    has_warp: bool,
    domain: SamplerDomain,
    neg_scan: NegativeScanConfig,
    shading: [f32; 3],
    pc: PushConstants,
}

impl OpticsSampler<'_> {
    #[inline]
    fn is_identity_pixel_copy(&self, window: &CpuTileWindow) -> bool {
        !self.has_warp
            && self.domain != SamplerDomain::LogDecode
            && !self.neg_scan.enabled
            && unpack_q3_13_high(self.pc.packed_halation_ca) <= 0.0
            && self.pc.spectral_dispersion_amount() <= 0.0
            && self.shading == [0.0, 0.0, 0.0]
            && !window.is_tiled_or_roi()
    }

    #[inline]
    fn is_neg_scan_only_copy(&self, window: &CpuTileWindow) -> bool {
        self.neg_scan.enabled
            && !self.has_warp
            && self.domain != SamplerDomain::LogDecode
            && unpack_q3_13_high(self.pc.packed_halation_ca) <= 0.0
            && self.pc.spectral_dispersion_amount() <= 0.0
            && self.shading == [0.0, 0.0, 0.0]
            && !window.is_tiled_or_roi()
    }

    #[inline]
    fn sample_uv(&self, uv: [f32; 2]) -> [f32; 3] {
        let sx = uv[0] * self.full_dims[0] - self.src_origin[0] - UV_CENTER;
        let sy = uv[1] * self.full_dims[1] - self.src_origin[1] - UV_CENTER;
        sample_bilinear(self.src_plane, self.src_dims, sx, sy)
    }

    #[inline]
    fn sample_primary_warped_uv(&self, uv: [f32; 2]) -> [f32; 3] {
        let sx = uv[0] * self.full_dims[0] - self.src_origin[0] - UV_CENTER;
        let sy = uv[1] * self.full_dims[1] - self.src_origin[1] - UV_CENTER;
        sample_lanczos3_rgb_f32(self.src_plane, self.src_dims, sx, sy)
    }

    #[inline]
    fn warp_uv(&self, uv: [f32; 2]) -> [f32; 2] {
        let hom_uv = self
            .keystone_inv
            .as_ref()
            .map_or(uv, |h| apply_homography_uv(uv, h));
        let desq = apply_anamorphic_desqueeze_uv(hom_uv, self.desqueeze);
        apply_brown_conrady_uv_auto_crop(desq, self.aspect, self.k1, self.k2, self.auto_lens_crop)
    }

    #[inline]
    fn shade_and_decode(&self, distorted_uv: [f32; 2], mut px: [f32; 3]) -> [f32; 3] {
        if self.domain == SamplerDomain::LogDecode {
            px = px.map(|v| (2.0_f32.powf(v) - 1.0).max(0.0));
        }
        let r2 = aspect_normalized_half_diag_r2(distorted_uv, self.aspect);
        let shaded = [
            px[0] * (1.0 + self.shading[0] * r2),
            px[1] * (1.0 + self.shading[1] * r2),
            px[2] * (1.0 + self.shading[2] * r2),
        ];
        if !self.neg_scan.enabled {
            return shaded;
        }
        if self.domain == SamplerDomain::RawLinear {
            apply_negative_scan_inversion_scalar_rgb(shaded, &self.neg_scan)
        } else {
            let lin = shaded.map(iec_61966_2_1_eotf);
            apply_negative_scan_inversion_scalar_rgb(lin, &self.neg_scan)
                .map(|v| iec_61966_2_1_oetf(v.clamp(0.0, 1.0)))
        }
    }

    fn eval_post_optics_pixel(&self, out_x: usize, out_y: usize) -> [f32; 3] {
        let gx = f32::from(u16::try_from(out_x).unwrap_or(u16::MAX)) + self.tile_offset[0];
        let gy = f32::from(u16::try_from(out_y).unwrap_or(u16::MAX)) + self.tile_offset[1];
        let uv = [
            (gx + UV_CENTER) / self.full_dims[0],
            (gy + UV_CENTER) / self.full_dims[1],
        ];
        let dist_uv = self.warp_uv(uv);
        let mut px = if self.has_warp {
            self.sample_primary_warped_uv(dist_uv)
        } else {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "bounded pixel coordinates fit in isize"
            )]
            let (sx, sy) = (
                (gx - self.src_origin[0]) as isize,
                (gy - self.src_origin[1]) as isize,
            );
            read_clamped(self.src_plane, self.src_dims, sx, sy)
        };
        let ca = unpack_q3_13_high(self.pc.packed_halation_ca);
        if ca > 0.0 {
            let off = [dist_uv[0] - UV_CENTER, dist_uv[1] - UV_CENTER];
            let shift = ca * (off[0] * off[0] + off[1] * off[1]).sqrt() * CA_SHIFT_SCALE;
            let r = self.sample_uv([dist_uv[0] + off[0] * shift, dist_uv[1] + off[1] * shift])[0];
            let b = self.sample_uv([dist_uv[0] - off[0] * shift, dist_uv[1] - off[1] * shift])[2];
            px = [r, px[1], b];
        }
        let disp = self.pc.spectral_dispersion_amount();
        if disp > 0.0 {
            let off = [dist_uv[0] - UV_CENTER, dist_uv[1] - UV_CENTER];
            let base = disp * CAUCHY_DISPERSION_SCALE * (off[0] * off[0] + off[1] * off[1]);
            let sr = self.sample_uv([
                dist_uv[0] + off[0] * base * CAUCHY_SHIFTS[0],
                dist_uv[1] + off[1] * base * CAUCHY_SHIFTS[0],
            ]);
            let sa = self.sample_uv([
                dist_uv[0] + off[0] * base * CAUCHY_SHIFTS[1],
                dist_uv[1] + off[1] * base * CAUCHY_SHIFTS[1],
            ]);
            let sc = self.sample_uv([
                dist_uv[0] + off[0] * base * CAUCHY_SHIFTS[2],
                dist_uv[1] + off[1] * base * CAUCHY_SHIFTS[2],
            ]);
            let sb = self.sample_uv([
                dist_uv[0] + off[0] * base * CAUCHY_SHIFTS[3],
                dist_uv[1] + off[1] * base * CAUCHY_SHIFTS[3],
            ]);
            px = [
                sr[0] * CAUCHY_BLEND_R[0] + sa[0] * CAUCHY_BLEND_R[1],
                sa[1] * CAUCHY_BLEND_G[0] + px[1] * CAUCHY_BLEND_G[1] + sc[1] * CAUCHY_BLEND_G[2],
                sc[2] * CAUCHY_BLEND_B[0] + sb[2] * CAUCHY_BLEND_B[1],
            ];
        }
        self.shade_and_decode(dist_uv, px)
    }

    fn sample_local_blurred(&self, col_f: f32, row_f: f32) -> [f32; 3] {
        let gx = col_f + self.tile_offset[0];
        let gy = row_f + self.tile_offset[1];
        let uv = [
            (gx + UV_CENTER) / self.full_dims[0],
            (gy + UV_CENTER) / self.full_dims[1],
        ];
        let dist_uv = self.warp_uv(uv);
        let (sx, sy) = if self.has_warp {
            (
                dist_uv[0] * self.full_dims[0] - self.src_origin[0] - UV_CENTER,
                dist_uv[1] * self.full_dims[1] - self.src_origin[1] - UV_CENTER,
            )
        } else {
            (gx - self.src_origin[0], gy - self.src_origin[1])
        };
        let blurred = sample_bilinear(self.raw_blurred, self.src_dims, sx, sy);
        self.shade_and_decode(dist_uv, blurred)
    }

    fn eval_fast_post_optics_neighbor(&self, col_f: f32, row_f: f32) -> [f32; 3] {
        let gx = (col_f + self.tile_offset[0]).clamp(0.0, (self.full_dims[0] - 1.0).max(0.0));
        let gy = (row_f + self.tile_offset[1]).clamp(0.0, (self.full_dims[1] - 1.0).max(0.0));
        let uv = [
            (gx + UV_CENTER) / self.full_dims[0],
            (gy + UV_CENTER) / self.full_dims[1],
        ];
        let dist_uv = self.warp_uv(uv);
        let (sx, sy) = if self.has_warp {
            (
                dist_uv[0] * self.full_dims[0] - self.src_origin[0] - UV_CENTER,
                dist_uv[1] * self.full_dims[1] - self.src_origin[1] - UV_CENTER,
            )
        } else {
            (gx - self.src_origin[0], gy - self.src_origin[1])
        };
        let px = sample_bilinear(self.src_plane, self.src_dims, sx, sy);
        self.shade_and_decode(dist_uv, px)
    }

    #[inline]
    fn sample_local_offset(
        &self,
        plane: &[[f32; 3]],
        out_dims: (usize, usize),
        (fx, fy): (f32, f32),
        (ox, oy): (f32, f32),
    ) -> [f32; 3] {
        if ox.abs() <= SHARED_FAST_APRON_LIMIT && oy.abs() <= SHARED_FAST_APRON_LIMIT {
            sample_bilinear(plane, out_dims, fx + ox, fy + oy)
        } else {
            self.eval_fast_post_optics_neighbor(fx + ox, fy + oy)
        }
    }

    fn apply_flares(&self, (col_f, row_f): (f32, f32), mut color: [f32; 3]) -> [f32; 3] {
        let uv = [
            (col_f + self.tile_offset[0] + UV_CENTER) / self.full_dims[0],
            (row_f + self.tile_offset[1] + UV_CENTER) / self.full_dims[1],
        ];
        let streak = self.pc.flare_anamorphic_streak();
        if streak > 0.0 && !self.raw_blurred.is_empty() {
            let b_ex = (luma_of(self.sample_local_blurred(col_f, row_f)) - ANAMORPHIC_LUMA_THRESH)
                .max(0.0);
            let mut energy = b_ex * STREAK_WEIGHT_BLUR;
            for (dx, w) in STREAK_OFFSETS_X.into_iter().zip(STREAK_WEIGHTS_X) {
                let ep = (luma_of(self.sample_uv([uv[0] + dx, uv[1]])) - ANAMORPHIC_LUMA_THRESH)
                    .max(0.0);
                let en = (luma_of(self.sample_uv([uv[0] - dx, uv[1]])) - ANAMORPHIC_LUMA_THRESH)
                    .max(0.0);
                energy += f32::midpoint(ep, en) * w;
            }
            if energy > 0.0 {
                let tint = match self.pc.flare_streak_tint() {
                    1 => [1.00, 0.68, 0.22],
                    2 => [0.95, 0.25, 0.85],
                    3 => [0.90, 0.92, 0.95],
                    _ => [0.25, 0.65, 1.00],
                };
                let g = energy * streak * ANAMORPHIC_GAIN;
                color = std::array::from_fn(|c| color[c] + g * tint[c]);
            }
        }
        let ghosts = self.pc.flare_ghost_intensity();
        if ghosts > 0.0 {
            let off = [uv[0] - UV_CENTER, uv[1] - UV_CENTER];
            let mut sum_g = 0.0_f32;
            for (go, gw) in GHOST_OFFSETS.into_iter().zip(GHOST_WEIGHTS) {
                let s = self.sample_uv([UV_CENTER - off[0] * go, UV_CENTER - off[1] * go]);
                sum_g += (luma_of(s) - GHOST_LUMA_THRESH).max(0.0) * gw;
            }
            let tg = sum_g * ghosts * GHOST_GAIN_SCALE;
            color = std::array::from_fn(|c| color[c] + tg * GHOST_TINT[c]);
        }
        let ray_count: u16 = match self.pc.aperture_blades() {
            5 => 10,
            6 => 6,
            7 => 14,
            8 => 8,
            9 => 18,
            _ => 0,
        };
        if ray_count > 0 {
            let step_ang = std::f32::consts::PI / f32::from(ray_count);
            let mut sb_e = 0.0_f32;
            for r in 0..ray_count {
                let ang = f32::from(r) * step_ang;
                let (dx, dy) = (ang.cos() * STARBURST_REACH, ang.sin() * STARBURST_REACH);
                for (st, sw) in STARBURST_STEPS.into_iter().zip(STARBURST_WEIGHTS) {
                    let fp = self.sample_uv([uv[0] + dx * st, uv[1] + dy * st]);
                    let fn_ = self.sample_uv([uv[0] - dx * st, uv[1] - dy * st]);
                    sb_e += ((luma_of(fp) - STARBURST_LUMA_THRESH).max(0.0)
                        + (luma_of(fn_) - STARBURST_LUMA_THRESH).max(0.0))
                        * sw;
                }
            }
            let gain = sb_e * STARBURST_BASE_GAIN / f32::from(ray_count).sqrt();
            color = std::array::from_fn(|c| color[c] + gain * STARBURST_CHANNEL_SCALES[c]);
        }
        color
    }
}

fn apply_cas_and_eberhard_px(
    plane: &[[f32; 3]],
    sampler: &OpticsSampler<'_>,
    out_dims: (usize, usize),
    (fx, fy): (f32, f32),
    color: [f32; 3],
    ctx: &SpatialContext,
) -> [f32; 3] {
    let sharp = unpack_q3_13_high(sampler.pc.packed_clarity_sharpening);
    if sharp <= 0.0 && ctx.eberhard_acutance <= 0.0 {
        return color;
    }
    let s = ctx.spatial_scale.clamp(BLUR_MIN_SCALE, BLUR_MAX_SCALE);
    let taps = [
        sampler.sample_local_offset(plane, out_dims, (fx, fy), (0.0, -s)),
        sampler.sample_local_offset(plane, out_dims, (fx, fy), (-s, 0.0)),
        sampler.sample_local_offset(plane, out_dims, (fx, fy), (s, 0.0)),
        sampler.sample_local_offset(plane, out_dims, (fx, fy), (0.0, s)),
    ];
    eval_cas_and_eberhard_from_taps(color, taps, s, sharp, ctx)
}

fn apply_post_nlm_spatial_pixel(
    plane: &[[f32; 3]],
    sampler: &OpticsSampler<'_>,
    out_dims: (usize, usize),
    (fx, fy): (f32, f32),
    color: [f32; 3],
    ctx: &SpatialContext,
) -> [f32; 3] {
    let c_flare = sampler.apply_flares((fx, fy), color);
    apply_cas_and_eberhard_px(plane, sampler, out_dims, (fx, fy), c_flare, ctx)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "bounded image dimensions (< 65536) fit losslessly in f32"
)]
fn build_optics_sampler<'a>(
    src_plane: &'a [[f32; RGB_CHANNELS]],
    raw_blurred: &'a [[f32; RGB_CHANNELS]],
    window: CpuTileWindow,
    recipe: &FilmRecipe,
    (is_raw, pc, neg_scan): (bool, PushConstants, NegativeScanConfig),
    keystone_inv: Option<[[f32; 3]; 3]>,
) -> OpticsSampler<'a> {
    let (src_w, src_h) = (window.src_dims.0 as usize, window.src_dims.1 as usize);
    let active_keystone = keystone_inv.filter(|h| !is_identity_homography(h));
    let desqueeze = AnamorphicDesqueeze::from_code(pc.desqueeze_ratio());
    let (k1, k2) = (pc.lens_distortion_k1(), pc.lens_distortion_k2());
    let has_warp = active_keystone.is_some()
        || desqueeze.factor() > IDENTITY_DESQUEEZE_EPSILON
        || k1.abs() > DISTORTION_COEFF_EPSILON
        || k2.abs() > DISTORTION_COEFF_EPSILON;
    let full_width = window.full_dims.0.max(1) as f32;
    let full_height = window.full_dims.1.max(1) as f32;
    let domain = if is_raw {
        SamplerDomain::RawLinear
    } else if recipe.log_mode == crate::recipe::SensorLogMode::AcesCct {
        SamplerDomain::LogDecode
    } else {
        SamplerDomain::SrgbEncoded
    };
    OpticsSampler {
        src_plane: &src_plane[..src_w * src_h],
        raw_blurred,
        src_dims: (src_w, src_h),
        src_origin: [window.src_origin.0 as f32, window.src_origin.1 as f32],
        tile_offset: [window.tile_offset.0 as f32, window.tile_offset.1 as f32],
        full_dims: [full_width, full_height],
        aspect: full_width / full_height.max(1.0),
        keystone_inv: active_keystone,
        desqueeze,
        k1,
        k2,
        auto_lens_crop: recipe.lens_correction.is_auto(),
        has_warp,
        domain,
        neg_scan,
        shading: [
            unpack_q3_13_low(pc.packed_lens_shading_rg),
            unpack_q3_13_high(pc.packed_lens_shading_rg),
            unpack_q3_13_low(pc.packed_lens_shading_b_ltm),
        ],
        pc,
    }
}

#[inline]
fn sample_scaled_3x3_post_optics(
    plane: &[[f32; 3]],
    sampler: &OpticsSampler<'_>,
    dims: (usize, usize),
    (px, py): (usize, usize),
    (fx, fy): (f32, f32),
    radius_px: f32,
    (w_center, w_axial, w_corner): (f32, f32, f32),
) -> [f32; 3] {
    let ctr = plane[py * dims.0 + px];
    let tl = sampler.sample_local_offset(plane, dims, (fx, fy), (-radius_px, -radius_px));
    let tr = sampler.sample_local_offset(plane, dims, (fx, fy), (radius_px, -radius_px));
    let bl = sampler.sample_local_offset(plane, dims, (fx, fy), (-radius_px, radius_px));
    let br = sampler.sample_local_offset(plane, dims, (fx, fy), (radius_px, radius_px));
    let n = sampler.sample_local_offset(plane, dims, (fx, fy), (0.0, -radius_px));
    let w = sampler.sample_local_offset(plane, dims, (fx, fy), (-radius_px, 0.0));
    let e = sampler.sample_local_offset(plane, dims, (fx, fy), (radius_px, 0.0));
    let s = sampler.sample_local_offset(plane, dims, (fx, fy), (0.0, radius_px));
    std::array::from_fn(|ch| {
        w_corner * (tl[ch] + tr[ch] + bl[ch] + br[ch])
            + w_axial * (n[ch] + w[ch] + e[ch] + s[ch])
            + w_center * ctr[ch]
    })
}

/// Delegates 2-scale physical diffusion + dehaze directly to the verified `crates/lens-optics`
/// single-source-of-truth (`apply_physical_diffusion_and_dehaze_pixel`).
#[inline]
fn eval_diffusion_and_dehaze_via_ssot(
    color: [f32; 3],
    fine_sample: Option<[f32; 3]>,
    bl_sample: [f32; 3],
    diffusion_amount: f32,
    dehaze_amount: f32,
    is_raw: bool,
) -> [f32; 3] {
    match fine_sample {
        Some(core_blurred) => apply_physical_diffusion_and_dehaze_pixel(
            color,
            core_blurred,
            bl_sample,
            diffusion_amount,
            dehaze_amount,
            is_raw,
        ),
        None => apply_optical_dehaze_pixel(color, bl_sample, dehaze_amount, is_raw),
    }
}

fn sample_neighbors_3x3(
    plane: &[[f32; 3]],
    dims: (usize, usize),
    px: usize,
    py: usize,
) -> [[f32; 3]; 8] {
    let (ix, iy) = (px.cast_signed(), py.cast_signed());
    [
        read_clamped(plane, dims, ix, iy - 1),
        read_clamped(plane, dims, ix, iy + 1),
        read_clamped(plane, dims, ix - 1, iy),
        read_clamped(plane, dims, ix + 1, iy),
        read_clamped(plane, dims, ix - 1, iy - 1),
        read_clamped(plane, dims, ix + 1, iy - 1),
        read_clamped(plane, dims, ix - 1, iy + 1),
        read_clamped(plane, dims, ix + 1, iy + 1),
    ]
}

fn sample_defringe_12tap(
    plane: &[[f32; 3]],
    dims: (usize, usize),
    px: usize,
    py: usize,
) -> [[f32; 3]; 12] {
    let n8 = sample_neighbors_3x3(plane, dims, px, py);
    let (ix, iy) = (px.cast_signed(), py.cast_signed());
    [
        n8[0],
        n8[1],
        n8[2],
        n8[3],
        n8[4],
        n8[5],
        n8[6],
        n8[7],
        read_clamped(plane, dims, ix, iy - 2),
        read_clamped(plane, dims, ix, iy + 2),
        read_clamped(plane, dims, ix - 2, iy),
        read_clamped(plane, dims, ix + 2, iy),
    ]
}

/// Optional pre-grade overrides (`keystone_inv` homography and [`SensorEmulsionModel`]).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct PregradeOpticsOptions {
    pub(crate) keystone_inv: Option<[[f32; 3]; 3]>,
    pub(crate) sensor_model: SensorEmulsionModel,
}

#[derive(Debug, Clone, Copy)]
struct SpatialPassFlags {
    has_nlm: bool,
    has_dir: bool,
    has_post: bool,
    sensor_model: SensorEmulsionModel,
}

/// Applies the neutral/pearly `CompactCcd2005` bright-point specular bloom pass matching
/// `apply_optical_diffusion_and_dehaze` in `lens_optics.tmpl.wgsl` 1:1.
#[inline]
#[must_use]
pub fn apply_ccd_specular_bloom_pixel(
    color: [f32; 3],
    blurred: [f32; 3],
    diffusion_amount: f32,
    is_raw: bool,
) -> [f32; 3] {
    if diffusion_amount <= LENS_OPTICS_EPSILON {
        return color;
    }
    let (lin, bl_lin) = if is_raw {
        (color.map(|v| v.max(0.0)), blurred.map(|v| v.max(0.0)))
    } else {
        (
            color.map(|v| iec_61966_2_1_eotf(v.clamp(0.0, 1.0))),
            blurred.map(|v| iec_61966_2_1_eotf(v.clamp(0.0, 1.0))),
        )
    };
    let excess = [
        (bl_lin[0] - lin[0]).max(0.0),
        (bl_lin[1] - lin[1]).max(0.0),
        (bl_lin[2] - lin[2]).max(0.0),
    ];
    let excess_y = luma_of(excess);
    let (bloom_onset, bloom_full, bloom_gain) = if is_raw {
        (
            CCD_SPECULAR_BLOOM_RAW_ONSET,
            CCD_SPECULAR_BLOOM_RAW_FULL,
            CCD_SPECULAR_BLOOM_RAW_GAIN,
        )
    } else {
        (
            CCD_SPECULAR_BLOOM_SRGB_ONSET,
            CCD_SPECULAR_BLOOM_SRGB_FULL,
            CCD_SPECULAR_BLOOM_SRGB_GAIN,
        )
    };
    let bloom_w = smoothstep_scalar(bloom_onset, bloom_full, excess_y)
        * diffusion_amount.clamp(0.0, 1.0)
        * bloom_gain;
    let out_lin =
        std::array::from_fn(|ch| (lin[ch] + (excess[ch] * bloom_w) / (1.0 + lin[ch])).max(0.0));
    if is_raw {
        out_lin
    } else {
        out_lin.map(|v| iec_61966_2_1_oetf(v.clamp(0.0, 1.0)))
    }
}

struct SpatialPixelEval<'a> {
    post_optics: &'a [[f32; 3]],
    sampler: &'a OpticsSampler<'a>,
    dims: (usize, usize),
    nlm_recipe: &'a FilmRecipe,
    passes: SpatialPassFlags,
    ctx: &'a SpatialContext,
    has_moire: bool,
    has_defringe: bool,
    has_mist_dehaze: bool,
    r_dir: f32,
    r_core: f32,
    dirlut: Option<DirNeutralWarpLut>,
}

impl SpatialPixelEval<'_> {
    fn eval(&self, px: usize, py: usize, fy: f32) -> [f32; 3] {
        let fx = f32::from(u16::try_from(px).unwrap_or(u16::MAX));
        let mut c = self.post_optics[py * self.dims.0 + px];
        if self.passes.has_nlm {
            c = crate::cpu_reference_spatial::apply_opponent_denoise_pixel(
                self.post_optics,
                self.dims,
                (px, py),
                c,
                self.nlm_recipe,
                self.ctx,
            );
        }
        if self.has_moire {
            let nb = sample_neighbors_3x3(self.post_optics, self.dims, px, py);
            c = apply_moire_suppression_3x3(c, &nb, self.nlm_recipe.moire_suppression);
        }
        if self.has_defringe {
            let ring = sample_defringe_12tap(self.post_optics, self.dims, px, py);
            c = apply_axial_defringe_12tap(c, &ring, self.nlm_recipe.defringe_amount);
        }
        if self.passes.has_dir {
            let dir_bar = sample_scaled_3x3_post_optics(
                self.post_optics,
                self.sampler,
                self.dims,
                (px, py),
                (fx, fy),
                self.r_dir,
                (
                    DIR_GAUSS_CENTER_WEIGHT,
                    DIR_GAUSS_AXIAL_WEIGHT,
                    DIR_GAUSS_CORNER_WEIGHT,
                ),
            );
            c = apply_dir_coupler_pixel_with_mode(
                c,
                dir_bar,
                self.ctx.dir_coupler_strength,
                self.ctx.dir_coupler_mode,
                self.dirlut.as_ref(),
            );
        }
        let mut cached_bl: Option<[f32; 3]> = None;
        if self.has_mist_dehaze {
            let bl = self.sampler.sample_local_blurred(fx, fy);
            cached_bl = Some(bl);
            let fine_opt = (!self.passes.sensor_model.is_compact_ccd()
                && self.nlm_recipe.diffusion_amount > LENS_OPTICS_EPSILON)
                .then(|| {
                    sample_scaled_3x3_post_optics(
                        self.post_optics,
                        self.sampler,
                        self.dims,
                        (px, py),
                        (fx, fy),
                        self.r_core,
                        (
                            DIFFUSION_CORE_TAP_CENTER,
                            DIFFUSION_CORE_TAP_AXIAL,
                            DIFFUSION_CORE_TAP_CORNER,
                        ),
                    )
                });
            let legacy_dehaze = if self.nlm_recipe.has_active_legacy_dehaze() {
                self.nlm_recipe.dehaze_amount
            } else {
                0.0
            };
            c = eval_diffusion_and_dehaze_via_ssot(
                c,
                fine_opt,
                bl,
                self.nlm_recipe.diffusion_amount,
                legacy_dehaze,
                self.ctx.is_raw,
            );
        }
        if self.passes.has_post {
            c = apply_post_nlm_spatial_pixel(
                self.post_optics,
                self.sampler,
                self.dims,
                (fx, fy),
                c,
                self.ctx,
            );
        }
        if self.passes.sensor_model.is_compact_ccd()
            && self.nlm_recipe.diffusion_amount > LENS_OPTICS_EPSILON
            && let Some(bl) = cached_bl
        {
            c = apply_ccd_specular_bloom_pixel(
                c,
                bl,
                self.nlm_recipe.diffusion_amount,
                self.ctx.is_raw,
            );
        }
        c
    }
}

fn dispatch_post_optics_spatial_rows(
    post_optics: &[[f32; 3]],
    sampler: &OpticsSampler<'_>,
    dims: (usize, usize),
    nlm_recipe: &FilmRecipe,
    passes: SpatialPassFlags,
    ctx: &SpatialContext,
) -> Vec<[f32; 3]> {
    let (out_w, out_h) = dims;
    let dirlut = (passes.has_dir && ctx.dir_coupler_mode.is_full_density())
        .then(|| DirNeutralWarpLut::for_dir_coupler(ctx.dir_coupler_strength));
    let evaluator = SpatialPixelEval {
        post_optics,
        sampler,
        dims,
        nlm_recipe,
        passes,
        ctx,
        has_moire: nlm_recipe.moire_suppression > LENS_OPTICS_EPSILON,
        has_defringe: nlm_recipe.defringe_amount > LENS_OPTICS_EPSILON,
        has_mist_dehaze: nlm_recipe.diffusion_amount > LENS_OPTICS_EPSILON
            || nlm_recipe.has_active_legacy_dehaze(),
        r_dir: compute_dir_coupler_radius_px(ctx.spatial_scale, ctx.film_gauge_mm),
        r_core: compute_diffusion_core_radius_px(ctx.spatial_scale, ctx.film_gauge_mm),
        dirlut,
    };
    let mut out = vec![[0.0_f32; 3]; out_w * out_h];
    let eval_row = |(py, dst_row): (usize, &mut [[f32; 3]])| {
        let fy = f32::from(u16::try_from(py).unwrap_or(u16::MAX));
        for (px, slot) in dst_row.iter_mut().enumerate() {
            *slot = evaluator.eval(px, py, fy);
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if out_w.saturating_mul(out_h) >= super::MIN_CPU_PARALLEL_PIXELS {
        use rayon::prelude::*;
        out.par_chunks_exact_mut(out_w)
            .enumerate()
            .for_each(eval_row);
        return out;
    }
    out.chunks_exact_mut(out_w).enumerate().for_each(eval_row);
    out
}

fn eval_post_optics_plane<'a>(
    sampler: &OpticsSampler<'_>,
    active_src: &'a [[f32; 3]],
    window: &CpuTileWindow,
    (out_w, out_h): (usize, usize),
) -> Cow<'a, [[f32; 3]]> {
    if sampler.is_identity_pixel_copy(window) {
        return Cow::Borrowed(active_src);
    }
    if sampler.is_neg_scan_only_copy(window) {
        let mut inverted = active_src[..out_w * out_h].to_vec();
        apply_negative_scan_stage_plane_simd(
            &mut inverted,
            &sampler.neg_scan,
            sampler.domain == SamplerDomain::RawLinear,
        );
        return Cow::Owned(inverted);
    }
    let mut warped = vec![[0.0_f32; 3]; out_w * out_h];
    let eval_warp_row = |(py, row): (usize, &mut [[f32; 3]])| {
        for (px, slot) in row.iter_mut().enumerate() {
            *slot = sampler.eval_post_optics_pixel(px, py);
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if out_w.saturating_mul(out_h) >= super::MIN_CPU_PARALLEL_PIXELS {
        use rayon::prelude::*;
        warped
            .par_chunks_exact_mut(out_w)
            .enumerate()
            .for_each(eval_warp_row);
        return Cow::Owned(warped);
    }
    warped
        .chunks_exact_mut(out_w)
        .enumerate()
        .for_each(eval_warp_row);
    Cow::Owned(warped)
}

#[must_use]
pub fn evaluate_pregrade_optics_and_spatial_cpu(
    src_plane: &[[f32; RGB_CHANNELS]],
    window: CpuTileWindow,
    recipe: &FilmRecipe,
    ctx: SpatialContext,
) -> Vec<[f32; RGB_CHANNELS]> {
    let sensor_model = StockSensitometry::resolve(recipe, None).sensor_model;
    evaluate_pregrade_optics_and_spatial_with_options_cpu(
        src_plane,
        window,
        recipe,
        ctx,
        PregradeOpticsOptions {
            keystone_inv: None,
            sensor_model,
        },
    )
}

fn prepare_pyramid_source_plane<'a>(
    src_slice: &'a [[f32; RGB_CHANNELS]],
    window: &CpuTileWindow,
    recipe: &FilmRecipe,
    ctx: &SpatialContext,
) -> (Cow<'a, [[f32; RGB_CHANNELS]]>, NegativeScanConfig) {
    let pyr_cfg = MultiscalePyramidConfig::from_resolved_parts(
        recipe,
        ctx.halation_tint,
        (ctx.noise_a, ctx.noise_b),
        ctx.is_rec2020,
        ctx.spatial_scale,
    )
    .with_full_long_edge_px(ctx.full_long_edge_px)
    .with_film_gauge_mm(ctx.film_gauge_mm)
    .with_negative_scan(ctx.negative_scan);
    apply_pregrade_scene_linear_stages_cpu(
        src_slice,
        (window.src_dims, window.src_origin, window.full_dims),
        recipe,
        pyr_cfg,
        ctx.is_rec2020,
    )
}

pub(crate) fn evaluate_pregrade_optics_and_spatial_with_options_cpu(
    src_plane: &[[f32; RGB_CHANNELS]],
    window: CpuTileWindow,
    recipe: &FilmRecipe,
    ctx: SpatialContext,
    options: PregradeOpticsOptions,
) -> Vec<[f32; RGB_CHANNELS]> {
    let (out_w, out_h) = (window.out_dims.0 as usize, window.out_dims.1 as usize);
    let (src_w, src_h) = (window.src_dims.0 as usize, window.src_dims.1 as usize);
    if out_w == 0 || out_h == 0 || src_w == 0 || src_h == 0 || src_plane.len() < src_w * src_h {
        return vec![[0.0; RGB_CHANNELS]; out_w * out_h];
    }
    let pc = create_push_constants(
        window.out_dims.0,
        window.out_dims.1,
        recipe,
        recipe.time,
        false,
    );
    let (active_src, post_pyr_neg_scan) =
        prepare_pyramid_source_plane(&src_plane[..src_w * src_h], &window, recipe, &ctx);
    let needs_blur = pc.flare_anamorphic_streak() > 0.0
        || recipe.diffusion_amount > LENS_OPTICS_EPSILON
        || recipe.has_active_legacy_dehaze();
    let raw_blurred = if needs_blur {
        blur_source_plane_separable(&active_src, (src_w, src_h), ctx.spatial_scale)
    } else {
        Vec::new()
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "bounded image dimensions (< 65536) fit losslessly in f32"
    )]
    let resolved_keystone_inv = options.keystone_inv.or_else(|| {
        let hk = recipe.horizon_keystone_config();
        (!hk.is_identity()).then(|| {
            let aspect = (window.full_dims.0.max(1) as f32) / (window.full_dims.1.max(1) as f32);
            crate::optics::build_inverse_keystone_homography(hk, aspect, true)
        })
    });
    let sampler = build_optics_sampler(
        &active_src,
        &raw_blurred,
        window,
        recipe,
        (ctx.is_raw, pc, post_pyr_neg_scan),
        resolved_keystone_inv,
    );

    let post_optics = eval_post_optics_plane(&sampler, &active_src, &window, (out_w, out_h));

    let nlm_recipe = FilmRecipe {
        denoise_luma: pc.denoise_luma(),
        denoise_chroma: pc.denoise_chroma(),
        ..recipe.clone()
    };
    let has_nlm = nlm_recipe.denoise_luma > 0.0 || nlm_recipe.denoise_chroma > 0.0;
    let has_lens_opt = nlm_recipe.moire_suppression > LENS_OPTICS_EPSILON
        || nlm_recipe.defringe_amount > LENS_OPTICS_EPSILON
        || nlm_recipe.diffusion_amount > LENS_OPTICS_EPSILON
        || nlm_recipe.has_active_legacy_dehaze();
    let has_dir = ctx.dir_coupler_strength > 0.0;
    let has_post = pc.flare_anamorphic_streak() > 0.0
        || pc.flare_ghost_intensity() > 0.0
        || pc.aperture_blades() >= 5
        || unpack_q3_13_high(pc.packed_clarity_sharpening) > 0.0
        || ctx.eberhard_acutance > 0.0;
    if !has_nlm && !has_lens_opt && !has_dir && !has_post {
        return post_optics.into_owned();
    }
    if has_dir && !has_nlm && !has_lens_opt && !has_post && !window.is_tiled_or_roi() {
        let r_dir = compute_dir_coupler_radius_px(ctx.spatial_scale, ctx.film_gauge_mm);
        return apply_dir_coupler_plane_scaled_with_mode_cpu(
            &post_optics,
            (out_w, out_h),
            ctx.dir_coupler_strength,
            r_dir,
            ctx.dir_coupler_mode,
        );
    }
    dispatch_post_optics_spatial_rows(
        &post_optics,
        &sampler,
        (out_w, out_h),
        &nlm_recipe,
        SpatialPassFlags {
            has_nlm,
            has_dir,
            has_post,
            sensor_model: options.sensor_model,
        },
        &ctx,
    )
}
