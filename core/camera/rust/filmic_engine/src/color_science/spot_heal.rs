//! Non-destructive object and spot removal (`Heal` and `Clone`) running in linear floating-point
//! light **before** film grain and color grading so the underlying RAW negative is untouched and
//! synthetic grain blends naturally across healed regions.
//!
//! * [`SpotHealMode::Heal`] solves a gradient-domain harmonic membrane (Dirichlet boundary
//!   `Δ = target - source` around the capsule rim with SOR relaxation, automatically coarse-to-fine
//!   for large high-megapixel strokes) so lighting and sky gradients match seamlessly.
//! * [`SpotHealMode::Clone`] copies bilinearly from `(x + source_dx, y + source_dy)` with
//!   smoothstep edge feathering.

use serde::{Deserialize, Serialize};

use crate::{
    color_science::working_space::srgb_u8_to_linear_lut,
    constants::RGB_CHANNELS,
    optics::BackprojectedSourceRoi,
    recipe::{MIN_SPOT_HEAL_RADIUS, SpotHealMode, SpotHealStroke},
};

const ENDCAP_STEPS: usize = 9;
const SIDE_RAIL_STEPS: usize = 6;
const SPINE_SAMPLES: usize = 7;
const COLLAR_INNER_MULT: f32 = 1.20;
const COLLAR_OUTER_MULT: f32 = 1.60;
const SEARCH_RADIUS_MULTS: [f32; 4] = [2.2, 3.0, 4.2, 5.6];
const SEARCH_ALONG_MULTS: [f32; 2] = [2.2, 3.2];
const SEARCH_ANGLES: usize = 36;
const MIN_SEPARATION_MULT: f32 = 2.05;
const FALLBACK_OFFSET_MULT: f32 = 2.5;
const INTERIOR_VARIANCE_WEIGHT: f32 = 0.15;
const SPINE_OUTLIER_WEIGHT: f32 = 0.65;
const BBOX_PAD_PX: i32 = 3;
const MAX_FEATHER_RATIO: f32 = 0.98;
const SOR_OMEGA: f32 = 1.62;
const DIRECT_SOLVE_ITERS: usize = 28;
const COARSE_MAX_EDGE: usize = 144;
const COARSE_SOLVE_ITERS: usize = 36;
const FINE_REFINE_ITERS: usize = 6;
const LARGE_PATCH_THRESHOLD: usize = 192;

/// Suggested normalized `(source_dx, source_dy)` patch offset returned by the concentric-ring
/// auto-source matcher.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpotHealOffsetSuggestion {
    /// Horizontal offset from target capsule to clean source region (`[-1.0, 1.0]`).
    pub source_dx: f32,
    /// Vertical offset from target capsule to clean source region (`[-1.0, 1.0]`).
    pub source_dy: f32,
    /// Normalized collar SSD match error (`0.0` = identical boundary texture).
    pub match_error: f32,
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() <= 1.0e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn point_to_segment_distance(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let len_sq = abx * abx + aby * aby;
    if len_sq <= 1.0e-8 {
        let dx = px - ax;
        let dy = py - ay;
        return (dx * dx + dy * dy).sqrt();
    }
    let t = (((px - ax) * abx + (py - ay) * aby) / len_sq).clamp(0.0, 1.0);
    let dx = px - (ax + t * abx);
    let dy = py - (ay + t * aby);
    (dx * dx + dy * dy).sqrt()
}

#[inline]
fn segments_orient(ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> f32 {
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

#[inline]
fn segments_intersect(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) -> bool {
    let o1 = segments_orient(a.0, a.1, b.0, b.1, c.0, c.1);
    let o2 = segments_orient(a.0, a.1, b.0, b.1, d.0, d.1);
    let o3 = segments_orient(c.0, c.1, d.0, d.1, a.0, a.1);
    let o4 = segments_orient(c.0, c.1, d.0, d.1, b.0, b.1);
    (o1 * o2 < 0.0) && (o3 * o4 < 0.0)
}

#[inline]
fn segment_to_segment_distance(
    a0: (f32, f32),
    b0: (f32, f32),
    a1: (f32, f32),
    b1: (f32, f32),
) -> f32 {
    if segments_intersect(a0, b0, a1, b1) {
        return 0.0;
    }
    point_to_segment_distance(a0.0, a0.1, a1.0, a1.1, b1.0, b1.1)
        .min(point_to_segment_distance(
            b0.0, b0.1, a1.0, a1.1, b1.0, b1.1,
        ))
        .min(point_to_segment_distance(
            a1.0, a1.1, a0.0, a0.1, b0.0, b0.1,
        ))
        .min(point_to_segment_distance(
            b1.0, b1.1, a0.0, a0.1, b0.0, b0.1,
        ))
}

#[inline]
fn u_to_f32(value: u32) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "image dimensions up to 16k are well within single-pixel precision"
    )]
    {
        value as f32
    }
}

#[inline]
fn usize_to_f32(value: usize) -> f32 {
    u_to_f32(u32::try_from(value).unwrap_or(u32::MAX))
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
fn sample_bilinear_plane(
    plane: &[[f32; 3]],
    width: usize,
    height: usize,
    fx: f32,
    fy: f32,
) -> [f32; 3] {
    let max_x = usize_to_f32(width.saturating_sub(1));
    let max_y = usize_to_f32(height.saturating_sub(1));
    let cx = fx.clamp(0.0, max_x);
    let cy = fy.clamp(0.0, max_y);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped non-negative pixel index fits cleanly in usize"
    )]
    let x0 = cx.floor() as usize;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped non-negative pixel index fits cleanly in usize"
    )]
    let y0 = cy.floor() as usize;
    let x1 = (x0 + 1).min(width.saturating_sub(1));
    let y1 = (y0 + 1).min(height.saturating_sub(1));
    let tx = cx - usize_to_f32(x0);
    let ty = cy - usize_to_f32(y0);

    let p00 = plane[y0 * width + x0];
    let p10 = plane[y0 * width + x1];
    let p01 = plane[y1 * width + x0];
    let p11 = plane[y1 * width + x1];

    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;

    [
        p00[0] * w00 + p10[0] * w10 + p01[0] * w01 + p11[0] * w11,
        p00[1] * w00 + p10[1] * w10 + p01[1] * w01 + p11[1] * w11,
        p00[2] * w00 + p10[2] * w10 + p01[2] * w01 + p11[2] * w11,
    ]
}

#[inline]
fn sample_bilinear_rgb8_linear(
    pixels: &[u8],
    width: usize,
    height: usize,
    fx: f32,
    fy: f32,
    lut: &[f32; 256],
) -> [f32; 3] {
    let max_x = usize_to_f32(width.saturating_sub(1));
    let max_y = usize_to_f32(height.saturating_sub(1));
    let cx = fx.clamp(0.0, max_x);
    let cy = fy.clamp(0.0, max_y);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped non-negative pixel index fits cleanly in usize"
    )]
    let x0 = cx.floor() as usize;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped non-negative pixel index fits cleanly in usize"
    )]
    let y0 = cy.floor() as usize;
    let x1 = (x0 + 1).min(width.saturating_sub(1));
    let y1 = (y0 + 1).min(height.saturating_sub(1));
    let tx = cx - usize_to_f32(x0);
    let ty = cy - usize_to_f32(y0);

    let read_px = |x: usize, y: usize| -> [f32; 3] {
        let off = (y * width + x) * RGB_CHANNELS;
        [
            lut[usize::from(pixels[off])],
            lut[usize::from(pixels[off + 1])],
            lut[usize::from(pixels[off + 2])],
        ]
    };
    let p00 = read_px(x0, y0);
    let p10 = read_px(x1, y0);
    let p01 = read_px(x0, y1);
    let p11 = read_px(x1, y1);

    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;

    [
        p00[0] * w00 + p10[0] * w10 + p01[0] * w01 + p11[0] * w11,
        p00[1] * w00 + p10[1] * w10 + p01[1] * w01 + p11[1] * w11,
        p00[2] * w00 + p10[2] * w10 + p01[2] * w01 + p11[2] * w11,
    ]
}

struct CapsuleGeometry {
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    mid_x: f32,
    mid_y: f32,
    r_px: f32,
}

struct CollarReference {
    offsets: Vec<(f32, f32)>,
    samples: Vec<[f32; 3]>,
    median_luma: f32,
}

fn sample_capsule_collar(
    pixels: &[u8],
    dims: (usize, usize),
    geom: &CapsuleGeometry,
    lut: &[f32; 256],
) -> CollarReference {
    let (w, h) = dims;
    let span_x = geom.bx - geom.ax;
    let span_y = geom.by - geom.ay;
    let seg_len = span_x.hypot(span_y);
    let (tx, ty) = if seg_len > 1.0e-4 {
        (span_x / seg_len, span_y / seg_len)
    } else {
        (1.0, 0.0)
    };
    let (nx, ny) = (-ty, tx);
    let mut offsets = Vec::with_capacity((ENDCAP_STEPS * 2 + SIDE_RAIL_STEPS * 2) * 2);
    let mut samples = Vec::with_capacity((ENDCAP_STEPS * 2 + SIDE_RAIL_STEPS * 2) * 2);
    let mut lumas = Vec::with_capacity((ENDCAP_STEPS * 2 + SIDE_RAIL_STEPS * 2) * 2);

    let mut push_sample = |px: f32, py: f32| {
        offsets.push((px - geom.mid_x, py - geom.mid_y));
        let rgb = sample_bilinear_rgb8_linear(pixels, w, h, px, py, lut);
        lumas.push(0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]);
        samples.push(rgb);
    };

    for ring_mult in [COLLAR_INNER_MULT, COLLAR_OUTER_MULT] {
        let rad = geom.r_px * ring_mult;
        for step in 0..ENDCAP_STEPS {
            let frac = usize_to_f32(step) / usize_to_f32(ENDCAP_STEPS.saturating_sub(1).max(1));
            let angle = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * frac;
            let ca = angle.cos();
            let sa = angle.sin();
            push_sample(
                geom.ax + (-tx * ca + nx * sa) * rad,
                geom.ay + (-ty * ca + ny * sa) * rad,
            );
            push_sample(
                geom.bx + (tx * ca + nx * sa) * rad,
                geom.by + (ty * ca + ny * sa) * rad,
            );
        }
        if seg_len > 0.5 * geom.r_px {
            for step in 1..=SIDE_RAIL_STEPS {
                let frac = usize_to_f32(step) / usize_to_f32(SIDE_RAIL_STEPS + 1);
                let sx = geom.ax + span_x * frac;
                let sy = geom.ay + span_y * frac;
                push_sample(sx + nx * rad, sy + ny * rad);
                push_sample(sx - nx * rad, sy - ny * rad);
            }
        }
    }
    lumas.sort_by(f32::total_cmp);
    let median_luma = lumas.get(lumas.len() / 2).copied().unwrap_or(0.5);
    CollarReference {
        offsets,
        samples,
        median_luma,
    }
}

fn score_collar_candidate(
    pixels: &[u8],
    dims: (usize, usize),
    geom: &CapsuleGeometry,
    step_vec: (f32, f32),
    collar: &CollarReference,
    lut: &[f32; 256],
) -> f32 {
    let (w, h) = dims;
    let (step_x, step_y) = step_vec;
    let cx = geom.mid_x + step_x;
    let cy = geom.mid_y + step_y;
    let mut ssd = 0.0_f32;
    let mut mean_luma = 0.0_f32;
    let mut luma_sq = 0.0_f32;
    for (&(ox, oy), &t_rgb) in collar.offsets.iter().zip(collar.samples.iter()) {
        let s_rgb = sample_bilinear_rgb8_linear(pixels, w, h, cx + ox, cy + oy, lut);
        let dr = s_rgb[0] - t_rgb[0];
        let dg = s_rgb[1] - t_rgb[1];
        let db = s_rgb[2] - t_rgb[2];
        ssd += dr * dr + dg * dg + db * db;
        let luma = 0.2126 * s_rgb[0] + 0.7152 * s_rgb[1] + 0.0722 * s_rgb[2];
        mean_luma += luma;
        luma_sq += luma * luma;
    }
    let mut max_spine_dev_sq = 0.0_f32;
    for idx in 0..SPINE_SAMPLES {
        let frac = usize_to_f32(idx) / usize_to_f32(SPINE_SAMPLES - 1);
        let px = geom.ax + (geom.bx - geom.ax) * frac + step_x;
        let py = geom.ay + (geom.by - geom.ay) * frac + step_y;
        let s_rgb = sample_bilinear_rgb8_linear(pixels, w, h, px, py, lut);
        let luma = 0.2126 * s_rgb[0] + 0.7152 * s_rgb[1] + 0.0722 * s_rgb[2];
        let dev = luma - collar.median_luma;
        max_spine_dev_sq = max_spine_dev_sq.max(dev * dev);
    }
    let count = usize_to_f32(collar.offsets.len()).max(1.0);
    let mean = mean_luma / count;
    let variance = (luma_sq / count - mean * mean).max(0.0);
    (ssd / count) + INTERIOR_VARIANCE_WEIGHT * variance + SPINE_OUTLIER_WEIGHT * max_spine_dev_sq
}

fn candidate_in_bounds(
    geom: &CapsuleGeometry,
    step_x: f32,
    step_y: f32,
    bounds: (f32, f32),
) -> bool {
    let (wf, hf) = bounds;
    let margin = geom.r_px * 1.05;
    if geom.ax + step_x < margin
        || geom.ax + step_x > wf - margin
        || geom.ay + step_y < margin
        || geom.ay + step_y > hf - margin
        || geom.bx + step_x < margin
        || geom.bx + step_x > wf - margin
        || geom.by + step_y < margin
        || geom.by + step_y > hf - margin
    {
        return false;
    }
    segment_to_segment_distance(
        (geom.ax, geom.ay),
        (geom.bx, geom.by),
        (geom.ax + step_x, geom.ay + step_y),
        (geom.bx + step_x, geom.by + step_y),
    ) >= geom.r_px * MIN_SEPARATION_MULT
}

/// Finds the cleanest nearby source patch offset `(source_dx, source_dy)` around a painted capsule
/// using capsule iso-contour collar SSD, structure-aligned 36-angle search, exact segment-to-segment
/// disjointness, and interior spine outlier rejection.
///
/// # Errors
///
/// Returns an error string when `width`/`height` is zero or `pixels` is shorter than `width * height * 3`.
pub fn suggest_spot_heal_source_offset_rgb8(
    pixels: &[u8],
    width: u32,
    height: u32,
    stroke: &SpotHealStroke,
) -> Result<SpotHealOffsetSuggestion, String> {
    if width == 0 || height == 0 {
        return Err("Cannot suggest spot heal source for an empty image".to_string());
    }
    let w = width as usize;
    let h = height as usize;
    let expected = w
        .checked_mul(h)
        .and_then(|n| n.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| "Image dimensions overflow RGB byte count".to_string())?;
    if pixels.len() < expected {
        return Err(format!(
            "RGB buffer too short for {width}x{height}: got {}, expected {expected}",
            pixels.len()
        ));
    }

    let mut clean = *stroke;
    clean.sanitize();
    let lut = srgb_u8_to_linear_lut();
    let wf = u_to_f32(width);
    let hf = u_to_f32(height);
    let ax = clean.start_x * wf;
    let ay = clean.start_y * hf;
    let bx = clean.end_x * wf;
    let by = clean.end_y * hf;
    let geom = CapsuleGeometry {
        ax,
        ay,
        bx,
        by,
        mid_x: f32::midpoint(ax, bx),
        mid_y: f32::midpoint(ay, by),
        r_px: (clean.radius.max(MIN_SPOT_HEAL_RADIUS) * wf.min(hf)).max(2.0),
    };
    let effective_r = geom.r_px + 0.5 * (bx - ax).hypot(by - ay);
    let collar = sample_capsule_collar(pixels, (w, h), &geom, lut);
    let mut search_dists = [
        geom.r_px * SEARCH_RADIUS_MULTS[0],
        geom.r_px * SEARCH_RADIUS_MULTS[1],
        geom.r_px * SEARCH_RADIUS_MULTS[2],
        geom.r_px * SEARCH_RADIUS_MULTS[3],
        effective_r * SEARCH_ALONG_MULTS[0],
        effective_r * SEARCH_ALONG_MULTS[1],
    ];
    search_dists.sort_by(f32::total_cmp);

    let mut best_offset_x = 0.0_f32;
    let mut best_offset_y = 0.0_f32;
    let mut best_err = f32::INFINITY;

    let angle_dirs: [(f32, f32); SEARCH_ANGLES] = std::array::from_fn(|step| {
        let theta = std::f32::consts::TAU * usize_to_f32(step) / usize_to_f32(SEARCH_ANGLES);
        let (sin_t, cos_t) = theta.sin_cos();
        (cos_t, sin_t)
    });
    for dist in search_dists {
        for &(cos_t, sin_t) in &angle_dirs {
            let step_x = dist * cos_t;
            let step_y = dist * sin_t;
            if !candidate_in_bounds(&geom, step_x, step_y, (wf, hf)) {
                continue;
            }
            let score =
                score_collar_candidate(pixels, (w, h), &geom, (step_x, step_y), &collar, lut);
            if score < best_err {
                best_err = score;
                best_offset_x = step_x;
                best_offset_y = step_y;
            }
        }
    }

    if !best_err.is_finite() {
        let fallback_step = geom.r_px * FALLBACK_OFFSET_MULT;
        best_offset_x = if geom.mid_x + fallback_step < wf - 1.0 {
            fallback_step
        } else {
            -fallback_step
        };
        best_offset_y = 0.0;
        best_err = 0.0;
    }

    Ok(SpotHealOffsetSuggestion {
        source_dx: (best_offset_x / wf).clamp(-1.0, 1.0),
        source_dy: (best_offset_y / hf).clamp(-1.0, 1.0),
        match_error: best_err,
    })
}

struct StrokeBox {
    x0: usize,
    y0: usize,
    bw: usize,
    bh: usize,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    r_px: f32,
    r_inner: f32,
    dx_px: f32,
    dy_px: f32,
    opacity: f32,
    mode: SpotHealMode,
}

fn compute_stroke_box(stroke: &SpotHealStroke, width: u32, height: u32) -> Option<StrokeBox> {
    let mut clean = *stroke;
    clean.sanitize();
    if !clean.is_active() || width < 2 || height < 2 {
        return None;
    }
    let wf = u_to_f32(width);
    let hf = u_to_f32(height);
    let min_dim = wf.min(hf);
    let ax = clean.start_x * wf;
    let ay = clean.start_y * hf;
    let bx = clean.end_x * wf;
    let by = clean.end_y * hf;
    let r_px = (clean.radius * min_dim).max(1.0);
    let r_inner = r_px * (1.0 - clean.feather.clamp(0.0, MAX_FEATHER_RATIO));
    let shift_x = clean.source_dx * wf;
    let shift_y = clean.source_dy * hf;

    let w_i32 = i32::try_from(width).ok()?;
    let h_i32 = i32::try_from(height).ok()?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped image coordinates fit cleanly in i32"
    )]
    let x0 = ((ax.min(bx) - r_px).floor() as i32 - BBOX_PAD_PX).clamp(0, w_i32 - 1);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped image coordinates fit cleanly in i32"
    )]
    let y0 = ((ay.min(by) - r_px).floor() as i32 - BBOX_PAD_PX).clamp(0, h_i32 - 1);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped image coordinates fit cleanly in i32"
    )]
    let x1 = ((ax.max(bx) + r_px).ceil() as i32 + BBOX_PAD_PX).clamp(x0, w_i32 - 1);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped image coordinates fit cleanly in i32"
    )]
    let y1 = ((ay.max(by) + r_px).ceil() as i32 + BBOX_PAD_PX).clamp(y0, h_i32 - 1);

    let x0_u = usize::try_from(x0).ok()?;
    let y0_u = usize::try_from(y0).ok()?;
    let bw = usize::try_from(x1 - x0 + 1).ok()?;
    let bh = usize::try_from(y1 - y0 + 1).ok()?;
    if bw < 3 || bh < 3 {
        return None;
    }
    Some(StrokeBox {
        x0: x0_u,
        y0: y0_u,
        bw,
        bh,
        ax,
        ay,
        bx,
        by,
        r_px,
        r_inner,
        dx_px: shift_x,
        dy_px: shift_y,
        opacity: clean.opacity,
        mode: clean.mode,
    })
}

fn relax_harmonic_membrane_sor(
    diff: &mut [[f32; 3]],
    interior: &[bool],
    bw: usize,
    bh: usize,
    iters: usize,
) {
    let one_minus_omega = 1.0 - SOR_OMEGA;
    let quarter_omega = 0.25 * SOR_OMEGA;
    for _ in 0..iters {
        for y in 1..(bh - 1) {
            let row = y * bw;
            for x in 1..(bw - 1) {
                let idx = row + x;
                if !interior[idx] {
                    continue;
                }
                let l = diff[idx - 1];
                let r = diff[idx + 1];
                let u = diff[idx - bw];
                let d = diff[idx + bw];
                let cur = diff[idx];
                diff[idx] = [
                    one_minus_omega * cur[0] + quarter_omega * (l[0] + r[0] + u[0] + d[0]),
                    one_minus_omega * cur[1] + quarter_omega * (l[1] + r[1] + u[1] + d[1]),
                    one_minus_omega * cur[2] + quarter_omega * (l[2] + r[2] + u[2] + d[2]),
                ];
            }
        }
    }
}

fn solve_harmonic_diff(diff: &mut [[f32; 3]], interior: &[bool], bw: usize, bh: usize) {
    let max_edge = bw.max(bh);
    if max_edge <= LARGE_PATCH_THRESHOLD {
        relax_harmonic_membrane_sor(diff, interior, bw, bh, DIRECT_SOLVE_ITERS);
        return;
    }
    let scale = usize_to_f32(COARSE_MAX_EDGE) / usize_to_f32(max_edge);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "coarse edge is clamped to [3, 144]"
    )]
    let cw = ((usize_to_f32(bw) * scale).round() as usize).clamp(3, COARSE_MAX_EDGE);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "coarse edge is clamped to [3, 144]"
    )]
    let ch = ((usize_to_f32(bh) * scale).round() as usize).clamp(3, COARSE_MAX_EDGE);

    let mut coarse_diff = vec![[0.0_f32; 3]; cw * ch];
    let mut coarse_interior = vec![false; cw * ch];
    for cy in 0..ch {
        let fy = usize_to_f32(cy) * usize_to_f32(bh - 1) / usize_to_f32(ch - 1);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "bounded coordinate in [0, bh - 1]"
        )]
        let sy = fy.round() as usize;
        for cx in 0..cw {
            let fx = usize_to_f32(cx) * usize_to_f32(bw - 1) / usize_to_f32(cw - 1);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "bounded coordinate in [0, bw - 1]"
            )]
            let sx = fx.round() as usize;
            let s_idx = sy.min(bh - 1) * bw + sx.min(bw - 1);
            let c_idx = cy * cw + cx;
            coarse_diff[c_idx] = diff[s_idx];
            coarse_interior[c_idx] = interior[s_idx];
        }
    }
    relax_harmonic_membrane_sor(
        &mut coarse_diff,
        &coarse_interior,
        cw,
        ch,
        COARSE_SOLVE_ITERS,
    );

    for y in 1..(bh - 1) {
        let fy = usize_to_f32(y) * usize_to_f32(ch - 1) / usize_to_f32(bh - 1);
        for x in 1..(bw - 1) {
            let idx = y * bw + x;
            if interior[idx] {
                let fx = usize_to_f32(x) * usize_to_f32(cw - 1) / usize_to_f32(bw - 1);
                diff[idx] = sample_bilinear_plane(&coarse_diff, cw, ch, fx, fy);
            }
        }
    }
    relax_harmonic_membrane_sor(diff, interior, bw, bh, FINE_REFINE_ITERS);
}

fn compute_coarse_boundary_margin(sb: &StrokeBox) -> f32 {
    let max_edge = sb.bw.max(sb.bh);
    if max_edge > LARGE_PATCH_THRESHOLD {
        let scale = usize_to_f32(COARSE_MAX_EDGE) / usize_to_f32(max_edge);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "coarse grid edge is clamped to [3, COARSE_MAX_EDGE]"
        )]
        let cw = ((usize_to_f32(sb.bw) * scale).round() as usize).clamp(3, COARSE_MAX_EDGE);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "coarse grid edge is clamped to [3, COARSE_MAX_EDGE]"
        )]
        let ch = ((usize_to_f32(sb.bh) * scale).round() as usize).clamp(3, COARSE_MAX_EDGE);
        let step_x = usize_to_f32(sb.bw.saturating_sub(1)) / usize_to_f32(cw - 1);
        let step_y = usize_to_f32(sb.bh.saturating_sub(1)) / usize_to_f32(ch - 1);
        step_x.hypot(step_y).ceil().max(2.0) + 1.0
    } else {
        3.0
    }
}

fn solve_and_composite_patch(
    sb: &StrokeBox,
    mut read_target: impl FnMut(usize, usize) -> [f32; 3],
    mut read_source: impl FnMut(f32, f32) -> [f32; 3],
    write_target: impl FnMut(usize, usize, [f32; 3]),
) {
    let count = sb.bw * sb.bh;
    let is_heal = sb.mode == SpotHealMode::Heal;
    let mut alphas = vec![0.0_f32; count];
    let mut interior = if is_heal {
        vec![false; count]
    } else {
        Vec::new()
    };
    let mut src_patch = vec![[0.0_f32; 3]; count];
    let mut dst_patch = vec![[0.0_f32; 3]; count];
    let mut diff = if is_heal {
        vec![[0.0_f32; 3]; count]
    } else {
        Vec::new()
    };
    let mut boundary_sum = [0.0_f64; 3];
    let mut boundary_count = 0_u64;
    let coarse_margin = compute_coarse_boundary_margin(sb);
    let sample_limit = if is_heal {
        sb.r_px + coarse_margin
    } else {
        sb.r_px
    };

    for ly in 0..sb.bh {
        let global_y = sb.y0 + ly;
        let coord_y = usize_to_f32(global_y);
        let row = ly * sb.bw;
        for lx in 0..sb.bw {
            let global_x = sb.x0 + lx;
            let coord_x = usize_to_f32(global_x);
            let idx = row + lx;
            let d = point_to_segment_distance(coord_x, coord_y, sb.ax, sb.ay, sb.bx, sb.by);
            if d > sample_limit {
                continue;
            }
            let t_px = read_target(global_x, global_y);
            let s_px = read_source(coord_x + sb.dx_px, coord_y + sb.dy_px);
            dst_patch[idx] = t_px;
            src_patch[idx] = s_px;
            if d <= sb.r_px {
                let a = sb.opacity * (1.0 - smoothstep(sb.r_inner, sb.r_px, d));
                alphas[idx] = a;
                if is_heal {
                    let on_box_edge = lx == 0 || ly == 0 || lx + 1 == sb.bw || ly + 1 == sb.bh;
                    interior[idx] = !on_box_edge;
                    if on_box_edge {
                        let delta = [t_px[0] - s_px[0], t_px[1] - s_px[1], t_px[2] - s_px[2]];
                        diff[idx] = delta;
                        boundary_sum[0] += f64::from(delta[0]);
                        boundary_sum[1] += f64::from(delta[1]);
                        boundary_sum[2] += f64::from(delta[2]);
                        boundary_count += 1;
                    }
                }
            } else if is_heal {
                let delta = [t_px[0] - s_px[0], t_px[1] - s_px[1], t_px[2] - s_px[2]];
                diff[idx] = delta;
                if d <= sb.r_px + 2.0 {
                    boundary_sum[0] += f64::from(delta[0]);
                    boundary_sum[1] += f64::from(delta[1]);
                    boundary_sum[2] += f64::from(delta[2]);
                    boundary_count += 1;
                }
            }
        }
    }

    if sb.mode == SpotHealMode::Heal {
        if boundary_count > 0 {
            let inv = 1.0 / f64::from(u32::try_from(boundary_count).unwrap_or(u32::MAX));
            #[expect(
                clippy::cast_possible_truncation,
                reason = "mean channel delta fits cleanly in f32"
            )]
            let init = [
                (boundary_sum[0] * inv) as f32,
                (boundary_sum[1] * inv) as f32,
                (boundary_sum[2] * inv) as f32,
            ];
            for (is_in, slot) in interior.iter().zip(diff.iter_mut()) {
                if *is_in {
                    *slot = init;
                }
            }
        }
        solve_harmonic_diff(&mut diff, &interior, sb.bw, sb.bh);
    }

    composite_solved_patch(sb, &alphas, &src_patch, &dst_patch, &diff, write_target);
}

fn composite_solved_patch(
    sb: &StrokeBox,
    alphas: &[f32],
    src_patch: &[[f32; 3]],
    dst_patch: &[[f32; 3]],
    diff: &[[f32; 3]],
    mut write_target: impl FnMut(usize, usize, [f32; 3]),
) {
    for ly in 0..sb.bh {
        let gy = sb.y0 + ly;
        let row = ly * sb.bw;
        for lx in 0..sb.bw {
            let idx = row + lx;
            let a = alphas[idx];
            if a <= 1.0e-5 {
                continue;
            }
            let s_px = src_patch[idx];
            let t_px = dst_patch[idx];
            let candidate = match sb.mode {
                SpotHealMode::Heal => {
                    let d = diff[idx];
                    [
                        (s_px[0] + d[0]).max(0.0),
                        (s_px[1] + d[1]).max(0.0),
                        (s_px[2] + d[2]).max(0.0),
                    ]
                }
                SpotHealMode::Clone => s_px,
            };
            let blended = [
                t_px[0] + (candidate[0] - t_px[0]) * a,
                t_px[1] + (candidate[1] - t_px[1]) * a,
                t_px[2] + (candidate[2] - t_px[2]) * a,
            ];
            write_target(sb.x0 + lx, gy, blended);
        }
    }
}

/// Expands a 1:1 Loupe [`BackprojectedSourceRoi`] to cover both the full target capsule and the
/// shifted source patch of any active [`SpotHealStroke`] intersecting `roi` (`O(1)` no-op when
/// no stroke overlaps `roi`), ensuring 1:1 Loupe tiles heal identically to full-frame export.
#[must_use]
pub fn expand_source_roi_for_spot_heals(
    roi: BackprojectedSourceRoi,
    full_dims: (u32, u32),
    strokes: &[SpotHealStroke],
    align_even: bool,
) -> BackprojectedSourceRoi {
    let (full_w, full_h) = full_dims;
    if strokes.is_empty() || full_w < 2 || full_h < 2 {
        return roi;
    }
    let mut min_x = roi.src_x as usize;
    let mut min_y = roi.src_y as usize;
    let mut max_x = (roi.src_x as usize).saturating_add(roi.src_w as usize);
    let mut max_y = (roi.src_y as usize).saturating_add(roi.src_h as usize);
    let mut changed = false;

    for stroke in strokes {
        let Some(sb) = compute_stroke_box(stroke, full_w, full_h) else {
            continue;
        };
        let tx1 = sb.x0 + sb.bw;
        let ty1 = sb.y0 + sb.bh;
        if tx1 <= min_x || sb.x0 >= max_x || ty1 <= min_y || sb.y0 >= max_y {
            continue;
        }
        changed = true;
        min_x = min_x.min(sb.x0);
        min_y = min_y.min(sb.y0);
        max_x = max_x.max(tx1);
        max_y = max_y.max(ty1);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped non-negative pixel bounds fit cleanly in usize"
        )]
        {
            let sx0 = ((usize_to_f32(sb.x0) + sb.dx_px).floor() - 2.0).max(0.0) as usize;
            let sy0 = ((usize_to_f32(sb.y0) + sb.dy_px).floor() - 2.0).max(0.0) as usize;
            let sx1 =
                ((usize_to_f32(tx1) + sb.dx_px).ceil() + 2.0).clamp(0.0, u_to_f32(full_w)) as usize;
            let sy1 =
                ((usize_to_f32(ty1) + sb.dy_px).ceil() + 2.0).clamp(0.0, u_to_f32(full_h)) as usize;
            min_x = min_x.min(sx0);
            min_y = min_y.min(sy0);
            max_x = max_x.max(sx1);
            max_y = max_y.max(sy1);
        }
    }
    if !changed {
        return roi;
    }
    if align_even {
        min_x &= !1;
        min_y &= !1;
        max_x = (max_x + 1) & !1;
        max_y = (max_y + 1) & !1;
    }
    let bound_right = max_x.min(full_w as usize);
    let bound_bottom = max_y.min(full_h as usize);
    let final_x = u32::try_from(min_x.min(bound_right.saturating_sub(1))).unwrap_or(roi.src_x);
    let final_y = u32::try_from(min_y.min(bound_bottom.saturating_sub(1))).unwrap_or(roi.src_y);
    let final_w = u32::try_from(bound_right.saturating_sub(final_x as usize).max(1)).unwrap_or(1);
    let final_h = u32::try_from(bound_bottom.saturating_sub(final_y as usize).max(1)).unwrap_or(1);
    BackprojectedSourceRoi {
        src_x: final_x,
        src_y: final_y,
        src_w: final_w,
        src_h: final_h,
    }
}

/// Applies all active [`SpotHealStroke`]s in place to a sub-window `plane` (`win_dims` at
/// `win_origin` inside `full_dims`) using exact full-frame `[0.0, 1.0]` stroke coordinates.
pub fn apply_spot_heal_strokes_to_float_window_in_place(
    plane: &mut [[f32; 3]],
    win_dims: (u32, u32),
    win_origin: (u32, u32),
    full_dims: (u32, u32),
    strokes: &[SpotHealStroke],
) {
    let (win_width, win_height) = win_dims;
    let (origin_x, origin_y) = win_origin;
    let (full_w, full_h) = full_dims;
    if strokes.is_empty() || win_width < 2 || win_height < 2 || full_w < 2 || full_h < 2 {
        return;
    }
    let ww = win_width as usize;
    let wh = win_height as usize;
    let ox = origin_x as usize;
    let oy = origin_y as usize;
    let win_left_f32 = u_to_f32(origin_x);
    let win_top_f32 = u_to_f32(origin_y);
    if plane.len() < ww.saturating_mul(wh) {
        return;
    }
    for stroke in strokes {
        let Some(sb) = compute_stroke_box(stroke, full_w, full_h) else {
            continue;
        };
        if sb.x0 + sb.bw <= ox || sb.x0 >= ox + ww || sb.y0 + sb.bh <= oy || sb.y0 >= oy + wh {
            continue;
        }
        let mut updates: Vec<(usize, [f32; 3])> = Vec::with_capacity(sb.bw * sb.bh);
        solve_and_composite_patch(
            &sb,
            |gx, gy| {
                let lx = gx.saturating_sub(ox).min(ww - 1);
                let ly = gy.saturating_sub(oy).min(wh - 1);
                plane[ly * ww + lx]
            },
            |fx, fy| sample_bilinear_plane(plane, ww, wh, fx - win_left_f32, fy - win_top_f32),
            |gx, gy, val| {
                if gx >= ox && gx < ox + ww && gy >= oy && gy < oy + wh {
                    updates.push(((gy - oy) * ww + (gx - ox), val));
                }
            },
        );
        for (idx, val) in updates {
            plane[idx] = val;
        }
    }
}

/// Applies all active [`SpotHealStroke`]s in place to an unbounded linear floating-point
/// `[f32; 3]` plane (`Linear Rec.2020` / linear float RGB) **before** film grain and grading.
pub fn apply_spot_heal_strokes_to_float_plane_in_place(
    plane: &mut [[f32; 3]],
    width: u32,
    height: u32,
    strokes: &[SpotHealStroke],
) {
    apply_spot_heal_strokes_to_float_window_in_place(
        plane,
        (width, height),
        (0, 0),
        (width, height),
        strokes,
    );
}

/// Applies all active [`SpotHealStroke`]s in place to a packed `RGB8` image, solving each stroke
/// bounding box in linear light and re-encoding via `iec_61966_2_1_oetf`.
pub fn apply_spot_heal_strokes_to_rgb8_in_place(
    pixels: &mut [u8],
    width: u32,
    height: u32,
    strokes: &[SpotHealStroke],
) {
    if strokes.is_empty() || width < 2 || height < 2 {
        return;
    }
    let w = width as usize;
    let h = height as usize;
    if pixels.len() < w.saturating_mul(h).saturating_mul(RGB_CHANNELS) {
        return;
    }
    let lut = srgb_u8_to_linear_lut();
    for stroke in strokes {
        let Some(sb) = compute_stroke_box(stroke, width, height) else {
            continue;
        };
        let mut updates: Vec<(usize, [u8; 3])> = Vec::with_capacity(sb.bw * sb.bh);
        solve_and_composite_patch(
            &sb,
            |gx, gy| {
                let off = (gy * w + gx) * RGB_CHANNELS;
                [
                    lut[usize::from(pixels[off])],
                    lut[usize::from(pixels[off + 1])],
                    lut[usize::from(pixels[off + 2])],
                ]
            },
            |fx, fy| sample_bilinear_rgb8_linear(pixels, w, h, fx, fy, lut),
            |gx, gy, val| {
                use crate::cpu_reference::fast_transfer::fast_srgb_oetf_unit_f32;
                updates.push((
                    (gy * w + gx) * RGB_CHANNELS,
                    [
                        f32_to_u8(fast_srgb_oetf_unit_f32(val[0])),
                        f32_to_u8(fast_srgb_oetf_unit_f32(val[1])),
                        f32_to_u8(fast_srgb_oetf_unit_f32(val[2])),
                    ],
                ));
            },
        );
        for (off, rgb) in updates {
            pixels[off] = rgb[0];
            pixels[off + 1] = rgb[1];
            pixels[off + 2] = rgb[2];
        }
    }
}
