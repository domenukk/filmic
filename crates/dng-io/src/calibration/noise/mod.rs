//! Calibrated, empirically estimated (unclamped optical-black MAD + `wide::f32x8` intra-quad
//! shot-noise regression), or ISO-fallback 3-channel Poisson-Gaussian DNG `NoiseProfile` (`0xC761`)
//! modeling and variance propagation across white balance, linear gain, and spatial downscaling.

mod nprof;
#[cfg(test)]
mod tests;

pub use nprof::{
    CameraNoiseProfile, ENV_FILMIC_NPROF_DIR, NPROF_FILE_EXTENSION, NPROF_SCHEMA_VERSION,
    NprofLookupOutcome, lookup_camera_noise_profile, lookup_camera_noise_profile_in_dir,
    lookup_camera_noise_profile_in_dir_with_diagnostics, nprof_cache_dir, nprof_filename,
    save_camera_noise_profile, save_camera_noise_profile_to_dir,
};
use wide::f32x8;

use crate::types::{
    BayerCfa, CfaColor, XTransCfaPattern, f64_to_f32, floor_non_negative_f32_to_u32, usize_to_f32,
};

const ISO_CFG: (u32, u32, f32) = (100, 25, 100.0);
const EXIF_ISO_OVERFLOW_SENTINEL: u32 = 65_535;
const MAX_RAW_AB: (f32, f32) = (0.25, 0.05);
const MAX_WB_AB: (f32, f32) = (2.0, 1.0);
const MAX_GAIN_AB: (f32, f32) = (32.0, 256.0);
const RGB_CHANNELS: usize = 3;
const CFA_PHASE_SLOTS: usize = 4;
const SIMD_LANES: usize = 8;
const QUAD_STEP: usize = 2;
const XTRANS_BLOCK_STEP: usize = 3;
const EMPIRICAL_MIN_ISO_BOUND_SCALE: f32 = 0.15;
const EMPIRICAL_MAX_ISO_BOUND_SCALE: f32 = 6.0;
const OB_LIMITS: (usize, usize, usize) = (256, 64, 16_384);
const OB_TRUNC_GUARD: (f32, f32) = (0.35, 0.5);
const GAUSSIAN_MAD_TO_STD: f32 = 1.482_602_2;
const INTRA_QUAD_G_RANGE: (f32, f32) = (0.002, 0.75);
const INTRA_QUAD_LOG_BINS: usize = 16;
const BIN_LIMITS: (usize, usize) = (16, 32_768);
const INTRA_QUAD_TRIM: (usize, usize, usize) = (1, 6, 10);
const VAR_SCALES: (f32, f32, f32) = (0.256_461_9, 8.0 / 17.0, 0.25);
const INTRA_QUAD_GRAD: (f32, f32) = (0.015, 0.08);
const REG_CFG: (f64, f32, f64) = (0.008, 0.025, 1.0e-18);
const WB_AND_CH_DIV: (f32, f32) = (1.0e-4, 3.0);

/// Calibrated or ISO-estimated 3-channel Poisson-Gaussian noise model `sigma_c^2(X) = a_c * X + b_c`.
#[derive(Debug, Clone, Copy)]
pub struct DngNoiseModel {
    /// Scalar shot-noise slope `a`.
    pub noise_a: f32,
    /// Scalar read-noise variance `b`.
    pub noise_b: f32,
    /// Per-channel `[R, G, B]` shot-noise slopes.
    pub noise_a_rgb: [f32; RGB_CHANNELS],
    /// Per-channel `[R, G, B]` read-noise variances.
    pub noise_b_rgb: [f32; RGB_CHANNELS],
    /// Normalized ISO factor `iso / 100.0`.
    pub iso_norm: f32,
    /// Effective ISO sensitivity (`>= 25`).
    pub iso: u32,
}

impl PartialEq for DngNoiseModel {
    fn eq(&self, o: &Self) -> bool {
        let key = |m: &Self| {
            (
                (
                    m.noise_a.to_bits(),
                    m.noise_b.to_bits(),
                    m.iso_norm.to_bits(),
                    m.iso,
                ),
                (
                    m.noise_a_rgb.map(f32::to_bits),
                    m.noise_b_rgb.map(f32::to_bits),
                ),
            )
        };
        key(self) == key(o)
    }
}

impl Eq for DngNoiseModel {}

const fn color_idx(c: CfaColor) -> usize {
    match c {
        CfaColor::Red => 0,
        CfaColor::Green => 1,
        CfaColor::Blue => 2,
    }
}

const fn resolve_metadata_iso_pair(iso: Option<u32>, rei: Option<u32>) -> Option<u32> {
    match (iso, rei) {
        (Some(EXIF_ISO_OVERFLOW_SENTINEL) | None, Some(r)) if r > 0 => Some(r),
        (Some(s), _) if s > 0 => Some(s),
        _ => None,
    }
}

const fn green_slot_offsets_and_signs(cfa: BayerCfa) -> ((usize, usize), (usize, usize), f32, f32) {
    match cfa {
        BayerCfa::Rggb | BayerCfa::Bggr => ((1, 0), (0, 1), 1.0, -1.0),
        BayerCfa::Grbg | BayerCfa::Gbrg => ((0, 0), (1, 1), -1.0, -1.0),
    }
}

#[inline]
fn pos_or_nan(v: f32) -> f32 {
    if v.is_finite() {
        v.max(f32::MIN_POSITIVE)
    } else {
        f32::NAN
    }
}

fn map_clamp_rgb(arr: [f32; 3], req_pos: bool, lo: f32, hi: f32, def: f32) -> [f32; 3] {
    arr.map(|v| {
        if v.is_finite() && (!req_pos || v > 0.0) {
            v.clamp(lo, hi)
        } else {
            def
        }
    })
}

fn exact_median_in_place(vals: &mut [f32]) -> Option<f32> {
    let mid = (!vals.is_empty()).then_some(vals.len() / 2)?;
    let (_, &mut hi, _) = vals.select_nth_unstable_by(mid, f32::total_cmp);
    if vals.len() % 2 == 1 {
        return Some(hi);
    }
    Some(f32::midpoint(
        vals[..mid]
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max),
        hi,
    ))
}

fn robust_mad_variance(samples: &mut [f32]) -> Option<f32> {
    let med = exact_median_in_place(samples)?;
    for v in samples.iter_mut() {
        *v = (*v - med).abs();
    }
    let sigma = GAUSSIAN_MAD_TO_STD * exact_median_in_place(samples)?;
    let var = sigma * sigma;
    (var.is_finite() && var > 0.0).then_some(var)
}

struct LogVarianceBins {
    u_bins: [Vec<f32>; INTRA_QUAD_LOG_BINS],
    g_sums: [f64; INTRA_QUAD_LOG_BINS],
    log_min: f32,
    inv_log_span: f32,
}

impl LogVarianceBins {
    fn new() -> Self {
        let (g_lo, g_hi) = INTRA_QUAD_G_RANGE;
        Self {
            u_bins: std::array::from_fn(|_| Vec::new()),
            g_sums: [0.0; INTRA_QUAD_LOG_BINS],
            log_min: g_lo.ln(),
            inv_log_span: usize_to_f32(INTRA_QUAD_LOG_BINS) / (g_hi / g_lo).ln(),
        }
    }

    #[inline]
    fn push(&mut self, g_bar: f32, half_diff_sq: f32) {
        let in_span = INTRA_QUAD_G_RANGE.0 < g_bar && g_bar < INTRA_QUAD_G_RANGE.1;
        if !(in_span && half_diff_sq.is_finite()) {
            return;
        }
        let pos = ((g_bar.ln() - self.log_min) * self.inv_log_span).max(0.0);
        let idx = (floor_non_negative_f32_to_u32(pos) as usize).min(INTRA_QUAD_LOG_BINS - 1);
        self.u_bins[idx].push(half_diff_sq);
        self.g_sums[idx] += f64::from(g_bar);
    }

    fn populated_points(mut self) -> Vec<(f32, f32)> {
        let mut pts = Vec::with_capacity(INTRA_QUAD_LOG_BINS);
        for (bin, &g_sum) in self.u_bins.iter_mut().zip(&self.g_sums) {
            let n = bin.len();
            if n < BIN_LIMITS.0 {
                continue;
            }
            bin.sort_unstable_by(f32::total_cmp);
            let k0 = (n * INTRA_QUAD_TRIM.0) / INTRA_QUAD_TRIM.2;
            let k1 = ((n * INTRA_QUAD_TRIM.1) / INTRA_QUAD_TRIM.2).max(k0 + 1);
            let slice = &bin[k0..k1.min(n)];
            let sum_u: f64 = slice.iter().map(|&v| f64::from(v)).sum();
            let cu = f64::from(u32::try_from(slice.len()).unwrap_or(1));
            let ca = f64::from(u32::try_from(n).unwrap_or(1));
            let var_est = f64_to_f32((sum_u / cu) / f64::from(VAR_SCALES.0));
            let g_mean = f64_to_f32(g_sum / ca);
            if var_est.is_finite() && g_mean.is_finite() {
                pts.push((g_mean, var_est));
            }
        }
        pts
    }
}

fn fit_raw_ab_from_bins(pts: &[(f32, f32)], b_green: Option<f32>) -> Option<(f32, Option<f32>)> {
    if let Some(bg) = b_green {
        let (mut num, mut den) = (0.0_f64, 0.0_f64);
        for &(g, v) in pts {
            let gf = f64::from(g);
            let wf = 1.0 / gf.max(REG_CFG.0).powi(2);
            num += wf * gf * (f64::from(v) - f64::from(bg));
            den += wf * gf * gf;
        }
        let a_est = if den > REG_CFG.2 {
            f64_to_f32(num / den)
        } else {
            0.0
        };
        return Some((a_est, Some(bg)));
    }
    let min_g = pts.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
    let max_g = pts.iter().map(|p| p.0).fold(0.0_f32, f32::max);
    if pts.len() < 2 || (max_g - min_g) < REG_CFG.1 {
        return None;
    }
    let (mut sw, mut sg, mut sv, mut sgg, mut sgv) = (0.0_f64, 0.0, 0.0, 0.0, 0.0);
    for &(g, v) in pts {
        let (gf, vf) = (f64::from(g), f64::from(v));
        let w = 1.0 / gf.max(REG_CFG.0).powi(2);
        sw += w;
        sg += w * gf;
        sv += w * vf;
        sgg += w * gf * gf;
        sgv += w * gf * vf;
    }
    let det = sw * sgg - sg * sg;
    let slope = f64_to_f32((sw * sgv - sg * sv) / det);
    let intercept = f64_to_f32((sgg * sv - sg * sgv) / det);
    (det > REG_CFG.2).then_some((slope, Some(intercept)))
}

fn solve_clamped_ab_from_bins(
    pts: &[(f32, f32)],
    ob_b_rgb: Option<[f32; RGB_CHANNELS]>,
    nominal: DngNoiseModel,
) -> DngNoiseModel {
    let emp3 =
        |a: [f32; 3], b: [f32; 3]| DngNoiseModel::from_empirical_rgb_and_iso(a, b, nominal.iso);
    let emp1 = |a: f32, b: f32| emp3([a; 3], [b; 3]);
    if let Some(raw_b) = ob_b_rgb {
        let clean_b = emp3([nominal.noise_a; 3], raw_b.map(pos_or_nan)).noise_b_rgb;
        let fit_a = fit_raw_ab_from_bins(pts, Some(clean_b[1]))
            .map_or(nominal.noise_a, |(a, _)| pos_or_nan(a));
        let a_est = if pts.is_empty() {
            nominal.noise_a
        } else {
            fit_a
        };
        return emp3([a_est; 3], clean_b);
    }
    if pts.is_empty() {
        return emp1(f32::MIN_POSITIVE, f32::MIN_POSITIVE);
    }
    if let Some((a_raw, Some(b_raw))) = fit_raw_ab_from_bins(pts, None) {
        return emp1(pos_or_nan(a_raw), pos_or_nan(b_raw));
    }
    let (g0, v0) = pts[0];
    let ratio = (v0 / (nominal.noise_a * g0 + nominal.noise_b).max(f32::MIN_POSITIVE))
        .clamp(EMPIRICAL_MIN_ISO_BOUND_SCALE, EMPIRICAL_MAX_ISO_BOUND_SCALE);
    emp1(nominal.noise_a * ratio, nominal.noise_b * ratio)
}

fn measure_optical_black_generic<F>(
    samples: &[u16],
    (width, height): (usize, usize),
    [top, right, bottom, left]: [usize; CFA_PHASE_SLOTS],
    site_ch_bl_inv: F,
) -> Option<[f32; RGB_CHANNELS]>
where
    F: Fn(usize, usize) -> (usize, f32, f32),
{
    let (act_bot, act_right) = (height.saturating_sub(bottom), width.saturating_sub(right));
    let border_px = (top + bottom).saturating_mul(width)
        + act_bot.saturating_sub(top).saturating_mul(left + right);
    if border_px < OB_LIMITS.0 || samples.len() < width.saturating_mul(height) {
        return None;
    }
    let stride = (border_px / (OB_LIMITS.2 * RGB_CHANNELS)).max(1);
    let mut ch_vals: [Vec<f32>; RGB_CHANNELS] =
        std::array::from_fn(|_| Vec::with_capacity(OB_LIMITS.2));
    let (mut ch_zero_cnt, mut step_idx) = ([0_usize; RGB_CHANNELS], 0_usize);
    let (tc, bc, lc) = (top.min(height), act_bot.min(height), left.min(width));
    let rx = act_right.max(lc);
    let by = act_bot.max(tc);
    for (y0, y1, x0, x1) in [
        (0, tc, 0, width),
        (tc, bc, 0, lc),
        (tc, bc, rx, width),
        (by, height, 0, width),
    ] {
        for y in y0..y1 {
            for x in x0..x1 {
                step_idx = step_idx.wrapping_add(1);
                let (ch, bl, inv) = site_ch_bl_inv(x, y);
                if step_idx.is_multiple_of(stride) && ch_vals[ch].len() < OB_LIMITS.2 {
                    let raw_u16 = samples[y * width + x];
                    ch_zero_cnt[ch] += usize::from(raw_u16 == 0 && bl <= OB_TRUNC_GUARD.1);
                    ch_vals[ch].push((f32::from(raw_u16) - bl) * inv);
                }
            }
        }
    }
    (ch_vals.iter().map(Vec::len).sum::<usize>() >= OB_LIMITS.0).then_some(())?;
    let mut b_opt = [None; RGB_CHANNELS];
    for ch in 0..RGB_CHANNELS {
        let n = ch_vals[ch].len();
        if n >= OB_LIMITS.1 {
            (usize_to_f32(ch_zero_cnt[ch]) <= OB_TRUNC_GUARD.0 * usize_to_f32(n)).then_some(())?;
            b_opt[ch] = robust_mad_variance(&mut ch_vals[ch]);
        }
    }
    let g_var = b_opt[1].or(b_opt[0]).or(b_opt[2])?;
    Some(b_opt.map(|v| v.unwrap_or(g_var)))
}

fn measure_masked_areas_mad_generic<F>(
    sample_at: &dyn Fn(usize) -> f32,
    (width, height): (usize, usize),
    masked_areas: &[[usize; 4]],
    site_ch_bl_inv: F,
) -> Option<[f32; RGB_CHANNELS]>
where
    F: Fn(usize, usize) -> (usize, f32, f32),
{
    if masked_areas.is_empty() || width == 0 || height == 0 {
        return None;
    }
    let mut border_px = 0_usize;
    for &[t, l, b, r] in masked_areas {
        let (bt, rt) = (b.min(height), r.min(width));
        border_px = border_px.saturating_add(
            bt.saturating_sub(t.min(bt))
                .saturating_mul(rt.saturating_sub(l.min(rt))),
        );
    }
    if border_px < OB_LIMITS.0 {
        return None;
    }
    let stride = (border_px / (OB_LIMITS.2 * RGB_CHANNELS)).max(1);
    let mut ch_vals: [Vec<f32>; RGB_CHANNELS] =
        std::array::from_fn(|_| Vec::with_capacity(OB_LIMITS.2));
    let (mut ch_zero_cnt, mut step_idx) = ([0_usize; RGB_CHANNELS], 0_usize);
    for &[t, l, b, r] in masked_areas {
        let (bt, rt) = (b.min(height), r.min(width));
        for y in t.min(bt)..bt {
            for x in l.min(rt)..rt {
                step_idx = step_idx.wrapping_add(1);
                let (ch, bl, inv) = site_ch_bl_inv(x, y);
                if step_idx.is_multiple_of(stride) && ch_vals[ch].len() < OB_LIMITS.2 {
                    let raw = sample_at(y * width + x);
                    ch_zero_cnt[ch] += usize::from(raw <= 0.0 && bl <= OB_TRUNC_GUARD.1);
                    ch_vals[ch].push((raw - bl) * inv);
                }
            }
        }
    }
    (ch_vals.iter().map(Vec::len).sum::<usize>() >= OB_LIMITS.0).then_some(())?;
    let mut b_opt = [None; RGB_CHANNELS];
    for ch in 0..RGB_CHANNELS {
        let n = ch_vals[ch].len();
        if n >= OB_LIMITS.1 {
            (usize_to_f32(ch_zero_cnt[ch]) <= OB_TRUNC_GUARD.0 * usize_to_f32(n)).then_some(())?;
            b_opt[ch] = robust_mad_variance(&mut ch_vals[ch]);
        }
    }
    let g_var = b_opt[1].or(b_opt[0]).or(b_opt[2])?;
    Some(b_opt.map(|v| v.unwrap_or(g_var)))
}

fn measure_optical_black_b_rgb(
    samples: &[u16],
    dims: (usize, usize),
    crops: [usize; CFA_PHASE_SLOTS],
    cfa: BayerCfa,
    (phase_blacks, inv_spans): ([f32; CFA_PHASE_SLOTS], [f32; CFA_PHASE_SLOTS]),
) -> Option<[f32; RGB_CHANNELS]> {
    let cell_colors = cfa.cell().map(color_idx);
    measure_optical_black_generic(samples, dims, crops, |x, y| {
        let slot = ((y & 1) << 1) | (x & 1);
        (cell_colors[slot], phase_blacks[slot], inv_spans[slot])
    })
}

fn quad_stride_for_span(quads_w: usize, quads_h: usize) -> usize {
    let total = quads_w.saturating_mul(quads_h);
    if total <= BIN_LIMITS.1 {
        return 1;
    }
    let ratio = total.div_ceil(BIN_LIMITS.1);
    let mut s = 1_usize;
    while s.saturating_mul(s) < ratio {
        s += 1;
    }
    s
}

#[inline]
fn push_bayer_quad_if_flat(
    bins: &mut LogVarianceBins,
    (g1, g2): (f32, f32),
    (hs, vs): (f32, f32),
    (gl, gr, gu, gd): (f32, f32, f32, f32),
) {
    let g_bar = f32::midpoint(g1, g2);
    let d_span = (gr - gl).abs().max((gd - gu).abs());
    let c_span = (gr - g_bar).abs().max((gd - g_bar).abs());
    if d_span.max(c_span) <= INTRA_QUAD_GRAD.0.max(INTRA_QUAD_GRAD.1 * g_bar) {
        let dg = (g1 - g2) - VAR_SCALES.2 * (hs * (gr - gl) + vs * (gd - gu));
        bins.push(g_bar, VAR_SCALES.1 * dg * dg);
    }
}

type ObAndBinPoints = (Option<[f32; RGB_CHANNELS]>, Vec<(f32, f32)>);

fn sample_bayer_ob_and_bins(
    samples: &[u16],
    dims: (usize, usize),
    crops: [usize; CFA_PHASE_SLOTS],
    cfa: BayerCfa,
    (phase_blacks, phase_whites): ([f32; CFA_PHASE_SLOTS], [f32; CFA_PHASE_SLOTS]),
) -> ObAndBinPoints {
    let (width, height) = dims;
    let inv_spans = std::array::from_fn(|s| 1.0 / (phase_whites[s] - phase_blacks[s]).max(1.0));
    let ob_b_rgb =
        measure_optical_black_b_rgb(samples, dims, crops, cfa, (phase_blacks, inv_spans));
    let [top, right, bottom, left] = crops;
    let act_w = width.saturating_sub(left + right);
    let act_h = height.saturating_sub(top + bottom);
    if act_w < 6 || act_h < 6 || samples.len() < width.saturating_mul(height) {
        return (ob_b_rgb, Vec::new());
    }
    let (dx, dy, src_pat) = (left & 1, top & 1, cfa.dng_pattern());
    let shifted_pat: [u8; CFA_PHASE_SLOTS] =
        std::array::from_fn(|s| src_pat[(((s >> 1) ^ dy) << 1) | ((s & 1) ^ dx)]);
    let active_cfa = BayerCfa::from_dng_pattern(&shifted_pat).unwrap_or(cfa);
    let shift_q = |q: [f32; CFA_PHASE_SLOTS]| -> [f32; CFA_PHASE_SLOTS] {
        std::array::from_fn(|s| q[(((s >> 1) ^ dy) << 1) | ((s & 1) ^ dx)])
    };
    let (act_bl, act_is) = (shift_q(phase_blacks), shift_q(inv_spans));
    let ((gx1, gy1), (gx2, gy2), hs, vs) = green_slot_offsets_and_signs(active_cfa);
    let (s1, s2) = ((gy1 << 1) | gx1, (gy2 << 1) | gx2);
    let (b1, k1, b2, k2) = (act_bl[s1], act_is[s1], act_bl[s2], act_is[s2]);
    let g_pair = |ay: usize, ax: usize| -> (f32, f32) {
        let g1 = (f32::from(samples[(top + ay + gy1) * width + left + ax + gx1]) - b1) * k1;
        let g2 = (f32::from(samples[(top + ay + gy2) * width + left + ax + gx2]) - b2) * k2;
        (g1, g2)
    };
    let gm = |ay: usize, ax: usize| {
        let (g1, g2) = g_pair(ay, ax);
        f32::midpoint(g1, g2)
    };
    let nb = |y: usize, x: usize| (gm(y, x - 2), gm(y, x + 2), gm(y - 2, x), gm(y + 2, x));
    let (quads_w, quads_h) = ((act_w - 4) / QUAD_STEP, (act_h - 4) / QUAD_STEP);
    let q_stride = quad_stride_for_span(quads_w, quads_h);
    let (b1_v, k1_v) = (f32x8::splat(b1), f32x8::splat(k1));
    let (b2_v, k2_v) = (f32x8::splat(b2), f32x8::splat(k2));
    let mut bins = LogVarianceBins::new();
    for qy in (0..quads_h).step_by(q_stride) {
        let (ay, mut qx) = (QUAD_STEP + qy * QUAD_STEP, 0_usize);
        if q_stride == 1 && quads_w >= SIMD_LANES {
            let r1 = &samples[(top + ay + gy1) * width + left..];
            let r2 = &samples[(top + ay + gy2) * width + left..];
            while qx + SIMD_LANES <= quads_w {
                let ax0 = QUAD_STEP + qx * QUAD_STEP;
                let a1: [f32; SIMD_LANES] =
                    std::array::from_fn(|k| f32::from(r1[ax0 + k * 2 + gx1]));
                let a2: [f32; SIMD_LANES] =
                    std::array::from_fn(|k| f32::from(r2[ax0 + k * 2 + gx2]));
                let g1_s = ((f32x8::from(a1) - b1_v) * k1_v).to_array();
                let g2_s = ((f32x8::from(a2) - b2_v) * k2_v).to_array();
                for lane in 0..SIMD_LANES {
                    let pair = (g1_s[lane], g2_s[lane]);
                    let gb = f32::midpoint(pair.0, pair.1);
                    if INTRA_QUAD_G_RANGE.0 < gb && gb < INTRA_QUAD_G_RANGE.1 {
                        push_bayer_quad_if_flat(&mut bins, pair, (hs, vs), nb(ay, ax0 + lane * 2));
                    }
                }
                qx += SIMD_LANES;
            }
        }
        for rem_qx in (qx..quads_w).step_by(q_stride) {
            let ax = QUAD_STEP + rem_qx * QUAD_STEP;
            push_bayer_quad_if_flat(&mut bins, g_pair(ay, ax), (hs, vs), nb(ay, ax));
        }
    }
    (ob_b_rgb, bins.populated_points())
}

impl DngNoiseModel {
    /// Default shot-noise slope at ISO 100 when `NoiseProfile` (`0xC761`) is absent.
    pub const FALLBACK_A_ISO100: f32 = 1.8e-4;
    /// Default read-noise variance at ISO 100 when `NoiseProfile` (`0xC761`) is absent.
    pub const FALLBACK_B_ISO100: f32 = 2.5e-6;
    const MAX_F32_ISO: u32 = 16_777_215;

    #[expect(clippy::cast_precision_loss, reason = "clamped <= 2^24 - 1")]
    const fn iso_u32_to_f32(v: u32) -> f32 {
        (if v > Self::MAX_F32_ISO {
            Self::MAX_F32_ISO
        } else {
            v
        }) as f32
    }

    /// Fallback noise model `a(ISO) = 1.8e-4 * (ISO/100)`, `b(ISO) = 2.5e-6 * (ISO/100)^2`.
    #[must_use]
    pub const fn from_iso(iso: u32) -> Self {
        let clean = if iso >= ISO_CFG.1 { iso } else { ISO_CFG.0 };
        let iso_norm = Self::iso_u32_to_f32(clean) / ISO_CFG.2;
        let a = Self::FALLBACK_A_ISO100 * iso_norm;
        let b = Self::FALLBACK_B_ISO100 * iso_norm * iso_norm;
        Self {
            noise_a: a,
            noise_b: b,
            noise_a_rgb: [a; 3],
            noise_b_rgb: [b; 3],
            iso_norm,
            iso: clean,
        }
    }

    /// Builds an explicit 3-channel [`DngNoiseModel`] from `(shot_slope_rgb, read_var_rgb)` and `iso`.
    #[must_use]
    pub fn from_rgb_profile(shot: [f32; 3], read: [f32; 3], iso: u32) -> Self {
        let mut base = Self::from_iso(iso);
        base.noise_a_rgb = map_clamp_rgb(shot, false, 0.0, MAX_WB_AB.0, base.noise_a);
        base.noise_b_rgb = map_clamp_rgb(read, false, 0.0, MAX_WB_AB.1, base.noise_b);
        base.noise_a = base.noise_a_rgb.iter().sum::<f32>() / WB_AND_CH_DIV.1;
        base.noise_b = base.noise_b_rgb.iter().sum::<f32>() / WB_AND_CH_DIV.1;
        base
    }

    fn extract_raw_and_wb_explicit_0xc761(bytes: &[u8]) -> Option<(Self, Self)> {
        let m = crate::extract_dng_tiff_metadata(bytes);
        (m.noise_profile.is_some() || m.noise_profile_rgb.is_some()).then_some(())?;
        let iso = resolve_metadata_iso_pair(m.iso_speed, m.rei_iso);
        let raw =
            Self::from_rgb_metadata_or_iso(m.noise_profile, m.noise_profile_rgb, iso, ISO_CFG.0);
        let cal = &m.calibration_input;
        let has_wb = cal.as_shot_neutral.is_some() || cal.as_shot_white_xy.is_some();
        let wb = if has_wb {
            raw.with_wb_gains(crate::solve_dng_color_calibration(cal).wb_gains)
        } else {
            raw
        };
        Some((raw, wb))
    }

    /// Extracts pre-WB `(noise_a, noise_b)` ONLY when an explicit DNG `NoiseProfile` (`0xC761`) tag exists.
    #[must_use]
    pub fn extract_pre_wb_explicit_dng_noise_ab(bytes: &[u8]) -> Option<(f32, f32)> {
        Self::extract_raw_and_wb_explicit_0xc761(bytes).map(|(raw, _)| (raw.noise_a, raw.noise_b))
    }

    /// Extracts a WB-scaled [`DngNoiseModel`] ONLY when an explicit DNG `NoiseProfile` (`0xC761`) tag exists.
    #[must_use]
    pub fn extract_explicit_dng_noise_profile_model(bytes: &[u8]) -> Option<Self> {
        Self::extract_raw_and_wb_explicit_0xc761(bytes).map(|(_, wb)| wb)
    }

    /// Estimates pre-ISO-clamped `([a_R, a_G, a_B], [b_R, b_G, b_B])` from an uncropped 16-bit Bayer mosaic.
    #[must_use]
    pub fn estimate_unclamped_bayer_u16_rgb(
        s: &[u16],
        dims: (usize, usize),
        crops: [usize; 4],
        cfa: BayerCfa,
        lv: ([f32; 4], [f32; 4]),
    ) -> Option<([f32; RGB_CHANNELS], [f32; RGB_CHANNELS])> {
        let (ob_b_rgb, pts) = sample_bayer_ob_and_bins(s, dims, crops, cfa, lv);
        if let Some(raw_b) = ob_b_rgb {
            let b_clean = raw_b.map(|v| v.clamp(0.0, MAX_RAW_AB.1));
            let (a_raw, _) = fit_raw_ab_from_bins(&pts, Some(b_clean[1])).unwrap_or((0.0, None));
            return Some(([a_raw.clamp(0.0, MAX_RAW_AB.0); RGB_CHANNELS], b_clean));
        }
        let (a_raw, b_opt) = fit_raw_ab_from_bins(&pts, None)?;
        let a_arr = [a_raw.clamp(0.0, MAX_RAW_AB.0); RGB_CHANNELS];
        let b_arr = [b_opt?.clamp(0.0, MAX_RAW_AB.1); RGB_CHANNELS];
        Some((a_arr, b_arr))
    }

    /// Clamps a pre-estimated `([a_R, a_G, a_B], [b_R, b_G, b_B])` tuple into `[0.15, 6.0] * from_iso(iso)`.
    #[must_use]
    pub fn from_empirical_rgb_and_iso(shot: [f32; 3], read: [f32; 3], iso: u32) -> Self {
        let nom = Self::from_iso(iso);
        let (lo, hi) = (EMPIRICAL_MIN_ISO_BOUND_SCALE, EMPIRICAL_MAX_ISO_BOUND_SCALE);
        let s = map_clamp_rgb(shot, true, lo * nom.noise_a, hi * nom.noise_a, nom.noise_a);
        let r = map_clamp_rgb(read, true, lo * nom.noise_b, hi * nom.noise_b, nom.noise_b);
        Self::from_rgb_profile(s, r, nom.iso)
    }

    /// Measures per-channel `[b_R, b_G, b_B]` optical-black MAD read-noise variance across DNG
    /// `MaskedAreas` (`0xC68E`, `[top, left, bottom, right]` rectangles) on a `2×2` Bayer plane
    /// before `ActiveArea` cropping.
    #[must_use]
    pub fn measure_bayer_masked_areas_read_var_rgb(
        sample_at: &dyn Fn(usize) -> f32,
        dims: (usize, usize),
        masked_areas: &[[usize; 4]],
        cfa: BayerCfa,
        (phase_blacks, phase_whites, min_span): (
            [f32; CFA_PHASE_SLOTS],
            [f32; CFA_PHASE_SLOTS],
            f32,
        ),
    ) -> Option<[f32; RGB_CHANNELS]> {
        let cell_colors = cfa.cell().map(color_idx);
        let inv_spans: [f32; CFA_PHASE_SLOTS] =
            std::array::from_fn(|s| 1.0 / (phase_whites[s] - phase_blacks[s]).max(min_span));
        measure_masked_areas_mad_generic(sample_at, dims, masked_areas, |x, y| {
            let slot = ((y & 1) << 1) | (x & 1);
            (cell_colors[slot], phase_blacks[slot], inv_spans[slot])
        })
    }

    /// Measures per-channel `[b_R, b_G, b_B]` optical-black MAD read-noise variance across DNG
    /// `MaskedAreas` (`0xC68E`, `[top, left, bottom, right]` rectangles) on a `6×6` Fujifilm
    /// X-Trans plane before `ActiveArea` cropping.
    #[must_use]
    pub fn measure_xtrans_masked_areas_read_var_rgb(
        sample_at: &dyn Fn(usize) -> f32,
        dims: (usize, usize),
        masked_areas: &[[usize; 4]],
        cfa: XTransCfaPattern,
        (default_black, white_level, min_span): (f32, f32, f32),
    ) -> Option<[f32; RGB_CHANNELS]> {
        let inv_span = 1.0 / (white_level - default_black).max(min_span);
        measure_masked_areas_mad_generic(sample_at, dims, masked_areas, |x, y| {
            let (rx, ry) = (u32::try_from(x).unwrap_or(0), u32::try_from(y).unwrap_or(0));
            (color_idx(cfa.color_at(ry, rx)), default_black, inv_span)
        })
    }

    /// Empirically estimates sensor `(a, b)` from a white-balanced linear `f32` Bayer CFA plane.
    #[must_use]
    pub fn estimate_from_unprofiled_bayer_f32(
        cfa_f32: &[f32],
        dims: (usize, usize),
        cfa: BayerCfa,
        wb_rgb: [f32; 3],
        iso: u32,
    ) -> Self {
        Self::estimate_from_unprofiled_bayer_f32_with_ob(cfa_f32, dims, cfa, wb_rgb, None, iso)
    }

    /// Variant of [`Self::estimate_from_unprofiled_bayer_f32`] anchored by optional pre-crop
    /// per-channel optical-black MAD read-noise variance `ob_b_rgb` measured before cropping.
    #[must_use]
    pub fn estimate_from_unprofiled_bayer_f32_with_ob(
        cfa_f32: &[f32],
        (width, height): (usize, usize),
        cfa: BayerCfa,
        wb_rgb: [f32; 3],
        ob_b_rgb: Option<[f32; RGB_CHANNELS]>,
        iso: u32,
    ) -> Self {
        let nominal = Self::from_iso(iso);
        if width < 6 || height < 6 || cfa_f32.len() < width.saturating_mul(height) {
            return solve_clamped_ab_from_bins(&[], ob_b_rgb, nominal);
        }
        let inv_wb_g = 1.0 / wb_rgb[1].max(WB_AND_CH_DIV.0);
        let ((gx1, gy1), (gx2, gy2), hs, vs) = green_slot_offsets_and_signs(cfa);
        let (quads_w, quads_h) = ((width - 4) / QUAD_STEP, (height - 4) / QUAD_STEP);
        let q_stride = quad_stride_for_span(quads_w, quads_h);
        let mut bins = LogVarianceBins::new();
        let at = |r: usize, c: usize| cfa_f32[r * width + c] * inv_wb_g;
        let qg = |y: usize, x: usize| f32::midpoint(at(y + gy1, x + gx1), at(y + gy2, x + gx2));
        for qy in (0..quads_h).step_by(q_stride) {
            let ay = QUAD_STEP + qy * QUAD_STEP;
            for qx in (0..quads_w).step_by(q_stride) {
                let ax = QUAD_STEP + qx * QUAD_STEP;
                let pair = (at(ay + gy1, ax + gx1), at(ay + gy2, ax + gx2));
                let lru = (qg(ay, ax - 2), qg(ay, ax + 2), qg(ay - 2, ax));
                push_bayer_quad_if_flat(
                    &mut bins,
                    pair,
                    (hs, vs),
                    (lru.0, lru.1, lru.2, qg(ay + 2, ax)),
                );
            }
        }
        solve_clamped_ab_from_bins(&bins.populated_points(), ob_b_rgb, nominal)
    }

    /// Measures pre-crop unclamped per-channel `[b_R, b_G, b_B]` optical-black read-noise variance
    /// on an uncropped 16-bit Fujifilm `6×6` X-Trans mosaic (e.g. camera-native `.RAF`).
    #[must_use]
    pub fn measure_xtrans_optical_black_u16(
        samples: &[u16],
        dims: (usize, usize),
        crops: [usize; CFA_PHASE_SLOTS],
        cfa: XTransCfaPattern,
        (blacks_rgb, whites_rgb): ([f32; RGB_CHANNELS], [f32; RGB_CHANNELS]),
    ) -> Option<[f32; RGB_CHANNELS]> {
        let inv: [f32; RGB_CHANNELS] =
            std::array::from_fn(|c| 1.0 / (whites_rgb[c] - blacks_rgb[c]).max(1.0));
        measure_optical_black_generic(samples, dims, crops, |x, y| {
            let (rx, ry) = (u32::try_from(x).unwrap_or(0), u32::try_from(y).unwrap_or(0));
            let ch = color_idx(cfa.color_at(ry, rx));
            (ch, blacks_rgb[ch], inv[ch])
        })
    }

    /// Empirically estimates WB-scaled sensor `(a, b)` from an unprofiled white-balanced linear
    /// `f32` Fujifilm X-Trans `6×6` CFA plane (`cfa_f32` of `(width, height)`).
    #[must_use]
    pub fn estimate_from_unprofiled_xtrans_f32(
        cfa_f32: &[f32],
        dims: (usize, usize),
        cfa: XTransCfaPattern,
        wb_rgb: [f32; 3],
        iso: u32,
    ) -> Self {
        Self::estimate_from_unprofiled_xtrans_f32_with_ob(cfa_f32, dims, cfa, wb_rgb, None, iso)
    }

    /// Variant of [`Self::estimate_from_unprofiled_xtrans_f32`] anchored by optional pre-crop
    /// per-channel optical-black read-noise variance `ob_b_rgb` measured before active-area crop.
    #[must_use]
    pub fn estimate_from_unprofiled_xtrans_f32_with_ob(
        cfa_f32: &[f32],
        (width, height): (usize, usize),
        cfa: XTransCfaPattern,
        wb_rgb: [f32; 3],
        ob_b_rgb: Option<[f32; RGB_CHANNELS]>,
        iso: u32,
    ) -> Self {
        let nominal = Self::from_iso(iso);
        if width < 12 || height < 12 || cfa_f32.len() < width.saturating_mul(height) {
            return solve_clamped_ab_from_bins(&[], ob_b_rgb, nominal).with_wb_gains(wb_rgb);
        }
        let inv_wb_g = 1.0 / wb_rgb[1].max(WB_AND_CH_DIV.0);
        let (mut ox0, mut oy0) = (0_usize, 0_usize);
        'find_phase: for oy in 0..3_u32 {
            for ox in 0..3_u32 {
                let is_green_x = cfa.color_at(oy, ox) == CfaColor::Green
                    && cfa.color_at(oy, ox + 2) == CfaColor::Green
                    && cfa.color_at(oy + 1, ox + 1) == CfaColor::Green
                    && cfa.color_at(oy + 2, ox) == CfaColor::Green
                    && cfa.color_at(oy + 2, ox + 2) == CfaColor::Green;
                if is_green_x {
                    (ox0, oy0) = (ox as usize, oy as usize);
                    break 'find_phase;
                }
            }
        }
        let bw = width.saturating_sub(ox0 + 6) / XTRANS_BLOCK_STEP;
        let bh = height.saturating_sub(oy0 + 6) / XTRANS_BLOCK_STEP;
        if bw == 0 || bh == 0 {
            return solve_clamped_ab_from_bins(&[], ob_b_rgb, nominal).with_wb_gains(wb_rgb);
        }
        let (b_stride, mut bins) = (quad_stride_for_span(bw, bh), LogVarianceBins::new());
        let at = |r: usize, c: usize| cfa_f32[r * width + c] * inv_wb_g;
        for by in (0..bh).step_by(b_stride) {
            let y0 = oy0 + XTRANS_BLOCK_STEP + by * XTRANS_BLOCK_STEP;
            for bx in (0..bw).step_by(b_stride) {
                let x0 = ox0 + XTRANS_BLOCK_STEP + bx * XTRANS_BLOCK_STEP;
                let (cy, cx) = (y0 + 1, x0 + 1);
                let (g11, gr, gd) = (at(cy, cx), at(cy, cx + 3), at(cy + 3, cx));
                let d_hv = (gr - at(cy, cx - 3)).abs().max((gd - at(cy - 3, cx)).abs());
                let d_c = (gr - g11).abs().max((gd - g11).abs());
                if d_hv.max(d_c) <= INTRA_QUAD_GRAD.0.max(INTRA_QUAD_GRAD.1 * g11) {
                    let (c00, c02) = (at(y0, x0), at(y0, x0 + 2));
                    let (c20, c22) = (at(y0 + 2, x0), at(y0 + 2, x0 + 2));
                    let g_bar = f32::midpoint(f32::midpoint(c00, c22), f32::midpoint(c02, c20));
                    let hh_saddle = f32::midpoint(c00, c22) - f32::midpoint(c02, c20);
                    bins.push(g_bar, hh_saddle * hh_saddle);
                }
            }
        }
        solve_clamped_ab_from_bins(&bins.populated_points(), ob_b_rgb, nominal)
            .with_wb_gains(wb_rgb)
    }

    fn scale_clamped(
        mut self,
        ka: [f32; 3],
        kb: [f32; 3],
        ga: f32,
        gb: f32,
        hi: (f32, f32),
    ) -> Self {
        self.noise_a_rgb = std::array::from_fn(|c| (self.noise_a_rgb[c] * ka[c]).clamp(0.0, hi.0));
        self.noise_b_rgb = std::array::from_fn(|c| (self.noise_b_rgb[c] * kb[c]).clamp(0.0, hi.1));
        self.noise_a = (self.noise_a * ga).clamp(0.0, hi.0);
        self.noise_b = (self.noise_b * gb).clamp(0.0, hi.1);
        self
    }

    /// Propagates `(a_c, b_c)` across per-channel WB multipliers (`w_c * a_c`, `w_c^2 * b_c`).
    #[must_use]
    pub fn with_wb_gains(self, wb_rgb: [f32; RGB_CHANNELS]) -> Self {
        let w = wb_rgb.map(|v| if v.is_finite() && v > 0.0 { v } else { 1.0 });
        self.scale_clamped(w, w.map(|v| v * v), w[1], w[1] * w[1], MAX_WB_AB)
    }

    /// Propagates variance across linear exposure scaling `Y = gain * X`.
    #[must_use]
    pub fn with_linear_gain(self, gain: f32) -> Self {
        if gain.is_finite() && gain > 0.0 {
            self.scale_clamped([gain; 3], [gain * gain; 3], gain, gain * gain, MAX_GAIN_AB)
        } else {
            self
        }
    }

    /// Propagates variance across box/area downscaling from `src_dims` to `dst_dims`.
    #[must_use]
    pub fn with_area_downscale(self, src_dims: (u32, u32), dst_dims: (u32, u32)) -> Self {
        let (sa, da) = (
            f64::from(src_dims.0) * f64::from(src_dims.1),
            f64::from(dst_dims.0) * f64::from(dst_dims.1),
        );
        if sa > 0.0 && da > 0.0 && sa > da {
            let k = f64_to_f32((da / sa).clamp(0.0, 1.0));
            self.scale_clamped([k; 3], [k; 3], k, k, (f32::MAX, f32::MAX))
        } else {
            self
        }
    }

    /// Resolves from optional scalar `(a, b)` `NoiseProfile` and EXIF ISO.
    #[must_use]
    pub fn from_metadata_or_iso(np: Option<(f32, f32)>, iso: Option<u32>, fb: u32) -> Self {
        Self::from_rgb_metadata_or_iso(np, None, iso, fb)
    }

    /// Resolves from optional scalar + 3-channel `NoiseProfile` and EXIF ISO.
    #[must_use]
    pub fn from_rgb_metadata_or_iso(
        np: Option<(f32, f32)>,
        np_rgb: Option<([f32; 3], [f32; 3])>,
        exif_iso: Option<u32>,
        fb: u32,
    ) -> Self {
        let def_iso = if fb > 0 { fb } else { ISO_CFG.0 };
        let mut base = Self::from_iso(exif_iso.filter(|&v| v > 0).unwrap_or(def_iso));
        if let Some((a, b)) =
            np.filter(|&(a, b)| a.is_finite() && b.is_finite() && (a > 0.0 || b > 0.0))
        {
            let (ca, cb) = (a.clamp(0.0, MAX_RAW_AB.0), b.clamp(0.0, MAX_RAW_AB.1));
            base.noise_a = ca;
            base.noise_b = cb;
            base.noise_a_rgb = [ca; 3];
            base.noise_b_rgb = [cb; 3];
        }
        let ok3 = |v: [f32; 3]| v.iter().all(|x| x.is_finite() && *x >= 0.0);
        if let Some((ar, br)) =
            np_rgb.filter(|&(a, b)| ok3(a) && ok3(b) && a.iter().chain(&b).any(|&x| x > 0.0))
        {
            base.noise_a_rgb = ar.map(|v| v.clamp(0.0, MAX_RAW_AB.0));
            base.noise_b_rgb = br.map(|v| v.clamp(0.0, MAX_RAW_AB.1));
            if np.is_none() {
                base.noise_a = base.noise_a_rgb.iter().sum::<f32>() / WB_AND_CH_DIV.1;
                base.noise_b = base.noise_b_rgb.iter().sum::<f32>() / WB_AND_CH_DIV.1;
            }
        }
        base
    }
}
