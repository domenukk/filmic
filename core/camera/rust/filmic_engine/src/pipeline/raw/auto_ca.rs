//! Re-exports automatic Green-anchored lateral chromatic aberration (`CA`) polynomial fitting and
//! Catmull-Rom / MLS same-color CFA warp (`2×2` Bayer + `6×6` X-Trans) from [`raw_develop`].

pub use raw_develop::{
    AutoCaUniforms, LateralCaPolynomial, apply_auto_ca_cfa_f32_simd,
    apply_auto_ca_cfa_roi_f32_simd, apply_xtrans_auto_ca_cfa_f32_simd,
    estimate_or_reuse_auto_ca_for_roi, estimate_raw_lateral_ca_polynomial,
    estimate_scaled_auto_ca_polynomial, estimate_scaled_xtrans_auto_ca_polynomial,
    estimate_xtrans_auto_ca_polynomial, normalize_auto_ca_strength,
};
