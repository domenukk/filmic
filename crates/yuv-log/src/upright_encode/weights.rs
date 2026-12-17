//! Fixed-point BT.709 YUV weights, 8-bit SDR / 10-bit `P010` sample formats, chroma placement
//! descriptors, and `wide::i32x8` safe SIMD lane helpers.

use wide::i32x8;

use crate::YuvSampleFormat;

/// Number of pixels processed per safe `wide::i32x8` SIMD iteration.
pub const SIMD_LANES: usize = 8;
/// Horizontal and vertical chroma subsampling factor for 4:2:0 layouts.
pub const CHROMA_SUBSAMPLING: usize = 2;
/// Left bit shift moving a 10-bit sample into the MSBs (`bits 6..15`) of a `P010` `u16`.
pub const P010_BIT_SHIFT: u32 = 6;
/// Byte width of one 10-bit `P010` sample.
pub const P010_BYTES_PER_SAMPLE: usize = 2;
/// Byte capacity of one eight-sample block at the widest supported format (`8 × 2` bytes).
pub const SAMPLE_BLOCK_BYTES: usize = SIMD_LANES * P010_BYTES_PER_SAMPLE;

pub(crate) const FP_ROUND: i32 = 128;
pub(crate) const FP_SHIFT: i32 = 8;
pub(crate) const CHROMA_OFFSET: i32 = 128;
pub(crate) const CHROMA_OFFSET_10BIT: i32 = 512;
pub(crate) const LUMA_OFFSET_10BIT: i32 = 0;
pub(crate) const Y_OFFSET: i32 = 16;
pub(crate) const Y_MIN: i32 = 16;
pub(crate) const Y_MAX: i32 = 235;
pub(crate) const UV_MIN: i32 = 16;
pub(crate) const UV_MAX: i32 = 240;
pub(crate) const COLOR_COMPONENT_MAX_10BIT: i32 = 1023;
const WIDEN_TO_10BIT_SHIFT: u32 = 2;
const WIDEN_TO_10BIT_FILL_SHIFT: u32 = 6;
const YUV8_BYTES_PER_SAMPLE: usize = 1;
const P010_UV_STRIDE: usize = 4;

/// Eight colour components of one channel (`r`, `g`, or `b`) processed in one `wide::i32x8` step.
pub type SimdLanes = [i32; SIMD_LANES];

/// Fixed-point (`>> 8`) RGB weights of one `Y`, `U`, or `V` component.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YuvWeights {
    /// Red channel fixed-point weight.
    pub r: i32,
    /// Green channel fixed-point weight.
    pub g: i32,
    /// Blue channel fixed-point weight.
    pub b: i32,
}

impl YuvWeights {
    /// Rounded fixed-point weighted sum of an `[r, g, b]` pixel.
    #[inline]
    #[must_use]
    pub const fn weigh(self, [r, g, b]: [i32; 3]) -> i32 {
        (self.r * r + self.g * g + self.b * b + FP_ROUND) >> FP_SHIFT
    }
}

/// Offset and clamp bounds of one 8-bit limited-range component.
#[derive(Clone, Copy, Debug)]
struct Yuv8Range {
    offset: i32,
    min: i32,
    max: i32,
}

/// Limited-range ITU-R BT.709 luma weights (`×256`, scaled by `219/255`).
pub const Y_SDR_WEIGHTS: YuvWeights = YuvWeights {
    r: 47,
    g: 157,
    b: 16,
};
/// Limited-range ITU-R BT.709 `Cb` (`U`) weights (`×256`, scaled by `224/255`, zero-sum).
pub const U_SDR_WEIGHTS: YuvWeights = YuvWeights {
    r: -26,
    g: -86,
    b: 112,
};
/// Limited-range ITU-R BT.709 `Cr` (`V`) weights (`×256`, scaled by `224/255`, zero-sum).
pub const V_SDR_WEIGHTS: YuvWeights = YuvWeights {
    r: 112,
    g: -102,
    b: -10,
};

const Y_SDR_RANGE: Yuv8Range = Yuv8Range {
    offset: Y_OFFSET,
    min: Y_MIN,
    max: Y_MAX,
};
const UV_SDR_RANGE: Yuv8Range = Yuv8Range {
    offset: CHROMA_OFFSET,
    min: UV_MIN,
    max: UV_MAX,
};

/// Full-range ITU-R BT.709 luma weights (`×256`) for 10-bit `P010` Log video.
pub const Y_LOG_WEIGHTS: YuvWeights = YuvWeights {
    r: 54,
    g: 183,
    b: 19,
};
/// Full-range ITU-R BT.709 `Cb` (`U`) weights (`×256`, zero-sum) for 10-bit `P010` Log video.
pub const U_LOG_WEIGHTS: YuvWeights = YuvWeights {
    r: -29,
    g: -99,
    b: 128,
};
/// Full-range ITU-R BT.709 `Cr` (`V`) weights (`×256`, zero-sum) for 10-bit `P010` Log video.
pub const V_LOG_WEIGHTS: YuvWeights = YuvWeights {
    r: 128,
    g: -116,
    b: -12,
};

/// Converts `value` to `u16`, saturating at `0` and `u16::MAX`.
#[inline]
#[must_use]
pub fn saturate_u16(value: i32) -> u16 {
    u16::try_from(value).unwrap_or(if value < 0 { u16::MIN } else { u16::MAX })
}

/// Converts `value` to `u8`, saturating at `0` and `u8::MAX`.
#[inline]
#[must_use]
pub fn saturate_u8(value: i32) -> u8 {
    u8::try_from(value).unwrap_or(if value < 0 { u8::MIN } else { u8::MAX })
}

#[inline]
fn p010_sample(weights: YuvWeights, rgb: [i32; 3], offset_10bit: i32) -> [u8; 2] {
    let rgb10 = rgb.map(|c| (c << WIDEN_TO_10BIT_SHIFT) | (c >> WIDEN_TO_10BIT_FILL_SHIFT));
    let v10 = (weights.weigh(rgb10) + offset_10bit).clamp(0, COLOR_COMPONENT_MAX_10BIT);
    (saturate_u16(v10) << P010_BIT_SHIFT).to_le_bytes()
}

#[inline]
fn yuv8_sample(weights: YuvWeights, rgb: [i32; 3], range: Yuv8Range) -> u8 {
    saturate_u8((weights.weigh(rgb) + range.offset).clamp(range.min, range.max))
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [range.min, range.max] within [16, 240] fits losslessly in u8"
)]
fn yuv8_lanes(
    weights: YuvWeights,
    r: &SimdLanes,
    g: &SimdLanes,
    b: &SimdLanes,
    range: Yuv8Range,
) -> [u8; SIMD_LANES] {
    let weighed = (i32x8::from(*r) * i32x8::splat(weights.r)
        + i32x8::from(*g) * i32x8::splat(weights.g)
        + i32x8::from(*b) * i32x8::splat(weights.b)
        + i32x8::splat(FP_ROUND))
        >> FP_SHIFT;
    let clamped = (weighed + i32x8::splat(range.offset))
        .max(i32x8::splat(range.min))
        .min(i32x8::splat(range.max))
        .to_array();
    std::array::from_fn(|lane| clamped[lane] as u8)
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0, 1023] 10-bit code fits losslessly in u16"
)]
fn p010_lanes(
    weights: YuvWeights,
    r: &SimdLanes,
    g: &SimdLanes,
    b: &SimdLanes,
    offset_10bit: i32,
) -> [[u8; P010_BYTES_PER_SAMPLE]; SIMD_LANES] {
    let widen10 = |ch: &SimdLanes| {
        let v = i32x8::from(*ch);
        (v << WIDEN_TO_10BIT_SHIFT) | (v >> WIDEN_TO_10BIT_FILL_SHIFT)
    };
    let weighed = (widen10(r) * i32x8::splat(weights.r)
        + widen10(g) * i32x8::splat(weights.g)
        + widen10(b) * i32x8::splat(weights.b)
        + i32x8::splat(FP_ROUND))
        >> FP_SHIFT;
    let clamped = (weighed + i32x8::splat(offset_10bit))
        .max(i32x8::ZERO)
        .min(i32x8::splat(COLOR_COMPONENT_MAX_10BIT))
        .to_array();
    std::array::from_fn(|lane| ((clamped[lane] as u16) << P010_BIT_SHIFT).to_le_bytes())
}

/// One encoded `Y`, `U`, or `V` sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodedSample {
    /// 8-bit limited-range SDR sample.
    Sdr8(u8),
    /// Little-endian 10-bit `P010` sample (`bits 6..15`).
    Log10([u8; 2]),
}

impl EncodedSample {
    /// Returns the encoded sample bytes (`1` byte for `Sdr8`, `2` bytes LE for `Log10`).
    #[inline]
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Sdr8(value) => std::slice::from_ref(value),
            Self::Log10(le_bytes) => le_bytes,
        }
    }
}

/// Writes `sample` at byte offset `idx`, skipping samples that would overrun `row`.
#[inline]
pub(crate) fn write_sample(row: &mut [u8], idx: usize, sample: EncodedSample) {
    let bytes = sample.bytes();
    if let Some(end) = idx.checked_add(bytes.len())
        && let Some(dst) = row.get_mut(idx..end)
    {
        dst.copy_from_slice(bytes);
    }
}

#[inline]
fn copy_fixed<const N: usize>(row: &mut [u8], base: usize, src: &[u8]) -> bool {
    let Some(end) = base.checked_add(N) else {
        return false;
    };
    match (row.get_mut(base..end), src.first_chunk::<N>()) {
        (Some(dst), Some(chunk)) => {
            dst.copy_from_slice(chunk);
            true
        }
        _ => false,
    }
}

/// Writes `lanes` samples of `bps` bytes from `block` at `base + lane * pixel_stride`, using a
/// contiguous fixed-width copy when packed and safely skipping trailing samples past `row.len()`.
#[inline]
pub(crate) fn write_block(
    row: &mut [u8],
    base: usize,
    pixel_stride: usize,
    bps: usize,
    block: &[u8],
    lanes: usize,
) {
    let n = lanes * bps;
    if pixel_stride == bps {
        let copied = match n {
            8 => copy_fixed::<8>(row, base, block),
            16 => copy_fixed::<16>(row, base, block),
            32 => copy_fixed::<32>(row, base, block),
            _ => base
                .checked_add(n)
                .and_then(|end| row.get_mut(base..end))
                .is_some_and(|dst| {
                    dst.copy_from_slice(&block[..n]);
                    true
                }),
        };
        if copied {
            return;
        }
    }
    for lane in 0..lanes {
        let idx = base + lane * pixel_stride;
        if let Some(end) = idx.checked_add(bps)
            && let Some(dst) = row.get_mut(idx..end)
        {
            for (byte, d) in dst.iter_mut().enumerate() {
                *d = block[lane * bps + byte];
            }
        }
    }
}

impl YuvSampleFormat {
    /// Maps a `10-bit Log` boolean flag onto a [`YuvSampleFormat`].
    #[must_use]
    pub const fn from_is_10bit_log(is_10bit_log: bool) -> Self {
        if is_10bit_log {
            Self::Log10
        } else {
            Self::Sdr8
        }
    }

    /// Bytes per encoded sample (`1` for `Sdr8`, `2` for `Log10`).
    #[must_use]
    pub const fn bytes_per_sample(self) -> usize {
        match self {
            Self::Sdr8 => YUV8_BYTES_PER_SAMPLE,
            Self::Log10 => P010_BYTES_PER_SAMPLE,
        }
    }

    /// Size in bytes of one contiguous semi-planar (`NV12` / `NV21` / `P010`) `width × height`
    /// frame, rounding chroma dimensions up cleanly for odd sizes.
    #[must_use]
    pub const fn semi_planar_frame_bytes(self, width: usize, height: usize) -> usize {
        let bps = self.bytes_per_sample();
        let luma_bytes = width * height * bps;
        let chroma_bytes = width.div_ceil(CHROMA_SUBSAMPLING)
            * CHROMA_SUBSAMPLING
            * height.div_ceil(CHROMA_SUBSAMPLING)
            * bps;
        luma_bytes + chroma_bytes
    }

    /// Effective chroma pixel stride; `P010` always advances at least one `U`+`V` pair (`4` bytes).
    #[must_use]
    pub fn chroma_pixel_stride(self, reported_stride: usize) -> usize {
        match self {
            Self::Sdr8 => reported_stride,
            Self::Log10 => reported_stride.max(P010_UV_STRIDE),
        }
    }

    /// Encodes one `[r, g, b]` (`0..=255`) pixel into a luma sample.
    #[inline]
    #[must_use]
    pub fn encode_luma_sample(self, rgb: [i32; 3]) -> EncodedSample {
        match self {
            Self::Sdr8 => EncodedSample::Sdr8(yuv8_sample(Y_SDR_WEIGHTS, rgb, Y_SDR_RANGE)),
            Self::Log10 => EncodedSample::Log10(p010_sample(Y_LOG_WEIGHTS, rgb, LUMA_OFFSET_10BIT)),
        }
    }

    /// Encodes one `[r, g, b]` (`0..=255`) pixel into a `[U, V]` chroma sample pair.
    #[inline]
    #[must_use]
    pub fn encode_chroma_sample(self, rgb: [i32; 3]) -> [EncodedSample; 2] {
        match self {
            Self::Sdr8 => [
                EncodedSample::Sdr8(yuv8_sample(U_SDR_WEIGHTS, rgb, UV_SDR_RANGE)),
                EncodedSample::Sdr8(yuv8_sample(V_SDR_WEIGHTS, rgb, UV_SDR_RANGE)),
            ],
            Self::Log10 => [
                EncodedSample::Log10(p010_sample(U_LOG_WEIGHTS, rgb, CHROMA_OFFSET_10BIT)),
                EncodedSample::Log10(p010_sample(V_LOG_WEIGHTS, rgb, CHROMA_OFFSET_10BIT)),
            ],
        }
    }

    /// Encodes eight `[r, g, b]` pixels into packed luma bytes (`8 × bytes_per_sample` active bytes)
    /// via safe `wide::i32x8` SIMD.
    #[inline]
    #[must_use]
    pub fn encode_luma_block(
        self,
        r: &SimdLanes,
        g: &SimdLanes,
        b: &SimdLanes,
    ) -> [u8; SAMPLE_BLOCK_BYTES] {
        let mut out = [0_u8; SAMPLE_BLOCK_BYTES];
        match self {
            Self::Sdr8 => {
                out[..SIMD_LANES].copy_from_slice(&yuv8_lanes(Y_SDR_WEIGHTS, r, g, b, Y_SDR_RANGE));
            }
            Self::Log10 => {
                let samples = p010_lanes(Y_LOG_WEIGHTS, r, g, b, LUMA_OFFSET_10BIT);
                for (dst, sample) in out
                    .as_chunks_mut::<P010_BYTES_PER_SAMPLE>()
                    .0
                    .iter_mut()
                    .zip(samples)
                {
                    *dst = sample;
                }
            }
        }
        out
    }

    /// Encodes eight `[r, g, b]` pixels into packed `(U, V)` blocks (`8 × bytes_per_sample` active
    /// bytes each) via safe `wide::i32x8` SIMD.
    #[inline]
    #[must_use]
    pub fn encode_chroma_blocks(
        self,
        r: &SimdLanes,
        g: &SimdLanes,
        b: &SimdLanes,
    ) -> ([u8; SAMPLE_BLOCK_BYTES], [u8; SAMPLE_BLOCK_BYTES]) {
        let mut u_out = [0_u8; SAMPLE_BLOCK_BYTES];
        let mut v_out = [0_u8; SAMPLE_BLOCK_BYTES];
        match self {
            Self::Sdr8 => {
                u_out[..SIMD_LANES].copy_from_slice(&yuv8_lanes(
                    U_SDR_WEIGHTS,
                    r,
                    g,
                    b,
                    UV_SDR_RANGE,
                ));
                v_out[..SIMD_LANES].copy_from_slice(&yuv8_lanes(
                    V_SDR_WEIGHTS,
                    r,
                    g,
                    b,
                    UV_SDR_RANGE,
                ));
            }
            Self::Log10 => {
                let us = p010_lanes(U_LOG_WEIGHTS, r, g, b, CHROMA_OFFSET_10BIT);
                let vs = p010_lanes(V_LOG_WEIGHTS, r, g, b, CHROMA_OFFSET_10BIT);
                for (dst, sample) in u_out
                    .as_chunks_mut::<P010_BYTES_PER_SAMPLE>()
                    .0
                    .iter_mut()
                    .zip(us)
                {
                    *dst = sample;
                }
                for (dst, sample) in v_out
                    .as_chunks_mut::<P010_BYTES_PER_SAMPLE>()
                    .0
                    .iter_mut()
                    .zip(vs)
                {
                    *dst = sample;
                }
            }
        }
        (u_out, v_out)
    }
}

/// Byte placement of interleaved `U` (`Cb`) and `V` (`Cr`) samples inside a single chroma row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChromaPlacement {
    /// Byte offset of the first `U` (`Cb`) sample in a chroma row.
    pub u_offset: usize,
    /// Byte offset of the first `V` (`Cr`) sample in a chroma row.
    pub v_offset: usize,
    /// Byte distance between consecutive `U` samples within a row.
    pub u_pixel_stride: usize,
    /// Byte distance between consecutive `V` samples within a row.
    pub v_pixel_stride: usize,
}

impl ChromaPlacement {
    /// Semi-planar `UV` layout (`NV12` / `P010`) where each `V` directly follows its `U`.
    #[must_use]
    pub const fn semi_planar_uv(format: YuvSampleFormat, pair_stride: usize) -> Self {
        Self {
            u_offset: 0,
            v_offset: format.bytes_per_sample(),
            u_pixel_stride: pair_stride,
            v_pixel_stride: pair_stride,
        }
    }

    /// Semi-planar `VU` layout (`NV21`) where each `U` directly follows its `V`.
    #[must_use]
    pub const fn semi_planar_vu(format: YuvSampleFormat, pair_stride: usize) -> Self {
        Self {
            u_offset: format.bytes_per_sample(),
            v_offset: 0,
            u_pixel_stride: pair_stride,
            v_pixel_stride: pair_stride,
        }
    }

    /// Returns `Some(cr_first)` when `U`/`V` form tightly packed back-to-back pairs of `bps`-byte
    /// samples (`NV12` / `P010` => `Some(false)`, `NV21` => `Some(true)`), or `None` otherwise.
    #[must_use]
    pub const fn packed_pair_order(&self, bps: usize) -> Option<bool> {
        let pair = CHROMA_SUBSAMPLING * bps;
        if self.u_pixel_stride != pair || self.v_pixel_stride != pair {
            None
        } else if self.v_offset == self.u_offset + bps {
            Some(false)
        } else if self.u_offset == self.v_offset + bps {
            Some(true)
        } else {
            None
        }
    }
}

/// Computes the centered aspect-matching source crop rectangle `(crop_x, crop_y, crop_w, crop_h)`
/// mapping `src_w × src_h` onto the aspect ratio of `dst_w × dst_h`.
#[inline]
#[must_use]
pub fn compute_aspect_crop_window(
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
) -> (usize, usize, usize, usize) {
    let src_lhs = src_w.saturating_mul(dst_h);
    let dst_rhs = dst_w.saturating_mul(src_h);
    if src_lhs > dst_rhs && dst_h > 0 {
        let crop_w = (src_h.saturating_mul(dst_w) / dst_h).clamp(1, src_w);
        ((src_w - crop_w) / 2, 0, crop_w, src_h)
    } else if src_lhs < dst_rhs && dst_w > 0 {
        let crop_h = (src_w.saturating_mul(dst_h) / dst_w).clamp(1, src_h);
        (0, (src_h - crop_h) / 2, src_w, crop_h)
    } else {
        (0, 0, src_w, src_h)
    }
}
