//! Re-exports deterministic `wide::f32x8` SIMD 2D Ottosson `OKab` polar vectorscope (`64×64`) and
//! logarithmic RGB parade (`3×64×64`) kernels from [`camera_metering`].

pub use camera_metering::{
    NormalizedScopes2dBins, RGB_PARADE_BIN_COUNT, RGB_PARADE_COLS, RGB_PARADE_LANE_COUNT,
    RGB_PARADE_PLANE_BINS, RGB_PARADE_ROWS, RawScopes2dCounts, SCOPE_LOG_DENSITY_GAIN,
    VECTORSCOPE_BIN_COUNT, VECTORSCOPE_CENTER_COORD, VECTORSCOPE_GRID_DIM,
    compute_2d_scopes_counts_rgb8_simd, compute_2d_scopes_rgb8_simd,
    compute_okab_vectorscope_bin_scalar, normalize_2d_scopes_counts,
    normalize_scope_counts_logarithmic,
};
