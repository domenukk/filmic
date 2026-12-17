//! Beer-Lambert / Cineon color-negative scan inversion (`Negadoctor`) and `wide::f32x8` SIMD
//! clear film-border `Dmin` estimation.

use serde::{Deserialize, Serialize};
use wide::f32x8;

use super::{ACTIVE_STRENGTH_EPS, DENSITY_MIN_TRANSMITTANCE, INV_LN_10, LN_10, SIMD_LANES};
use crate::{
    color_science::working_space::{iec_61966_2_1_eotf, iec_61966_2_1_oetf},
    constants::{
        NEG_SCAN_MAX_D_MAX, NEG_SCAN_MAX_DENSITY_OFFSET, NEG_SCAN_MAX_PAPER_GAMMA,
        NEG_SCAN_MAX_PAPER_SHOULDER, NEG_SCAN_MAX_PRINT_EXPOSURE, NEG_SCAN_MIN_D_MAX,
        NEG_SCAN_MIN_PAPER_GAMMA, NEG_SCAN_MIN_PRINT_EXPOSURE, RGB_CHANNELS,
    },
};

const DMIN_BORDER_TRIM_FRAC: f32 = 0.15;
const DMIN_DEFAULT_BORDER_DIVISOR: usize = 12;
const DEFAULT_C41_DMIN: [f32; RGB_CHANNELS] = [0.85, 0.48, 0.28];
const DEFAULT_NEG_D_MAX: f32 = 1.10;
const DEFAULT_NEG_PAPER_GAMMA: f32 = 1.65;
const DEFAULT_NEG_PRINT_EXPOSURE: f32 = 1.0;
const DEFAULT_NEG_PAPER_TOE: f32 = 0.02;
const DEFAULT_NEG_PAPER_SHOULDER: f32 = 0.12;

/// Calibrated Beer-Lambert / Cineon color-negative scan inversion parameters (`Negadoctor`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NegativeScanConfig {
    /// Whether negative-scan inversion is enabled.
    pub enabled: bool,
    /// Unexposed orange film-base + fog linear transmittance `[R, G, B]` (`D_min`, e.g. `[0.85, 0.48, 0.28]`).
    pub dmin_rgb: [f32; 3],
    /// Base fog density floor subtracted from `-log10(T_norm)` (`>= 0.0`, default `0.0`).
    pub density_offset: f32,
    /// Negative optical density span mapping to full paper white (`> 0.05`, default `1.10`).
    pub d_max: f32,
    /// Photographic paper contrast grade (`gamma`, default `1.65`).
    pub paper_gamma: f32,
    /// Enlarger print exposure linear gain (`> 0.0`, default `1.0`).
    pub print_exposure: f32,
    /// Smooth photographic paper `D_max` black-point toe (`[0.0, 1.0]`, default `0.02`).
    pub paper_toe: f32,
    /// Smooth photographic paper highlight shoulder compression (`[0.0, 2.0]`, default `0.12`).
    pub paper_shoulder: f32,
}

impl NegativeScanConfig {
    /// Neutral disabled configuration (`enabled = false`).
    pub const DISABLED: Self = Self {
        enabled: false,
        dmin_rgb: [1.0, 1.0, 1.0],
        density_offset: 0.0,
        d_max: DEFAULT_NEG_D_MAX,
        paper_gamma: DEFAULT_NEG_PAPER_GAMMA,
        print_exposure: DEFAULT_NEG_PRINT_EXPOSURE,
        paper_toe: DEFAULT_NEG_PAPER_TOE,
        paper_shoulder: DEFAULT_NEG_PAPER_SHOULDER,
    };

    /// Canonical C-41 orange-masked negative-scan inversion (`D_min = [0.85, 0.48, 0.28]`).
    pub const DEFAULT_C41_ORANGE_MASK: Self = Self::orange_mask_c41(DEFAULT_C41_DMIN);

    /// Constructs an active C-41 orange-masked negative inversion config for `dmin_rgb`.
    #[must_use]
    pub const fn orange_mask_c41(dmin_rgb: [f32; RGB_CHANNELS]) -> Self {
        Self {
            enabled: true,
            dmin_rgb,
            density_offset: 0.0,
            d_max: DEFAULT_NEG_D_MAX,
            paper_gamma: DEFAULT_NEG_PAPER_GAMMA,
            print_exposure: DEFAULT_NEG_PRINT_EXPOSURE,
            paper_toe: DEFAULT_NEG_PAPER_TOE,
            paper_shoulder: DEFAULT_NEG_PAPER_SHOULDER,
        }
    }

    /// Sanitizes all 7 calibration parameters to finite, physically valid pipeline ranges.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let clamp_or = |val: f32, lo: f32, hi: f32, fallback: f32| {
            if val.is_finite() {
                val.clamp(lo, hi)
            } else {
                fallback
            }
        };
        let dmin_rgb = std::array::from_fn(|ch| {
            clamp_or(
                self.dmin_rgb[ch],
                DENSITY_MIN_TRANSMITTANCE,
                1.0,
                DEFAULT_C41_DMIN[ch],
            )
        });
        Self {
            enabled: self.enabled,
            dmin_rgb,
            density_offset: clamp_or(self.density_offset, 0.0, NEG_SCAN_MAX_DENSITY_OFFSET, 0.0),
            d_max: clamp_or(
                self.d_max,
                NEG_SCAN_MIN_D_MAX,
                NEG_SCAN_MAX_D_MAX,
                DEFAULT_NEG_D_MAX,
            ),
            paper_gamma: clamp_or(
                self.paper_gamma,
                NEG_SCAN_MIN_PAPER_GAMMA,
                NEG_SCAN_MAX_PAPER_GAMMA,
                DEFAULT_NEG_PAPER_GAMMA,
            ),
            print_exposure: clamp_or(
                self.print_exposure,
                NEG_SCAN_MIN_PRINT_EXPOSURE,
                NEG_SCAN_MAX_PRINT_EXPOSURE,
                DEFAULT_NEG_PRINT_EXPOSURE,
            ),
            paper_toe: clamp_or(self.paper_toe, 0.0, 1.0, DEFAULT_NEG_PAPER_TOE),
            paper_shoulder: clamp_or(
                self.paper_shoulder,
                0.0,
                NEG_SCAN_MAX_PAPER_SHOULDER,
                DEFAULT_NEG_PAPER_SHOULDER,
            ),
        }
    }
}

impl Default for NegativeScanConfig {
    fn default() -> Self {
        Self::DISABLED
    }
}

/// Evaluates Beer-Lambert / Cineon color-negative scan inversion (`Negadoctor`) on one linear RGB pixel.
#[inline]
#[must_use]
pub fn apply_negative_scan_inversion_scalar_rgb(
    rgb_lin: [f32; RGB_CHANNELS],
    cfg: &NegativeScanConfig,
) -> [f32; RGB_CHANNELS] {
    if !cfg.enabled {
        return rgb_lin;
    }
    let d_max = cfg.d_max.max(NEG_SCAN_MIN_D_MAX);
    let gamma = cfg
        .paper_gamma
        .clamp(NEG_SCAN_MIN_PAPER_GAMMA, NEG_SCAN_MAX_PAPER_GAMMA);
    let exposure = cfg.print_exposure.max(NEG_SCAN_MIN_PRINT_EXPOSURE);
    let toe = cfg.paper_toe.clamp(0.0, 1.0);
    let shoulder = cfg.paper_shoulder.clamp(0.0, NEG_SCAN_MAX_PAPER_SHOULDER);
    let r_black = exposure * (LN_10 * (-gamma * d_max)).exp();
    let black_sub = r_black * (1.0 - toe);
    let inv_toe_span = 1.0 / (1.0 - black_sub).max(NEG_SCAN_MIN_PRINT_EXPOSURE);

    std::array::from_fn(|ch| {
        let dmin = cfg.dmin_rgb[ch].max(DENSITY_MIN_TRANSMITTANCE);
        let t_norm = (rgb_lin[ch].max(0.0) / dmin).clamp(DENSITY_MIN_TRANSMITTANCE, 1.0);
        let d_neg = (-t_norm.ln() * INV_LN_10 - cfg.density_offset).max(0.0);
        let r_raw = exposure * (LN_10 * gamma * (d_neg - d_max)).exp();
        let r_toe = ((r_raw - black_sub).max(0.0)) * inv_toe_span;
        if shoulder <= ACTIVE_STRENGTH_EPS {
            r_toe.max(0.0)
        } else {
            (((1.0 + shoulder) * r_toe) / (1.0 + shoulder * r_toe)).max(0.0)
        }
    })
}

/// Evaluates [`apply_negative_scan_inversion_scalar_rgb`] across 8 linear RGB pixels (`wide::f32x8`).
#[inline]
#[must_use]
pub fn apply_negative_scan_inversion_block_simd(
    rgb_lin: [f32x8; RGB_CHANNELS],
    cfg: &NegativeScanConfig,
) -> [f32x8; RGB_CHANNELS] {
    if !cfg.enabled {
        return rgb_lin;
    }
    let d_max = cfg.d_max.max(NEG_SCAN_MIN_D_MAX);
    let gamma = cfg
        .paper_gamma
        .clamp(NEG_SCAN_MIN_PAPER_GAMMA, NEG_SCAN_MAX_PAPER_GAMMA);
    let exposure = cfg.print_exposure.max(NEG_SCAN_MIN_PRINT_EXPOSURE);
    let toe = cfg.paper_toe.clamp(0.0, 1.0);
    let shoulder = cfg.paper_shoulder.clamp(0.0, NEG_SCAN_MAX_PAPER_SHOULDER);
    let r_black = exposure * (LN_10 * (-gamma * d_max)).exp();
    let black_sub = r_black * (1.0 - toe);
    let inv_toe_span = 1.0 / (1.0 - black_sub).max(NEG_SCAN_MIN_PRINT_EXPOSURE);

    let floor_v = f32x8::splat(DENSITY_MIN_TRANSMITTANCE);
    let neg_inv_ln10 = f32x8::splat(-INV_LN_10);
    let d_off_v = f32x8::splat(cfg.density_offset);
    let d_max_v = f32x8::splat(d_max);
    let ln10_gamma_v = f32x8::splat(LN_10 * gamma);
    let exp_v = f32x8::splat(exposure);
    let black_sub_v = f32x8::splat(black_sub);
    let inv_span_v = f32x8::splat(inv_toe_span);
    let sh_v = f32x8::splat(shoulder);
    let one_plus_sh_v = f32x8::splat(1.0 + shoulder);

    std::array::from_fn(|ch| {
        let dmin_v = f32x8::splat(cfg.dmin_rgb[ch].max(DENSITY_MIN_TRANSMITTANCE));
        let t_norm = (rgb_lin[ch].max(f32x8::ZERO) / dmin_v)
            .max(floor_v)
            .min(f32x8::ONE);
        let d_neg = (t_norm.ln() * neg_inv_ln10 - d_off_v).max(f32x8::ZERO);
        let r_raw = exp_v * (ln10_gamma_v * (d_neg - d_max_v)).exp();
        let r_toe = (r_raw - black_sub_v).max(f32x8::ZERO) * inv_span_v;
        if shoulder <= ACTIVE_STRENGTH_EPS {
            r_toe.max(f32x8::ZERO)
        } else {
            ((one_plus_sh_v * r_toe) / (f32x8::ONE + sh_v * r_toe)).max(f32x8::ZERO)
        }
    })
}

/// Applies Beer-Lambert / Cineon negative-scan inversion in place across a linear RGB `plane`
/// via `wide::f32x8`.
pub fn apply_negative_scan_inversion_plane_simd(
    plane: &mut [[f32; RGB_CHANNELS]],
    cfg: &NegativeScanConfig,
) {
    if !cfg.enabled {
        return;
    }
    for chunk in plane.chunks_mut(SIMD_LANES) {
        if chunk.len() == SIMD_LANES {
            let r = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| chunk[i][0]));
            let g = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| chunk[i][1]));
            let b = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| chunk[i][2]));
            let [or, og, ob] = apply_negative_scan_inversion_block_simd([r, g, b], cfg);
            let (ra, ga, ba) = (or.to_array(), og.to_array(), ob.to_array());
            for i in 0..SIMD_LANES {
                chunk[i] = [ra[i], ga[i], ba[i]];
            }
        } else {
            for px in chunk.iter_mut() {
                *px = apply_negative_scan_inversion_scalar_rgb(*px, cfg);
            }
        }
    }
}

/// Applies negative-scan inversion across `plane` in either linear RAW (`is_raw = true`) or
/// sRGB-OETF display encoding (`is_raw = false`), matching `apply_negative_scan_stage` 1:1.
pub fn apply_negative_scan_stage_plane_simd(
    plane: &mut [[f32; RGB_CHANNELS]],
    cfg: &NegativeScanConfig,
    is_raw: bool,
) {
    if !cfg.enabled {
        return;
    }
    if is_raw {
        apply_negative_scan_inversion_plane_simd(plane, cfg);
        return;
    }
    for px in plane.iter_mut() {
        let lin = [
            iec_61966_2_1_eotf(px[0]),
            iec_61966_2_1_eotf(px[1]),
            iec_61966_2_1_eotf(px[2]),
        ];
        let inv = apply_negative_scan_inversion_scalar_rgb(lin, cfg);
        *px = [
            iec_61966_2_1_oetf(inv[0].clamp(0.0, 1.0)),
            iec_61966_2_1_oetf(inv[1].clamp(0.0, 1.0)),
            iec_61966_2_1_oetf(inv[2].clamp(0.0, 1.0)),
        ];
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "trimmed border median indices are bounded by sample vector length"
)]
fn robust_trimmed_median(samples: &mut [f32], fallback: f32) -> f32 {
    if samples.is_empty() {
        return fallback;
    }
    samples.sort_by(f32::total_cmp);
    let n = samples.len();
    let trim = ((n as f32) * DMIN_BORDER_TRIM_FRAC).floor() as usize;
    let lo = trim.min(n.saturating_sub(1));
    let hi = n.saturating_sub(trim).max(lo + 1);
    let mid_slice = &samples[lo..hi];
    let m = mid_slice.len();
    if m == 0 {
        fallback
    } else if m % 2 == 1 {
        mid_slice[m / 2]
    } else {
        f32::midpoint(mid_slice[m / 2 - 1], mid_slice[m / 2])
    }
}

/// Robust `wide::f32x8` SIMD trimmed-median `Dmin` film-base estimator over an explicit clear
/// film-border / leader ROI `(roi_x, roi_y, roi_w, roi_h)`.
#[must_use]
pub fn sample_negative_film_border_dmin_simd(
    plane: &[[f32; RGB_CHANNELS]],
    (width, height): (usize, usize),
    (roi_x, roi_y, roi_w, roi_h): (usize, usize, usize, usize),
) -> [f32; RGB_CHANNELS] {
    if width == 0
        || height == 0
        || roi_w == 0
        || roi_h == 0
        || roi_x >= width
        || roi_y >= height
        || plane.len() < width.saturating_mul(height)
    {
        return DEFAULT_C41_DMIN;
    }
    let x0 = roi_x;
    let y0 = roi_y;
    let x1 = roi_x.saturating_add(roi_w).min(width);
    let y1 = roi_y.saturating_add(roi_h).min(height);
    let est_cap = x1.saturating_sub(x0).saturating_mul(y1.saturating_sub(y0));
    if est_cap == 0 {
        return DEFAULT_C41_DMIN;
    }
    let mut chans: [Vec<f32>; RGB_CHANNELS] = std::array::from_fn(|_| Vec::with_capacity(est_cap));
    let floor_v = f32x8::splat(DENSITY_MIN_TRANSMITTANCE);
    for y in y0..y1 {
        let row = &plane[y * width + x0..y * width + x1];
        let (chunks, rem) = row.as_chunks::<SIMD_LANES>();
        for chunk in chunks {
            for (c, dst) in chans.iter_mut().enumerate() {
                let raw = std::array::from_fn::<f32, SIMD_LANES, _>(|i| chunk[i][c]);
                let clean = f32x8::from(raw).max(floor_v).min(f32x8::ONE).to_array();
                for (&orig, &clamped) in raw.iter().zip(clean.iter()) {
                    if orig.is_finite() && orig > 0.0 {
                        dst.push(clamped);
                    }
                }
            }
        }
        for px in rem {
            for (c, dst) in chans.iter_mut().enumerate() {
                if px[c].is_finite() && px[c] > 0.0 {
                    dst.push(px[c].clamp(DENSITY_MIN_TRANSMITTANCE, 1.0));
                }
            }
        }
    }
    std::array::from_fn(|c| robust_trimmed_median(&mut chans[c], DEFAULT_C41_DMIN[c]))
}

/// Convenience border `Dmin` sampler inspecting the top clear film-border strip (`height / 12`).
#[must_use]
pub fn sample_negative_film_border_dmin_default_border_simd(
    plane: &[[f32; RGB_CHANNELS]],
    (width, height): (usize, usize),
) -> [f32; RGB_CHANNELS] {
    let strip_h = (height / DMIN_DEFAULT_BORDER_DIVISOR).max(1);
    sample_negative_film_border_dmin_simd(plane, (width, height), (0, 0, width, strip_h))
}
