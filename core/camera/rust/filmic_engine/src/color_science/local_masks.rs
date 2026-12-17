//! Local adjustment mask synthesis (`MagicSelect`, `SkyAuto`, `SkinAuto`, `LinearGradient`,
//! `RadialGradient`, `LumaRange`), linear/perceptual local grading, and preview mask overlays.

use bytemuck::{Pod, Zeroable};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

pub use super::local_masks_gpu::{
    PregradeMaskOverlay, apply_pregrade_mask_overlay_to_rgb8_in_place,
};
use super::{
    guided_filter::{
        ColorGuidedFilterCoeffs, GuideGridDims, GuideVec3, GuidedFilterCoeffs, GuidedSample,
        box_mean_2d, compute_color_guided_filter_coeffs,
    },
    local_mask_selectors::{
        build_magic_select_coarse, build_skin_auto_coarse, build_sky_auto_coarse,
        f32_to_usize_clamped,
    },
    local_masks_gpu::{
        LOCAL_MASKS_GPU_MIN_PIXELS, compute_guide_lab_gradient, decode_rgb8_to_linear_plane_par,
        encode_linear_plane_to_rgb8_par, for_each_row_indexed_mut, pack_compiled_layer_for_gpu,
        try_apply_compiled_local_layers_gpu,
    },
};
use crate::{
    color_science::working_space::linear_rec2020_to_srgb,
    constants::{
        LUMA_B, LUMA_G, LUMA_R, REC2020_LUMA_B, REC2020_LUMA_G, REC2020_LUMA_R, RGB_CHANNELS,
    },
    cpu_reference::oklch_science::linear_srgb_to_oklab_cpu,
    recipe::{LocalAdjustmentLayer, LocalMaskKind},
};

const GUIDE_MAX_EDGE: usize = 384;
const ACTIVITY_EPSILON: f32 = 1.0e-4;
const MIN_LUMA_FLOOR: f32 = 1.0e-5;
const GUIDE_CHROMA_SCALE: f32 = 2.6;
#[cfg(not(target_arch = "wasm32"))]
const PARALLEL_ROWS_THRESHOLD: usize = 64;

#[inline]
fn u32_to_f32(val: u32) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "image dimensions fit cleanly in f32"
    )]
    {
        val as f32
    }
}

#[inline]
pub(super) fn usize_to_f32(val: usize) -> f32 {
    u32_to_f32(u32::try_from(val).unwrap_or(u32::MAX))
}

#[inline]
fn f32_to_u8(unit: f32) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped [0, 255] rounded float fits losslessly in u8"
    )]
    {
        (unit.clamp(0.0, 1.0) * 255.0).round() as u8
    }
}

#[inline]
pub(super) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if span.abs() <= 1.0e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn perceptual_luma(px: [f32; 3], is_rec2020: bool) -> f32 {
    let lin_srgb = if is_rec2020 {
        linear_rec2020_to_srgb(px)
    } else {
        px
    };
    let y = (LUMA_R * lin_srgb[0] + LUMA_G * lin_srgb[1] + LUMA_B * lin_srgb[2]).max(0.0);
    (y / (1.0 + y)).sqrt()
}

#[inline]
const fn working_luma(px: [f32; 3], is_rec2020: bool) -> f32 {
    if is_rec2020 {
        REC2020_LUMA_R * px[0] + REC2020_LUMA_G * px[1] + REC2020_LUMA_B * px[2]
    } else {
        LUMA_R * px[0] + LUMA_G * px[1] + LUMA_B * px[2]
    }
}

/// Perceptual `OKLab` color (`#[repr(C)]` `Pod` layout matching `wgsl-tmpl` shaders).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, Pod, Zeroable)]
pub struct OklabColor {
    /// Lightness `L`.
    pub l: f32,
    /// Green–red opponent axis `a`.
    pub a: f32,
    /// Blue–yellow opponent axis `b`.
    pub b: f32,
}

impl OklabColor {
    #[inline]
    fn from_array(raw: [f32; 3]) -> Self {
        Self {
            l: raw[0],
            a: raw[1],
            b: raw[2],
        }
    }

    #[inline]
    fn to_guide_vec(self) -> GuideVec3 {
        GuideVec3::new(
            self.l.clamp(0.0, 1.0),
            self.a * GUIDE_CHROMA_SCALE,
            self.b * GUIDE_CHROMA_SCALE,
        )
    }

    #[inline]
    pub(super) fn distance(self, other: Self) -> f32 {
        let dl = (self.l - other.l) * 0.85;
        let da = (self.a - other.a) * 2.4;
        let db = (self.b - other.b) * 2.4;
        (dl * dl + da * da + db * db).sqrt()
    }
}

#[inline]
fn guide_color_vec(px: [f32; 3], is_rec2020: bool) -> GuideVec3 {
    let lin_srgb = if is_rec2020 {
        linear_rec2020_to_srgb(px)
    } else {
        px
    };
    let compressed = lin_srgb.map(|c| {
        let pos = c.max(0.0);
        pos / (1.0 + pos)
    });
    OklabColor::from_array(linear_srgb_to_oklab_cpu(compressed)).to_guide_vec()
}

pub(super) struct GuideGrid {
    pub(super) dims: GuideGridDims,
    pub(super) lab: Vec<OklabColor>,
    guide_vec: Vec<GuideVec3>,
    pub(super) grad: Vec<f32>,
    base_luma_coeffs: GuidedFilterCoeffs,
}

type GuideRowTuple<'a> = ((&'a mut [OklabColor], &'a mut [GuideVec3]), &'a mut [f32]);

impl GuideGrid {
    fn from_float_plane(
        plane: &[[f32; 3]],
        width: u32,
        height: u32,
        is_rec2020: bool,
        layers: &[LocalAdjustmentLayer],
    ) -> Self {
        let src_w = (width as usize).max(1);
        let src_h = (height as usize).max(1);
        let scale = (usize_to_f32(GUIDE_MAX_EDGE) / usize_to_f32(src_w.max(src_h))).min(1.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "downsampled guide dimension is bounded in [2, GUIDE_MAX_EDGE]"
        )]
        let gw = ((usize_to_f32(src_w) * scale).round() as usize).clamp(2, GUIDE_MAX_EDGE);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "downsampled guide dimension is bounded in [2, GUIDE_MAX_EDGE]"
        )]
        let gh = ((usize_to_f32(src_h) * scale).round() as usize).clamp(2, GUIDE_MAX_EDGE);
        let dims = GuideGridDims::from_usize(gw, gh);
        let total = dims.cell_count();
        let needs_grad = layers
            .iter()
            .any(|l| l.enabled && l.kind == LocalMaskKind::SkyAuto);
        let needs_base_luma = layers
            .iter()
            .any(|l| l.is_adjustment_active() && l.clarity.abs() > 1.0e-4);

        let x_coords: Vec<(usize, usize)> = (0..gw)
            .map(|gx| {
                let x0 = (gx * src_w) / gw;
                let x1 = (((gx + 1) * src_w) / gw).max(x0 + 1).min(src_w);
                (x0, (x0 + x1 - 1) / 2)
            })
            .collect();
        let mut lab = vec![OklabColor::default(); total];
        let mut guide_vec = vec![GuideVec3::new(0.0, 0.0, 0.0); total];
        let mut luma = vec![0.0_f32; total];
        let fill_row = |(gy, ((lab_row, gv_row), luma_row)): (usize, GuideRowTuple<'_>)| {
            let y0 = (gy * src_h) / gh;
            let y1 = (((gy + 1) * src_h) / gh).max(y0 + 1).min(src_h);
            let row_mid = (y0 + y1 - 1) / 2;
            let r0 = &plane[y0 * src_w..(y0 + 1) * src_w];
            let rm = &plane[row_mid * src_w..(row_mid + 1) * src_w];
            for (gx, &(x0, col_mid)) in x_coords.iter().enumerate() {
                let (p00, p11) = (r0[x0], rm[col_mid]);
                let px = [
                    f32::midpoint(p00[0], p11[0]),
                    f32::midpoint(p00[1], p11[1]),
                    f32::midpoint(p00[2], p11[2]),
                ];
                let lin_srgb = if is_rec2020 {
                    linear_rec2020_to_srgb(px)
                } else {
                    px
                };
                let compressed = lin_srgb.map(|c| {
                    let pos = c.max(0.0);
                    pos / (1.0 + pos)
                });
                let cell_lab = OklabColor::from_array(linear_srgb_to_oklab_cpu(compressed));
                gv_row[gx] = cell_lab.to_guide_vec();
                lab_row[gx] = cell_lab;
                if needs_base_luma {
                    let y = (LUMA_R * lin_srgb[0] + LUMA_G * lin_srgb[1] + LUMA_B * lin_srgb[2])
                        .max(0.0);
                    luma_row[gx] = (y / (1.0 + y)).sqrt();
                }
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        lab.par_chunks_mut(gw)
            .zip(guide_vec.par_chunks_mut(gw))
            .zip(luma.par_chunks_mut(gw))
            .enumerate()
            .for_each(fill_row);
        #[cfg(target_arch = "wasm32")]
        lab.chunks_mut(gw)
            .zip(guide_vec.chunks_mut(gw))
            .zip(luma.chunks_mut(gw))
            .enumerate()
            .for_each(fill_row);

        let grad = if needs_grad {
            compute_guide_lab_gradient(&lab, gw, gh)
        } else {
            Vec::new()
        };

        let mean_i = if needs_base_luma {
            box_mean_2d(&luma, dims, (gw.min(gh) / 18).clamp(2, 16))
        } else {
            luma
        };
        let base_luma_coeffs = GuidedFilterCoeffs::base_luma_only(dims, mean_i);
        Self {
            dims,
            lab,
            guide_vec,
            grad,
            base_luma_coeffs,
        }
    }
}

pub(super) enum CompiledMask {
    GuidedColor(ColorGuidedFilterCoeffs),
    Linear {
        ax: f32,
        ay: f32,
        abx: f32,
        aby: f32,
        inv_len_sq: f32,
        feather: f32,
    },
    Radial {
        cx: f32,
        cy: f32,
        inv_rx: f32,
        inv_ry: f32,
        inner_r: f32,
    },
    Luma {
        lo: f32,
        hi: f32,
        span: f32,
    },
}

pub(super) struct CompiledLayer {
    pub(super) layer: LocalAdjustmentLayer,
    pub(super) mask: CompiledMask,
    pub(super) exp_gain_at_one: f32,
    pub(super) wb_gains_at_one: [f32; 3],
}

impl CompiledLayer {
    fn compile(raw: &LocalAdjustmentLayer, grid: &GuideGrid) -> Self {
        let mut layer = raw.clone();
        layer.sanitize();
        let min_dim = grid.dims.width_usize().min(grid.dims.height_usize());
        let radius =
            f32_to_usize_clamped(usize_to_f32(min_dim) * 0.030 * (0.35 + layer.feather), 2, 8);
        let eps = (0.0014 * (1.05 - layer.selectivity).powi(3)).max(2.0e-5);

        let mask = match layer.kind {
            LocalMaskKind::MagicSelect => {
                let coarse = build_magic_select_coarse(grid, &layer);
                CompiledMask::GuidedColor(compute_color_guided_filter_coeffs(
                    &grid.guide_vec,
                    &coarse,
                    grid.dims,
                    radius,
                    eps,
                ))
            }
            LocalMaskKind::SkyAuto => {
                let coarse = build_sky_auto_coarse(grid, &layer);
                CompiledMask::GuidedColor(compute_color_guided_filter_coeffs(
                    &grid.guide_vec,
                    &coarse,
                    grid.dims,
                    radius,
                    eps,
                ))
            }
            LocalMaskKind::SkinAuto => {
                let coarse = build_skin_auto_coarse(grid, &layer);
                CompiledMask::GuidedColor(compute_color_guided_filter_coeffs(
                    &grid.guide_vec,
                    &coarse,
                    grid.dims,
                    radius,
                    eps,
                ))
            }
            LocalMaskKind::LinearGradient => {
                let abx = layer.end_x - layer.start_x;
                let aby = layer.end_y - layer.start_y;
                let len_sq = (abx * abx + aby * aby).max(1.0e-5);
                CompiledMask::Linear {
                    ax: layer.start_x,
                    ay: layer.start_y,
                    abx,
                    aby,
                    inv_len_sq: 1.0 / len_sq,
                    feather: layer.feather,
                }
            }
            LocalMaskKind::RadialGradient => CompiledMask::Radial {
                cx: layer.center_x,
                cy: layer.center_y,
                inv_rx: 1.0 / layer.radius_x.max(0.02),
                inv_ry: 1.0 / layer.radius_y.max(0.02),
                inner_r: (1.0 - layer.feather.clamp(0.02, 0.98)).clamp(0.0, 0.98),
            },
            LocalMaskKind::LumaRange => CompiledMask::Luma {
                lo: layer.luma_min,
                hi: layer.luma_max,
                span: (layer.feather * 0.28).max(0.015),
            },
        };

        let exp_gain_at_one = layer.exposure_ev.exp2();
        let warm = (layer.temp_shift * 0.26).exp2();
        let tint_g = (1.0 - layer.tint_shift * 0.22).clamp(0.5, 1.6);
        let wb_gains_at_one = [warm, tint_g, 1.0 / warm];

        Self {
            layer,
            mask,
            exp_gain_at_one,
            wb_gains_at_one,
        }
    }

    #[inline]
    fn evaluate_weight_and_base(
        &self,
        norm_x: f32,
        norm_y: f32,
        px: [f32; 3],
        p_luma: f32,
        is_rec2020: bool,
        fallback_base: &GuidedFilterCoeffs,
    ) -> GuidedSample {
        let (mut raw_w, base) = match &self.mask {
            CompiledMask::GuidedColor(gf) => {
                let g_vec = guide_color_vec(px, is_rec2020);
                let sample = gf.sample_mask_and_base(norm_x, norm_y, g_vec);
                let b = if self.layer.clarity.abs() > ACTIVITY_EPSILON {
                    fallback_base.sample_base_only(norm_x, norm_y)
                } else {
                    p_luma
                };
                (sample.mask_alpha, b)
            }
            CompiledMask::Linear {
                ax,
                ay,
                abx,
                aby,
                inv_len_sq,
                feather,
            } => {
                let proj = ((norm_x - ax) * abx + (norm_y - ay) * aby) * inv_len_sq;
                let lo = 0.5 - 0.5 * feather;
                let hi = 0.5 + 0.5 * feather;
                let w = 1.0 - smoothstep(lo, hi, proj);
                let b = if self.layer.clarity.abs() > ACTIVITY_EPSILON {
                    fallback_base.sample_base_only(norm_x, norm_y)
                } else {
                    p_luma
                };
                (w, b)
            }
            CompiledMask::Radial {
                cx,
                cy,
                inv_rx,
                inv_ry,
                inner_r,
            } => {
                let dx = (norm_x - cx) * inv_rx;
                let dy = (norm_y - cy) * inv_ry;
                let dist = dx.hypot(dy);
                let w = 1.0 - smoothstep(*inner_r, 1.0, dist);
                let b = if self.layer.clarity.abs() > ACTIVITY_EPSILON {
                    fallback_base.sample_base_only(norm_x, norm_y)
                } else {
                    p_luma
                };
                (w, b)
            }
            CompiledMask::Luma { lo, hi, span } => {
                let rise = if *lo <= 0.005 {
                    1.0
                } else {
                    smoothstep(lo - span, lo + span, p_luma)
                };
                let fall = if *hi >= 0.995 {
                    1.0
                } else {
                    1.0 - smoothstep(hi - span, hi + span, p_luma)
                };
                let b = if self.layer.clarity.abs() > ACTIVITY_EPSILON {
                    fallback_base.sample_base_only(norm_x, norm_y)
                } else {
                    p_luma
                };
                (rise * fall, b)
            }
        };
        if self.layer.invert {
            raw_w = 1.0 - raw_w;
        }
        GuidedSample {
            mask_alpha: (raw_w * self.layer.opacity).clamp(0.0, 1.0),
            base_luma: base,
        }
    }

    #[inline]
    fn apply_to_linear_pixel(
        &self,
        mut px: [f32; 3],
        norm_x: f32,
        norm_y: f32,
        is_rec2020: bool,
        fallback_base: &GuidedFilterCoeffs,
    ) -> [f32; 3] {
        let p_luma = perceptual_luma(px, is_rec2020);
        let sample =
            self.evaluate_weight_and_base(norm_x, norm_y, px, p_luma, is_rec2020, fallback_base);
        let w = sample.mask_alpha;
        let base_luma = sample.base_luma;
        if w <= ACTIVITY_EPSILON {
            return px;
        }
        let l = &self.layer;

        // 1. Scene-linear Exposure + White Balance shift
        if l.exposure_ev.abs() > ACTIVITY_EPSILON
            || l.temp_shift.abs() > ACTIVITY_EPSILON
            || l.tint_shift.abs() > ACTIVITY_EPSILON
        {
            let exp_g = 1.0 + (self.exp_gain_at_one - 1.0) * w;
            px[0] *= exp_g * (1.0 + (self.wb_gains_at_one[0] - 1.0) * w);
            px[1] *= exp_g * (1.0 + (self.wb_gains_at_one[1] - 1.0) * w);
            px[2] *= exp_g * (1.0 + (self.wb_gains_at_one[2] - 1.0) * w);
        }

        // 2. Dehaze (atmospheric veil subtraction + mild contrast restore)
        if l.dehaze.abs() > ACTIVITY_EPSILON {
            let min_c = px[0].min(px[1]).min(px[2]).max(0.0);
            let veil = min_c * 0.48 * l.dehaze * w;
            let boost = 1.0 + 0.25 * l.dehaze * w;
            px[0] = ((px[0] - veil) * boost).max(0.0);
            px[1] = ((px[1] - veil) * boost).max(0.0);
            px[2] = ((px[2] - veil) * boost).max(0.0);
        }

        // 3. Shadows, Highlights (HDR-aware), Contrast, and Clarity (from Guided Filter base!)
        if l.shadows.abs() > ACTIVITY_EPSILON
            || l.highlights.abs() > ACTIVITY_EPSILON
            || l.contrast.abs() > ACTIVITY_EPSILON
            || l.clarity.abs() > ACTIVITY_EPSILON
        {
            let y_lin = working_luma(px, is_rec2020).max(MIN_LUMA_FLOOR);
            let y_comp = (y_lin / (1.0 + y_lin)).sqrt();
            let sh_mask = (1.0 - smoothstep(0.05, 0.58, y_comp)) * smoothstep(0.0, 0.06, y_comp);
            let hi_mask = smoothstep(0.42, 0.92, y_comp);

            let mut stops = 0.0_f32;
            stops += w * l.shadows * sh_mask * 1.15;
            stops += w * l.highlights * hi_mask * 1.25;
            if l.contrast.abs() > ACTIVITY_EPSILON {
                stops += w * l.contrast * (y_comp - 0.46) * 1.65;
            }
            if l.clarity.abs() > ACTIVITY_EPSILON {
                let detail = (p_luma - base_luma).clamp(-0.35, 0.35);
                let mid_gate = 1.0 - (2.0 * y_comp - 1.0).powi(2);
                stops += w * l.clarity * detail * mid_gate * 3.4;
            }
            let ratio = stops.exp2();
            px[0] = (px[0] * ratio).max(0.0);
            px[1] = (px[1] * ratio).max(0.0);
            px[2] = (px[2] * ratio).max(0.0);
        }

        // 4. Local saturation around scene luminance
        if l.saturation.abs() > ACTIVITY_EPSILON {
            let y_lin = working_luma(px, is_rec2020);
            let sat = (1.0 + w * l.saturation).max(0.0);
            px[0] = (y_lin + (px[0] - y_lin) * sat).max(0.0);
            px[1] = (y_lin + (px[1] - y_lin) * sat).max(0.0);
            px[2] = (y_lin + (px[2] - y_lin) * sat).max(0.0);
        }
        px
    }
}

/// Applies enabled [`LocalAdjustmentLayer`]s strictly via the `local_masks_apply.tmpl.wgsl` GPU
/// compute shader regardless of pixel count (returning `false` if no GPU device is available).
#[must_use]
pub fn apply_local_layers_to_float_plane_gpu_or_false(
    plane: &mut [[f32; 3]],
    width: u32,
    height: u32,
    is_rec2020: bool,
    layers: &[LocalAdjustmentLayer],
) -> bool {
    let w = width as usize;
    let h = height as usize;
    if w < 2
        || h < 2
        || plane.len() < w.saturating_mul(h)
        || !layers
            .iter()
            .any(LocalAdjustmentLayer::is_adjustment_active)
    {
        return false;
    }
    let grid = GuideGrid::from_float_plane(plane, width, height, is_rec2020, layers);
    let compiled: Vec<CompiledLayer> = layers
        .iter()
        .filter(|l| l.is_adjustment_active())
        .map(|l| CompiledLayer::compile(l, &grid))
        .collect();
    if compiled.is_empty() {
        return false;
    }
    let inv_w = 1.0 / u32_to_f32(width.saturating_sub(1).max(1));
    let inv_h = 1.0 / u32_to_f32(height.saturating_sub(1).max(1));
    let slices: Vec<_> = compiled
        .iter()
        .map(|cl| {
            pack_compiled_layer_for_gpu(cl, (width, height), (inv_w, inv_h), is_rec2020, grid.dims)
        })
        .collect();
    super::local_masks_gpu::try_apply_compiled_local_layers_any_vulkan(
        plane,
        width,
        height,
        &grid.base_luma_coeffs.mean_i,
        &slices,
    )
}

fn capture_overlay_from_compiled(
    plane: &[[f32; 3]],
    width: u32,
    height: u32,
    is_rec2020: bool,
    grid: &GuideGrid,
    compiled: &[CompiledLayer],
) -> Option<PregradeMaskOverlay> {
    let overlays: Vec<&CompiledLayer> = compiled
        .iter()
        .filter(|cl| cl.layer.is_overlay_active())
        .collect();
    if overlays.is_empty() {
        return None;
    }
    let (img_w, img_h) = (width as usize, height as usize);
    let inv_w = 1.0 / u32_to_f32(width.saturating_sub(1).max(1));
    let inv_h = 1.0 / u32_to_f32(height.saturating_sub(1).max(1));
    let mut alpha = vec![0_u8; img_w * img_h];
    for_each_row_indexed_mut(&mut alpha, img_w, |(row, alpha_row)| {
        let ny = usize_to_f32(row) * inv_h;
        let row_px = &plane[row * img_w..(row + 1) * img_w];
        for (col, (dst_a, &px)) in alpha_row.iter_mut().zip(row_px.iter()).enumerate() {
            let nx = usize_to_f32(col) * inv_w;
            let p_luma = perceptual_luma(px, is_rec2020);
            let mut max_w = 0.0_f32;
            for cl in &overlays {
                max_w = max_w.max(
                    cl.evaluate_weight_and_base(
                        nx,
                        ny,
                        px,
                        p_luma,
                        is_rec2020,
                        &grid.base_luma_coeffs,
                    )
                    .mask_alpha,
                );
            }
            *dst_a = f32_to_u8(max_w);
        }
    });
    Some(PregradeMaskOverlay {
        width,
        height,
        alpha,
    })
}

/// Captures pre-grade `Show Mask` overlay alpha AND applies active local adjustments in a single
/// `GuideGrid` + guided-filter compile pass (avoiding duplicate mask synthesis when both are active).
#[must_use]
pub fn apply_local_layers_and_capture_overlay_float_plane_in_place(
    plane: &mut [[f32; 3]],
    width: u32,
    height: u32,
    is_rec2020: bool,
    layers: &[LocalAdjustmentLayer],
    capture_overlay: bool,
) -> Option<PregradeMaskOverlay> {
    let (w, h) = (width as usize, height as usize);
    let has_adj = layers
        .iter()
        .any(LocalAdjustmentLayer::is_adjustment_active);
    let has_ovl = capture_overlay && layers.iter().any(LocalAdjustmentLayer::is_overlay_active);
    if w < 2 || h < 2 || plane.len() < w.saturating_mul(h) || (!has_adj && !has_ovl) {
        return None;
    }
    let grid = GuideGrid::from_float_plane(plane, width, height, is_rec2020, layers);
    let compiled: Vec<CompiledLayer> = layers
        .iter()
        .filter(|l| l.is_adjustment_active() || (capture_overlay && l.is_overlay_active()))
        .map(|l| CompiledLayer::compile(l, &grid))
        .collect();
    let overlay = if has_ovl {
        capture_overlay_from_compiled(plane, width, height, is_rec2020, &grid, &compiled)
    } else {
        None
    };
    let adjustments: Vec<&CompiledLayer> = compiled
        .iter()
        .filter(|cl| cl.layer.is_adjustment_active())
        .collect();
    if adjustments.is_empty() {
        return overlay;
    }
    let inv_w = 1.0 / u32_to_f32(width.saturating_sub(1).max(1));
    let inv_h = 1.0 / u32_to_f32(height.saturating_sub(1).max(1));
    if w.saturating_mul(h) >= LOCAL_MASKS_GPU_MIN_PIXELS {
        let slices: Vec<_> = adjustments
            .iter()
            .map(|cl| {
                pack_compiled_layer_for_gpu(
                    cl,
                    (width, height),
                    (inv_w, inv_h),
                    is_rec2020,
                    grid.dims,
                )
            })
            .collect();
        if try_apply_compiled_local_layers_gpu(
            plane,
            width,
            height,
            &grid.base_luma_coeffs.mean_i,
            &slices,
        ) {
            return overlay;
        }
    }
    let usable = &mut plane[..(w * h)];
    let process_row = |(row_idx, row_slice): (usize, &mut [[f32; 3]])| {
        let ny = usize_to_f32(row_idx) * inv_h;
        for (col_idx, px_slot) in row_slice.iter_mut().enumerate() {
            let nx = usize_to_f32(col_idx) * inv_w;
            let mut px = *px_slot;
            for cl in &adjustments {
                px = cl.apply_to_linear_pixel(px, nx, ny, is_rec2020, &grid.base_luma_coeffs);
            }
            *px_slot = px;
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if h >= PARALLEL_ROWS_THRESHOLD
        && w.saturating_mul(h) >= crate::cpu_reference::MIN_CPU_PARALLEL_PIXELS
    {
        usable.par_chunks_mut(w).enumerate().for_each(process_row);
        return overlay;
    }
    usable.chunks_mut(w).enumerate().for_each(process_row);
    overlay
}

/// Applies all enabled [`LocalAdjustmentLayer`]s in place to a linear float `[f32; 3]` plane
/// (`Linear Rec.2020` when `is_rec2020 == true`, linear `sRGB` otherwise) prior to tonemapping
/// and film grain. Immediate no-op when no layer has active adjustments.
pub fn apply_local_layers_to_float_plane_in_place(
    plane: &mut [[f32; 3]],
    width: u32,
    height: u32,
    is_rec2020: bool,
    layers: &[LocalAdjustmentLayer],
) {
    if apply_local_layers_and_capture_overlay_float_plane_in_place(
        plane, width, height, is_rec2020, layers, false,
    )
    .is_some()
    {
        log::debug!("Unexpected overlay captured when capture_overlay=false");
    }
}

/// Applies enabled [`LocalAdjustmentLayer`]s in place to a 1:1 Loupe float sub-window `plane`
/// (`win_dims` at `win_origin` inside `full_dims`) using full-frame normalized `[0.0, 1.0]`
/// coordinates for gradient, radial, luminance, and skin masks.
pub fn apply_local_layers_to_float_window_in_place(
    plane: &mut [[f32; 3]],
    win_dims: (u32, u32),
    win_origin: (u32, u32),
    full_dims: (u32, u32),
    is_rec2020: bool,
    layers: &[LocalAdjustmentLayer],
) {
    let (win_w, win_h) = win_dims;
    let (orig_x, orig_y) = win_origin;
    let (full_w, full_h) = full_dims;
    let ww = win_w as usize;
    let wh = win_h as usize;
    if ww < 2
        || wh < 2
        || full_w < 2
        || full_h < 2
        || plane.len() < ww.saturating_mul(wh)
        || !layers
            .iter()
            .any(LocalAdjustmentLayer::is_adjustment_active)
    {
        return;
    }
    if win_dims == full_dims && win_origin == (0, 0) {
        apply_local_layers_to_float_plane_in_place(plane, win_w, win_h, is_rec2020, layers);
        return;
    }
    let grid = GuideGrid::from_float_plane(plane, win_w, win_h, is_rec2020, layers);
    let compiled: Vec<CompiledLayer> = layers
        .iter()
        .filter(|l| {
            l.is_adjustment_active()
                && matches!(
                    l.kind,
                    LocalMaskKind::LinearGradient
                        | LocalMaskKind::RadialGradient
                        | LocalMaskKind::LumaRange
                        | LocalMaskKind::SkinAuto
                )
        })
        .map(|l| CompiledLayer::compile(l, &grid))
        .collect();
    if compiled.is_empty() {
        return;
    }
    let inv_full_w = 1.0 / u32_to_f32(full_w.saturating_sub(1).max(1));
    let inv_full_h = 1.0 / u32_to_f32(full_h.saturating_sub(1).max(1));
    let inv_win_w = 1.0 / u32_to_f32(win_w.saturating_sub(1).max(1));
    let inv_win_h = 1.0 / u32_to_f32(win_h.saturating_sub(1).max(1));
    let usable = &mut plane[..(ww * wh)];
    let process_row = |(row, row_slice): (usize, &mut [[f32; 3]])| {
        let global_y = (u32_to_f32(orig_y) + usize_to_f32(row)) * inv_full_h;
        let tile_y = usize_to_f32(row) * inv_win_h;
        for (col, px_slot) in row_slice.iter_mut().enumerate() {
            let global_x = (u32_to_f32(orig_x) + usize_to_f32(col)) * inv_full_w;
            let tile_x = usize_to_f32(col) * inv_win_w;
            let mut px = *px_slot;
            for cl in &compiled {
                let (nx, ny) = if cl.layer.kind == LocalMaskKind::SkinAuto {
                    (tile_x, tile_y)
                } else {
                    (global_x, global_y)
                };
                px = cl.apply_to_linear_pixel(px, nx, ny, is_rec2020, &grid.base_luma_coeffs);
            }
            *px_slot = px;
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        const MIN_PARALLEL_WINDOW_PIXELS: usize = 65_536;
        if ww.saturating_mul(wh) >= MIN_PARALLEL_WINDOW_PIXELS {
            usable.par_chunks_mut(ww).enumerate().for_each(process_row);
            return;
        }
    }
    usable.chunks_mut(ww).enumerate().for_each(process_row);
}

/// Captures pre-grade `Show Mask` overlay alpha AND applies active local adjustments to an 8-bit
/// `sRGB` buffer with a single `RGB8 -> linear f32` decode and single `GuideGrid` compile.
#[must_use]
pub fn apply_local_layers_and_capture_overlay_rgb8_in_place(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    layers: &[LocalAdjustmentLayer],
    capture_overlay: bool,
) -> Option<PregradeMaskOverlay> {
    let total = (width as usize).saturating_mul(height as usize);
    let has_adj = layers
        .iter()
        .any(LocalAdjustmentLayer::is_adjustment_active);
    let has_ovl = capture_overlay && layers.iter().any(LocalAdjustmentLayer::is_overlay_active);
    if width < 2
        || height < 2
        || rgb.len() < total.saturating_mul(RGB_CHANNELS)
        || (!has_adj && !has_ovl)
    {
        return None;
    }
    let mut plane = decode_rgb8_to_linear_plane_par(rgb, total);
    let overlay = apply_local_layers_and_capture_overlay_float_plane_in_place(
        &mut plane,
        width,
        height,
        false,
        layers,
        capture_overlay,
    );
    if has_adj {
        encode_linear_plane_to_rgb8_par(&plane, rgb, total);
    }
    overlay
}

/// Applies all enabled [`LocalAdjustmentLayer`]s in place to an 8-bit `sRGB` buffer in linear light.
pub fn apply_local_layers_to_rgb8_in_place(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    layers: &[LocalAdjustmentLayer],
) {
    if apply_local_layers_and_capture_overlay_rgb8_in_place(rgb, width, height, layers, false)
        .is_some()
    {
        log::debug!("Unexpected overlay captured when capture_overlay=false");
    }
}

/// Captures exact pre-grade overlay alpha weights from a linear float plane when any
/// [`LocalAdjustmentLayer`] has `show_mask_overlay == true` (`None` otherwise, zero allocation).
#[must_use]
pub fn capture_pregrade_mask_overlay_from_float_plane(
    plane: &[[f32; 3]],
    width: u32,
    height: u32,
    is_rec2020: bool,
    layers: &[LocalAdjustmentLayer],
) -> Option<PregradeMaskOverlay> {
    let total = (width as usize).saturating_mul(height as usize);
    if width < 2
        || height < 2
        || plane.len() < total
        || !layers.iter().any(LocalAdjustmentLayer::is_overlay_active)
    {
        return None;
    }
    let grid = GuideGrid::from_float_plane(plane, width, height, is_rec2020, layers);
    let active_overlays: Vec<CompiledLayer> = layers
        .iter()
        .filter(|l| l.is_overlay_active())
        .map(|l| CompiledLayer::compile(l, &grid))
        .collect();
    capture_overlay_from_compiled(plane, width, height, is_rec2020, &grid, &active_overlays)
}

/// Captures exact pre-grade overlay alpha weights from an ungraded 8-bit `sRGB` buffer.
#[must_use]
pub fn capture_pregrade_mask_overlay_from_rgb8(
    rgb: &[u8],
    width: u32,
    height: u32,
    layers: &[LocalAdjustmentLayer],
) -> Option<PregradeMaskOverlay> {
    let total = (width as usize).saturating_mul(height as usize);
    if width < 2
        || height < 2
        || rgb.len() < total.saturating_mul(RGB_CHANNELS)
        || !layers.iter().any(LocalAdjustmentLayer::is_overlay_active)
    {
        return None;
    }
    let plane = decode_rgb8_to_linear_plane_par(rgb, total);
    capture_pregrade_mask_overlay_from_float_plane(&plane, width, height, false, layers)
}

/// Renders translucent amber/rubylith mask overlays onto a graded `RGB8` preview buffer whenever
/// one or more [`LocalAdjustmentLayer`]s have `show_mask_overlay == true`.
pub fn render_local_mask_overlays_to_rgb8_in_place(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    layers: &[LocalAdjustmentLayer],
) {
    if let Some(overlay) = capture_pregrade_mask_overlay_from_rgb8(rgb, width, height, layers) {
        apply_pregrade_mask_overlay_to_rgb8_in_place(rgb, width, height, &overlay);
    }
}
