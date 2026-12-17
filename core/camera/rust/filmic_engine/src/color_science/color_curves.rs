//! Clean-room Fritsch-Carlson (1980) monotone cubic `PCHIP` spline evaluator, `C/Y` & `C/C`
//! `OKLab` chroma curves, compact `512 × vec4<f32>` (`8 KiB`) [`PackedColorCurvesLut`] baker &
//! SIMD/scalar sampler, `3×3` `L`-guided `OKLab` `(a, b)` linear filter (He-Sun-Tang 2013), and
//! CIE 1931 2-degree spectral-locus out-of-gamut classifier (`S79.5b-1`, `MIT OR Apache-2.0`).

use wide::f32x8;

use crate::{
    color_science::{
        linear_rec2020_to_display_p3, linear_rec2020_to_srgb, linear_srgb_to_rec2020,
        working_space::mat3_mul_vec3,
    },
    constants::{REC2020_TO_XYZ_D65, RGB_CHANNELS, SRGB_TO_DISPLAY_P3},
    recipe::{
        CHROMA_BY_CHROMA_MAX_C, CHROMA_CURVE_KNOT_COUNT, CHROMA_CURVE_MAX_MULTIPLIER,
        CHROMA_CURVE_MIN_MULTIPLIER, CHROMA_CURVE_NEUTRAL_MULTIPLIER, ColorCurvesConfig,
        FreeformSplineCurve, GamutWarningSpace, MAX_SPLINE_CONTROL_POINTS, SplineControlPoint,
        dequantize_guided_oklab_smooth, quantize_guided_oklab_smooth_u32, sanitize_chroma_knots,
    },
};

/// Number of samples per 1D curve in [`PackedColorCurvesLut`].
pub const COLOR_CURVES_LUT_SIZE: usize = 256;

/// Highest valid 1D sample index (`255`) in [`PackedColorCurvesLut`].
pub const COLOR_CURVES_LUT_MAX_IDX: usize = COLOR_CURVES_LUT_SIZE - 1;

/// Float maximum sample index (`255.0`) used for 2-tap linear interpolation.
pub const COLOR_CURVES_LUT_MAX_IDX_F32: f32 = 255.0;

/// Starting index (`256`) of the `[c_by_y, c_by_c, 0, 0]` half in [`PackedColorCurvesLut`].
pub const COLOR_CURVES_CHROMA_OFFSET: usize = COLOR_CURVES_LUT_SIZE;

/// Total `vec4<f32>` elements (`512` = `8 KiB`) in [`PackedColorCurvesLut`].
pub const PACKED_COLOR_CURVES_LUT_LEN: usize = COLOR_CURVES_LUT_SIZE * 2;

/// `L`-variance regularization (`1e-4` = `0.01^2` in `OKLab` `L`) for the `3×3` guided chroma filter.
pub const GUIDED_OKLAB_EPS_VAR: f32 = 1.0e-4;

/// Out-of-gamut boundary epsilon for linear Rec.709 / Display P3 / Rec.2020 channel bounds.
pub const GAMUT_WARNING_EPS: f32 = 1.0e-4;

/// Convex-hull edge tolerance for CIE 1931 2-degree spectral-locus containment.
pub const SPECTRAL_LOCUS_TOL: f32 = 1.0e-4;

/// Number of vertices in [`CIE_1931_LOCUS_VERTICES`].
pub const CIE_1931_LOCUS_VERTEX_COUNT: usize = 17;

/// Strictly convex clockwise 17-vertex CIE 1931 2-degree spectral-locus polygon (ISO/CIE 11664-1).
pub const CIE_1931_LOCUS_VERTICES: [[f32; 2]; CIE_1931_LOCUS_VERTEX_COUNT] = [
    [0.174_11, 0.004_96], // 380 nm
    [0.156_64, 0.017_71], // 450 nm
    [0.131_00, 0.046_00], // 467 nm (Rec.2020 B)
    [0.109_60, 0.086_84], // 475 nm
    [0.078_25, 0.171_65], // 483 nm
    [0.045_40, 0.295_00], // 490 nm
    [0.008_17, 0.538_42], // 500 nm
    [0.003_86, 0.654_82], // 505 nm
    [0.013_87, 0.750_19], // 510 nm
    [0.038_85, 0.812_02], // 515 nm
    [0.074_30, 0.833_80], // 520 nm
    [0.170_00, 0.797_10], // 532 nm (Rec.2020 G)
    [0.229_62, 0.754_33], // 540 nm
    [0.301_60, 0.692_31], // 550 nm
    [0.444_06, 0.554_72], // 570 nm
    [0.544_79, 0.454_43], // 585 nm
    [0.734_69, 0.265_31], // 700 nm
];

/// Linear IEC 61966-2-1 sRGB / ITU-R BT.709 (`D65`) to CIE XYZ (`D65`) `3×3` row-major matrix.
pub const SRGB_TO_XYZ_D65: [[f32; 3]; 3] = [
    [0.412_456_4, 0.357_576_1, 0.180_437_5],
    [0.212_672_9, 0.715_152_2, 0.072_175],
    [0.019_333_9, 0.119_192, 0.950_304_1],
];

const CHROMA_KNOT_LAST_IDX_F32: f32 = 7.0;
const PCHIP_SECANT_EPS: f32 = 1.0e-12;
const PCHIP_MONOTONE_RADIUS: f32 = 3.0;
const PCHIP_MONOTONE_RADIUS_SQ: f32 = 9.0;
const HERMITE_TWO: f32 = 2.0;
const HERMITE_THREE: f32 = 3.0;
const INV_NINE_F32: f32 = 1.0 / 9.0;
const XYZ_SUM_MIN_EPS: f32 = 1.0e-6;
const SIMD_LANES: usize = 8;
const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_PRIME: u64 = 0x0000_0100_0000_01b3;
const TONE_CH_MASTER: usize = 0;
const TONE_CH_RED: usize = 1;
const TONE_CH_GREEN: usize = 2;
const TONE_CH_BLUE: usize = 3;
const CHROMA_CH_BY_LUMA: usize = 0;
const CHROMA_CH_BY_CHROMA: usize = 1;
const LUT_MAX_IDX_U8: u8 = 255;

/// Precomputed Fritsch-Carlson (1980) monotone piecewise cubic Hermite interpolator over up to
/// [`MAX_SPLINE_CONTROL_POINTS`] strictly increasing knots.
#[derive(Debug, Clone)]
pub struct PchipSpline1D {
    xs: [f32; MAX_SPLINE_CONTROL_POINTS],
    ys: [f32; MAX_SPLINE_CONTROL_POINTS],
    slopes: [f32; MAX_SPLINE_CONTROL_POINTS],
    len: usize,
    y_min: f32,
    y_max: f32,
}

impl PchipSpline1D {
    /// Builds a monotone `C^1` Fritsch-Carlson PCHIP spline from pre-sorted, deduplicated knots.
    #[must_use]
    pub fn from_sorted_knots(knots: &[SplineControlPoint], y_min: f32, y_max: f32) -> Self {
        let len = knots.len().min(MAX_SPLINE_CONTROL_POINTS);
        let mut xs = [0.0_f32; MAX_SPLINE_CONTROL_POINTS];
        let mut ys = [0.0_f32; MAX_SPLINE_CONTROL_POINTS];
        let mut slopes = [0.0_f32; MAX_SPLINE_CONTROL_POINTS];
        for (i, pt) in knots.iter().take(len).enumerate() {
            xs[i] = pt.x;
            ys[i] = pt.y.clamp(y_min, y_max);
        }
        if len >= 2 {
            let mut h = [0.0_f32; MAX_SPLINE_CONTROL_POINTS];
            let mut delta = [0.0_f32; MAX_SPLINE_CONTROL_POINTS];
            for k in 0..(len - 1) {
                h[k] = (xs[k + 1] - xs[k]).max(PCHIP_SECANT_EPS);
                delta[k] = (ys[k + 1] - ys[k]) / h[k];
            }
            if len == 2 {
                slopes[0] = delta[0];
                slopes[1] = delta[0];
            } else {
                for k in 1..(len - 1) {
                    if delta[k - 1] * delta[k] <= 0.0 {
                        slopes[k] = 0.0;
                    } else {
                        let w1 = HERMITE_TWO * h[k] + h[k - 1];
                        let w2 = h[k] + HERMITE_TWO * h[k - 1];
                        slopes[k] = (w1 + w2) / (w1 / delta[k - 1] + w2 / delta[k]);
                    }
                }
                slopes[0] = compute_pchip_endpoint_slope(h[0], h[1], delta[0], delta[1]);
                let last = len - 1;
                slopes[last] = compute_pchip_endpoint_slope(
                    h[last - 1],
                    h[last - 2],
                    delta[last - 1],
                    delta[last - 2],
                );
                enforce_fritsch_carlson_monotonicity(len, &delta, &mut slopes);
            }
        }
        Self {
            xs,
            ys,
            slopes,
            len,
            y_min,
            y_max,
        }
    }

    /// Evaluates the PCHIP spline at `raw_x` safely for all inputs (including `NaN`, `±Inf`, and
    /// out-of-range queries).
    #[inline]
    #[must_use]
    pub fn evaluate(&self, raw_x: f32) -> f32 {
        let x = if raw_x.is_finite() { raw_x } else { 0.0 };
        if self.len == 0 {
            return x.clamp(self.y_min, self.y_max);
        }
        if self.len == 1 || x <= self.xs[0] {
            return self.ys[0];
        }
        let last = self.len - 1;
        if x >= self.xs[last] {
            return self.ys[last];
        }
        let mut lo = 0_usize;
        let mut hi = last;
        while lo + 1 < hi {
            let mid = lo.midpoint(hi);
            if self.xs[mid] <= x {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let h = (self.xs[lo + 1] - self.xs[lo]).max(PCHIP_SECANT_EPS);
        let t = ((x - self.xs[lo]) / h).clamp(0.0, 1.0);
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = HERMITE_TWO * t3 - HERMITE_THREE * t2 + 1.0;
        let h10 = t3 - HERMITE_TWO * t2 + t;
        let h01 = -HERMITE_TWO * t3 + HERMITE_THREE * t2;
        let h11 = t3 - t2;
        let y = h00 * self.ys[lo]
            + h10 * h * self.slopes[lo]
            + h01 * self.ys[lo + 1]
            + h11 * h * self.slopes[lo + 1];
        y.clamp(self.y_min, self.y_max)
    }
}

#[inline]
fn compute_pchip_endpoint_slope(h_near: f32, h_far: f32, d_near: f32, d_far: f32) -> f32 {
    let raw = ((HERMITE_TWO * h_near + h_far) * d_near - h_near * d_far) / (h_near + h_far);
    if raw * d_near <= 0.0 {
        0.0
    } else if d_near * d_far <= 0.0 && raw.abs() > PCHIP_MONOTONE_RADIUS * d_near.abs() {
        PCHIP_MONOTONE_RADIUS * d_near
    } else {
        raw
    }
}

fn enforce_fritsch_carlson_monotonicity(
    len: usize,
    delta: &[f32; MAX_SPLINE_CONTROL_POINTS],
    slopes: &mut [f32; MAX_SPLINE_CONTROL_POINTS],
) {
    for k in 0..(len - 1) {
        let dk = delta[k];
        if dk.abs() <= PCHIP_SECANT_EPS {
            slopes[k] = 0.0;
            slopes[k + 1] = 0.0;
            continue;
        }
        let alpha = slopes[k] / dk;
        let beta = slopes[k + 1] / dk;
        let r_sq = alpha * alpha + beta * beta;
        if r_sq > PCHIP_MONOTONE_RADIUS_SQ {
            let tau = PCHIP_MONOTONE_RADIUS / r_sq.sqrt();
            slopes[k] = tau * alpha * dk;
            slopes[k + 1] = tau * beta * dk;
        }
    }
}

/// Evaluates a [`FreeformSplineCurve`] at `x` via clean-room Fritsch-Carlson PCHIP (`[0.0, 1.0]`).
#[must_use]
pub fn evaluate_freeform_spline_curve(curve: &FreeformSplineCurve, x: f32) -> f32 {
    let clean = curve.sanitized();
    let spline = PchipSpline1D::from_sorted_knots(&clean.points, 0.0, 1.0);
    spline.evaluate(x)
}

fn build_uniform_chroma_pchip(knots: [f32; CHROMA_CURVE_KNOT_COUNT]) -> PchipSpline1D {
    let clean = sanitize_chroma_knots(knots);
    let points: [SplineControlPoint; CHROMA_CURVE_KNOT_COUNT] = std::array::from_fn(|idx| {
        let idx_u8 = u8::try_from(idx).unwrap_or(0);
        SplineControlPoint::new(f32::from(idx_u8) / CHROMA_KNOT_LAST_IDX_F32, clean[idx])
    });
    PchipSpline1D::from_sorted_knots(
        &points,
        CHROMA_CURVE_MIN_MULTIPLIER,
        CHROMA_CURVE_MAX_MULTIPLIER,
    )
}

/// Evaluates an 8-knot `C/Y` chroma-vs-luma multiplier curve at `OKLab` lightness `L in [0.0, 1.0]`.
#[must_use]
pub fn evaluate_chroma_by_luma_curve(knots: [f32; CHROMA_CURVE_KNOT_COUNT], oklab_l: f32) -> f32 {
    build_uniform_chroma_pchip(knots).evaluate(oklab_l.clamp(0.0, 1.0))
}

/// Evaluates an 8-knot `C/C` chroma-vs-chroma multiplier curve at `OKLab` chroma `C in [0.0, 0.40]`.
#[must_use]
pub fn evaluate_chroma_by_chroma_curve(knots: [f32; CHROMA_CURVE_KNOT_COUNT], oklab_c: f32) -> f32 {
    let u = if oklab_c.is_finite() {
        (oklab_c / CHROMA_BY_CHROMA_MAX_C).clamp(0.0, 1.0)
    } else {
        0.0
    };
    build_uniform_chroma_pchip(knots).evaluate(u)
}

/// Baked compact `512 × [f32; 4]` (`8 KiB`) curve LUT uploaded once per recipe change to GPU
/// `@binding(2)` (`lut_pixels` tail) and sampled identically on CPU (`0–1 LSB` GPU↔CPU parity).
#[derive(Debug, Clone)]
pub struct PackedColorCurvesLut {
    /// `entries[0..256]` stores `[master_y, red_y, green_y, blue_y]`;
    /// `entries[256..512]` stores `[c_by_y_mult, c_by_c_mult, 0.0, 0.0]`.
    pub entries: Box<[[f32; 4]; PACKED_COLOR_CURVES_LUT_LEN]>,
    pub has_tone_curves: bool,
    pub has_chroma_curves: bool,
    pub guided_oklab_chroma_smooth: f32,
}

impl PackedColorCurvesLut {
    /// Builds the exact identity LUT (`y = x`, `C/Y = 1.0`, `C/C = 1.0`).
    #[must_use]
    pub fn identity() -> Self {
        let mut entries = Box::new([[0.0_f32; 4]; PACKED_COLOR_CURVES_LUT_LEN]);
        for i in 0..COLOR_CURVES_LUT_SIZE {
            let x =
                f32::from(u8::try_from(i).unwrap_or(LUT_MAX_IDX_U8)) / COLOR_CURVES_LUT_MAX_IDX_F32;
            entries[i] = [x, x, x, x];
            entries[COLOR_CURVES_CHROMA_OFFSET + i] = [
                CHROMA_CURVE_NEUTRAL_MULTIPLIER,
                CHROMA_CURVE_NEUTRAL_MULTIPLIER,
                0.0,
                0.0,
            ];
        }
        Self {
            entries,
            has_tone_curves: false,
            has_chroma_curves: false,
            guided_oklab_chroma_smooth: 0.0,
        }
    }

    /// Returns a baked [`PackedColorCurvesLut`] for `cfg`, reusing the last-baked table when the
    /// sanitized [`ColorCurvesConfig`] matches so consecutive preview/scope frames skip redundant
    /// Fritsch-Carlson PCHIP spline solves.
    #[must_use]
    pub fn bake_cached(cfg: &ColorCurvesConfig) -> Self {
        static LAST_BAKED: std::sync::Mutex<Option<(ColorCurvesConfig, PackedColorCurvesLut)>> =
            std::sync::Mutex::new(None);
        let clean = cfg.sanitized();
        {
            let guard = LAST_BAKED
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some((ref cached_cfg, ref cached_lut)) = *guard
                && *cached_cfg == clean
            {
                return cached_lut.clone();
            }
        }
        let baked = Self::bake_sanitized(&clean);
        let mut guard = LAST_BAKED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some((clean, baked.clone()));
        baked
    }

    /// Bakes a [`ColorCurvesConfig`] into a fixed-size `512 × [f32; 4]` LUT via Fritsch-Carlson PCHIP.
    #[must_use]
    pub fn bake(cfg: &ColorCurvesConfig) -> Self {
        let clean = cfg.sanitized();
        Self::bake_sanitized(&clean)
    }

    fn bake_sanitized(clean: &ColorCurvesConfig) -> Self {
        let has_tone_curves = clean.has_active_tone_curves();
        let has_chroma_curves = clean.has_active_chroma_curves();
        let guided_oklab_chroma_smooth = dequantize_guided_oklab_smooth(
            quantize_guided_oklab_smooth_u32(clean.guided_oklab_chroma_smooth),
        );
        if !has_tone_curves && !has_chroma_curves {
            let mut id = Self::identity();
            id.guided_oklab_chroma_smooth = guided_oklab_chroma_smooth;
            return id;
        }
        let make_tone = |opt: &Option<FreeformSplineCurve>| {
            opt.as_ref()
                .filter(|c| !c.is_identity())
                .map(|c| PchipSpline1D::from_sorted_knots(&c.points, 0.0, 1.0))
        };
        let master_sp = make_tone(&clean.master_luma);
        let red_sp = make_tone(&clean.red);
        let green_sp = make_tone(&clean.green);
        let blue_sp = make_tone(&clean.blue);
        let luma_chroma_sp = clean.chroma_by_luma.map(build_uniform_chroma_pchip);
        let sat_chroma_sp = clean.chroma_by_chroma.map(build_uniform_chroma_pchip);

        let mut entries = Box::new([[0.0_f32; 4]; PACKED_COLOR_CURVES_LUT_LEN]);
        for i in 0..COLOR_CURVES_LUT_SIZE {
            let u =
                f32::from(u8::try_from(i).unwrap_or(LUT_MAX_IDX_U8)) / COLOR_CURVES_LUT_MAX_IDX_F32;
            entries[i] = [
                master_sp.as_ref().map_or(u, |sp| sp.evaluate(u)),
                red_sp.as_ref().map_or(u, |sp| sp.evaluate(u)),
                green_sp.as_ref().map_or(u, |sp| sp.evaluate(u)),
                blue_sp.as_ref().map_or(u, |sp| sp.evaluate(u)),
            ];
            entries[COLOR_CURVES_CHROMA_OFFSET + i] = [
                luma_chroma_sp
                    .as_ref()
                    .map_or(CHROMA_CURVE_NEUTRAL_MULTIPLIER, |sp| sp.evaluate(u)),
                sat_chroma_sp
                    .as_ref()
                    .map_or(CHROMA_CURVE_NEUTRAL_MULTIPLIER, |sp| sp.evaluate(u)),
                0.0,
                0.0,
            ];
        }
        Self {
            entries,
            has_tone_curves,
            has_chroma_curves,
            guided_oklab_chroma_smooth,
        }
    }

    #[inline]
    fn sample_linear(&self, base_offset: usize, x_unit: f32, ch: usize) -> f32 {
        let clamped = if x_unit.is_finite() {
            x_unit.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let scaled = clamped * COLOR_CURVES_LUT_MAX_IDX_F32;
        let idx0 = usize::from(floor_unit_u8(scaled));
        let idx1 = (idx0 + 1).min(COLOR_CURVES_LUT_MAX_IDX);
        let frac = scaled - f32::from(u8::try_from(idx0).unwrap_or(LUT_MAX_IDX_U8));
        let v0 = self.entries[base_offset + idx0][ch];
        let v1 = self.entries[base_offset + idx1][ch];
        v0 + (v1 - v0) * frac
    }

    /// Samples one baked tone curve channel (`0 = master`, `1 = R`, `2 = G`, `3 = B`).
    #[inline]
    #[must_use]
    pub fn sample_tone_channel(&self, x: f32, ch: usize) -> f32 {
        self.sample_linear(0, x, ch)
    }

    /// Applies the baked master + per-channel RGB freeform PCHIP curves to one RGB pixel.
    #[inline]
    #[must_use]
    pub fn apply_tone_curves_rgb(&self, rgb: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
        if !self.has_tone_curves {
            return rgb;
        }
        let mr = self.sample_tone_channel(rgb[0], TONE_CH_MASTER);
        let mg = self.sample_tone_channel(rgb[1], TONE_CH_MASTER);
        let mb = self.sample_tone_channel(rgb[2], TONE_CH_MASTER);
        [
            self.sample_tone_channel(mr, TONE_CH_RED),
            self.sample_tone_channel(mg, TONE_CH_GREEN),
            self.sample_tone_channel(mb, TONE_CH_BLUE),
        ]
    }

    /// Applies the baked master + per-channel RGB freeform PCHIP curves across 8 pixels using
    /// `wide::f32x8` vectorized linear interpolation.
    #[inline]
    #[must_use]
    pub fn apply_tone_curves_block_simd(
        &self,
        block: &[[f32; RGB_CHANNELS]; SIMD_LANES],
    ) -> [[f32; RGB_CHANNELS]; SIMD_LANES] {
        if !self.has_tone_curves {
            return *block;
        }
        let r_in = f32x8::from(block.map(|px| px[0]));
        let g_in = f32x8::from(block.map(|px| px[1]));
        let b_in = f32x8::from(block.map(|px| px[2]));
        let mr = self.sample_tone_channel_simd(r_in, TONE_CH_MASTER);
        let mg = self.sample_tone_channel_simd(g_in, TONE_CH_MASTER);
        let mb = self.sample_tone_channel_simd(b_in, TONE_CH_MASTER);
        let out_r = self.sample_tone_channel_simd(mr, TONE_CH_RED).to_array();
        let out_g = self.sample_tone_channel_simd(mg, TONE_CH_GREEN).to_array();
        let out_b = self.sample_tone_channel_simd(mb, TONE_CH_BLUE).to_array();
        std::array::from_fn(|lane| [out_r[lane], out_g[lane], out_b[lane]])
    }

    #[inline]
    fn sample_tone_channel_simd(&self, vals: f32x8, ch: usize) -> f32x8 {
        let clamped = vals.max(f32x8::ZERO).min(f32x8::ONE);
        let scaled = clamped * f32x8::splat(COLOR_CURVES_LUT_MAX_IDX_F32);
        let scaled_arr = scaled.to_array();
        let mut v0_arr = [0.0_f32; SIMD_LANES];
        let mut v1_arr = [0.0_f32; SIMD_LANES];
        let mut base_arr = [0.0_f32; SIMD_LANES];
        for lane in 0..SIMD_LANES {
            let idx0_u8 = floor_unit_u8(scaled_arr[lane]);
            let idx0 = usize::from(idx0_u8);
            let idx1 = (idx0 + 1).min(COLOR_CURVES_LUT_MAX_IDX);
            v0_arr[lane] = self.entries[idx0][ch];
            v1_arr[lane] = self.entries[idx1][ch];
            base_arr[lane] = f32::from(idx0_u8);
        }
        let v0 = f32x8::from(v0_arr);
        let v1 = f32x8::from(v1_arr);
        let frac = scaled - f32x8::from(base_arr);
        v0 + (v1 - v0) * frac
    }

    /// Samples the baked `C/Y` chroma multiplier at `OKLab` lightness `L in [0.0, 1.0]`.
    #[inline]
    #[must_use]
    pub fn sample_c_by_y(&self, oklab_l: f32) -> f32 {
        self.sample_linear(COLOR_CURVES_CHROMA_OFFSET, oklab_l, CHROMA_CH_BY_LUMA)
    }

    /// Samples the baked `C/C` chroma multiplier at `OKLab` chroma `C in [0.0, 0.40]`.
    #[inline]
    #[must_use]
    pub fn sample_c_by_c(&self, oklab_c: f32) -> f32 {
        let u = if oklab_c.is_finite() {
            oklab_c / CHROMA_BY_CHROMA_MAX_C
        } else {
            0.0
        };
        self.sample_linear(COLOR_CURVES_CHROMA_OFFSET, u, CHROMA_CH_BY_CHROMA)
    }

    /// Deterministic FNV-1a bit hash of the packed `512 × [f32; 4]` table for GPU upload caching.
    #[must_use]
    pub fn content_hash(&self) -> u64 {
        let mut hash = FNV1A_OFFSET_BASIS;
        for px in &*self.entries {
            for &ch in px {
                for byte in ch.to_bits().to_le_bytes() {
                    hash ^= u64::from(byte);
                    hash = hash.wrapping_mul(FNV1A_PRIME);
                }
            }
        }
        hash
    }
}

#[inline]
fn floor_unit_u8(scaled: f32) -> u8 {
    let mut lo = 0_u8;
    let mut hi = LUT_MAX_IDX_U8;
    while lo < hi {
        let mid = lo.midpoint(hi);
        let next = mid + 1;
        if f32::from(next) <= scaled {
            lo = next;
        } else {
            hi = mid;
        }
    }
    lo
}

#[inline]
const fn sanitize_finite_f32(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

#[inline]
const fn rgb_has_non_finite(rgb: [f32; RGB_CHANNELS]) -> bool {
    !rgb[0].is_finite() || !rgb[1].is_finite() || !rgb[2].is_finite()
}

/// Fitted `3×3` He-Sun-Tang (2013) `L`-guided linear model for `OKLab` `(a, b)` chroma.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GuidedOklabLinearModel {
    /// Mean `OKLab` `L` across the `3×3` pre-spatial neighborhood.
    pub mean_luma: f32,
    /// Mean `OKLab` `a` across the `3×3` pre-spatial neighborhood.
    pub mean_rg: f32,
    /// Mean `OKLab` `b` across the `3×3` pre-spatial neighborhood.
    pub mean_by: f32,
    /// Local linear slope `cov(L, a) / (var(L) + eps)`.
    pub slope_rg: f32,
    /// Local linear slope `cov(L, b) / (var(L) + eps)`.
    pub slope_by: f32,
}

impl GuidedOklabLinearModel {
    /// Evaluates the local linear model at a target `OKLab` `L`, returning `[guided_a, guided_b]`.
    #[inline]
    #[must_use]
    pub fn evaluate_ab_at_luma(self, target_luma: f32) -> [f32; 2] {
        let safe_l = if target_luma.is_finite() {
            target_luma
        } else {
            self.mean_luma
        };
        let delta_l = safe_l - self.mean_luma;
        [
            self.mean_rg + self.slope_rg * delta_l,
            self.mean_by + self.slope_by * delta_l,
        ]
    }
}

/// Clean-room He-Sun-Tang (2013) `3×3` `L`-guided `OKLab` `(a, b)` local linear model,
/// matching WGSL `compute_guided_oklab_ab_3x3` 1:1 with zero extra GPU passes.
#[inline]
#[must_use]
pub fn fit_guided_oklab_ab_model_3x3(
    neighbors_lab: &[[f32; RGB_CHANNELS]; 9],
) -> GuidedOklabLinearModel {
    let (mut acc_luma, mut acc_red_green, mut acc_blue_yellow) = (0.0_f32, 0.0_f32, 0.0_f32);
    let (mut acc_luma_sq, mut acc_luma_rg, mut acc_luma_by) = (0.0_f32, 0.0_f32, 0.0_f32);
    for &[raw_l, raw_a, raw_b] in neighbors_lab {
        let l_n = sanitize_finite_f32(raw_l);
        let a_n = sanitize_finite_f32(raw_a);
        let b_n = sanitize_finite_f32(raw_b);
        acc_luma += l_n;
        acc_red_green += a_n;
        acc_blue_yellow += b_n;
        acc_luma_sq += l_n * l_n;
        acc_luma_rg += l_n * a_n;
        acc_luma_by += l_n * b_n;
    }
    let mean_luma = acc_luma * INV_NINE_F32;
    let mean_rg = acc_red_green * INV_NINE_F32;
    let mean_by = acc_blue_yellow * INV_NINE_F32;
    let var_luma = (acc_luma_sq * INV_NINE_F32 - mean_luma * mean_luma).max(0.0);
    let cov_luma_rg = acc_luma_rg * INV_NINE_F32 - mean_luma * mean_rg;
    let cov_luma_by = acc_luma_by * INV_NINE_F32 - mean_luma * mean_by;
    let inv_denom = 1.0 / (var_luma + GUIDED_OKLAB_EPS_VAR);
    GuidedOklabLinearModel {
        mean_luma,
        mean_rg,
        mean_by,
        slope_rg: cov_luma_rg * inv_denom,
        slope_by: cov_luma_by * inv_denom,
    }
}

/// Returns `true` when CIE 1931 chromaticity `(x, y)` lies inside (or within [`SPECTRAL_LOCUS_TOL`]
/// of) the strictly convex clockwise 17-vertex spectral-locus polygon [`CIE_1931_LOCUS_VERTICES`].
#[inline]
#[must_use]
pub fn is_xy_inside_cie1931_spectral_locus(x: f32, y: f32) -> bool {
    if !x.is_finite() || !y.is_finite() {
        return false;
    }
    for i in 0..CIE_1931_LOCUS_VERTEX_COUNT {
        let v0 = CIE_1931_LOCUS_VERTICES[i];
        let v1 = CIE_1931_LOCUS_VERTICES[(i + 1) % CIE_1931_LOCUS_VERTEX_COUNT];
        let cross = (v1[0] - v0[0]) * (y - v0[1]) - (v1[1] - v0[1]) * (x - v0[0]);
        if cross > SPECTRAL_LOCUS_TOL {
            return false;
        }
    }
    true
}

#[inline]
fn target_gamut_linear_rgb(
    lin_rgb: [f32; RGB_CHANNELS],
    is_rec2020: bool,
    space: GamutWarningSpace,
) -> [f32; RGB_CHANNELS] {
    match space {
        GamutWarningSpace::Off => lin_rgb,
        GamutWarningSpace::Rec709 => {
            if is_rec2020 {
                linear_rec2020_to_srgb(lin_rgb)
            } else {
                lin_rgb
            }
        }
        GamutWarningSpace::DisplayP3 => {
            if is_rec2020 {
                linear_rec2020_to_display_p3(lin_rgb)
            } else {
                mat3_mul_vec3(&SRGB_TO_DISPLAY_P3, lin_rgb)
            }
        }
        GamutWarningSpace::Rec2020 => {
            if is_rec2020 {
                lin_rgb
            } else {
                linear_srgb_to_rec2020(lin_rgb)
            }
        }
        GamutWarningSpace::SpectralLocus => {
            if is_rec2020 {
                mat3_mul_vec3(&REC2020_TO_XYZ_D65, lin_rgb)
            } else {
                mat3_mul_vec3(&SRGB_TO_XYZ_D65, lin_rgb)
            }
        }
    }
}

/// Evaluates whether a working-space linear RGB triplet is out of gamut in `space`, matching
/// `is_linear_working_rgb_out_of_gamut` in `shaders/include/preview_overlays.tmpl.wgsl` 1:1.
#[inline]
#[must_use]
pub fn is_linear_working_rgb_out_of_gamut(
    lin_rgb: [f32; RGB_CHANNELS],
    is_rec2020: bool,
    space: GamutWarningSpace,
) -> bool {
    if space == GamutWarningSpace::Off {
        return false;
    }
    if rgb_has_non_finite(lin_rgb) {
        return true;
    }
    match space {
        GamutWarningSpace::Off => false,
        GamutWarningSpace::Rec709 | GamutWarningSpace::DisplayP3 | GamutWarningSpace::Rec2020 => {
            let target = target_gamut_linear_rgb(lin_rgb, is_rec2020, space);
            if rgb_has_non_finite(target) {
                return true;
            }
            let min_c = target[0].min(target[1]).min(target[2]);
            let max_c = target[0].max(target[1]).max(target[2]);
            min_c < -GAMUT_WARNING_EPS || max_c > 1.0 + GAMUT_WARNING_EPS
        }
        GamutWarningSpace::SpectralLocus => {
            let xyz =
                target_gamut_linear_rgb(lin_rgb, is_rec2020, GamutWarningSpace::SpectralLocus);
            if rgb_has_non_finite(xyz) {
                return true;
            }
            if xyz[0] < -GAMUT_WARNING_EPS
                || xyz[1] < -GAMUT_WARNING_EPS
                || xyz[2] < -GAMUT_WARNING_EPS
            {
                return true;
            }
            let sum = xyz[0] + xyz[1] + xyz[2];
            if !sum.is_finite() {
                return true;
            }
            if sum <= XYZ_SUM_MIN_EPS {
                return false;
            }
            !is_xy_inside_cie1931_spectral_locus(xyz[0] / sum, xyz[1] / sum)
        }
    }
}

/// Evaluates post-matrix linear working RGB before gamut compression/clamping: flags negative
/// target-gamut primaries, non-finite samples, imaginary CIE 1931 spectral-locus colors, and
/// (for display-referred inputs where no scene tonemap follows) `> 1.0` highlights.
#[inline]
#[must_use]
pub fn is_post_matrix_linear_rgb_out_of_gamut(
    lin_rgb: [f32; RGB_CHANNELS],
    is_rec2020: bool,
    is_raw_mode: bool,
    space: GamutWarningSpace,
) -> bool {
    if space == GamutWarningSpace::Off {
        return false;
    }
    if rgb_has_non_finite(lin_rgb) {
        return true;
    }
    match space {
        GamutWarningSpace::Off => false,
        GamutWarningSpace::SpectralLocus => is_linear_working_rgb_out_of_gamut(
            lin_rgb,
            is_rec2020,
            GamutWarningSpace::SpectralLocus,
        ),
        GamutWarningSpace::Rec709 | GamutWarningSpace::DisplayP3 | GamutWarningSpace::Rec2020 => {
            let target = target_gamut_linear_rgb(lin_rgb, is_rec2020, space);
            if rgb_has_non_finite(target) {
                return true;
            }
            let min_c = target[0].min(target[1]).min(target[2]);
            if min_c < -GAMUT_WARNING_EPS {
                return true;
            }
            if !is_raw_mode {
                let max_c = target[0].max(target[1]).max(target[2]);
                return max_c > 1.0 + GAMUT_WARNING_EPS;
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pchip_monotone_steep_scurve_and_plateaus_have_zero_overshoot() {
        let curve = FreeformSplineCurve {
            points: vec![
                SplineControlPoint::new(0.0, 0.0),
                SplineControlPoint::new(0.25, 0.05),
                SplineControlPoint::new(0.50, 0.50),
                SplineControlPoint::new(0.65, 0.90),
                SplineControlPoint::new(0.85, 0.90),
                SplineControlPoint::new(1.0, 1.0),
            ],
        };
        let mut prev = -1.0_f32;
        for step in 0..=1000_u16 {
            let x = f32::from(step) / 1000.0;
            let y = evaluate_freeform_spline_curve(&curve, x);
            assert!(
                y >= prev - 1.0e-6,
                "PCHIP non-monotone at x={x}: y={y} < prev={prev}"
            );
            if (0.65..=0.85).contains(&x) {
                assert!(
                    (y - 0.90).abs() <= 1.0e-5,
                    "PCHIP plateau overshoot at x={x}: y={y}"
                );
            }
            prev = y;
        }
    }

    #[test]
    fn pchip_handles_degenerate_and_unsorted_inputs_safely() {
        let empty = FreeformSplineCurve::default();
        assert!((evaluate_freeform_spline_curve(&empty, 0.37) - 0.37).abs() < 1.0e-6);
        assert!((evaluate_freeform_spline_curve(&empty, f32::NAN)).abs() < 1.0e-6);

        let single = FreeformSplineCurve {
            points: vec![SplineControlPoint::new(0.5, 0.72)],
        };
        assert!((evaluate_freeform_spline_curve(&single, 0.0) - 0.72).abs() < 1.0e-6);
        assert!((evaluate_freeform_spline_curve(&single, 1.0) - 0.72).abs() < 1.0e-6);

        let messy = FreeformSplineCurve {
            points: vec![
                SplineControlPoint::new(f32::NAN, 0.5),
                SplineControlPoint::new(1.0, 1.0),
                SplineControlPoint::new(0.5, 0.2),
                SplineControlPoint::new(0.5, 0.8),
                SplineControlPoint::new(0.0, 0.0),
                SplineControlPoint::new(f32::INFINITY, 0.4),
            ],
        };
        let clean = messy.sanitized();
        assert_eq!(clean.points.len(), 3);
        assert!((evaluate_freeform_spline_curve(&messy, 0.5) - 0.8).abs() < 1.0e-5);
        assert!((evaluate_freeform_spline_curve(&messy, -0.5)).abs() < 1.0e-5);
        assert!((evaluate_freeform_spline_curve(&messy, 1.5) - 1.0).abs() < 1.0e-5);
    }

    #[test]
    fn cie1931_spectral_locus_hull_is_strictly_convex_and_separates_real_vs_imaginary() {
        for i in 0..CIE_1931_LOCUS_VERTEX_COUNT {
            let v0 = CIE_1931_LOCUS_VERTICES[i];
            let v1 = CIE_1931_LOCUS_VERTICES[(i + 1) % CIE_1931_LOCUS_VERTEX_COUNT];
            let v2 = CIE_1931_LOCUS_VERTICES[(i + 2) % CIE_1931_LOCUS_VERTEX_COUNT];
            let turn = (v1[0] - v0[0]) * (v2[1] - v0[1]) - (v1[1] - v0[1]) * (v2[0] - v0[0]);
            assert!(turn < 0.0, "vertex {i} is not strictly CW convex: {turn}");
        }
        assert!(is_xy_inside_cie1931_spectral_locus(0.3127, 0.3290));
        assert!(is_xy_inside_cie1931_spectral_locus(0.003_86, 0.654_82));
        assert!(is_xy_inside_cie1931_spectral_locus(0.708, 0.292));
        assert!(is_xy_inside_cie1931_spectral_locus(0.170, 0.797));
        assert!(is_xy_inside_cie1931_spectral_locus(0.131, 0.046));
        assert!(!is_xy_inside_cie1931_spectral_locus(0.0, 1.0));
        assert!(!is_xy_inside_cie1931_spectral_locus(0.45, 0.05));
    }

    #[test]
    fn gamut_classifier_flags_non_finite_samples_and_guided_model_sanitizes_nan() {
        for space in [
            GamutWarningSpace::Rec709,
            GamutWarningSpace::DisplayP3,
            GamutWarningSpace::Rec2020,
            GamutWarningSpace::SpectralLocus,
        ] {
            for sample in [
                [f32::NAN, 0.5, 0.5],
                [f32::NAN, f32::NAN, f32::NAN],
                [f32::INFINITY, 0.5, 0.5],
                [f32::NEG_INFINITY, 0.5, 0.5],
            ] {
                assert!(is_linear_working_rgb_out_of_gamut(sample, false, space));
                assert!(is_linear_working_rgb_out_of_gamut(sample, true, space));
                assert!(is_post_matrix_linear_rgb_out_of_gamut(
                    sample, false, false, space
                ));
                assert!(is_post_matrix_linear_rgb_out_of_gamut(
                    sample, true, true, space
                ));
            }
        }
        let mut neighbors = [[0.5_f32, 0.1_f32, -0.05_f32]; 9];
        neighbors[0] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        let model = fit_guided_oklab_ab_model_3x3(&neighbors);
        let ab = model.evaluate_ab_at_luma(f32::NAN);
        assert!(ab[0].is_finite() && ab[1].is_finite());
    }
}
