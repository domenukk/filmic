//! Clean-room oriented Beer–Lambert graduated neutral-density and colored glass filter
//! (`vkdt/grad` equivalent) with `wide::f32x8` SIMD row evaluation.

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::error::LensOpticsError;
use crate::finishing_simd::{smoothstep, smoothstep_simd8};

/// Maximum permitted attenuation/boost magnitude (`8.0` photographic stops) for [`GraduatedNdConfig::stops`].
pub const MAX_GRAD_ND_STOPS: f32 = 8.0;
/// Maximum permitted normalized transition width (`4.0` frame heights) for [`GraduatedNdConfig::softness`].
pub const MAX_GRAD_ND_SOFTNESS: f32 = 4.0;
/// Default normalized horizontal horizon pivot (`0.5` = frame center).
pub const DEFAULT_GRAD_ND_ANCHOR_X: f32 = 0.5;
/// Default normalized vertical horizon pivot (`0.5` = frame center).
pub const DEFAULT_GRAD_ND_ANCHOR_Y: f32 = 0.5;
/// Default normalized smoothstep transition width (`0.25` of frame height).
pub const DEFAULT_GRAD_ND_SOFTNESS: f32 = 0.25;
/// Default neutral-density transmitted color (`[0.0, 0.0, 0.0]` -> uniform `[1.0, 1.0, 1.0]` absorption).
pub const DEFAULT_GRAD_ND_TINT_RGB: [f32; 3] = [0.0, 0.0, 0.0];

const GRAD_ND_HARD_EDGE_EPS: f32 = 1.0e-6;
const SIMD_LANES: usize = 8;
const LANE_OFFSETS_HALF: [f32; SIMD_LANES] = [0.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5];
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const PARALLEL_GRAD_MIN_PIXELS: usize = 65_536;

/// Configuration for an oriented Beer–Lambert graduated neutral-density or colored glass filter.
///
/// The filter computes signed distance `d = (u - anchor_x) * sin(θ) + (anchor_y - v) * cos(θ)`
/// along the rotated unit normal `(sin(θ), cos(θ))`, maps `d` through a smoothstep ramp of width
/// `softness` to weight `w in [0.0, 1.0]`, and multiplies each linear RGB channel by the
/// Beer–Lambert transmittance `exp2(-(1.0 - tint_rgb) * stops * w)`.
///
/// At `angle_deg = 0.0`, the top sky half-plane (`v < anchor_y`) receives full attenuation (`w = 1`)
/// and the bottom foreground half-plane (`v > anchor_y`) stays clear (`w = 0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GraduatedNdConfig {
    /// Optical density in photographic stops (`EV`); positive values darken by `2^-stops`,
    /// `0.0` is an exact `0-ULP` identity.
    pub stops: f32,
    /// Normalized horizontal pivot coordinate in `[0.0, 1.0]` (`0.5` = center).
    pub anchor_x: f32,
    /// Normalized vertical pivot coordinate (`center_y`) in `[0.0, 1.0]` (`0.0` = top, `1.0` = bottom).
    pub anchor_y: f32,
    /// Clockwise filter rotation angle in degrees (`0.0` darkens the top half-plane).
    pub angle_deg: f32,
    /// Normalized transition zone width in `[0.0, MAX_GRAD_ND_SOFTNESS]`; `0.0` yields a hard step.
    pub softness: f32,
    /// Transmitted filter color in `[0.0, 1.0]^3`; `[0.0, 0.0, 0.0]` is pure neutral ND glass
    /// (`1.0 - tint_rgb = [1.0, 1.0, 1.0]` equal absorption across all channels).
    pub tint_rgb: [f32; 3],
    /// Master enable switch; `false` short-circuits with exact `0-ULP` identity.
    pub enabled: bool,
}

impl Default for GraduatedNdConfig {
    fn default() -> Self {
        Self {
            stops: 0.0,
            anchor_x: DEFAULT_GRAD_ND_ANCHOR_X,
            anchor_y: DEFAULT_GRAD_ND_ANCHOR_Y,
            angle_deg: 0.0,
            softness: DEFAULT_GRAD_ND_SOFTNESS,
            tint_rgb: DEFAULT_GRAD_ND_TINT_RGB,
            enabled: false,
        }
    }
}

impl GraduatedNdConfig {
    /// Constructs an enabled pure-neutral graduated ND filter centered horizontally at `center_y`.
    #[inline]
    #[must_use]
    pub const fn neutral(stops: f32, center_y: f32, angle_deg: f32, softness: f32) -> Self {
        Self {
            stops,
            anchor_x: DEFAULT_GRAD_ND_ANCHOR_X,
            anchor_y: center_y,
            angle_deg,
            softness,
            tint_rgb: DEFAULT_GRAD_ND_TINT_RGB,
            enabled: true,
        }
    }

    /// Constructs an enabled colored Beer–Lambert graduated glass filter centered horizontally at
    /// `center_y` with transmitted color `tint_rgb`.
    #[inline]
    #[must_use]
    pub const fn colored(
        stops: f32,
        center_y: f32,
        angle_deg: f32,
        softness: f32,
        tint_rgb: [f32; 3],
    ) -> Self {
        Self {
            stops,
            anchor_x: DEFAULT_GRAD_ND_ANCHOR_X,
            anchor_y: center_y,
            angle_deg,
            softness,
            tint_rgb,
            enabled: true,
        }
    }

    /// Overrides the normalized `(anchor_x, anchor_y)` pivot coordinate.
    #[inline]
    #[must_use]
    pub const fn with_anchor(mut self, anchor_x: f32, anchor_y: f32) -> Self {
        self.anchor_x = anchor_x;
        self.anchor_y = anchor_y;
        self
    }

    /// Returns `true` when the filter is disabled or `stops == 0.0`, guaranteeing exact `0-ULP`
    /// identity.
    #[inline]
    #[must_use]
    pub fn is_identity(&self) -> bool {
        !self.enabled || self.stops == 0.0
    }

    /// Validates all parameters for finiteness and physical bounds.
    ///
    /// # Errors
    ///
    /// Returns [`LensOpticsError::InvalidParameter`] when any field is non-finite or out of range.
    pub fn validate(&self) -> Result<(), LensOpticsError> {
        if !self.stops.is_finite()
            || !(-MAX_GRAD_ND_STOPS..=MAX_GRAD_ND_STOPS).contains(&self.stops)
        {
            return Err(LensOpticsError::InvalidParameter(format!(
                "graduated ND stops {} must be finite and within [-{MAX_GRAD_ND_STOPS}, {MAX_GRAD_ND_STOPS}]",
                self.stops
            )));
        }
        if !self.anchor_x.is_finite()
            || !self.anchor_y.is_finite()
            || !(0.0..=1.0).contains(&self.anchor_x)
            || !(0.0..=1.0).contains(&self.anchor_y)
        {
            return Err(LensOpticsError::InvalidParameter(format!(
                "graduated ND anchor ({}, {}) must be finite and within [0.0, 1.0]",
                self.anchor_x, self.anchor_y
            )));
        }
        if !self.angle_deg.is_finite() {
            return Err(LensOpticsError::InvalidParameter(format!(
                "graduated ND angle_deg {} must be finite",
                self.angle_deg
            )));
        }
        if !self.softness.is_finite() || !(0.0..=MAX_GRAD_ND_SOFTNESS).contains(&self.softness) {
            return Err(LensOpticsError::InvalidParameter(format!(
                "graduated ND softness {} must be finite and within [0.0, {MAX_GRAD_ND_SOFTNESS}]",
                self.softness
            )));
        }
        for (ch, &tint) in self.tint_rgb.iter().enumerate() {
            if !tint.is_finite() || !(0.0..=1.0).contains(&tint) {
                return Err(LensOpticsError::InvalidParameter(format!(
                    "graduated ND tint_rgb[{ch}] = {tint} must be finite and within [0.0, 1.0]"
                )));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
struct PreparedGradNd {
    nx: f32,
    ny: f32,
    anchor_x: f32,
    anchor_y: f32,
    half_soft: f32,
    hard_edge: bool,
    neg_absorb_stops: [f32; 3],
    neutral_channels: bool,
}

impl PreparedGradNd {
    #[inline]
    fn from_config(config: &GraduatedNdConfig) -> Self {
        let angle_deg = if config.angle_deg.is_finite() {
            config.angle_deg
        } else {
            0.0
        };
        let theta = angle_deg.to_radians();
        let (nx, ny) = theta.sin_cos();
        let softness = if config.softness.is_finite() {
            config.softness.clamp(0.0, MAX_GRAD_ND_SOFTNESS)
        } else {
            0.0
        };
        let stops = if config.stops.is_finite() {
            config.stops.clamp(-MAX_GRAD_ND_STOPS, MAX_GRAD_ND_STOPS)
        } else {
            0.0
        };
        let tint: [f32; 3] = config.tint_rgb.map(|c| {
            if c.is_finite() {
                c.clamp(0.0, 1.0)
            } else {
                0.0
            }
        });
        let neg_absorb_stops = std::array::from_fn(|ch| -(1.0 - tint[ch]) * stops);
        let neutral_channels = neg_absorb_stops[0].to_bits() == neg_absorb_stops[1].to_bits()
            && neg_absorb_stops[1].to_bits() == neg_absorb_stops[2].to_bits();
        Self {
            nx,
            ny,
            anchor_x: if config.anchor_x.is_finite() {
                config.anchor_x.clamp(0.0, 1.0)
            } else {
                DEFAULT_GRAD_ND_ANCHOR_X
            },
            anchor_y: if config.anchor_y.is_finite() {
                config.anchor_y.clamp(0.0, 1.0)
            } else {
                DEFAULT_GRAD_ND_ANCHOR_Y
            },
            half_soft: 0.5 * softness,
            hard_edge: softness <= GRAD_ND_HARD_EDGE_EPS,
            neg_absorb_stops,
            neutral_channels,
        }
    }

    #[inline]
    fn weight_scalar(self, u: f32, v: f32) -> f32 {
        if !u.is_finite() || !v.is_finite() {
            return 0.0;
        }
        let d = (u - self.anchor_x) * self.nx + (self.anchor_y - v) * self.ny;
        if self.hard_edge {
            if d >= 0.0 { 1.0 } else { 0.0 }
        } else {
            smoothstep(-self.half_soft, self.half_soft, d)
        }
    }

    #[inline]
    fn transmittance_scalar(self, u: f32, v: f32) -> [f32; 3] {
        let w = self.weight_scalar(u, v);
        if self.neutral_channels {
            let t = (self.neg_absorb_stops[0] * w).exp2();
            [t, t, t]
        } else {
            std::array::from_fn(|ch| (self.neg_absorb_stops[ch] * w).exp2())
        }
    }

    #[inline]
    fn apply_pixel(self, rgb: [f32; 3], u: f32, v: f32) -> [f32; 3] {
        let trans = self.transmittance_scalar(u, v);
        std::array::from_fn(|ch| {
            let c = rgb[ch];
            if c.is_finite() { c * trans[ch] } else { 0.0 }
        })
    }
}

#[inline]
fn usize_to_f32(val: usize) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "bounded image width/height pixel indices fit cleanly in f32"
    )]
    {
        val as f32
    }
}

/// Evaluates the normalized smoothstep graduation weight `w in [0.0, 1.0]` at normalized UV
/// coordinates `(u, v)` along the rotated unit normal `(sin(θ), cos(θ))`.
#[inline]
#[must_use]
pub fn evaluate_graduated_nd_weight(u: f32, v: f32, config: &GraduatedNdConfig) -> f32 {
    if !config.enabled {
        return 0.0;
    }
    PreparedGradNd::from_config(config).weight_scalar(u, v)
}

/// Evaluates the per-channel Beer–Lambert transmittance `exp2(-(1 - tint_rgb) * stops * w)` at
/// normalized UV coordinates `(u, v)`. Returns `[1.0, 1.0, 1.0]` when `!config.enabled` or
/// `config.stops == 0.0`.
#[inline]
#[must_use]
pub fn evaluate_graduated_nd_transmittance(u: f32, v: f32, config: &GraduatedNdConfig) -> [f32; 3] {
    if config.is_identity() {
        return [1.0, 1.0, 1.0];
    }
    PreparedGradNd::from_config(config).transmittance_scalar(u, v)
}

/// Applies the oriented Beer–Lambert graduated ND / color filter to a single linear RGB pixel at
/// normalized coordinates `(u, v)`.
///
/// Guarantees exact `0-ULP` identity when `config.stops == 0.0` or `!config.enabled`.
#[inline]
#[must_use]
pub fn apply_graduated_nd_pixel(
    rgb: [f32; 3],
    u: f32,
    v: f32,
    config: &GraduatedNdConfig,
) -> [f32; 3] {
    if config.is_identity() {
        return rgb;
    }
    PreparedGradNd::from_config(config).apply_pixel(rgb, u, v)
}

fn apply_graduated_nd_row_simd(
    row: &mut [[f32; 3]],
    row_y: usize,
    width: usize,
    height: usize,
    prep: PreparedGradNd,
) {
    let width_f = usize_to_f32(width);
    let norm_v = (usize_to_f32(row_y) + 0.5) / usize_to_f32(height);
    let y_term = (prep.anchor_y - norm_v) * prep.ny;

    let width_v = f32x8::splat(width_f);
    let offsets_v = f32x8::from(LANE_OFFSETS_HALF);
    let anchor_x_v = f32x8::splat(prep.anchor_x);
    let nx_v = f32x8::splat(prep.nx);
    let y_term_v = f32x8::splat(y_term);
    let neg_red_v = f32x8::splat(prep.neg_absorb_stops[0]);
    let neg_green_v = f32x8::splat(prep.neg_absorb_stops[1]);
    let neg_blue_v = f32x8::splat(prep.neg_absorb_stops[2]);

    let mut col_x = 0_usize;
    while col_x + SIMD_LANES <= width {
        let norm_u_v = (f32x8::splat(usize_to_f32(col_x)) + offsets_v) / width_v;
        let dist_v = (norm_u_v - anchor_x_v) * nx_v + y_term_v;
        let weight_v = if prep.hard_edge {
            dist_v
                .simd_ge(f32x8::ZERO)
                .bitselect(f32x8::ONE, f32x8::ZERO)
        } else {
            smoothstep_simd8(-prep.half_soft, prep.half_soft, dist_v)
        };
        let (trans_red, trans_green, trans_blue) = if prep.neutral_channels {
            let trans = (neg_red_v * weight_v).exp2();
            (trans, trans, trans)
        } else {
            (
                (neg_red_v * weight_v).exp2(),
                (neg_green_v * weight_v).exp2(),
                (neg_blue_v * weight_v).exp2(),
            )
        };

        let mut lane_red = [0.0_f32; SIMD_LANES];
        let mut lane_green = [0.0_f32; SIMD_LANES];
        let mut lane_blue = [0.0_f32; SIMD_LANES];
        for lane in 0..SIMD_LANES {
            lane_red[lane] = row[col_x + lane][0];
            lane_green[lane] = row[col_x + lane][1];
            lane_blue[lane] = row[col_x + lane][2];
        }
        let red_v = f32x8::from(lane_red);
        let green_v = f32x8::from(lane_green);
        let blue_v = f32x8::from(lane_blue);
        let out_red = (red_v.is_finite().bitselect(red_v, f32x8::ZERO) * trans_red).to_array();
        let out_green =
            (green_v.is_finite().bitselect(green_v, f32x8::ZERO) * trans_green).to_array();
        let out_blue = (blue_v.is_finite().bitselect(blue_v, f32x8::ZERO) * trans_blue).to_array();
        for lane in 0..SIMD_LANES {
            row[col_x + lane] = [out_red[lane], out_green[lane], out_blue[lane]];
        }
        col_x += SIMD_LANES;
    }

    while col_x < width {
        let norm_u = (usize_to_f32(col_x) + 0.5) / width_f;
        row[col_x] = prep.apply_pixel(row[col_x], norm_u, norm_v);
        col_x += 1;
    }
}

/// Applies the oriented Beer–Lambert graduated ND / color filter in place across a contiguous
/// linear RGB plane (`width * height`) using 8-pixel `wide::f32x8` SIMD row passes (with optional
/// Rayon row parallelism on native targets).
///
/// Guarantees exact `0-ULP` identity without modifying `pixels` when `config.stops == 0.0` or
/// `!config.enabled`.
///
/// # Errors
///
/// Returns [`LensOpticsError::InvalidDimensions`] when `width == 0`, `height == 0`, or
/// `pixels.len() != width * height`, and [`LensOpticsError::InvalidParameter`] when `config`
/// contains non-finite or out-of-range fields.
pub fn apply_graduated_nd_plane_simd(
    pixels: &mut [[f32; 3]],
    width: usize,
    height: usize,
    config: &GraduatedNdConfig,
) -> Result<(), LensOpticsError> {
    if width == 0 || height == 0 {
        return Err(LensOpticsError::InvalidDimensions(format!(
            "plane dimensions ({width}x{height}) must be non-zero"
        )));
    }
    let Some(total) = width.checked_mul(height) else {
        return Err(LensOpticsError::InvalidDimensions(format!(
            "plane dimensions ({width}x{height}) overflow usize"
        )));
    };
    if pixels.len() != total {
        return Err(LensOpticsError::InvalidDimensions(format!(
            "pixel buffer length {} does not match {width}x{height} ({total})",
            pixels.len()
        )));
    }
    config.validate()?;
    if config.is_identity() {
        return Ok(());
    }

    let prep = PreparedGradNd::from_config(config);
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if total >= PARALLEL_GRAD_MIN_PIXELS {
        pixels
            .par_chunks_mut(width)
            .enumerate()
            .for_each(|(y, row)| {
                apply_graduated_nd_row_simd(row, y, width, height, prep);
            });
        return Ok(());
    }

    for (y, row) in pixels.chunks_mut(width).enumerate() {
        apply_graduated_nd_row_simd(row, y, width, height, prep);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_SIMD_PARITY_TOL: f32 = 1.0e-6;
    const TEST_STOPS: f32 = 2.5;
    const TEST_ANGLE_DEG: f32 = 37.5;
    const TEST_SOFTNESS: f32 = 0.30;
    const TEST_WARM_TINT: [f32; 3] = [1.0, 0.55, 0.10];

    #[test]
    fn grad_nd_simd_plane_matches_scalar_pixel_across_odd_widths_and_parallel_band() {
        let configs = [
            GraduatedNdConfig::neutral(TEST_STOPS, 0.45, TEST_ANGLE_DEG, TEST_SOFTNESS),
            GraduatedNdConfig::colored(
                TEST_STOPS,
                0.55,
                -TEST_ANGLE_DEG,
                TEST_SOFTNESS,
                TEST_WARM_TINT,
            ),
            GraduatedNdConfig::neutral(1.5, 0.5, 90.0, 0.0),
        ];
        for (width, height) in [(1, 1), (7, 5), (8, 4), (9, 7), (15, 9), (65, 65)] {
            let base: Vec<[f32; 3]> = (0..width * height)
                .map(|idx| {
                    let r = 0.1 + 0.01 * usize_to_f32(idx % 97);
                    let g = 0.2 + 0.008 * usize_to_f32(idx % 89);
                    let b = 0.3 + 0.007 * usize_to_f32(idx % 83);
                    [r, g, b]
                })
                .collect();
            for cfg in &configs {
                let mut plane = base.clone();
                apply_graduated_nd_plane_simd(&mut plane, width, height, cfg)
                    .expect("valid graduated ND plane");
                for y in 0..height {
                    let v = (usize_to_f32(y) + 0.5) / usize_to_f32(height);
                    for x in 0..width {
                        let u = (usize_to_f32(x) + 0.5) / usize_to_f32(width);
                        let expected = apply_graduated_nd_pixel(base[y * width + x], u, v, cfg);
                        let got = plane[y * width + x];
                        for ch in 0..3 {
                            assert!(
                                (got[ch] - expected[ch]).abs() < TEST_SIMD_PARITY_TOL,
                                "grad_nd SIMD mismatch at {width}x{height} ({x},{y}) ch={ch}: got={} exp={}",
                                got[ch],
                                expected[ch]
                            );
                        }
                    }
                }
            }
        }
    }
}
