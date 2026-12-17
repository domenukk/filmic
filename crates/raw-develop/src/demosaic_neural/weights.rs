//! Clean-room `FNNET v1` weight tensor validation, serialization, and calibrated default weights.

use thiserror::Error;

use crate::constants::{
    NEURAL_HIDDEN_CHANNELS, NEURAL_KERNEL_SIZE, NEURAL_MAX_WEIGHT_ABS, NEURAL_OUTPUT_HEADS,
    NEURAL_WEIGHTS_MAGIC, NEURAL_WEIGHTS_VERSION,
};

pub(super) const KERNEL_TAPS: usize = NEURAL_KERNEL_SIZE * NEURAL_KERNEL_SIZE;
pub(super) const CONV_TAP_STRIDE: usize = NEURAL_HIDDEN_CHANNELS * NEURAL_HIDDEN_CHANNELS;
const CONV_WEIGHT_COUNT: usize = KERNEL_TAPS * CONV_TAP_STRIDE;
const HEAD_WEIGHT_COUNT: usize = NEURAL_HIDDEN_CHANNELS * NEURAL_OUTPUT_HEADS;

const NEURAL_HIDDEN_U32: u32 = 8;
const NEURAL_KERNEL_U32: u32 = 3;
const NEURAL_HEADS_U32: u32 = 12;
const NEURAL_WEIGHT_COUNT_U32: u32 = 1_276;
const _: () = assert!(NEURAL_HIDDEN_U32 as usize == NEURAL_HIDDEN_CHANNELS);
const _: () = assert!(NEURAL_KERNEL_U32 as usize == NEURAL_KERNEL_SIZE);
const _: () = assert!(NEURAL_HEADS_U32 as usize == NEURAL_OUTPUT_HEADS);
const _: () = assert!(NEURAL_WEIGHT_COUNT_U32 as usize == NEURAL_DEMOSAIC_WEIGHT_COUNT);

/// Total scalar `f32` parameter count (`1,276` floats = `5,104` B) of `FNNET v1`.
pub const NEURAL_DEMOSAIC_WEIGHT_COUNT: usize = CONV_WEIGHT_COUNT
    + NEURAL_HIDDEN_CHANNELS
    + CONV_WEIGHT_COUNT
    + NEURAL_HIDDEN_CHANNELS
    + HEAD_WEIGHT_COUNT
    + NEURAL_OUTPUT_HEADS;

pub(super) const OFF_CONV1_W: usize = 0;
pub(super) const OFF_CONV1_B: usize = OFF_CONV1_W + CONV_WEIGHT_COUNT;
pub(super) const OFF_CONV2_W: usize = OFF_CONV1_B + NEURAL_HIDDEN_CHANNELS;
pub(super) const OFF_CONV2_B: usize = OFF_CONV2_W + CONV_WEIGHT_COUNT;
pub(super) const OFF_HEAD_W: usize = OFF_CONV2_B + NEURAL_HIDDEN_CHANNELS;
pub(super) const OFF_HEAD_B: usize = OFF_HEAD_W + HEAD_WEIGHT_COUNT;

const FNNET_MAGIC_LEN: usize = 8;
const FNNET_VERSION_OFF: usize = 8;
const FNNET_HIDDEN_OFF: usize = 12;
const FNNET_KERNEL_OFF: usize = 16;
const FNNET_HEADS_OFF: usize = 20;
const FNNET_COUNT_OFF: usize = 24;
const FNNET_HEADER_PREFIX_BYTES: usize = 28;
const FNNET_HEADER_BYTES: usize = 36;
const FNNET_TOTAL_BYTES: usize = FNNET_HEADER_BYTES + NEURAL_DEMOSAIC_WEIGHT_COUNT * 4;
const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_PRIME: u64 = 0x0000_0100_0000_01b3;

const CH_GREEN: usize = 1;
const CH_DIR_HV: usize = 3;
const CH_DIR_DIAG: usize = 4;
const CH_EDGE_MAG: usize = 5;
const CH_CHROMA_SPREAD: usize = 6;
pub(super) const CH_SIGMA_U: usize = 7;
pub(super) const KPN_CENTER_TAP: usize = 4;
const KPN_CARDINAL_TAPS: [usize; 4] = [1, 3, 5, 7];
const KPN_DIAGONAL_TAPS: [usize; 4] = [0, 2, 6, 8];
pub(super) const HEAD_RES_R: usize = 9;
pub(super) const HEAD_RES_G: usize = 10;
pub(super) const HEAD_RES_B: usize = 11;
const CONV2_DIR_GAIN: f32 = 0.5;
const CONV2_LAPLACIAN_GAIN: f32 = 0.35;
const HEAD_CENTER_BIAS: f32 = 1.9;
const HEAD_CARDINAL_BIAS: f32 = -0.35;
const HEAD_DIAGONAL_BIAS: f32 = -0.85;
const HEAD_AXIS_HV_GAIN: f32 = 2.4;
const HEAD_AXIS_DIAG_GAIN: f32 = 2.1;
const HEAD_EDGE_CENTER_GAIN: f32 = 3.0;
const HEAD_SIGMA_CENTER_GAIN: f32 = -18.0;
const HEAD_SIGMA_CARDINAL_GAIN: f32 = 22.0;
const HEAD_SIGMA_DIAGONAL_GAIN: f32 = 18.0;
const HEAD_RESIDUAL_RB_GAIN: f32 = -0.04;
const HEAD_RESIDUAL_G_GAIN: f32 = -0.02;

/// Validation failure returned by [`NeuralDemosaicWeights::from_bytes`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NeuralWeightsError {
    /// Input buffer length did not match the exact expected `.fnnet` byte count.
    #[error("invalid .fnnet byte length: got {actual}, expected {expected}")]
    InvalidLength {
        /// Actual supplied byte count.
        actual: usize,
        /// Exact required byte count.
        expected: usize,
    },
    /// Leading 8-byte magic did not match `FNNET001`.
    #[error("invalid .fnnet magic header")]
    InvalidMagic,
    /// Binary schema version is unsupported.
    #[error("unsupported .fnnet version {0} (expected {NEURAL_WEIGHTS_VERSION})")]
    UnsupportedVersion(u32),
    /// Network tensor dimensions do not match `(8, 3, 12, 1276)`.
    #[error(
        "incompatible .fnnet shape ({hidden}, {kernel}, {heads}, {count}), expected ({NEURAL_HIDDEN_CHANNELS}, {NEURAL_KERNEL_SIZE}, {NEURAL_OUTPUT_HEADS}, {NEURAL_DEMOSAIC_WEIGHT_COUNT})"
    )]
    InvalidShape {
        /// Encoded hidden channel count.
        hidden: u32,
        /// Encoded spatial kernel size.
        kernel: u32,
        /// Encoded output head count.
        heads: u32,
        /// Encoded total `f32` weight count.
        count: u32,
    },
    /// Header/payload checksum mismatch indicating corrupt bytes.
    #[error("corrupt .fnnet checksum: expected {expected:#018x}, computed {computed:#018x}")]
    ChecksumMismatch {
        /// Checksum encoded in the header.
        expected: u64,
        /// Recomputed FNV-1a-64 checksum.
        computed: u64,
    },
    /// One or more weights were non-finite (`NaN`/`Inf`) or exceeded [`NEURAL_MAX_WEIGHT_ABS`].
    #[error("invalid weight value at index {index}")]
    InvalidWeightValue {
        /// Zero-based index of the first invalid weight.
        index: usize,
    },
}

/// Validated compact `FNNET v1` weight tensor (`1,276` `f32`s = `5,104` B) shared identically by
/// `demosaic_neural.tmpl.wgsl` and the `wide::f32x8` CPU reference.
#[derive(Clone, Debug, PartialEq)]
pub struct NeuralDemosaicWeights {
    weights: Vec<f32>,
}

fn compute_fnnet_checksum(header_prefix: &[u8], payload: &[u8]) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    for &b in header_prefix.iter().chain(payload.iter()) {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

fn set_conv_weight(buf: &mut [f32], base: usize, tap: usize, in_c: usize, out_c: usize, val: f32) {
    buf[base + tap * CONV_TAP_STRIDE + in_c * NEURAL_HIDDEN_CHANNELS + out_c] = val;
}

fn set_head_weight(buf: &mut [f32], in_c: usize, out_h: usize, val: f32) {
    buf[OFF_HEAD_W + in_c * NEURAL_OUTPUT_HEADS + out_h] = val;
}

fn populate_default_head_weights(w: &mut [f32]) {
    w[OFF_HEAD_B + KPN_CENTER_TAP] = HEAD_CENTER_BIAS;
    for cardinal in KPN_CARDINAL_TAPS {
        w[OFF_HEAD_B + cardinal] = HEAD_CARDINAL_BIAS;
    }
    for diag in KPN_DIAGONAL_TAPS {
        w[OFF_HEAD_B + diag] = HEAD_DIAGONAL_BIAS;
    }
    set_head_weight(w, 0, 3, HEAD_AXIS_HV_GAIN);
    set_head_weight(w, 0, 5, HEAD_AXIS_HV_GAIN);
    set_head_weight(w, 1, 1, HEAD_AXIS_HV_GAIN);
    set_head_weight(w, 1, 7, HEAD_AXIS_HV_GAIN);
    set_head_weight(w, 2, 0, HEAD_AXIS_DIAG_GAIN);
    set_head_weight(w, 2, 8, HEAD_AXIS_DIAG_GAIN);
    set_head_weight(w, 3, 2, HEAD_AXIS_DIAG_GAIN);
    set_head_weight(w, 3, 6, HEAD_AXIS_DIAG_GAIN);

    set_head_weight(w, CH_EDGE_MAG, KPN_CENTER_TAP, HEAD_EDGE_CENTER_GAIN);
    set_head_weight(w, CH_SIGMA_U, KPN_CENTER_TAP, HEAD_SIGMA_CENTER_GAIN);
    for cardinal in KPN_CARDINAL_TAPS {
        set_head_weight(w, CH_SIGMA_U, cardinal, HEAD_SIGMA_CARDINAL_GAIN);
    }
    for diag in KPN_DIAGONAL_TAPS {
        set_head_weight(w, CH_SIGMA_U, diag, HEAD_SIGMA_DIAGONAL_GAIN);
    }
    set_head_weight(w, CH_DIR_DIAG, HEAD_RES_R, HEAD_RESIDUAL_RB_GAIN);
    set_head_weight(w, CH_DIR_DIAG, HEAD_RES_G, HEAD_RESIDUAL_G_GAIN);
    set_head_weight(w, CH_DIR_DIAG, HEAD_RES_B, HEAD_RESIDUAL_RB_GAIN);
}

impl NeuralDemosaicWeights {
    /// Returns the deterministic, offline, clean-room calibrated compact `FNNET v1` weights.
    #[must_use]
    pub fn builtin_default() -> Self {
        const GAUSS_3X3: [f32; KERNEL_TAPS] = [
            0.0625, 0.125, 0.0625, 0.125, 0.25, 0.125, 0.0625, 0.125, 0.0625,
        ];
        const LAPLACIAN_3X3: [f32; KERNEL_TAPS] = [
            -0.125, -0.125, -0.125, -0.125, 1.0, -0.125, -0.125, -0.125, -0.125,
        ];
        const HORIZ_3X3: [f32; KERNEL_TAPS] = [0.0, 0.0, 0.0, 0.25, 0.5, 0.25, 0.0, 0.0, 0.0];
        const VERT_3X3: [f32; KERNEL_TAPS] = [0.0, 0.25, 0.0, 0.0, 0.5, 0.0, 0.0, 0.25, 0.0];
        const DIAG1_3X3: [f32; KERNEL_TAPS] = [0.25, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.25];
        const DIAG2_3X3: [f32; KERNEL_TAPS] = [0.0, 0.0, 0.25, 0.0, 0.5, 0.0, 0.25, 0.0, 0.0];

        let mut w = vec![0.0_f32; NEURAL_DEMOSAIC_WEIGHT_COUNT];
        for tap in 0..KERNEL_TAPS {
            let g = GAUSS_3X3[tap];
            set_conv_weight(&mut w, OFF_CONV1_W, tap, CH_DIR_HV, 0, g);
            set_conv_weight(&mut w, OFF_CONV1_W, tap, CH_DIR_HV, 1, -g);
            set_conv_weight(&mut w, OFF_CONV1_W, tap, CH_DIR_DIAG, 2, g);
            set_conv_weight(&mut w, OFF_CONV1_W, tap, CH_DIR_DIAG, 3, -g);
            set_conv_weight(&mut w, OFF_CONV1_W, tap, CH_GREEN, 4, LAPLACIAN_3X3[tap]);
            set_conv_weight(&mut w, OFF_CONV1_W, tap, CH_EDGE_MAG, CH_EDGE_MAG, g);
            set_conv_weight(
                &mut w,
                OFF_CONV1_W,
                tap,
                CH_CHROMA_SPREAD,
                CH_CHROMA_SPREAD,
                g,
            );
            set_conv_weight(&mut w, OFF_CONV1_W, tap, CH_SIGMA_U, CH_SIGMA_U, g);

            set_conv_weight(
                &mut w,
                OFF_CONV2_W,
                tap,
                0,
                0,
                CONV2_DIR_GAIN * HORIZ_3X3[tap],
            );
            set_conv_weight(
                &mut w,
                OFF_CONV2_W,
                tap,
                1,
                1,
                CONV2_DIR_GAIN * VERT_3X3[tap],
            );
            set_conv_weight(
                &mut w,
                OFF_CONV2_W,
                tap,
                2,
                2,
                CONV2_DIR_GAIN * DIAG1_3X3[tap],
            );
            set_conv_weight(
                &mut w,
                OFF_CONV2_W,
                tap,
                3,
                3,
                CONV2_DIR_GAIN * DIAG2_3X3[tap],
            );
            set_conv_weight(&mut w, OFF_CONV2_W, tap, 4, 4, CONV2_LAPLACIAN_GAIN * g);
            set_conv_weight(
                &mut w,
                OFF_CONV2_W,
                tap,
                CH_EDGE_MAG,
                CH_EDGE_MAG,
                CONV2_DIR_GAIN * g,
            );
            set_conv_weight(
                &mut w,
                OFF_CONV2_W,
                tap,
                CH_CHROMA_SPREAD,
                CH_CHROMA_SPREAD,
                CONV2_DIR_GAIN * g,
            );
            set_conv_weight(
                &mut w,
                OFF_CONV2_W,
                tap,
                CH_SIGMA_U,
                CH_SIGMA_U,
                CONV2_DIR_GAIN * g,
            );
        }

        populate_default_head_weights(&mut w);
        Self { weights: w }
    }

    /// Flat read-only slice of all `1,276` `f32` network weights for direct GPU upload.
    #[must_use]
    pub fn as_f32_slice(&self) -> &[f32] {
        &self.weights
    }

    /// Constructs a validated [`NeuralDemosaicWeights`] from raw `f32` parameters.
    ///
    /// # Errors
    ///
    /// Returns [`NeuralWeightsError`] if the slice length is wrong or any weight is non-finite or
    /// exceeds [`NEURAL_MAX_WEIGHT_ABS`].
    pub fn from_f32_slice(slice: &[f32]) -> Result<Self, NeuralWeightsError> {
        if slice.len() != NEURAL_DEMOSAIC_WEIGHT_COUNT {
            if let Ok(count) = u32::try_from(slice.len()) {
                return Err(NeuralWeightsError::InvalidShape {
                    hidden: NEURAL_HIDDEN_U32,
                    kernel: NEURAL_KERNEL_U32,
                    heads: NEURAL_HEADS_U32,
                    count,
                });
            }
            return Err(NeuralWeightsError::InvalidLength {
                actual: slice.len(),
                expected: NEURAL_DEMOSAIC_WEIGHT_COUNT,
            });
        }
        for (index, &val) in slice.iter().enumerate() {
            if !val.is_finite() || val.abs() > NEURAL_MAX_WEIGHT_ABS {
                return Err(NeuralWeightsError::InvalidWeightValue { index });
            }
        }
        Ok(Self {
            weights: slice.to_vec(),
        })
    }

    /// Serializes these weights into the strongly-typed `.fnnet` binary container format.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut header_prefix = Vec::with_capacity(FNNET_HEADER_PREFIX_BYTES);
        header_prefix.extend_from_slice(&NEURAL_WEIGHTS_MAGIC);
        header_prefix.extend_from_slice(&NEURAL_WEIGHTS_VERSION.to_le_bytes());
        header_prefix.extend_from_slice(&NEURAL_HIDDEN_U32.to_le_bytes());
        header_prefix.extend_from_slice(&NEURAL_KERNEL_U32.to_le_bytes());
        header_prefix.extend_from_slice(&NEURAL_HEADS_U32.to_le_bytes());
        header_prefix.extend_from_slice(&NEURAL_WEIGHT_COUNT_U32.to_le_bytes());
        let mut payload = Vec::with_capacity(NEURAL_DEMOSAIC_WEIGHT_COUNT * 4);
        for &val in &self.weights {
            payload.extend_from_slice(&val.to_le_bytes());
        }
        let checksum = compute_fnnet_checksum(&header_prefix, &payload);
        let mut out = Vec::with_capacity(FNNET_TOTAL_BYTES);
        out.extend_from_slice(&header_prefix);
        out.extend_from_slice(&checksum.to_le_bytes());
        out.extend_from_slice(&payload);
        out
    }

    /// Parses and strictly validates an external `.fnnet` binary weight pack.
    ///
    /// Fails loudly on wrong length, bad magic, unsupported version, shape mismatch, checksum
    /// corruption, or non-finite / out-of-range weights.
    ///
    /// # Errors
    ///
    /// Returns [`NeuralWeightsError`] describing the exact structural or integrity violation.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, NeuralWeightsError> {
        if bytes.len() != FNNET_TOTAL_BYTES {
            return Err(NeuralWeightsError::InvalidLength {
                actual: bytes.len(),
                expected: FNNET_TOTAL_BYTES,
            });
        }
        if bytes[..FNNET_MAGIC_LEN] != NEURAL_WEIGHTS_MAGIC {
            return Err(NeuralWeightsError::InvalidMagic);
        }
        let read_u32 = |off: usize| -> u32 {
            u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
        };
        let version = read_u32(FNNET_VERSION_OFF);
        if version != NEURAL_WEIGHTS_VERSION {
            return Err(NeuralWeightsError::UnsupportedVersion(version));
        }
        let hidden = read_u32(FNNET_HIDDEN_OFF);
        let kernel = read_u32(FNNET_KERNEL_OFF);
        let heads = read_u32(FNNET_HEADS_OFF);
        let count = read_u32(FNNET_COUNT_OFF);
        if hidden != NEURAL_HIDDEN_U32
            || kernel != NEURAL_KERNEL_U32
            || heads != NEURAL_HEADS_U32
            || count != NEURAL_WEIGHT_COUNT_U32
        {
            return Err(NeuralWeightsError::InvalidShape {
                hidden,
                kernel,
                heads,
                count,
            });
        }
        let expected = u64::from_le_bytes([
            bytes[FNNET_HEADER_PREFIX_BYTES],
            bytes[FNNET_HEADER_PREFIX_BYTES + 1],
            bytes[FNNET_HEADER_PREFIX_BYTES + 2],
            bytes[FNNET_HEADER_PREFIX_BYTES + 3],
            bytes[FNNET_HEADER_PREFIX_BYTES + 4],
            bytes[FNNET_HEADER_PREFIX_BYTES + 5],
            bytes[FNNET_HEADER_PREFIX_BYTES + 6],
            bytes[FNNET_HEADER_PREFIX_BYTES + 7],
        ]);
        let payload = &bytes[FNNET_HEADER_BYTES..];
        let computed = compute_fnnet_checksum(&bytes[..FNNET_HEADER_PREFIX_BYTES], payload);
        if expected != computed {
            return Err(NeuralWeightsError::ChecksumMismatch { expected, computed });
        }
        let mut weights = Vec::with_capacity(NEURAL_DEMOSAIC_WEIGHT_COUNT);
        for (index, chunk) in payload.as_chunks::<4>().0.iter().enumerate() {
            let val = f32::from_le_bytes(*chunk);
            if !val.is_finite() || val.abs() > NEURAL_MAX_WEIGHT_ABS {
                return Err(NeuralWeightsError::InvalidWeightValue { index });
            }
            weights.push(val);
        }
        Ok(Self { weights })
    }
}
