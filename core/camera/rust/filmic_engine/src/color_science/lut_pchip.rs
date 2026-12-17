//! Re-exports separable 3D Fritsch-Carlson Monotone `PCHIP` and tetrahedral LUT interpolation
//! kernels from [`cube_lut`].

pub use cube_lut::{
    apply_lut_pchip_plane_in_place_simd, apply_lut_tetrahedral_plane_in_place_simd,
    evaluate_lut_in_space_cpu, fc_monotone_slope_scalar, fc_monotone_slope_simd, pchip_1d_scalar,
    pchip_1d_simd, sample_packed_lut_pchip, sample_packed_lut_pchip_block_simd,
    sample_packed_lut_tetrahedral,
};
