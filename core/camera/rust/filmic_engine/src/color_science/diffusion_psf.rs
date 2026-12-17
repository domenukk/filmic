//! Clean-room physical optical mist radial Point-Spread Function (PSF) and analytical
//! Glasser / Maxwell-Boltzmann log-sigma Gaussian pyramid projection (`p(u) ~ u^3 exp(-u^2 / 2)`).
//!
//! Models four brand-free glass diffusion topologies in physical film-gate micrometres (`µm`),
//! ensuring gauge- and resolution-invariant scatter across `Super8` (`5.79 mm`) through `4×5`
//! (`127.0 mm`), exact `1:1` flat-field exposure & white-balance neutrality (`sum_k W_{k,c} == 1`),
//! zero-net-tint warmth-redistributed specular halos (cool-blue inner scatter, warm-amber rim),
//! and piecewise-linear `log2(strength)` commercial mist stop scaling (`1/8, 1/4, 1/2, 1, 2`).

use serde::{Deserialize, Serialize};

use crate::constants::{
    DEFAULT_OPTICAL_MIST_SCALE, GRAIN_DEFAULT_GAUGE_MM, MAX_OPTICAL_MIST_SCALE,
    MAX_OPTICAL_MIST_STRENGTH, MAX_OPTICAL_MIST_WARMTH, MIN_OPTICAL_MIST_SCALE,
    MIN_OPTICAL_MIST_WARMTH, OPTICAL_MIST_ACTIVE_EPS, OPTICAL_MIST_LOG2_STOP_OFFSET,
    OPTICAL_MIST_MIN_STOP, OPTICAL_MIST_STOP_STEP, PYRAMID_MAX_OCTAVES, RGB_CHANNELS,
};

/// Maximum number of dyadic Gaussian pyramid octaves supported by [`project_mist_octave_weights`]
/// (`7`, matching `L0..=L6` in `multiscale_pyramid.tmpl.wgsl`).
pub const MAX_MIST_PYRAMID_OCTAVES: usize = PYRAMID_MAX_OCTAVES;

/// Exact cumulative pixel standard deviations `sigma_k = sqrt((4^(k+1) - 1) / 3)` for the
/// 7-octave Burt-Adelson 5-tap `B3`-spline Gaussian pyramid (`L0..=L6`).
pub const BURT_ADELSON_OCTAVE_SIGMAS_PX: [f64; MAX_MIST_PYRAMID_OCTAVES] = [
    1.0,
    2.236_067_977_499_79,
    4.582_575_694_955_84,
    9.219_544_457_292_887,
    18.466_185_312_619_39,
    36.945_906_403_822_33,
    73.898_579_147_369_27,
];

const CORE_LOBES: usize = 2;
const HALO_LOBES: usize = 3;
const BLOOM_LOBES: usize = 4;
const TOTAL_PSF_LOBES: usize = 9;

// First-principles geometric progressions of exponential radial decay lengths (in gate µm):
// half-octave diffraction core, near-octave dispersive halo, and decade-spanning atmospheric veil.
const CORE_LOG_SPREAD: f64 = 1.38;
const HALO_LOG_SPREAD: f64 = 1.85;
const BLOOM_LOG_SPREAD: f64 = 2.30;

const MICROMETRES_PER_MM: f64 = 1_000.0;
const MIN_GAUGE_MM: f64 = 4.0;
const MAX_SCATTER_CLAMP: f32 = 0.78;
const WEIGHT_SUM_EPS: f64 = 1.0e-15;
const MIN_SIGMA_PX: f64 = 0.25;
const MAX_MB_ARG: f64 = 24.0;

/// Exact zero-sum dyadic radial chromatic dispersion axis `(R, G, B)` (`0.875 + 0.0625 - 0.9375 == 0.0`)
/// keeping all lobe weights strictly positive for `|warmth| <= 1.0` (cool inner scatter, warm rim).
const HALO_WARMTH_AXIS: [f64; RGB_CHANNELS] = [0.875, 0.0625, -0.9375];
const HALO_RADIAL_GRAD: [f64; HALO_LOBES] = [-1.0, 0.0, 1.0];

/// Brand-free physical optical glass diffusion profiles parameterized in gate micrometres (`µm`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum OpticalMistProfile {
    /// Balanced fine-core and luminous mid-halo glass mist (`15 µm` core, `162 µm` halo, `610 µm` bloom).
    #[default]
    ClassicMist = 0,
    /// Subtle micro-contrast skin/pore softener with minimal wide veil (`11.5 µm` core, neutral halo).
    SoftMicro = 1,
    /// Controlled dark-contrast mist with cool-inner / warm-outer specular halo (`17.5 µm` core).
    WarmHalo = 2,
    /// Dreamy wide atmospheric highlight veil with warm amber scatter (`22.5 µm` core, `880 µm` bloom).
    AtmosphericBloom = 3,
}

/// Complete physical optical mist configuration (profile, stop strength, radius scale, warmth, gate).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpticalMistParams {
    pub profile: OpticalMistProfile,
    /// Commercial mist stop grade in `[0.0, 2.0]` (`1/8, 1/4, 1/2, 1, 2`; `<= 0.0` is `0-ULP` off).
    pub strength: f32,
    /// Physical PSF micrometre radius multiplier in `[0.25, 4.0]` (`1.0` = nominal profile radius).
    pub scale: f32,
    /// Zero-net-tint halo warmth offset in `[-1.0, 1.0]` (`0.0` = nominal profile warmth).
    pub warmth: f32,
    /// Physical film gate long-edge dimension in millimetres (`36.0 mm` full-frame 35mm default).
    pub film_gauge_mm: f32,
}

impl Default for OpticalMistParams {
    fn default() -> Self {
        Self {
            profile: OpticalMistProfile::ClassicMist,
            strength: 0.0,
            scale: DEFAULT_OPTICAL_MIST_SCALE,
            warmth: 0.0,
            film_gauge_mm: GRAIN_DEFAULT_GAUGE_MM,
        }
    }
}

impl OpticalMistParams {
    /// Returns `true` when optical mist scatter is finite and above [`OPTICAL_MIST_ACTIVE_EPS`].
    #[inline]
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.strength.is_finite() && self.strength > OPTICAL_MIST_ACTIVE_EPS
    }
}

#[derive(Copy, Clone)]
struct MistProfileSpec {
    core_um: f64,
    halo_um: f64,
    bloom_um: f64,
    core_weight: f64,
    halo_weight: f64,
    bloom_weight: f64,
    bloom_alpha: f64,
    halo_warmth: f64,
    scatter_gain: f64,
}

#[derive(Copy, Clone)]
struct ExponentialLobe {
    lambda_um: f64,
    weight_rgb: [f64; RGB_CHANNELS],
}

/// Projected per-octave RGB scatter weights and flux-conserving scatter fraction `scatter_p`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectedMistPyramid {
    /// Active octave count (`1..=MAX_MIST_PYRAMID_OCTAVES`).
    pub octave_count: usize,
    /// Flux-conserving total scatter fraction `p_s` in `[0.0, 0.78]`; unscattered ray gets `1 - p_s`.
    pub scatter_fraction: f32,
    /// Physical image-plane pixel pitch (`µm / px`) derived from gate size and long edge.
    pub pixel_pitch_um: f32,
    /// Per-octave `[R, G, B]` weights summing to `1.0` in each channel across `0..octave_count`.
    pub octave_weights_rgb: [[f32; RGB_CHANNELS]; MAX_MIST_PYRAMID_OCTAVES],
}

/// Maps a commercial cinema mist stop grade (`0.0`, `1/8 = 0.125`, `1/4 = 0.25`, `1/2 = 0.5`,
/// `1 = 1.0`, `2 = 2.0`) onto a perceptual `[0.0, 1.0]` density via a piecewise-linear
/// `log2(strength)` ladder (`0.20` per doubling from `1/8` through `2`, linear taper below `1/8`).
#[inline]
#[must_use]
pub fn mist_commercial_stop_curve(strength: f32) -> f32 {
    if !strength.is_finite() || strength <= 0.0 {
        return 0.0;
    }
    let s = strength.clamp(0.0, MAX_OPTICAL_MIST_STRENGTH);
    if s < OPTICAL_MIST_MIN_STOP {
        (s / OPTICAL_MIST_MIN_STOP) * OPTICAL_MIST_STOP_STEP
    } else {
        (OPTICAL_MIST_STOP_STEP * (s.log2() + OPTICAL_MIST_LOG2_STOP_OFFSET)).clamp(0.0, 1.0)
    }
}

impl OpticalMistProfile {
    /// Canonical list of all four brand-free optical mist profiles.
    pub const ALL: [Self; 4] = [
        Self::ClassicMist,
        Self::SoftMicro,
        Self::WarmHalo,
        Self::AtmosphericBloom,
    ];

    /// Stable kebab-case identifier for CLI and serialization.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::ClassicMist => "classic-mist",
            Self::SoftMicro => "soft-micro",
            Self::WarmHalo => "warm-halo",
            Self::AtmosphericBloom => "atmospheric-bloom",
        }
    }

    const fn spec(self) -> MistProfileSpec {
        match self {
            Self::ClassicMist => MistProfileSpec {
                core_um: 15.0,
                halo_um: 162.0,
                bloom_um: 610.0,
                core_weight: 0.26,
                halo_weight: 0.48,
                bloom_weight: 0.26,
                bloom_alpha: 2.95,
                halo_warmth: 0.38,
                scatter_gain: 0.60,
            },
            Self::SoftMicro => MistProfileSpec {
                core_um: 11.5,
                halo_um: 64.0,
                bloom_um: 290.0,
                core_weight: 0.64,
                halo_weight: 0.28,
                bloom_weight: 0.08,
                bloom_alpha: 3.45,
                halo_warmth: 0.0,
                scatter_gain: 0.44,
            },
            Self::WarmHalo => MistProfileSpec {
                core_um: 17.5,
                halo_um: 112.0,
                bloom_um: 430.0,
                core_weight: 0.36,
                halo_weight: 0.50,
                bloom_weight: 0.14,
                bloom_alpha: 3.20,
                halo_warmth: 0.68,
                scatter_gain: 0.54,
            },
            Self::AtmosphericBloom => MistProfileSpec {
                core_um: 22.5,
                halo_um: 215.0,
                bloom_um: 880.0,
                core_weight: 0.20,
                halo_weight: 0.36,
                bloom_weight: 0.44,
                bloom_alpha: 2.65,
                halo_warmth: 0.74,
                scatter_gain: 0.70,
            },
        }
    }

    fn build_nine_exponential_lobes(
        self,
        radius_scale: f64,
        warmth_offset: f64,
    ) -> [ExponentialLobe; TOTAL_PSF_LOBES] {
        let s = self.spec();
        let eff_warmth = (s.halo_warmth + warmth_offset).clamp(-1.0, 1.0);
        let mut lobes = [ExponentialLobe {
            lambda_um: 1.0,
            weight_rgb: [0.0; RGB_CHANNELS],
        }; TOTAL_PSF_LOBES];

        // 1. Core micro-contrast lobes (2 log-spaced exponentials, achromatic).
        let core_scales = [1.0 / CORE_LOG_SPREAD, CORE_LOG_SPREAD];
        let core_each = s.core_weight / f64::from(u8::try_from(CORE_LOBES).unwrap_or(2));
        for (i, &mult) in core_scales.iter().enumerate() {
            lobes[i] = ExponentialLobe {
                lambda_um: s.core_um * radius_scale * mult,
                weight_rgb: [core_each; RGB_CHANNELS],
            };
        }

        // 2. Warmth-redistributed halo lobes (3 log-spaced exponentials, exact per-channel sum == halo_weight).
        let halo_scales = [1.0 / HALO_LOG_SPREAD, 1.0, HALO_LOG_SPREAD];
        let mut raw_halo = [[0.0_f64; RGB_CHANNELS]; HALO_LOBES];
        let mut ch_sums = [0.0_f64; RGB_CHANNELS];
        for i in 0..HALO_LOBES {
            for c in 0..RGB_CHANNELS {
                let w =
                    ((1.0 + eff_warmth * HALO_WARMTH_AXIS[c] * HALO_RADIAL_GRAD[i]) / 3.0).max(0.0);
                raw_halo[i][c] = w;
                ch_sums[c] += w;
            }
        }
        for i in 0..HALO_LOBES {
            lobes[CORE_LOBES + i] = ExponentialLobe {
                lambda_um: s.halo_um * radius_scale * halo_scales[i],
                weight_rgb: std::array::from_fn(|c| {
                    s.halo_weight * raw_halo[i][c] / ch_sums[c].max(WEIGHT_SUM_EPS)
                }),
            };
        }

        // 3. Power-law wide atmospheric bloom lobes (4 log-spaced exponentials, weights ~ lambda^(2-alpha)).
        let mut raw_bloom = [0.0_f64; BLOOM_LOBES];
        let mut bloom_lams = [0.0_f64; BLOOM_LOBES];
        let mut bloom_sum = 0.0_f64;
        for i in 0..BLOOM_LOBES {
            let frac = -1.0
                + 2.0 * (u32::try_from(i).map_or(0.0, f64::from))
                    / f64::from(u8::try_from(BLOOM_LOBES - 1).unwrap_or(6));
            let lam = s.bloom_um * radius_scale * BLOOM_LOG_SPREAD.powf(frac);
            let w = lam.powf(2.0 - s.bloom_alpha);
            bloom_lams[i] = lam;
            raw_bloom[i] = w;
            bloom_sum += w;
        }
        for i in 0..BLOOM_LOBES {
            let w = s.bloom_weight * raw_bloom[i] / bloom_sum.max(WEIGHT_SUM_EPS);
            lobes[CORE_LOBES + HALO_LOBES + i] = ExponentialLobe {
                lambda_um: bloom_lams[i],
                weight_rgb: [w; RGB_CHANNELS],
            };
        }
        lobes
    }
}

/// Evaluates the unnormalized Maxwell-Boltzmann log-sigma Laplace projection kernel
/// `p_MB(u) = u^3 * exp(-0.5 * u^2)` linking a 2D exponential PSF `exp(-r / λ)` to 2D Gaussians
/// `G_{u λ}(r)` over `d(ln σ)`.
#[inline]
#[must_use]
pub fn maxwell_boltzmann_log_sigma_weight(sigma_um: f64, lambda_um: f64) -> f64 {
    if sigma_um <= 0.0 || lambda_um <= 0.0 || !sigma_um.is_finite() || !lambda_um.is_finite() {
        return 0.0;
    }
    let u = (sigma_um / lambda_um).min(MAX_MB_ARG);
    let u2 = u * u;
    u * u2 * (-0.5 * u2).exp()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "normalized unit weights and pitch fit in f32"
)]
fn project_lobes_onto_sigmas(
    params: OpticalMistParams,
    long_edge_px: u32,
    octave_sigmas_px: &[f64],
) -> ProjectedMistPyramid {
    let count = octave_sigmas_px.len().clamp(1, MAX_MIST_PYRAMID_OCTAVES);
    let gauge = if params.film_gauge_mm.is_finite() && params.film_gauge_mm > 0.0 {
        f64::from(params.film_gauge_mm).max(MIN_GAUGE_MM)
    } else {
        f64::from(GRAIN_DEFAULT_GAUGE_MM)
    };
    let pitch_um = (MICROMETRES_PER_MM * gauge) / f64::from(long_edge_px.max(1));
    let curve_density = mist_commercial_stop_curve(params.strength);
    let spec = params.profile.spec();
    let scatter_fraction =
        ((f64::from(curve_density) * spec.scatter_gain) as f32).clamp(0.0, MAX_SCATTER_CLAMP);
    let eff_scale = if params.scale.is_finite() && params.scale > 0.0 {
        f64::from(
            params
                .scale
                .clamp(MIN_OPTICAL_MIST_SCALE, MAX_OPTICAL_MIST_SCALE),
        )
    } else {
        f64::from(DEFAULT_OPTICAL_MIST_SCALE)
    };
    let eff_warmth = if params.warmth.is_finite() {
        f64::from(
            params
                .warmth
                .clamp(MIN_OPTICAL_MIST_WARMTH, MAX_OPTICAL_MIST_WARMTH),
        )
    } else {
        0.0
    };
    let lobes = params
        .profile
        .build_nine_exponential_lobes(eff_scale, eff_warmth);
    let sigma0_um = octave_sigmas_px[0].max(MIN_SIGMA_PX) * pitch_um;

    let mut raw = [[0.0_f64; RGB_CHANNELS]; MAX_MIST_PYRAMID_OCTAVES];
    for lobe in &lobes {
        let mut mb = [0.0_f64; MAX_MIST_PYRAMID_OCTAVES];
        let mut mb_sum = 0.0_f64;
        for (k, slot) in mb.iter_mut().enumerate().take(count) {
            let octave_um = octave_sigmas_px[k].max(MIN_SIGMA_PX) * pitch_um;
            let w = maxwell_boltzmann_log_sigma_weight(octave_um, lobe.lambda_um);
            *slot = w;
            mb_sum += w;
        }
        if mb_sum > WEIGHT_SUM_EPS {
            for (k, &mk) in mb.iter().enumerate().take(count) {
                let frac = mk / mb_sum;
                for c in 0..RGB_CHANNELS {
                    raw[k][c] += lobe.weight_rgb[c] * frac;
                }
            }
        } else {
            let target_k = if lobe.lambda_um <= sigma0_um {
                0
            } else {
                count - 1
            };
            for c in 0..RGB_CHANNELS {
                raw[target_k][c] += lobe.weight_rgb[c];
            }
        }
    }

    let mut ch_totals = [0.0_f64; RGB_CHANNELS];
    for row in raw.iter().take(count) {
        for c in 0..RGB_CHANNELS {
            ch_totals[c] += row[c];
        }
    }
    let mut out = [[0.0_f32; RGB_CHANNELS]; MAX_MIST_PYRAMID_OCTAVES];
    let mut f32_sums = [0.0_f32; RGB_CHANNELS];
    for k in 0..count {
        for c in 0..RGB_CHANNELS {
            let v = (raw[k][c] / ch_totals[c].max(WEIGHT_SUM_EPS)) as f32;
            out[k][c] = v;
            f32_sums[c] += v;
        }
    }
    // Enforce exact 0-ULP unit sum per channel on the dominant octave so uniform patches are 1:1.
    for c in 0..RGB_CHANNELS {
        let best_k = (0..count)
            .max_by(|&a, &b| out[a][c].total_cmp(&out[b][c]))
            .unwrap_or(0);
        out[best_k][c] += 1.0_f32 - f32_sums[c];
    }

    ProjectedMistPyramid {
        octave_count: count,
        scatter_fraction,
        pixel_pitch_um: pitch_um as f32,
        octave_weights_rgb: out,
    }
}

/// Projects `params` onto the exact cumulative pixel sigmas of the 7-octave Burt-Adelson
/// `B3`-spline pyramid (`L0..=L(octave_count - 1)`), normalizing each RGB channel to exact `1.0`.
#[must_use]
pub fn project_mist_for_burt_adelson_pyramid(
    params: OpticalMistParams,
    long_edge_px: u32,
    octave_count: usize,
) -> ProjectedMistPyramid {
    let count = octave_count.clamp(1, MAX_MIST_PYRAMID_OCTAVES);
    project_lobes_onto_sigmas(
        params,
        long_edge_px,
        &BURT_ADELSON_OCTAVE_SIGMAS_PX[..count],
    )
}

/// Projects `profile` at `diffusion_amount` (`0.0..=2.0`), frame `long_edge_px`, and physical film
/// gate width `film_gauge_mm` onto `octave_count` (`1..=7`) dyadic Gaussian scales
/// `σ_k = base_sigma_px * 2^k`, normalizing each RGB channel to exact unit sum (`1.0`).
#[must_use]
pub fn project_mist_octave_weights(
    profile: OpticalMistProfile,
    diffusion_amount: f32,
    long_edge_px: u32,
    film_gauge_mm: f32,
    base_sigma_px: f32,
    octave_count: usize,
) -> ProjectedMistPyramid {
    let count = octave_count.clamp(1, MAX_MIST_PYRAMID_OCTAVES);
    let base = f64::from(base_sigma_px).max(MIN_SIGMA_PX);
    let octave_sigmas: [f64; MAX_MIST_PYRAMID_OCTAVES] = std::array::from_fn(|k| {
        let dyadic = f64::from(1_u32 << u32::try_from(k).unwrap_or(0));
        base * dyadic
    });
    project_lobes_onto_sigmas(
        OpticalMistParams {
            profile,
            strength: diffusion_amount,
            scale: DEFAULT_OPTICAL_MIST_SCALE,
            warmth: 0.0,
            film_gauge_mm,
        },
        long_edge_px,
        &octave_sigmas[..count],
    )
}

/// Evaluates a flux-conserving multi-octave optical mist blend on a linear RGB pixel given its
/// blurred dyadic octave taps `octave_blurs[0..proj.octave_count]`.
#[inline]
#[must_use]
pub fn evaluate_projected_mist_pixel(
    linear_rgb: [f32; RGB_CHANNELS],
    octave_blurs: &[[f32; RGB_CHANNELS]],
    proj: &ProjectedMistPyramid,
) -> [f32; RGB_CHANNELS] {
    let p_s = proj.scatter_fraction;
    if p_s <= 0.0 || octave_blurs.is_empty() {
        return linear_rgb;
    }
    let n = proj.octave_count.min(octave_blurs.len());
    let mut scattered = [0.0_f32; RGB_CHANNELS];
    for (k, blur) in octave_blurs.iter().enumerate().take(n) {
        let w = proj.octave_weights_rgb[k];
        scattered[0] += w[0] * blur[0].max(0.0);
        scattered[1] += w[1] * blur[1].max(0.0);
        scattered[2] += w[2] * blur[2].max(0.0);
    }
    let keep = 1.0 - p_s;
    [
        (keep * linear_rgb[0].max(0.0) + p_s * scattered[0]).max(0.0),
        (keep * linear_rgb[1].max(0.0) + p_s * scattered[1]).max(0.0),
        (keep * linear_rgb[2].max(0.0) + p_s * scattered[2]).max(0.0),
    ]
}

/// Applies the physical 9-exponential [`OpticalMistParams`] PSF projected onto the linear
/// pre-tonemap 7-octave downsampled Burt-Adelson pyramid (`wide::f32x8` SIMD + `rayon`, matching
/// `multiscale_pyramid.tmpl.wgsl` `SUB_MODE_OPTICAL_MIST` 1:1 with exact `0-ULP` no-op when
/// `strength <= 0.0`, `< 1e-5` flat-field neutrality, and unbounded HDR specular bloom).
pub fn apply_optical_mist_psf_plane_with_params(
    plane: &mut [[f32; RGB_CHANNELS]],
    (width, height): (usize, usize),
    params: OpticalMistParams,
) {
    let count = width.saturating_mul(height);
    if count == 0 || plane.len() < count || !params.is_active() {
        return;
    }
    let w_u32 = u32::try_from(width).unwrap_or(u32::MAX);
    let h_u32 = u32::try_from(height).unwrap_or(u32::MAX);
    crate::color_science::multiscale_pyramid::apply_optical_mist_pyramid_in_place_cpu(
        &mut plane[..count],
        w_u32,
        h_u32,
        crate::color_science::MultiscalePyramidDomain::Linear,
        params,
        None,
    );
}

/// Applies the physical 9-exponential [`OpticalMistProfile`] PSF over a linear RGB plane using the
/// 7-octave downsampled Burt-Adelson `wide::f32x8` SIMD pyramid (`0-ULP` no-op when `amount <= 0`).
pub fn apply_optical_mist_psf_plane(
    plane: &mut [[f32; RGB_CHANNELS]],
    (width, height): (usize, usize),
    profile: OpticalMistProfile,
    amount: f32,
    film_gauge_mm: f32,
) {
    apply_optical_mist_psf_plane_with_params(
        plane,
        (width, height),
        OpticalMistParams {
            profile,
            strength: amount,
            scale: DEFAULT_OPTICAL_MIST_SCALE,
            warmth: 0.0,
            film_gauge_mm,
        },
    );
}
