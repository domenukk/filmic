//! ITU-T T.81 quantization matrices, zig-zag scan tables, and folded AAN FDCT scale factors.

use wide::f32x8;

use crate::constants::{MAX_JPEG_QUALITY, MIN_JPEG_QUALITY};

/// Side length of an `8×8` DCT block.
pub(super) const BLOCK_DIM: usize = 8;
/// Total sample/coefficient count in an `8×8` DCT block (`64`).
pub(super) const BLOCK_LEN: usize = BLOCK_DIM * BLOCK_DIM;
/// Side length in pixels of a `4:2:0` Minimum Coded Unit (`16×16`).
pub(super) const MCU_420_DIM: usize = 16;

const QUALITY_PIVOT: u32 = 50;
const LOW_QUALITY_NUMERATOR: u32 = 5_000;
const HIGH_QUALITY_BASE: u32 = 200;
const SCALE_PERCENT_ROUND: u32 = 50;
const SCALE_PERCENT_DIVISOR: u32 = 100;
const MIN_QUANT_VALUE: u32 = 1;
const MAX_BASELINE_QUANT_VALUE: u32 = 255;
const FDCT_2D_DIVISOR: f32 = 8.0;

/// ITU-T T.81 Annex K Table K.1 luminance quantization matrix in natural row-major `8×8` order.
const BASE_LUMA_QUANT_NATURAL: [u8; BLOCK_LEN] = [
    16, 11, 10, 16, 24, 40, 51, 61, //
    12, 12, 14, 19, 26, 58, 60, 55, //
    14, 13, 16, 24, 40, 57, 69, 56, //
    14, 17, 22, 29, 51, 87, 80, 62, //
    18, 22, 37, 56, 68, 109, 103, 77, //
    24, 35, 55, 64, 81, 104, 113, 92, //
    49, 64, 78, 87, 103, 121, 120, 101, //
    72, 92, 95, 98, 112, 100, 103, 99,
];

/// Shadow-preserving chrominance quantization matrix in natural row-major `8×8` order.
///
/// Low-frequency chroma DC and first AC rings use finer divisors than ITU-T T.81 Annex K Table K.2
/// (`8/9/13` vs `17/18/24`) so `4:2:0` dark neutral shadows preserve smooth tint transitions and
/// fine film grain instead of snapping whole `16×16` blocks to ±1 `Cb`/`Cr` magenta/olive steps.
const BASE_CHROMA_QUANT_NATURAL: [u8; BLOCK_LEN] = [
    8, 9, 13, 28, 72, 99, 99, 99, //
    9, 11, 14, 40, 88, 99, 99, 99, //
    13, 14, 28, 66, 99, 99, 99, 99, //
    28, 40, 66, 99, 99, 99, 99, 99, //
    72, 88, 99, 99, 99, 99, 99, 99, //
    99, 99, 99, 99, 99, 99, 99, 99, //
    99, 99, 99, 99, 99, 99, 99, 99, //
    99, 99, 99, 99, 99, 99, 99, 99,
];

/// Maps each zig-zag position `0..64` to its natural row-major index `row * 8 + col`.
pub(super) const NATURAL_INDEX_AT_ZIGZAG: [usize; BLOCK_LEN] = [
    0, 1, 8, 16, 9, 2, 3, 10, //
    17, 24, 32, 25, 18, 11, 4, 5, //
    12, 19, 26, 33, 40, 48, 41, 34, //
    27, 20, 13, 6, 7, 14, 21, 28, //
    35, 42, 49, 56, 57, 50, 43, 36, //
    29, 22, 15, 23, 30, 37, 44, 51, //
    58, 59, 52, 45, 38, 31, 39, 46, //
    53, 60, 61, 54, 47, 55, 62, 63,
];

/// 1D Arai-Agui-Nakajima (AAN) FDCT output scale factors: `a_0 = 1.0`,
/// `a_k = cos(k * pi / 16) * sqrt(2)` for `k = 1..7`.
const AAN_SCALE_FACTORS: [f32; BLOCK_DIM] = [
    1.0,
    1.387_039_8,
    1.306_563,
    1.175_875_6,
    1.0,
    0.785_694_96,
    0.541_196_1,
    0.275_899_38,
];

/// Pre-scaled quantization tables for one component (luminance or chrominance).
#[derive(Debug, Clone, Copy)]
pub(super) struct QuantTablePair {
    /// 8-bit `DQT` payload in zig-zag order (`0..64`).
    pub(super) dqt_zigzag: [u8; BLOCK_LEN],
    /// Reciprocal multipliers `1.0 / (q[row, col] * aan[row] * aan[col] * 8.0)` organized by
    /// horizontal frequency column `u` (`0..8`), with SIMD lanes `v = 0..8` matching transposed
    /// 2D AAN FDCT output `cols[u] = [F(0, u), ..., F(7, u)]`.
    pub(super) inv_scaled_cols: [f32x8; BLOCK_DIM],
}

impl QuantTablePair {
    #[must_use]
    fn from_base(base_natural: &[u8; BLOCK_LEN], quality: u8) -> Self {
        let q = u32::from(quality.clamp(MIN_JPEG_QUALITY, MAX_JPEG_QUALITY));
        let scale = if q < QUALITY_PIVOT {
            LOW_QUALITY_NUMERATOR / q
        } else {
            HIGH_QUALITY_BASE.saturating_sub(q * 2)
        };

        let mut natural_q = [1_u8; BLOCK_LEN];
        for (slot, &base_val) in natural_q.iter_mut().zip(base_natural.iter()) {
            let scaled =
                (u32::from(base_val) * scale + SCALE_PERCENT_ROUND) / SCALE_PERCENT_DIVISOR;
            let clamped = scaled.clamp(MIN_QUANT_VALUE, MAX_BASELINE_QUANT_VALUE);
            *slot = u8::try_from(clamped).unwrap_or(u8::MAX);
        }

        let mut dqt_zigzag = [1_u8; BLOCK_LEN];
        for (z_idx, &nat_idx) in NATURAL_INDEX_AT_ZIGZAG.iter().enumerate() {
            dqt_zigzag[z_idx] = natural_q[nat_idx];
        }

        let inv_scaled_cols = std::array::from_fn(|col_u| {
            let col_scale = AAN_SCALE_FACTORS[col_u];
            let lanes: [f32; BLOCK_DIM] = std::array::from_fn(|row_v| {
                let q_val = f32::from(natural_q[row_v * BLOCK_DIM + col_u]);
                1.0 / (q_val * AAN_SCALE_FACTORS[row_v] * col_scale * FDCT_2D_DIVISOR)
            });
            f32x8::from_array(lanes)
        });

        Self {
            dqt_zigzag,
            inv_scaled_cols,
        }
    }

    /// Builds the `(luma, chroma)` quantization table pair for `quality` (`1..=100`).
    #[must_use]
    pub(super) fn luma_and_chroma(quality: u8) -> (Self, Self) {
        (
            Self::from_base(&BASE_LUMA_QUANT_NATURAL, quality),
            Self::from_base(&BASE_CHROMA_QUANT_NATURAL, quality),
        )
    }
}
