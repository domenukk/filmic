//! Automatic horizon & architectural vertical keystone estimator (`Auto Level`), interactive
//! 2-point horizon/plumb solver, and multiscale Difference-of-Gaussians sensor-dust spot detector
//! (`Auto Dust`).

use serde::{Deserialize, Serialize};

use super::{
    guided_filter::{GuideGridDims, box_mean_2d},
    spot_heal::suggest_spot_heal_source_offset_rgb8,
    working_space::srgb_u8_to_linear_lut,
};
use crate::{
    constants::RGB_CHANNELS,
    recipe::{DEFAULT_SPOT_HEAL_FEATHER, SpotHealMode, SpotHealStroke},
};

const LEVEL_MAX_EDGE: usize = 384;
const MAX_ROLL_DEG: f32 = 15.0;
const HIST_BINS: usize = 301; // [-15.0° .. +15.0°] at 0.1° resolution
const HIST_BIN_STEP_DEG: f32 = 0.1;
const MIN_EDGE_GRAD_NORM: f32 = 0.045;
const MIN_CONFIDENCE_RATIO: f32 = 2.0;
const MAX_AUTO_KEYSTONE_PITCH: f32 = 0.35;
const RAD_TO_DEG: f32 = 180.0 / std::f32::consts::PI;

const DUST_MAX_EDGE: usize = 640;
const DUST_INNER_RADIUS: usize = 2;
const DUST_OUTER_RADIUS: usize = 7;
const DUST_MIN_DOG_CONTRAST: f32 = 0.024;
const DUST_MAX_COLLAR_STD: f32 = 0.020;
const DUST_MIN_BG_LUMA: f32 = 0.14;
const DUST_BORDER_MARGIN: usize = 10;
const DUST_NMS_RADIUS: usize = 12;
const DEFAULT_MAX_NEW_DUST_SPOTS: usize = 16;

/// Estimated horizon straighten angle (`degrees`) and vertical architectural keystone tilt
/// returned by [`estimate_auto_horizon_and_keystone_rgb8`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AutoGeometrySuggestion {
    /// Suggested `horizon_roll_deg` (`[-15.0, +15.0]°`) leveling horizontal & vertical lines.
    pub horizon_roll_deg: f32,
    /// Suggested vertical `keystone_pitch` (`[-0.35, +0.35]`) correcting converging verticals.
    pub keystone_pitch: f32,
    /// Normalized peak confidence in `[0.0, 1.0]` (`0.0` when no clear structural lines exist).
    pub confidence: f32,
}

#[inline]
fn usize_to_f32(val: usize) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "downsampled analysis dimensions fit cleanly in f32"
    )]
    {
        val as f32
    }
}

/// Solves `horizon_roll_deg` (`[-15.0, +15.0]°`) from a user-drawn 2-point reference line
/// `(x0, y0) -> (x1, y1)` in normalized `[0.0, 1.0]` image coordinates (given `aspect = width / height`).
///
/// Automatically detects whether the drawn line is closer to horizontal (`<= 45°`, leveling to `0°`)
/// or vertical (`> 45°`, leveling to `90°` plumb).
#[must_use]
pub fn solve_two_point_horizon_roll_deg(
    start: (f32, f32),
    end: (f32, f32),
    aspect_ratio: f32,
) -> f32 {
    let aspect = if aspect_ratio.is_finite() && aspect_ratio > 0.05 {
        aspect_ratio
    } else {
        1.0
    };
    let dx = (end.0 - start.0) * aspect;
    let dy = end.1 - start.1;
    if dx.hypot(dy) <= 1.0e-4 {
        return 0.0;
    }
    let angle_deg = dy.atan2(dx) * RAD_TO_DEG; // [-180, 180]
    // Fold into [-90, +90]
    let folded = if angle_deg > 90.0 {
        angle_deg - 180.0
    } else if angle_deg < -90.0 {
        angle_deg + 180.0
    } else {
        angle_deg
    };
    let tilt_deg = if folded.abs() <= 45.0 {
        // Horizontal reference line: inverse homography R_z(rz) maps y_out=0 onto dy_src/dx_src = tan(rz).
        folded
    } else if folded > 0.0 {
        // Near-vertical line (~+90°): R_z(rz) maps x_out=0 onto (-sin(rz), cos(rz)).
        folded - 90.0
    } else {
        folded + 90.0
    };
    tilt_deg.clamp(-MAX_ROLL_DEG, MAX_ROLL_DEG)
}

fn downsample_linear_luma(
    pixels: &[u8],
    width: u32,
    height: u32,
    max_edge: usize,
) -> (usize, usize, Vec<f32>) {
    #[cfg(not(target_arch = "wasm32"))]
    use rayon::prelude::*;
    use wide::f32x8;

    let src_w = width as usize;
    let src_h = height as usize;
    let scale = (usize_to_f32(max_edge) / usize_to_f32(src_w.max(src_h))).min(1.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "downsampled dimension is bounded in [4, max_edge]"
    )]
    let dw = ((usize_to_f32(src_w) * scale).round() as usize).clamp(4, max_edge);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "downsampled dimension is bounded in [4, max_edge]"
    )]
    let dh = ((usize_to_f32(src_h) * scale).round() as usize).clamp(4, max_edge);

    let lut = srgb_u8_to_linear_lut();
    let mut out = vec![0.0_f32; dw * dh];
    let x_ranges: Vec<(usize, usize)> = (0..dw)
        .map(|dx| {
            let x0 = (dx * src_w) / dw;
            let x1 = (((dx + 1) * src_w) / dw).max(x0 + 1).min(src_w);
            (x0, x1)
        })
        .collect();
    let process_row = |(dy, out_row): (usize, &mut [f32])| {
        let y0 = (dy * src_h) / dh;
        let y1 = (((dy + 1) * src_h) / dh).max(y0 + 1).min(src_h);
        for (dx, &(x0, x1)) in x_ranges.iter().enumerate() {
            let mut sum = 0.0_f64;
            let span_x = x1 - x0;
            let simd_x = x0 + (span_x & !7);
            for sy in y0..y1 {
                let row = sy * src_w;
                let mut sx = x0;
                while sx < simd_x {
                    let mut ys = [0.0_f32; 8];
                    for (lane, slot) in ys.iter_mut().enumerate() {
                        let off = (row + sx + lane) * RGB_CHANNELS;
                        *slot = 0.2126 * lut[usize::from(pixels[off])]
                            + 0.7152 * lut[usize::from(pixels[off + 1])]
                            + 0.0722 * lut[usize::from(pixels[off + 2])];
                    }
                    let sq = f32x8::from_array(ys).sqrt().to_array();
                    for v in sq {
                        sum += f64::from(v);
                    }
                    sx += 8;
                }
                for sx_tail in simd_x..x1 {
                    let off = (row + sx_tail) * RGB_CHANNELS;
                    let y = 0.2126 * lut[usize::from(pixels[off])]
                        + 0.7152 * lut[usize::from(pixels[off + 1])]
                        + 0.0722 * lut[usize::from(pixels[off + 2])];
                    sum += f64::from(y.sqrt());
                }
            }
            let count = (y1 - y0).saturating_mul(span_x).max(1);
            #[expect(
                clippy::cast_possible_truncation,
                reason = "unit average luma fits cleanly in f32"
            )]
            {
                out_row[dx] = (sum / f64::from(u32::try_from(count).unwrap_or(1))) as f32;
            }
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    out.par_chunks_mut(dw).enumerate().for_each(process_row);
    #[cfg(target_arch = "wasm32")]
    out.chunks_mut(dw).enumerate().for_each(process_row);
    (dw, dh, out)
}

struct SobelOrientationStats {
    hist: [f32; HIST_BINS],
    left_vert_sum: f64,
    left_vert_w: f64,
    right_vert_sum: f64,
    right_vert_w: f64,
}

fn accumulate_sobel_orientations(smooth: &[f32], dw: usize, dh: usize) -> SobelOrientationStats {
    let mut stats = SobelOrientationStats {
        hist: [0.0_f32; HIST_BINS],
        left_vert_sum: 0.0,
        left_vert_w: 0.0,
        right_vert_sum: 0.0,
        right_vert_w: 0.0,
    };
    for y in 2..(dh - 2) {
        for x in 2..(dw - 2) {
            let gx = (smooth[(y - 1) * dw + x + 1]
                + 2.0 * smooth[y * dw + x + 1]
                + smooth[(y + 1) * dw + x + 1])
                - (smooth[(y - 1) * dw + x - 1]
                    + 2.0 * smooth[y * dw + x - 1]
                    + smooth[(y + 1) * dw + x - 1]);
            let gy = (smooth[(y + 1) * dw + x - 1]
                + 2.0 * smooth[(y + 1) * dw + x]
                + smooth[(y + 1) * dw + x + 1])
                - (smooth[(y - 1) * dw + x - 1]
                    + 2.0 * smooth[(y - 1) * dw + x]
                    + smooth[(y - 1) * dw + x + 1]);
            let mag_sq = gx * gx + gy * gy;
            if mag_sq < MIN_EDGE_GRAD_NORM * MIN_EDGE_GRAD_NORM {
                continue;
            }
            let mag = mag_sq.sqrt();
            let mut line_deg = gx.atan2(-gy) * RAD_TO_DEG;
            if line_deg > 90.0 {
                line_deg -= 180.0;
            } else if line_deg < -90.0 {
                line_deg += 180.0;
            }

            let correction_deg = if line_deg.abs() <= MAX_ROLL_DEG {
                Some(line_deg)
            } else if (line_deg.abs() - 90.0).abs() <= MAX_ROLL_DEG {
                let vert_err = if line_deg > 0.0 {
                    line_deg - 90.0
                } else {
                    line_deg + 90.0
                };
                let x_norm = usize_to_f32(x) / usize_to_f32(dw - 1);
                if x_norm < 0.42 {
                    stats.left_vert_sum += f64::from(vert_err * mag);
                    stats.left_vert_w += f64::from(mag);
                } else if x_norm > 0.58 {
                    stats.right_vert_sum += f64::from(vert_err * mag);
                    stats.right_vert_w += f64::from(mag);
                }
                Some(vert_err * 0.75)
            } else {
                None
            };

            if let Some(corr) = correction_deg
                && (-MAX_ROLL_DEG..=MAX_ROLL_DEG).contains(&corr)
            {
                let pos = (corr + MAX_ROLL_DEG) / HIST_BIN_STEP_DEG;
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "bounded histogram bin index in 0..HIST_BINS"
                )]
                let idx = (pos.round() as usize).min(HIST_BINS - 1);
                let weight = mag * mag;
                stats.hist[idx] += weight;
                if idx > 0 {
                    stats.hist[idx - 1] += 0.5 * weight;
                }
                if idx + 1 < HIST_BINS {
                    stats.hist[idx + 1] += 0.5 * weight;
                }
            }
        }
    }
    stats
}

/// Estimates automatic horizon roll (`[-15.0, +15.0]°`) and vertical architectural keystone pitch
/// (`[-0.35, +0.35]`) from dominant horizontal and vertical Sobel line orientations.
///
/// # Errors
///
/// Returns an error string when `width`/`height` is zero or `pixels` is shorter than `width * height * 3`.
pub fn estimate_auto_horizon_and_keystone_rgb8(
    pixels: &[u8],
    width: u32,
    height: u32,
) -> Result<AutoGeometrySuggestion, String> {
    if width < 8 || height < 8 {
        return Err("Image is too small for automatic horizon estimation".to_string());
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| "Image dimensions overflow RGB byte count".to_string())?;
    if pixels.len() < expected {
        return Err("RGB buffer shorter than width * height * 3".to_string());
    }

    let (dw, dh, raw_luma) = downsample_linear_luma(pixels, width, height, LEVEL_MAX_EDGE);
    let smooth = box_mean_2d(&raw_luma, GuideGridDims::from_usize(dw, dh), 1);
    let stats = accumulate_sobel_orientations(&smooth, dw, dh);

    let mut best_bin = HIST_BINS / 2;
    let mut best_val = 0.0_f32;
    for (idx, &val) in stats.hist.iter().enumerate() {
        if val > best_val {
            best_val = val;
            best_bin = idx;
        }
    }
    let mut sorted = stats.hist.to_vec();
    sorted.sort_by(f32::total_cmp);
    let median = sorted[sorted.len() / 2].max(1.0e-6);
    let ratio = best_val / median;
    if best_val <= 1.0e-5 || ratio < MIN_CONFIDENCE_RATIO {
        return Ok(AutoGeometrySuggestion {
            horizon_roll_deg: 0.0,
            keystone_pitch: 0.0,
            confidence: 0.0,
        });
    }

    let sub_offset = if best_bin > 0 && best_bin + 1 < HIST_BINS {
        let left = stats.hist[best_bin - 1];
        let right = stats.hist[best_bin + 1];
        let denom = 2.0 * (left - 2.0 * best_val + right);
        if denom.abs() > 1.0e-6 {
            ((left - right) / denom).clamp(-0.5, 0.5)
        } else {
            0.0
        }
    } else {
        0.0
    };
    let roll_deg = (-MAX_ROLL_DEG + (usize_to_f32(best_bin) + sub_offset) * HIST_BIN_STEP_DEG)
        .clamp(-MAX_ROLL_DEG, MAX_ROLL_DEG);
    let clean_roll = if roll_deg.abs() < 0.08 { 0.0 } else { roll_deg };

    let keystone_pitch = if stats.left_vert_w > 1.5 && stats.right_vert_w > 1.5 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "bounded angle convergence fits cleanly in f32"
        )]
        let convergence_deg = ((stats.right_vert_sum / stats.right_vert_w)
            - (stats.left_vert_sum / stats.left_vert_w)) as f32;
        if convergence_deg.abs() > 0.8 {
            (convergence_deg * 0.022).clamp(-MAX_AUTO_KEYSTONE_PITCH, MAX_AUTO_KEYSTONE_PITCH)
        } else {
            0.0
        }
    } else {
        0.0
    };
    let confidence = ((ratio - MIN_CONFIDENCE_RATIO) / 8.0).clamp(0.1, 1.0);

    Ok(AutoGeometrySuggestion {
        horizon_roll_deg: clean_roll,
        keystone_pitch,
        confidence,
    })
}

fn find_dust_dog_candidates(luma: &[f32], dw: usize, dh: usize) -> Vec<(usize, usize, f32)> {
    use super::guided_filter::{BoxMeanScratch, box_mean_2d_into};

    let dims = GuideGridDims::from_usize(dw, dh);
    let mut scratch = BoxMeanScratch::default();
    let mut inner = Vec::new();
    let mut outer = Vec::new();
    let mut outer_sq = Vec::new();
    box_mean_2d_into(luma, dims, DUST_INNER_RADIUS, &mut scratch, &mut inner);
    box_mean_2d_into(luma, dims, DUST_OUTER_RADIUS, &mut scratch, &mut outer);
    let luma_sq: Vec<f32> = luma.iter().map(|&v| v * v).collect();
    box_mean_2d_into(
        &luma_sq,
        dims,
        DUST_OUTER_RADIUS,
        &mut scratch,
        &mut outer_sq,
    );
    let max_ring_var = DUST_MAX_COLLAR_STD * DUST_MAX_COLLAR_STD;
    let max_total_var = (DUST_MAX_COLLAR_STD * 3.2) * (DUST_MAX_COLLAR_STD * 3.2);

    let mut candidates: Vec<(usize, usize, f32)> = Vec::new();
    for y in DUST_BORDER_MARGIN..(dh - DUST_BORDER_MARGIN) {
        for x in DUST_BORDER_MARGIN..(dw - DUST_BORDER_MARGIN) {
            let idx = y * dw + x;
            let bg = outer[idx];
            if bg < DUST_MIN_BG_LUMA {
                continue;
            }
            let dog = bg - inner[idx];
            if dog < DUST_MIN_DOG_CONTRAST {
                continue;
            }
            let ring_samples = [
                outer[(y - DUST_OUTER_RADIUS) * dw + x],
                outer[(y + DUST_OUTER_RADIUS) * dw + x],
                outer[y * dw + x - DUST_OUTER_RADIUS],
                outer[y * dw + x + DUST_OUTER_RADIUS],
            ];
            let ring_mean = 0.25 * ring_samples.iter().sum::<f32>();
            let ring_var = 0.25
                * ring_samples
                    .iter()
                    .map(|&v| (v - ring_mean) * (v - ring_mean))
                    .sum::<f32>();
            let total_var = (outer_sq[idx] - bg * bg).max(0.0);
            if ring_var > max_ring_var || total_var > max_total_var {
                continue;
            }
            let is_peak = (-1_isize..=1).all(|oy| {
                (-1_isize..=1).all(|ox| {
                    if ox == 0 && oy == 0 {
                        return true;
                    }
                    let nx = (x.cast_signed() + ox).cast_unsigned();
                    let ny = (y.cast_signed() + oy).cast_unsigned();
                    let n_idx = ny * dw + nx;
                    dog >= (outer[n_idx] - inner[n_idx])
                })
            });
            if is_peak {
                candidates.push((x, y, dog));
            }
        }
    }
    candidates.sort_by(|a, b| b.2.total_cmp(&a.2));
    candidates
}

/// Automatically detects compact dark sensor-dust blobs across smooth low-variance skies, water,
/// or studio backdrops using multiscale Difference-of-Gaussians + collar variance gating and
/// returns ready-to-apply [`SpotHealStroke`]s with verified clean source offsets.
///
/// # Errors
///
/// Returns an error string when `width`/`height` is too small or `pixels` is shorter than `width * height * 3`.
pub fn detect_sensor_dust_spots_rgb8(
    pixels: &[u8],
    width: u32,
    height: u32,
    existing_strokes: &[SpotHealStroke],
    max_new_spots: usize,
) -> Result<Vec<SpotHealStroke>, String> {
    if width < 32 || height < 32 {
        return Ok(Vec::new());
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| "Image dimensions overflow RGB byte count".to_string())?;
    if pixels.len() < expected {
        return Err("RGB buffer shorter than width * height * 3".to_string());
    }
    let cap = if max_new_spots == 0 {
        DEFAULT_MAX_NEW_DUST_SPOTS
    } else {
        max_new_spots.min(32)
    };

    let (dw, dh, luma) = downsample_linear_luma(pixels, width, height, DUST_MAX_EDGE);
    if dw <= DUST_BORDER_MARGIN * 2 || dh <= DUST_BORDER_MARGIN * 2 {
        return Ok(Vec::new());
    }
    let candidates = find_dust_dog_candidates(&luma, dw, dh);
    let mut chosen: Vec<(usize, usize)> = Vec::new();
    let mut shortlisted: Vec<SpotHealStroke> = Vec::new();
    let spot_radius_norm = (6.5 / usize_to_f32(dw.min(dh))).clamp(0.008, 0.035);

    for (cx, cy, _) in candidates {
        if shortlisted.len() >= cap {
            break;
        }
        if chosen.iter().any(|&(px, py)| {
            cx.abs_diff(px).pow(2) + cy.abs_diff(py).pow(2) < DUST_NMS_RADIUS * DUST_NMS_RADIUS
        }) {
            continue;
        }
        let norm_x = usize_to_f32(cx) / usize_to_f32(dw - 1);
        let norm_y = usize_to_f32(cy) / usize_to_f32(dh - 1);
        if existing_strokes.iter().any(|s| {
            let dx = s.start_x - norm_x;
            let dy = s.start_y - norm_y;
            let limit = (s.radius + spot_radius_norm) * 1.2;
            dx * dx + dy * dy < limit * limit
        }) {
            continue;
        }
        chosen.push((cx, cy));
        shortlisted.push(SpotHealStroke {
            start_x: norm_x,
            start_y: norm_y,
            end_x: norm_x,
            end_y: norm_y,
            radius: spot_radius_norm,
            feather: DEFAULT_SPOT_HEAL_FEATHER,
            source_dx: 0.0,
            source_dy: 0.0,
            opacity: 1.0,
            mode: SpotHealMode::Heal,
        });
    }
    let resolve_candidate = |mut stroke: SpotHealStroke| match suggest_spot_heal_source_offset_rgb8(
        pixels, width, height, &stroke,
    ) {
        Ok(sug) => {
            stroke.source_dx = sug.source_dx;
            stroke.source_dy = sug.source_dy;
            Some(stroke)
        }
        Err(err) => {
            log::debug!("Skipping auto-dust candidate without valid source offset: {err}");
            None
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    let strokes: Vec<SpotHealStroke> = {
        use rayon::prelude::*;
        shortlisted
            .into_par_iter()
            .filter_map(resolve_candidate)
            .collect()
    };
    #[cfg(target_arch = "wasm32")]
    let strokes: Vec<SpotHealStroke> = shortlisted
        .into_iter()
        .filter_map(resolve_candidate)
        .collect();
    Ok(strokes)
}
