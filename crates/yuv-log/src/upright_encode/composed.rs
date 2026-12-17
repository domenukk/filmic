//! Composed fixed-point camera `Y'CbCr` -> encoder `Y'CbCr` `wide::i32x8` SIMD row encoder over
//! pre-gathered [`UprightYuv420`] planes.

use wide::i32x8;

use super::{
    ChromaRowMut, YuvRowEncoder,
    weights::{
        CHROMA_OFFSET, CHROMA_OFFSET_10BIT, COLOR_COMPONENT_MAX_10BIT, EncodedSample, FP_SHIFT,
        LUMA_OFFSET_10BIT, P010_BIT_SHIFT, P010_BYTES_PER_SAMPLE, SIMD_LANES, U_LOG_WEIGHTS,
        U_SDR_WEIGHTS, UV_MAX, UV_MIN, V_LOG_WEIGHTS, V_SDR_WEIGHTS, Y_LOG_WEIGHTS, Y_MAX, Y_MIN,
        Y_OFFSET, Y_SDR_WEIGHTS, YuvWeights, saturate_u8, saturate_u16, write_block, write_sample,
    },
};
use crate::{
    UprightYuv420, YuvLogError, YuvSampleFormat,
    yuv420_decode::{U_TO_B_FP, U_TO_G_FP, V_TO_G_FP, V_TO_R_FP},
};

const COEF_SHIFT: i32 = 12;
const COEF_ROUND: i32 = 1 << (COEF_SHIFT - 1);
const COEF_ONE: f64 = (1 << COEF_SHIFT) as f64;
pub(super) const DECODE_ONE: f64 = 65_536.0;
pub(super) const WEIGHT_ONE: f64 = (1 << FP_SHIFT) as f64;
pub(super) const WIDEN_10BIT: f64 = 1023.0 / 255.0;
pub(super) const SEGMENT_SAMPLES: usize = 256;
const SEGMENT_BYTES: usize = SEGMENT_SAMPLES * P010_BYTES_PER_SAMPLE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Composed {
    pub(super) cy: i16,
    cu: i16,
    cv: i16,
    bias: i32,
    min: i16,
    max: i16,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "every composed coefficient is below 8 in magnitude, far inside i16 at COEF_SHIFT"
)]
const fn to_fixed(value: f64) -> i16 {
    let scaled = value * COEF_ONE;
    (if scaled < 0.0 {
        scaled - 0.5
    } else {
        scaled + 0.5
    }) as i16
}

impl Composed {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "output code ranges (at most 0..=1023) fit losslessly in i16"
    )]
    const fn new(weights: YuvWeights, widen: f64, offset: i32, min: i32, max: i32) -> Self {
        let scale = widen / WEIGHT_ONE;
        let (r, g, b) = (weights.r as f64, weights.g as f64, weights.b as f64);
        let v_to_r = V_TO_R_FP as f64 / DECODE_ONE;
        let u_to_g = U_TO_G_FP as f64 / DECODE_ONE;
        let v_to_g = V_TO_G_FP as f64 / DECODE_ONE;
        let u_to_b = U_TO_B_FP as f64 / DECODE_ONE;
        Self {
            cy: to_fixed(scale * (r + g + b)),
            cu: to_fixed(scale * (b * u_to_b - g * u_to_g)),
            cv: to_fixed(scale * (r * v_to_r - g * v_to_g)),
            bias: offset << COEF_SHIFT,
            min: min as i16,
            max: max as i16,
        }
    }

    #[inline]
    pub(super) fn apply(self, y: u8, cb: u8, cr: u8) -> i32 {
        let acc = i32::from(self.cy) * i32::from(y)
            + i32::from(self.cu) * (i32::from(cb) - CHROMA_OFFSET)
            + i32::from(self.cv) * (i32::from(cr) - CHROMA_OFFSET)
            + self.bias;
        ((acc + COEF_ROUND) >> COEF_SHIFT).clamp(i32::from(self.min), i32::from(self.max))
    }

    #[inline]
    fn apply_lanes(self, y: i32x8, cb: i32x8, cr: i32x8) -> [i32; SIMD_LANES] {
        let offset = i32x8::splat(CHROMA_OFFSET);
        let acc = i32x8::splat(i32::from(self.cy)) * y
            + i32x8::splat(i32::from(self.cu)) * (cb - offset)
            + i32x8::splat(i32::from(self.cv)) * (cr - offset)
            + i32x8::splat(self.bias);
        ((acc + i32x8::splat(COEF_ROUND)) >> COEF_SHIFT)
            .max(i32x8::splat(i32::from(self.min)))
            .min(i32x8::splat(i32::from(self.max)))
            .to_array()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ComposedMatrix {
    pub(super) y: Composed,
    pub(super) u: Composed,
    pub(super) v: Composed,
}

const SDR_MATRIX: ComposedMatrix = ComposedMatrix {
    y: Composed::new(Y_SDR_WEIGHTS, 1.0, Y_OFFSET, Y_MIN, Y_MAX),
    u: Composed::new(U_SDR_WEIGHTS, 1.0, CHROMA_OFFSET, UV_MIN, UV_MAX),
    v: Composed::new(V_SDR_WEIGHTS, 1.0, CHROMA_OFFSET, UV_MIN, UV_MAX),
};

const LOG_MATRIX: ComposedMatrix = ComposedMatrix {
    y: Composed::new(
        Y_LOG_WEIGHTS,
        WIDEN_10BIT,
        LUMA_OFFSET_10BIT,
        0,
        COLOR_COMPONENT_MAX_10BIT,
    ),
    u: Composed::new(
        U_LOG_WEIGHTS,
        WIDEN_10BIT,
        CHROMA_OFFSET_10BIT,
        0,
        COLOR_COMPONENT_MAX_10BIT,
    ),
    v: Composed::new(
        V_LOG_WEIGHTS,
        WIDEN_10BIT,
        CHROMA_OFFSET_10BIT,
        0,
        COLOR_COMPONENT_MAX_10BIT,
    ),
};

impl ComposedMatrix {
    pub(super) const fn of(format: YuvSampleFormat) -> Self {
        match format {
            YuvSampleFormat::Sdr8 => SDR_MATRIX,
            YuvSampleFormat::Log10 => LOG_MATRIX,
        }
    }
}

#[inline]
fn encode_value(format: YuvSampleFormat, value: i32) -> EncodedSample {
    match format {
        YuvSampleFormat::Sdr8 => EncodedSample::Sdr8(saturate_u8(value)),
        YuvSampleFormat::Log10 => {
            EncodedSample::Log10((saturate_u16(value) << P010_BIT_SHIFT).to_le_bytes())
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct LumaSource<'a> {
    pub(super) y: &'a [u8],
    pub(super) cb: &'a [u8],
    pub(super) cr: &'a [u8],
    pub(super) subsampled: bool,
}

impl LumaSource<'_> {
    fn segment(self, x0: usize, x1: usize) -> Self {
        let (c0, c1) = if self.subsampled {
            (x0 / 2, x1.div_ceil(2))
        } else {
            (x0, x1)
        };
        Self {
            y: &self.y[x0..x1],
            cb: &self.cb[c0..c1],
            cr: &self.cr[c0..c1],
            subsampled: self.subsampled,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ChromaSource<'a> {
    pub(super) cb: &'a [u8],
    pub(super) cr: &'a [u8],
    pub(super) step: usize,
    pub(super) cols: usize,
}

impl ChromaSource<'_> {
    fn segment(self, c0: usize, c1: usize) -> Self {
        Self {
            cb: &self.cb[c0 * self.step..],
            cr: &self.cr[c0 * self.step..],
            step: self.step,
            cols: c1 - c0,
        }
    }
}

#[derive(Debug)]
pub(super) enum PackedChroma<'a> {
    Pairs { out: &'a mut [u8], cr_first: bool },
    Planar { cb: &'a mut [u8], cr: &'a mut [u8] },
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped output codes fit losslessly in u8 (Sdr8) or 10-bit u16 (Log10)"
)]
pub(super) fn encode_luma_packed(
    m: Composed,
    format: YuvSampleFormat,
    src: LumaSource<'_>,
    out: &mut [u8],
) {
    let bps = format.bytes_per_sample();
    let max_samples = src.y.len().min(out.len() / bps);
    let simd_blocks = max_samples / SIMD_LANES;
    for blk in 0..simd_blocks {
        let base = blk * SIMD_LANES;
        let y_v = i32x8::from(std::array::from_fn(|l| i32::from(src.y[base + l])));
        let blue_chroma = i32x8::from(std::array::from_fn(|l| {
            let c = if src.subsampled {
                usize::midpoint(base, l)
            } else {
                base + l
            };
            i32::from(src.cb[c])
        }));
        let red_chroma = i32x8::from(std::array::from_fn(|l| {
            let c = if src.subsampled {
                usize::midpoint(base, l)
            } else {
                base + l
            };
            i32::from(src.cr[c])
        }));
        let vals = m.apply_lanes(y_v, blue_chroma, red_chroma);
        match format {
            YuvSampleFormat::Sdr8 => {
                for (l, &val) in vals.iter().enumerate() {
                    out[base + l] = val as u8;
                }
            }
            YuvSampleFormat::Log10 => {
                for (l, &val) in vals.iter().enumerate() {
                    let le = ((val as u16) << P010_BIT_SHIFT).to_le_bytes();
                    let off = (base + l) * P010_BYTES_PER_SAMPLE;
                    out[off] = le[0];
                    out[off + 1] = le[1];
                }
            }
        }
    }
    for x in (simd_blocks * SIMD_LANES)..src.y.len() {
        let c = if src.subsampled { x / 2 } else { x };
        let value = m.apply(src.y[x], src.cb[c], src.cr[c]);
        write_sample(out, x * bps, encode_value(format, value));
    }
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped output codes fit losslessly in u8 (Sdr8) or 10-bit u16 (Log10)"
)]
fn write_chroma_simd_block(
    out: &mut PackedChroma<'_>,
    format: YuvSampleFormat,
    base: usize,
    u_vals: [i32; SIMD_LANES],
    v_vals: [i32; SIMD_LANES],
) {
    match (out, format) {
        (PackedChroma::Pairs { out, cr_first }, YuvSampleFormat::Sdr8) => {
            for l in 0..SIMD_LANES {
                let (a, b) = if *cr_first {
                    (v_vals[l] as u8, u_vals[l] as u8)
                } else {
                    (u_vals[l] as u8, v_vals[l] as u8)
                };
                let off = (base + l) * 2;
                out[off] = a;
                out[off + 1] = b;
            }
        }
        (PackedChroma::Pairs { out, cr_first }, YuvSampleFormat::Log10) => {
            for l in 0..SIMD_LANES {
                let u_le = ((u_vals[l] as u16) << P010_BIT_SHIFT).to_le_bytes();
                let v_le = ((v_vals[l] as u16) << P010_BIT_SHIFT).to_le_bytes();
                let (first, second) = if *cr_first {
                    (v_le, u_le)
                } else {
                    (u_le, v_le)
                };
                let off = (base + l) * 4;
                out[off..off + 2].copy_from_slice(&first);
                out[off + 2..off + 4].copy_from_slice(&second);
            }
        }
        (PackedChroma::Planar { cb, cr }, YuvSampleFormat::Sdr8) => {
            for l in 0..SIMD_LANES {
                cb[base + l] = u_vals[l] as u8;
                cr[base + l] = v_vals[l] as u8;
            }
        }
        (PackedChroma::Planar { cb, cr }, YuvSampleFormat::Log10) => {
            for l in 0..SIMD_LANES {
                let off = (base + l) * P010_BYTES_PER_SAMPLE;
                cb[off..off + 2]
                    .copy_from_slice(&((u_vals[l] as u16) << P010_BIT_SHIFT).to_le_bytes());
                cr[off..off + 2]
                    .copy_from_slice(&((v_vals[l] as u16) << P010_BIT_SHIFT).to_le_bytes());
            }
        }
    }
}

pub(super) fn encode_chroma_packed(
    matrix: &ComposedMatrix,
    format: YuvSampleFormat,
    src: ChromaSource<'_>,
    mut out: PackedChroma<'_>,
) {
    let bps = format.bytes_per_sample();
    let cap_cols = match &out {
        PackedChroma::Pairs { out, .. } => out.len() / (2 * bps),
        PackedChroma::Planar { cb, cr } => (cb.len() / bps).min(cr.len() / bps),
    };
    let simd_blocks = src.cols.min(cap_cols) / SIMD_LANES;
    for blk in 0..simd_blocks {
        let base = blk * SIMD_LANES;
        let blue_chroma = i32x8::from(std::array::from_fn(|l| {
            i32::from(src.cb[(base + l) * src.step])
        }));
        let red_chroma = i32x8::from(std::array::from_fn(|l| {
            i32::from(src.cr[(base + l) * src.step])
        }));
        let u_vals = matrix.u.apply_lanes(i32x8::ZERO, blue_chroma, red_chroma);
        let v_vals = matrix.v.apply_lanes(i32x8::ZERO, blue_chroma, red_chroma);
        write_chroma_simd_block(&mut out, format, base, u_vals, v_vals);
    }
    for i in (simd_blocks * SIMD_LANES)..src.cols {
        let (cb, cr) = (src.cb[i * src.step], src.cr[i * src.step]);
        let u = encode_value(format, matrix.u.apply(0, cb, cr));
        let v = encode_value(format, matrix.v.apply(0, cb, cr));
        match &mut out {
            PackedChroma::Pairs { out, cr_first } => {
                let (first, second) = if *cr_first { (v, u) } else { (u, v) };
                write_sample(out, 2 * i * bps, first);
                write_sample(out, (2 * i + 1) * bps, second);
            }
            PackedChroma::Planar { cb, cr } => {
                write_sample(cb, i * bps, u);
                write_sample(cr, i * bps, v);
            }
        }
    }
}

/// Safe `wide::i32x8` [`YuvRowEncoder`] converting gathered [`UprightYuv420`] camera planes into
/// BT.709 `Sdr8` or 10-bit `P010` `Log10` output via a single composed fixed-point matrix.
#[derive(Debug)]
pub struct UprightYuvEncoder<'a> {
    frame: &'a UprightYuv420,
    format: YuvSampleFormat,
    matrix: ComposedMatrix,
}

impl<'a> UprightYuvEncoder<'a> {
    /// Validates `frame` dimensions and backing plane lengths and constructs an encoder.
    ///
    /// # Errors
    ///
    /// Returns [`YuvLogError::InvalidDimensions`] if `frame.width` or `frame.height` is zero or
    /// overflows `usize`, and [`YuvLogError::BufferMismatch`] if `y`, `u`, or `v` is undersized.
    pub fn new(frame: &'a UprightYuv420, format: YuvSampleFormat) -> Result<Self, YuvLogError> {
        if frame.width == 0 || frame.height == 0 {
            return Err(YuvLogError::InvalidDimensions(format!(
                "upright YUV frame dimensions must be positive ({}x{})",
                frame.width, frame.height
            )));
        }
        let y_req = frame.width.checked_mul(frame.height).ok_or_else(|| {
            YuvLogError::InvalidDimensions("upright YUV luma size overflow".to_owned())
        })?;
        let c_req = frame
            .chroma_width()
            .checked_mul(frame.chroma_height())
            .ok_or_else(|| {
                YuvLogError::InvalidDimensions("upright YUV chroma size overflow".to_owned())
            })?;
        if frame.y.len() < y_req || frame.u.len() < c_req || frame.v.len() < c_req {
            return Err(YuvLogError::BufferMismatch(format!(
                "upright YUV buffers (y={}, u={}, v={}) shorter than required (y={y_req}, c={c_req})",
                frame.y.len(),
                frame.u.len(),
                frame.v.len()
            )));
        }
        Ok(Self {
            frame,
            format,
            matrix: ComposedMatrix::of(format),
        })
    }

    fn luma_source(&self, dy: usize) -> LumaSource<'a> {
        let frame = self.frame;
        let (width, cw) = (frame.width, frame.chroma_width());
        let c_row = if frame.chroma_subsampled { dy / 2 } else { dy };
        LumaSource {
            y: &frame.y[dy * width..(dy + 1) * width],
            cb: &frame.u[c_row * cw..(c_row + 1) * cw],
            cr: &frame.v[c_row * cw..(c_row + 1) * cw],
            subsampled: frame.chroma_subsampled,
        }
    }

    fn chroma_source(&self, uv_row: usize) -> ChromaSource<'a> {
        let frame = self.frame;
        let cw = frame.chroma_width();
        let (c_row, step) = if frame.chroma_subsampled {
            (uv_row, 1)
        } else {
            (uv_row * 2, 2)
        };
        ChromaSource {
            cb: &frame.u[c_row * cw..(c_row + 1) * cw],
            cr: &frame.v[c_row * cw..(c_row + 1) * cw],
            step,
            cols: frame.width.div_ceil(2),
        }
    }

    fn scatter_chroma(
        &self,
        src: ChromaSource<'_>,
        mut write: impl FnMut(usize, usize, &[u8], &[u8]),
    ) {
        let bps = self.format.bytes_per_sample();
        let (mut cb, mut cr) = ([0_u8; SEGMENT_BYTES], [0_u8; SEGMENT_BYTES]);
        for c0 in (0..src.cols).step_by(SEGMENT_SAMPLES) {
            let c1 = (c0 + SEGMENT_SAMPLES).min(src.cols);
            let len = (c1 - c0) * bps;
            encode_chroma_packed(
                &self.matrix,
                self.format,
                src.segment(c0, c1),
                PackedChroma::Planar {
                    cb: &mut cb[..len],
                    cr: &mut cr[..len],
                },
            );
            write(c0, c1 - c0, &cb[..len], &cr[..len]);
        }
    }
}

impl YuvRowEncoder for UprightYuvEncoder<'_> {
    fn dst_w(&self) -> usize {
        self.frame.width
    }

    fn dst_h(&self) -> usize {
        self.frame.height
    }

    fn format(&self) -> YuvSampleFormat {
        self.format
    }

    fn luma_row(&self, dy: usize, row: &mut [u8], pixel_stride: usize) {
        let (format, bps) = (self.format, self.format.bytes_per_sample());
        let src = self.luma_source(dy);
        let width = src.y.len();
        let mut segment = [0_u8; SEGMENT_BYTES];
        if pixel_stride == bps
            && let Some(out) = row.get_mut(..width * bps)
        {
            for x0 in (0..width).step_by(SEGMENT_SAMPLES) {
                let x1 = (x0 + SEGMENT_SAMPLES).min(width);
                let byte_len = (x1 - x0) * bps;
                let packed = &mut segment[..byte_len];
                encode_luma_packed(self.matrix.y, format, src.segment(x0, x1), packed);
                out[x0 * bps..x0 * bps + byte_len].copy_from_slice(packed);
            }
            return;
        }
        for x0 in (0..width).step_by(SEGMENT_SAMPLES) {
            let x1 = (x0 + SEGMENT_SAMPLES).min(width);
            let packed = &mut segment[..(x1 - x0) * bps];
            encode_luma_packed(self.matrix.y, format, src.segment(x0, x1), packed);
            write_block(row, x0 * pixel_stride, pixel_stride, bps, packed, x1 - x0);
        }
    }

    fn chroma_row(&self, uv_row: usize, out: ChromaRowMut<'_>) {
        const CHROMA_PAIR_SEGMENT_BYTES: usize = SEGMENT_SAMPLES * 2 * P010_BYTES_PER_SAMPLE;
        let (format, bps) = (self.format, self.format.bytes_per_sample());
        let src = self.chroma_source(uv_row);
        match out {
            ChromaRowMut::Interleaved(row, placement) => {
                if let Some(cr_first) = placement.packed_pair_order(bps) {
                    let base = placement.u_offset.min(placement.v_offset);
                    if let Some(pairs) = row.get_mut(base..base + src.cols * 2 * bps) {
                        let mut segment = [0_u8; CHROMA_PAIR_SEGMENT_BYTES];
                        for c0 in (0..src.cols).step_by(SEGMENT_SAMPLES) {
                            let c1 = (c0 + SEGMENT_SAMPLES).min(src.cols);
                            let byte_len = (c1 - c0) * 2 * bps;
                            let packed = &mut segment[..byte_len];
                            encode_chroma_packed(
                                &self.matrix,
                                format,
                                src.segment(c0, c1),
                                PackedChroma::Pairs {
                                    out: packed,
                                    cr_first,
                                },
                            );
                            let dst_off = c0 * 2 * bps;
                            pairs[dst_off..dst_off + byte_len].copy_from_slice(packed);
                        }
                        return;
                    }
                }
                self.scatter_chroma(src, |c0, cols, cb, cr| {
                    let (u_stride, v_stride) = (placement.u_pixel_stride, placement.v_pixel_stride);
                    write_block(
                        row,
                        placement.u_offset + c0 * u_stride,
                        u_stride,
                        bps,
                        cb,
                        cols,
                    );
                    write_block(
                        row,
                        placement.v_offset + c0 * v_stride,
                        v_stride,
                        bps,
                        cr,
                        cols,
                    );
                });
            }
            ChromaRowMut::Planar {
                u,
                v,
                u_pixel_stride,
                v_pixel_stride,
            } => {
                let len = src.cols * bps;
                if u_pixel_stride == bps
                    && v_pixel_stride == bps
                    && u.len() >= len
                    && v.len() >= len
                {
                    encode_chroma_packed(
                        &self.matrix,
                        format,
                        src,
                        PackedChroma::Planar {
                            cb: &mut u[..len],
                            cr: &mut v[..len],
                        },
                    );
                    return;
                }
                self.scatter_chroma(src, |c0, cols, cb, cr| {
                    write_block(u, c0 * u_pixel_stride, u_pixel_stride, bps, cb, cols);
                    write_block(v, c0 * v_pixel_stride, v_pixel_stride, bps, cr, cols);
                });
            }
        }
    }
}
