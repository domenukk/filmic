//! Pixel format and float conversions for GPU compute pipelines.

use gpu_compute::layout::ShaderType;
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use wide::f32x8;

pub const U8_MAX_F32: f32 = 255.0;
pub const INV_U8_MAX_F32: f32 = 1.0 / 255.0;
pub const U16_MAX_F32: f32 = 65535.0;
pub const INV_U16_MAX_F32: f32 = 1.0 / 65535.0;
pub const OPAQUE_ALPHA: f32 = 1.0;
pub const RGB_CHANNELS: usize = 3;
pub const RGBA_CHANNELS: usize = 4;
pub const BYTES_PER_U16: usize = 2;
/// Maximum finite IEEE 754 binary16 (FP16) magnitude (`65504.0`).
///
/// Clamping scene-linear HDR floats to `[-FP16_MAX_FINITE, FP16_MAX_FINITE]` prior to
/// `pack2x16float` prevents bright specular highlights from overflowing to `Inf` -> `NaN`.
pub const FP16_MAX_FINITE: f32 = 65_504.0;
/// Byte size of one [`PackedHalfRgba`] pixel (`8` bytes = 50% of [`RgbaPixel`]'s `16` bytes).
pub const PACKED_HALF_RGBA_BYTES: usize = 8;
const F16_PAIR_HIGH_SHIFT: u32 = 16;
const F16_PAIR_LOW_MASK: u32 = 0xFFFF;

const SIMD_LANES: usize = 8;
const ROUND_HALF_F32: f32 = 0.5;
#[cfg(not(target_arch = "wasm32"))]
/// Minimum pixel count before spawning Rayon tasks (`1024 × 768`): keeps sub-megapixel live
/// viewfinder frames on the active caller core instead of waking sleeping big.LITTLE efficiency
/// cores twice per frame, while full-resolution captures and tiles still parallelize across cores.
const MIN_PARALLEL_PIXELS: usize = 786_432;
#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_BLOCKS: usize = MIN_PARALLEL_PIXELS / SIMD_LANES;

/// 24-bit packed sRGB pixel (`[R, G, B]`).
pub type Rgb8Pixel = [u8; RGB_CHANNELS];

/// RGBA 32-bit float pixel (`[R, G, B, A]`) matching `alias RgbaPixel = vec4<f32>` in WGSL shaders.
pub type RgbaPixel = [f32; RGBA_CHANNELS];

/// RGBA 16-bit half-float pixel (`[R, G, B, A]` raw `f16` bit patterns).
pub type RgbaF16Pixel = [u16; RGBA_CHANNELS];

/// Core-WGSL `pack2x16float`-compatible packed RGBA half-float pixel (`[u32; 2]`, `8` bytes/pixel =
/// 50% of [`RgbaPixel`]).
///
/// Stored as `[pack2x16float(R, G), pack2x16float(B, A)]` so storage buffers halve VRAM and memory
/// bandwidth on Vulkan 1.1, Android Mali/Adreno, Metal, WebGPU, and `wasm32` without requiring the
/// optional `f16` shader extension.
#[repr(C, align(8))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, bytemuck::Pod, bytemuck::Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct PackedHalfRgba {
    /// Low 16 bits = `R`, high 16 bits = `G` (matching WGSL `pack2x16float(vec2<f32>(r, g))`).
    pub rg: u32,
    /// Low 16 bits = `B`, high 16 bits = `A` (matching WGSL `pack2x16float(vec2<f32>(b, a))`).
    pub ba: u32,
}

const _: () = {
    assert!(size_of::<PackedHalfRgba>() == PACKED_HALF_RGBA_BYTES);
    assert!(size_of::<PackedHalfRgba>() * 2 == size_of::<RgbaPixel>());
};

impl PackedHalfRgba {
    /// Zeroed packed half-float pixel (`[0.0, 0.0, 0.0, 0.0]`).
    pub const ZERO: Self = Self { rg: 0, ba: 0 };

    /// Constructs a [`PackedHalfRgba`] from raw `[rg, ba]` `u32` words.
    #[inline]
    #[must_use]
    pub const fn from_words([rg, ba]: [u32; 2]) -> Self {
        Self { rg, ba }
    }

    /// Returns the raw `[rg, ba]` `u32` words matching WGSL `vec2<u32>`.
    #[inline]
    #[must_use]
    pub const fn to_words(self) -> [u32; 2] {
        [self.rg, self.ba]
    }

    /// Packs a 4-channel `f32` pixel into finite FP16 words clamped to `[-65504.0, 65504.0]`,
    /// mirroring WGSL `pack2x16float(clamp(v, -65504.0, 65504.0))`.
    #[inline]
    #[must_use]
    pub fn from_rgba_f32([r, g, b, a]: RgbaPixel) -> Self {
        Self {
            rg: pack_f16_pair_finite(r, g),
            ba: pack_f16_pair_finite(b, a),
        }
    }

    /// Unpacks this half-float pixel back into `[R, G, B, A]` `f32` lanes.
    #[inline]
    #[must_use]
    pub fn to_rgba_f32(self) -> RgbaPixel {
        let [r, g] = unpack_f16_pair(self.rg);
        let [b, a] = unpack_f16_pair(self.ba);
        [r, g, b, a]
    }
}

/// Clamps `val` to finite FP16 range `[-FP16_MAX_FINITE, FP16_MAX_FINITE]` (`NaN` -> `0.0`)
/// and converts it to an IEEE 754 binary16 bit pattern (`u16`).
#[inline]
#[must_use]
pub fn f32_to_f16_finite(val: f32) -> u16 {
    let finite = if val.is_nan() {
        0.0
    } else {
        val.clamp(-FP16_MAX_FINITE, FP16_MAX_FINITE)
    };
    f32_to_f16(finite)
}

/// Packs two `f32` channels into one `u32` (`lo` in low 16 bits, `hi` in high 16 bits) after
/// clamping both to finite FP16 range `[-FP16_MAX_FINITE, FP16_MAX_FINITE]`.
#[inline]
#[must_use]
pub fn pack_f16_pair_finite(lo: f32, hi: f32) -> u32 {
    u32::from(f32_to_f16_finite(lo)) | (u32::from(f32_to_f16_finite(hi)) << F16_PAIR_HIGH_SHIFT)
}

/// Unpacks a `pack2x16float`-encoded `u32` into `[lo, hi]` `f32` lanes.
#[inline]
#[must_use]
pub fn unpack_f16_pair(word: u32) -> [f32; 2] {
    let lo = u16::try_from(word & F16_PAIR_LOW_MASK).unwrap_or(0);
    let hi = u16::try_from((word >> F16_PAIR_HIGH_SHIFT) & F16_PAIR_LOW_MASK).unwrap_or(0);
    [f16_to_f32(lo), f16_to_f32(hi)]
}

/// Returns the byte footprint of a single `width × height` [`PackedHalfRgba`] buffer (`8 B/px`).
#[inline]
#[must_use]
pub const fn packed_half_rgba_buffer_bytes(width: u32, height: u32) -> u64 {
    (width as u64)
        .saturating_mul(height as u64)
        .saturating_mul(PACKED_HALF_RGBA_BYTES as u64)
}

/// Returns the byte footprint of a single `width × height` [`RgbaPixel`] buffer (`16 B/px`).
#[inline]
#[must_use]
pub const fn rgba_f32_buffer_bytes(width: u32, height: u32) -> u64 {
    (width as u64)
        .saturating_mul(height as u64)
        .saturating_mul(size_of::<RgbaPixel>() as u64)
}

/// Little-endian 16-bit raw Bayer sensor sample (`[lo, hi]`).
pub type BayerU16LeSample = [u8; BYTES_PER_U16];

type SimdF32Block = [f32; SIMD_LANES];
type SimdU8Block = [u8; SIMD_LANES];
type SimdU16LeBlock = [BayerU16LeSample; SIMD_LANES];
type SimdRgb8Block = [Rgb8Pixel; SIMD_LANES];
type SimdRgbaF32Block = [RgbaPixel; SIMD_LANES];
type SimdRgbaF16Block = [RgbaF16Pixel; SIMD_LANES];

/// Raw Bayer sensor sample bit-depth encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BayerSampleDepth {
    /// 8-bit unsigned Bayer samples (`1` byte per photosite).
    U8,
    /// 16-bit little-endian unsigned Bayer samples (`2` bytes per photosite).
    U16Le,
}

impl BayerSampleDepth {
    /// Maps a boolean `is_16bit` flag to a strongly-typed [`BayerSampleDepth`].
    #[must_use]
    pub const fn from_is_16bit(is_16bit: bool) -> Self {
        if is_16bit { Self::U16Le } else { Self::U8 }
    }
}

const F16_SIGN_MASK: u16 = 0x8000;
const F16_SIGN_SHIFT: u32 = 16;
const F16_EXP_SHIFT: u16 = 10;
const F16_EXP_MASK: u16 = 0x1F;
const F16_MANTISSA_MASK: u16 = 0x03FF;
const F16_MANTISSA_MASK_U32: u32 = 0x03FF;
const F16_SUBNORMAL_SHIFT_OFFSET: u32 = 21;
const F16_EXP_BIAS_DIFF: u32 = 112; // 127 - 15
const F32_EXP_SHIFT: u32 = 23;
const F32_MANTISSA_SHIFT: u32 = 13;
const F32_INF_EXP_BITS: u32 = 0x7F80_0000;
pub const F16_POS_INF: u16 = 0x7C00;
pub const F16_NEG_INF: u16 = 0xFC00;

#[inline]
#[must_use]
pub fn bayer_u16_le_to_f32(sample: BayerU16LeSample) -> f32 {
    f32::from(u16::from_le_bytes(sample)) * INV_U16_MAX_F32
}

#[inline]
#[must_use]
pub fn bayer_u8_to_f32(byte: u8) -> f32 {
    f32::from(byte) * INV_U8_MAX_F32
}

#[inline]
#[must_use]
pub fn rgb8_to_rgba_f32([r, g, b]: Rgb8Pixel) -> RgbaPixel {
    let [rf, gf, bf] = [r, g, b].map(bayer_u8_to_f32);
    [rf, gf, bf, OPAQUE_ALPHA]
}

#[inline]
#[must_use]
// SAFETY-OF-CAST: r, g, b are explicitly clamped to [0.0, 1.0] before scaling by 255.0 and adding 0.5.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "r, g, b are explicitly clamped to [0.0, 1.0] before scaling by 255.0 and adding 0.5"
)]
pub fn srgb8_from_rgb_f32(r: f32, g: f32, b: f32) -> Rgb8Pixel {
    [r, g, b].map(|c| ((c.clamp(0.0, 1.0) * U8_MAX_F32) + ROUND_HALF_F32) as u8)
}

#[inline]
pub fn write_srgb8_rgb(dst: &mut Rgb8Pixel, r: f32, g: f32, b: f32) {
    *dst = srgb8_from_rgb_f32(r, g, b);
}

#[inline]
#[must_use]
pub fn rgba_to_srgb8([r, g, b, _]: RgbaPixel) -> Rgb8Pixel {
    srgb8_from_rgb_f32(r, g, b)
}

#[inline]
#[must_use]
pub fn rgba_f16_to_srgb8_pixel([r, g, b, _]: RgbaF16Pixel) -> Rgb8Pixel {
    srgb8_from_rgb_f32(f16_to_f32(r), f16_to_f32(g), f16_to_f32(b))
}

#[inline]
fn bayer_u16_block_to_f32(samples: &SimdU16LeBlock) -> SimdF32Block {
    let raw = f32x8::from(samples.map(|s| f32::from(u16::from_le_bytes(s))));
    (raw * f32x8::splat(INV_U16_MAX_F32)).to_array()
}

#[inline]
fn bayer_u8_block_to_f32(samples: SimdU8Block) -> SimdF32Block {
    let raw = f32x8::from(samples.map(f32::from));
    (raw * f32x8::splat(INV_U8_MAX_F32)).to_array()
}

#[inline]
fn rgb8_block_to_rgba_f32(pixels: &SimdRgb8Block) -> SimdRgbaF32Block {
    let scale = f32x8::splat(INV_U8_MAX_F32);
    let r = (f32x8::from(pixels.map(|[r, _, _]| f32::from(r))) * scale).to_array();
    let g = (f32x8::from(pixels.map(|[_, g, _]| f32::from(g))) * scale).to_array();
    let b = (f32x8::from(pixels.map(|[_, _, b]| f32::from(b))) * scale).to_array();
    std::array::from_fn(|lane| [r[lane], g[lane], b[lane], OPAQUE_ALPHA])
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "lanes are clamped to [0.0, 1.0], scaled by 255.0, and rounded before casting to u8"
)]
fn quantize_srgb8_lanes(channel: f32x8) -> SimdU8Block {
    let clamped = channel.max(f32x8::ZERO).min(f32x8::ONE);
    let rounded = (clamped * f32x8::splat(U8_MAX_F32) + f32x8::splat(ROUND_HALF_F32)).to_array();
    rounded.map(|v| v as u8)
}

#[inline]
fn pack_quantized_rgb8_block(r: SimdU8Block, g: SimdU8Block, b: SimdU8Block) -> SimdRgb8Block {
    std::array::from_fn(|lane| [r[lane], g[lane], b[lane]])
}

#[inline]
fn rgba_block_to_srgb8(pixels: &SimdRgbaF32Block) -> SimdRgb8Block {
    pack_quantized_rgb8_block(
        quantize_srgb8_lanes(f32x8::from(pixels.map(|[r, _, _, _]| r))),
        quantize_srgb8_lanes(f32x8::from(pixels.map(|[_, g, _, _]| g))),
        quantize_srgb8_lanes(f32x8::from(pixels.map(|[_, _, b, _]| b))),
    )
}

#[inline]
fn rgba_f16_block_to_srgb8(pixels: &SimdRgbaF16Block) -> SimdRgb8Block {
    pack_quantized_rgb8_block(
        quantize_srgb8_lanes(f32x8::from(pixels.map(|[r, _, _, _]| f16_to_f32(r)))),
        quantize_srgb8_lanes(f32x8::from(pixels.map(|[_, g, _, _]| f16_to_f32(g)))),
        quantize_srgb8_lanes(f32x8::from(pixels.map(|[_, _, b, _]| f16_to_f32(b)))),
    )
}

#[inline]
fn map_simd_blocks<D, S>(
    dst: &mut [D],
    src: &[S],
    block_op: impl Fn(&[S; SIMD_LANES]) -> [D; SIMD_LANES] + Sync + Send,
    scalar_op: impl Fn(S) -> D,
) where
    D: Send,
    S: Copy + Sync,
{
    let count = dst.len().min(src.len());
    let (dst_blocks, dst_rem) = dst[..count].as_chunks_mut::<SIMD_LANES>();
    let (src_blocks, src_rem) = src[..count].as_chunks::<SIMD_LANES>();
    #[cfg(not(target_arch = "wasm32"))]
    {
        dst_blocks
            .par_iter_mut()
            .with_min_len(MIN_PARALLEL_BLOCKS)
            .zip(src_blocks.par_iter())
            .for_each(|(out, blk)| *out = block_op(blk));
    }
    #[cfg(target_arch = "wasm32")]
    {
        for (out, blk) in dst_blocks.iter_mut().zip(src_blocks.iter()) {
            *out = block_op(blk);
        }
    }
    for (out, &item) in dst_rem.iter_mut().zip(src_rem.iter()) {
        *out = scalar_op(item);
    }
}

/// Populates a slice of `f32` Bayer pixels in-place from strongly-typed [`BayerSampleDepth`] raw bytes.
pub fn fill_bayer_floats_typed(dst: &mut [f32], raw_bytes: &[u8], depth: BayerSampleDepth) {
    match depth {
        BayerSampleDepth::U16Le => {
            let (samples, _) = raw_bytes.as_chunks::<BYTES_PER_U16>();
            map_simd_blocks(dst, samples, bayer_u16_block_to_f32, bayer_u16_le_to_f32);
        }
        BayerSampleDepth::U8 => {
            map_simd_blocks(
                dst,
                raw_bytes,
                |&blk| bayer_u8_block_to_f32(blk),
                bayer_u8_to_f32,
            );
        }
    }
}

/// Populates a slice of `f32` Bayer pixels in-place from 8-bit or 16-bit LE raw bytes.
pub fn fill_bayer_floats(dst: &mut [f32], raw_bytes: &[u8], is_16bit: bool) {
    fill_bayer_floats_typed(dst, raw_bytes, BayerSampleDepth::from_is_16bit(is_16bit));
}

/// Populates a slice of [`RgbaPixel`] (`[f32; 4]`) pixels in-place from 8-bit RGB bytes.
pub fn fill_rgb_floats(dst: &mut [RgbaPixel], rgb_bytes: &[u8]) {
    let (rgb_pixels, _) = rgb_bytes.as_chunks::<RGB_CHANNELS>();
    map_simd_blocks(dst, rgb_pixels, rgb8_block_to_rgba_f32, rgb8_to_rgba_f32);
}

/// Populates a slice of [`RgbaPixel`] (`[f32; 4]`) pixels in-place from unquantized `[f32; 3]` pixels.
pub fn fill_rgb_plane_floats(dst: &mut [RgbaPixel], rgb_plane: &[[f32; RGB_CHANNELS]]) {
    map_simd_blocks(
        dst,
        rgb_plane,
        |blk| std::array::from_fn(|lane| [blk[lane][0], blk[lane][1], blk[lane][2], OPAQUE_ALPHA]),
        |[r, g, b]| [r, g, b, OPAQUE_ALPHA],
    );
}

/// Converts [`RgbaPixel`] (`[f32; 4]`) pixels into a caller-provided `[f32; 3]` slice without
/// 8-bit quantization.
pub fn rgba_f32_to_rgb_f32_into(pixels: &[RgbaPixel], dst_rgb: &mut [[f32; RGB_CHANNELS]]) {
    map_simd_blocks(
        dst_rgb,
        pixels,
        |blk| {
            std::array::from_fn(|lane| {
                [
                    blk[lane][0].clamp(0.0, 1.0),
                    blk[lane][1].clamp(0.0, 1.0),
                    blk[lane][2].clamp(0.0, 1.0),
                ]
            })
        },
        |[r, g, b, _]| [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)],
    );
}

/// Converts [`RgbaPixel`] (`[f32; 4]`) pixels into unquantized `[f32; 3]` pixels (`[0.0, 1.0]`).
#[must_use]
pub fn rgba_f32_to_rgb_f32(pixels: &[RgbaPixel]) -> Vec<[f32; RGB_CHANNELS]> {
    let mut rgb = vec![[0.0_f32; RGB_CHANNELS]; pixels.len()];
    rgba_f32_to_rgb_f32_into(pixels, &mut rgb);
    rgb
}

/// Converts [`RgbaPixel`] (`[f32; 4]`) pixels in `[0.0, 1.0]` into a caller-provided 8-bit sRGB
/// slice (`dst_srgb`, length at least `pixels.len() * 3`) without heap allocation.
pub fn rgba_f32_to_srgb8_into(pixels: &[RgbaPixel], dst_srgb: &mut [u8]) {
    let (dst_pixels, _) = dst_srgb.as_chunks_mut::<RGB_CHANNELS>();
    map_simd_blocks(dst_pixels, pixels, rgba_block_to_srgb8, rgba_to_srgb8);
}

/// Converts [`RgbaPixel`] (`[f32; 4]`) pixels in `[0.0, 1.0]` into 8-bit sRGB `Vec<u8>`.
#[must_use]
pub fn rgba_f32_to_srgb8(pixels: &[RgbaPixel]) -> Vec<u8> {
    let mut srgb = vec![0u8; pixels.len().saturating_mul(RGB_CHANNELS)];
    rgba_f32_to_srgb8_into(pixels, &mut srgb);
    srgb
}

const F32_SIGN_MASK: u32 = 0x8000_0000;
const F32_EXP_MASK: u32 = 0x00FF;
const F32_MANTISSA_MASK: u32 = 0x007F_FFFF;
const F32_SPECIAL_EXP: i32 = 255;
const F32_EXP_BIAS: i32 = 127;
const F16_EXP_BIAS: i32 = 15;
const F16_MAX_NORMAL_EXP: i32 = 31;
const F16_MIN_SUBNORMAL_EXP: i32 = -10;
const F32_IMPLICIT_LEADING_BIT: u32 = 0x0080_0000;
const F16_SUBNORMAL_SHIFT_BASE: i32 = 14;
const F16_MIN_NAN_MANTISSA: u16 = 1;

/// Converts a 32-bit float (`f32`) to an IEEE 754 half-precision float bit pattern (`u16`).
#[inline]
#[must_use]
pub fn f32_to_f16(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = if (bits & F32_SIGN_MASK) != 0 {
        F16_SIGN_MASK
    } else {
        0_u16
    };
    let exp_f32 = i32::try_from((bits >> F32_EXP_SHIFT) & F32_EXP_MASK).unwrap_or(0);
    let mant_f32 = bits & F32_MANTISSA_MASK;

    if exp_f32 == F32_SPECIAL_EXP {
        if mant_f32 == 0 {
            sign | F16_POS_INF
        } else {
            let mant_f16 = u16::try_from(mant_f32 >> F32_MANTISSA_SHIFT).unwrap_or(0);
            sign | F16_POS_INF
                | if mant_f16 == 0 {
                    F16_MIN_NAN_MANTISSA
                } else {
                    mant_f16
                }
        }
    } else {
        let exp_f16 = exp_f32 - F32_EXP_BIAS + F16_EXP_BIAS;
        if exp_f16 >= F16_MAX_NORMAL_EXP {
            sign | F16_POS_INF
        } else if exp_f16 <= 0 {
            if exp_f16 < F16_MIN_SUBNORMAL_EXP {
                sign
            } else {
                let mant = mant_f32 | F32_IMPLICIT_LEADING_BIT;
                let shift = u32::try_from(F16_SUBNORMAL_SHIFT_BASE - exp_f16).unwrap_or(0);
                let mant_f16 = u16::try_from(mant >> shift).unwrap_or(0);
                sign | mant_f16
            }
        } else {
            let half_exp = u16::try_from(exp_f16).unwrap_or(0);
            let mant_f16 = u16::try_from(mant_f32 >> F32_MANTISSA_SHIFT).unwrap_or(0);
            sign | (half_exp << F16_EXP_SHIFT) | mant_f16
        }
    }
}

/// Converts an IEEE 754 half-precision float bit pattern (`u16`) to a 32-bit float (`f32`).
#[inline]
#[must_use]
pub fn f16_to_f32(h: u16) -> f32 {
    let s = u32::from(h & F16_SIGN_MASK) << F16_SIGN_SHIFT;
    let e = u32::from((h >> F16_EXP_SHIFT) & F16_EXP_MASK);
    let m = u32::from(h & F16_MANTISSA_MASK);
    let bits = if e == 0 {
        if m == 0 {
            s
        } else {
            let shift = m.leading_zeros() - F16_SUBNORMAL_SHIFT_OFFSET;
            let m_norm = (m << shift) & F16_MANTISSA_MASK_U32;
            let e_norm = F16_EXP_BIAS_DIFF + 1 - shift;
            s | (e_norm << F32_EXP_SHIFT) | (m_norm << F32_MANTISSA_SHIFT)
        }
    } else if e == u32::from(F16_EXP_MASK) {
        s | F32_INF_EXP_BITS | (m << F32_MANTISSA_SHIFT)
    } else {
        s | ((e + F16_EXP_BIAS_DIFF) << F32_EXP_SHIFT) | (m << F32_MANTISSA_SHIFT)
    };
    f32::from_bits(bits)
}

/// Converts RGBA `f16` (`u16` bit-pattern) pixels in `[0.0, 1.0]` into 8-bit sRGB `Vec<u8>`.
#[must_use]
pub fn rgba_f16_to_srgb8(raw_halves: &[u16], pixel_count: usize) -> Vec<u8> {
    let mut srgb = vec![0u8; pixel_count.saturating_mul(RGB_CHANNELS)];
    let (dst_pixels, _) = srgb.as_chunks_mut::<RGB_CHANNELS>();
    let (src_pixels, _) = raw_halves.as_chunks::<RGBA_CHANNELS>();
    map_simd_blocks(
        dst_pixels,
        src_pixels,
        rgba_f16_block_to_srgb8,
        rgba_f16_to_srgb8_pixel,
    );
    srgb
}

#[cfg(test)]
mod tests;
