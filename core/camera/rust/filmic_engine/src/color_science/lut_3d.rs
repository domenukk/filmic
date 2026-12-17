//! Re-exports Adobe/Iridas `.cube` 3D LUT parsing, multi-colorspace encoding, and lattice
//! resampling from [`cube_lut`], alongside the FRB [`CustomLutSummary`] DTO.

pub use cube_lut::{
    CubeLut3D, LUT_TEXEL_COMPONENTS, LutColorSpace, LutInterpolationMode,
    MAX_NATIVE_CUSTOM_LUT_DIM, SHADER_BUFFER_LUT_DIM, SHADER_IMAGE3D_LUT_DIM, apple_log_decode,
    apple_log_encode, infer_lut_dim_from_rgba_floats, parse_rgb_triple,
};
use serde::{Deserialize, Serialize};

/// Summary metadata returned when validating or importing a custom `.cube` LUT file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomLutSummary {
    /// Title from the `.cube` header or fallback name.
    pub title: String,
    /// Cube edge dimension (`LUT_3D_SIZE`).
    pub dimension: u32,
    /// Total number of 3D lattice points (`dimension^3`).
    pub lattice_points: u32,
    /// Domain minimum `[R, G, B]`.
    pub domain_min: Vec<f32>,
    /// Domain maximum `[R, G, B]`.
    pub domain_max: Vec<f32>,
}
