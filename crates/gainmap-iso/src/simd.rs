//! `wide::f32x8` 8-lane SIMD + Rayon multi-core shoulder-gated ISO 21496-1 gain-map kernels.

use std::sync::OnceLock;

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::{
    GainMapGamut, ISO_GAIN_MAP_OFFSET, LUMA_REC2020, ShoulderHeadroomConfig, SynthesizedGainMap,
};

const SIMD_LANES: usize = 8;
/// Scene-linear diffuse paper-white ceiling (`1.0`): all scene pixels at or below `1.0` receive
/// exact `0.0 EV` gain (`byte == 0`) so paper-white diffuse surfaces and frames never glow in HDR.
const DIFFUSE_WHITE_FLOOR_LINEAR: f32 = 1.0;
const MIN_EV_CLAMP: f32 = -8.0;
const MAX_EV_CLAMP: f32 = 8.0;

/// Returns a cached 256-entry IEC 61966-2-1 sRGB `u8 -> linear f32` lookup table.
#[must_use]
pub fn srgb_u8_to_linear_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|code| {
            let v = f32::from(u8::try_from(code).unwrap_or(u8::MAX)) / 255.0;
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        })
    })
}

#[inline]
fn smootherstep01_simd(x: f32x8) -> f32x8 {
    let t = x.max(f32x8::ZERO).min(f32x8::ONE);
    let poly = t
        .mul_add(f32x8::splat(6.0), f32x8::splat(-15.0))
        .mul_add(t, f32x8::splat(10.0));
    t * t * t * poly
}

#[inline]
fn smootherstep01_scalar(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] rounded f32 lanes fit strictly inside u8"
)]
#[inline]
fn quantize_lanes_u8(norm: f32x8) -> [u8; SIMD_LANES] {
    let scaled = norm.max(f32x8::ZERO).min(f32x8::ONE) * f32x8::splat(255.0) + f32x8::splat(0.5);
    scaled.to_array().map(|v| (v.floor() as u32).min(255) as u8)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] rounded f32 fits strictly inside u8"
)]
#[inline]
fn quantize_scalar_u8(norm: f32) -> u8 {
    (norm.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn eval_block_luma_and_peak(
    rgb8: &[u8],
    w: usize,
    (x0, x1, y0, y1): (usize, usize, usize, usize),
    weights: [f32; 3],
    lut: &[f32; 256],
) -> (f32, f32) {
    let [wr, wg, wb] = weights;
    let (mut sum_y, mut sum_peak, mut count) = (0.0_f32, 0.0_f32, 0_u16);
    for py in y0..y1 {
        let row_off = py * w * 3;
        for px in x0..x1 {
            let off = row_off + px * 3;
            let rl = lut[usize::from(rgb8[off])];
            let gl = lut[usize::from(rgb8[off + 1])];
            let bl = lut[usize::from(rgb8[off + 2])];
            sum_y += wr * rl + wg * gl + wb * bl;
            sum_peak += rl.max(gl).max(bl);
            count = count.saturating_add(1);
        }
    }
    let inv_n = 1.0 / f32::from(count.max(1));
    (sum_y * inv_n, sum_peak * inv_n)
}

fn compute_display_row_simd(
    out_row: &mut [u8],
    gy: usize,
    rgb8: &[u8],
    (w, h, step): (usize, usize, usize),
    weights: [f32; 3],
    (onset, inv_span, peak_mix): (f32, f32, f32),
    lut: &[f32; 256],
) {
    let y0 = gy * step;
    let y1 = (y0 + step).min(h);
    let gw = out_row.len();
    let onset_v = f32x8::splat(onset);
    let inv_span_v = f32x8::splat(inv_span);
    let luma_mix_v = f32x8::splat(1.0 - peak_mix);
    let peak_mix_v = f32x8::splat(peak_mix);

    let mut gx = 0_usize;
    while gx + SIMD_LANES <= gw {
        let mut ys = [0.0_f32; SIMD_LANES];
        let mut pks = [0.0_f32; SIMD_LANES];
        for lane in 0..SIMD_LANES {
            let col = gx + lane;
            let x0 = col * step;
            let x1 = (x0 + step).min(w);
            let (ym, pm) = eval_block_luma_and_peak(rgb8, w, (x0, x1, y0, y1), weights, lut);
            ys[lane] = ym;
            pks[lane] = pm;
        }
        let eff = f32x8::from(ys) * luma_mix_v + f32x8::from(pks) * peak_mix_v;
        let ramp = smootherstep01_simd((eff - onset_v) * inv_span_v);
        let bytes = quantize_lanes_u8(ramp);
        let eff_arr = eff.to_array();
        for lane in 0..SIMD_LANES {
            out_row[gx + lane] = if eff_arr[lane] <= onset {
                0
            } else {
                bytes[lane]
            };
        }
        gx += SIMD_LANES;
    }
    while gx < gw {
        let x0 = gx * step;
        let x1 = (x0 + step).min(w);
        let (ym, pm) = eval_block_luma_and_peak(rgb8, w, (x0, x1, y0, y1), weights, lut);
        let eff = (1.0 - peak_mix) * ym + peak_mix * pm;
        out_row[gx] = if eff <= onset {
            0
        } else {
            quantize_scalar_u8(smootherstep01_scalar((eff - onset) * inv_span))
        };
        gx += 1;
    }
}

/// Synthesizes a shoulder-gated [`SynthesizedGainMap`] from an 8-bit SDR RGB buffer using
/// `wide::f32x8` 8-column SIMD + Rayon parallel rows.
#[must_use]
pub fn synthesize_display_gain_map_simd(
    rgb8: &[u8],
    width: u32,
    height: u32,
    gamut: GainMapGamut,
    config: ShoulderHeadroomConfig,
) -> Option<SynthesizedGainMap> {
    let headroom = config.sanitized_headroom();
    if headroom <= 0.0 || width == 0 || height == 0 {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    if rgb8.len() != w.checked_mul(h)?.checked_mul(3)? {
        return None;
    }
    let step = if width >= 4 && height >= 4 {
        (config.downsample_factor.max(1)) as usize
    } else {
        1
    };
    let (gw, gh) = (w.div_ceil(step), h.div_ceil(step));
    let onset = config.onset_linear.clamp(0.0, 0.98);
    let inv_span = 1.0 / (config.ceiling_linear - onset).max(1.0e-4);
    let peak_mix = config.peak_channel_mix.clamp(0.0, 1.0);
    let weights = gamut.luma_weights();
    let lut = srgb_u8_to_linear_lut();
    let mut gray8 = vec![0_u8; gw * gh];

    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    gray8
        .par_chunks_exact_mut(gw)
        .enumerate()
        .for_each(|(gy, row)| {
            compute_display_row_simd(
                row,
                gy,
                rgb8,
                (w, h, step),
                weights,
                (onset, inv_span, peak_mix),
                lut,
            );
        });
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    for (gy, row) in gray8.chunks_exact_mut(gw).enumerate() {
        compute_display_row_simd(
            row,
            gy,
            rgb8,
            (w, h, step),
            weights,
            (onset, inv_span, peak_mix),
            lut,
        );
    }

    Some(SynthesizedGainMap {
        width: u32::try_from(gw).ok()?,
        height: u32::try_from(gh).ok()?,
        headroom_stops: headroom,
        gray8,
    })
}

#[inline]
fn soft_shoulder_stops(raw_stops: f32, max_stops: f32) -> f32 {
    if raw_stops <= 0.0 || max_stops <= 0.0 {
        return 0.0;
    }
    max_stops * (raw_stops / max_stops).tanh()
}

fn compute_scene_linear_row_simd(
    out_row: &mut [u8],
    gy: usize,
    (scene_rec2020, sdr_rgb8): (&[[f32; 3]], &[u8]),
    (w, h, step): (usize, usize, usize),
    weights: [f32; 3],
    (ev_gain, onset, inv_span, headroom, peak_mix): (f32, f32, f32, f32, f32),
    lut: &[f32; 256],
) {
    let y0 = gy * step;
    let y1 = (y0 + step).min(h);
    let [wr, wg, wb] = weights;
    let luma_mix = 1.0 - peak_mix;
    let inv_headroom = 1.0 / headroom;
    let inv_white_denom = 1.0 / (DIFFUSE_WHITE_FLOOR_LINEAR + ISO_GAIN_MAP_OFFSET);
    let onset_v = f32x8::splat(onset);
    let inv_span_v = f32x8::splat(inv_span);
    let gw = out_row.len();

    let eval_cell = |col: usize| -> (f32, f32) {
        let (x0, x1) = (col * step, (col * step + step).min(w));
        let (mut s_sum, mut d_sum, mut cnt) = (0.0_f32, 0.0_f32, 0_u16);
        for py in y0..y1 {
            for px in x0..x1 {
                let idx = py * w + px;
                let [sr, sg, sb] =
                    scene_rec2020[idx].map(|c| if c.is_finite() { c.max(0.0) } else { 0.0 });
                let scene_luma = LUMA_REC2020[0] * sr + LUMA_REC2020[1] * sg + LUMA_REC2020[2] * sb;
                let scene_peak = sr.max(sg).max(sb);
                s_sum += (luma_mix * scene_luma + peak_mix * scene_peak) * ev_gain;
                let off = idx * 3;
                d_sum += wr * lut[usize::from(sdr_rgb8[off])]
                    + wg * lut[usize::from(sdr_rgb8[off + 1])]
                    + wb * lut[usize::from(sdr_rgb8[off + 2])];
                cnt = cnt.saturating_add(1);
            }
        }
        let inv_n = 1.0 / f32::from(cnt.max(1));
        (s_sum * inv_n, d_sum * inv_n)
    };

    let eval_norm = |scene_y: f32, sdr_y: f32, gate: f32| -> f32 {
        if sdr_y <= onset || scene_y <= DIFFUSE_WHITE_FLOOR_LINEAR {
            return 0.0;
        }
        let ratio = (scene_y + ISO_GAIN_MAP_OFFSET) * inv_white_denom;
        if ratio <= 1.0 {
            return 0.0;
        }
        gate * soft_shoulder_stops(ratio.log2(), headroom) * inv_headroom
    };

    let mut gx = 0_usize;
    while gx + SIMD_LANES <= gw {
        let mut sy_arr = [0.0_f32; SIMD_LANES];
        let mut dy_arr = [0.0_f32; SIMD_LANES];
        for lane in 0..SIMD_LANES {
            (sy_arr[lane], dy_arr[lane]) = eval_cell(gx + lane);
        }
        let gates = smootherstep01_simd((f32x8::from(dy_arr) - onset_v) * inv_span_v).to_array();
        let norms: [f32; SIMD_LANES] =
            std::array::from_fn(|lane| eval_norm(sy_arr[lane], dy_arr[lane], gates[lane]));
        let bytes = quantize_lanes_u8(f32x8::from(norms));
        for lane in 0..SIMD_LANES {
            out_row[gx + lane] =
                if sy_arr[lane] <= DIFFUSE_WHITE_FLOOR_LINEAR || dy_arr[lane] <= onset {
                    0
                } else {
                    bytes[lane]
                };
        }
        gx += SIMD_LANES;
    }
    while gx < gw {
        let (scene_y, sdr_y) = eval_cell(gx);
        out_row[gx] = if sdr_y <= onset || scene_y <= DIFFUSE_WHITE_FLOOR_LINEAR {
            0
        } else {
            let gate = smootherstep01_scalar((sdr_y - onset) * inv_span);
            quantize_scalar_u8(eval_norm(scene_y, sdr_y, gate))
        };
        gx += 1;
    }
}

/// Synthesizes a physically grounded [`SynthesizedGainMap`] comparing unbounded `SceneLinearRec2020`
/// pre-tonemap radiance against delivered 8-bit SDR luminance via `wide::f32x8` SIMD + Rayon.
///
/// Enforces a strict `0.0 EV` diffuse-white floor (`scene_y <= 1.0` produces exact `0` bytes) so
/// neutral paper-white diffuse surfaces and photo-frame borders never glow on HDR displays while
/// genuine super-white speculars (`scene_y > 1.0`) expand smoothly up to `headroom_stops`.
#[must_use]
pub fn synthesize_scene_linear_gain_map_simd(
    scene_rec2020: &[[f32; 3]],
    sdr_rgb8: &[u8],
    width: u32,
    height: u32,
    exposure_ev: f32,
    gamut: GainMapGamut,
    config: ShoulderHeadroomConfig,
) -> Option<SynthesizedGainMap> {
    let headroom = config.sanitized_headroom();
    if headroom <= 0.0 || width == 0 || height == 0 {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    let px_count = w.checked_mul(h)?;
    if scene_rec2020.len() != px_count || sdr_rgb8.len() != px_count.checked_mul(3)? {
        return None;
    }
    let ev_gain = if exposure_ev.is_finite() {
        exposure_ev.clamp(MIN_EV_CLAMP, MAX_EV_CLAMP).exp2()
    } else {
        1.0
    };
    let step = if width >= 4 && height >= 4 {
        (config.downsample_factor.max(1)) as usize
    } else {
        1
    };
    let (gw, gh) = (w.div_ceil(step), h.div_ceil(step));
    let onset = config.onset_linear.clamp(0.0, 0.98);
    let inv_span = 1.0 / (config.ceiling_linear - onset).max(1.0e-4);
    let peak_mix = config.peak_channel_mix.clamp(0.0, 1.0);
    let weights = gamut.luma_weights();
    let lut = srgb_u8_to_linear_lut();
    let mut gray8 = vec![0_u8; gw * gh];
    let params = (ev_gain, onset, inv_span, headroom, peak_mix);

    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    gray8
        .par_chunks_exact_mut(gw)
        .enumerate()
        .for_each(|(gy, row)| {
            compute_scene_linear_row_simd(
                row,
                gy,
                (scene_rec2020, sdr_rgb8),
                (w, h, step),
                weights,
                params,
                lut,
            );
        });
    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    for (gy, row) in gray8.chunks_exact_mut(gw).enumerate() {
        compute_scene_linear_row_simd(
            row,
            gy,
            (scene_rec2020, sdr_rgb8),
            (w, h, step),
            weights,
            params,
            lut,
        );
    }

    // Omit an all-zero gain map on pure diffuse SDR scenes (no pixel exceeded 1.0 diffuse white)
    // unless caller inspects explicit SDR unity — wait: keeping `Some(gray8)` with exact zeros or
    // checking active pixels? Returning `Some` with exact `0` bytes for diffuse white preserves
    // explicit requested HDR container signalling while guaranteeing 0.0 EV on paper-white!
    Some(SynthesizedGainMap {
        width: u32::try_from(gw).ok()?,
        height: u32::try_from(gh).ok()?,
        headroom_stops: headroom,
        gray8,
    })
}
