//! Thin `filmic_engine` re-export of [`lens_optics`] SIMD pregrade optical finishing kernels
//! (moiré suppression, axial defringing, flux-conserving physical diffusion, and local-contrast
//! veiling-glare dehaze) matching `src/shaders/include/lens_optics.tmpl.wgsl` 1:1.
//!
//! Dark-Channel He–Sun–Tang guided dehaze (`dehaze_guided`) and oriented Beer–Lambert graduated ND
//! (`grad_nd`) are consumed directly from [`lens_optics`] alongside `src/shaders/guided_dehaze.tmpl.wgsl`
//! and `src/shaders/include/pregrade_optics.tmpl.wgsl`.

pub use lens_optics::{
    AUTO_LENS_CORRECTION_FLAG_BIT, LENS_OPTICS_EPSILON, MAX_DEHAZE_AMOUNT, MIN_DEHAZE_AMOUNT,
    apply_axial_defringe_12tap_simd as apply_axial_defringe_12tap,
    apply_diffusion_and_dehaze_row_simd,
    apply_moire_suppression_3x3_simd as apply_moire_suppression_3x3, apply_optical_dehaze_pixel,
    apply_optical_diffusion_pixel, apply_physical_diffusion_and_dehaze_pixel,
    apply_physical_diffusion_and_dehaze_row_simd, compute_diffusion_core_radius_px,
    pack_low16_with_unit_hi, pack_seed_flags_and_dehaze, unpack_dehaze_hi, unpack_unit_hi,
};
