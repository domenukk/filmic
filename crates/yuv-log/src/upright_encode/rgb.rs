//! Safe `wide::i32x8` packed `RGB8` -> `YUV420` (`NV12`, `NV21`, `I420`, 10-bit `P010`) row
//! encoder supporting aspect-ratio center-crop, nearest-neighbor or fixed-point bilinear
//! resampling, and clockwise `0°` / `90°` / `180°` / `270°` rotations.

use std::sync::Arc;

use wide::i32x8;

use super::{
    ChromaRowMut, YuvRowEncoder,
    weights::{
        CHROMA_SUBSAMPLING, SAMPLE_BLOCK_BYTES, SIMD_LANES, SimdLanes, compute_aspect_crop_window,
        write_block, write_sample,
    },
};
use crate::{
    BilinearAxisLuts, BilinearTap, YuvLogError, YuvSampleFormat, cached_bilinear_axis_luts,
    yuv420_decode::{MAX_CHANNEL_I32, RGB_CHANNELS},
};

const BILINEAR_FP_ONE: i32 = 256;
const BILINEAR_WEIGHT_BITS: i32 = 16;
const BILINEAR_WEIGHT_ROUND: i32 = 1 << (BILINEAR_WEIGHT_BITS - 1);
const BOX_AVG_ROUND: i32 = 2;
const BOX_AVG_SHIFT: i32 = 2;

/// Resampling kernel used when scaling packed `RGB8` frames into YUV planes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum YuvResampleMode {
    /// Nearest-neighbor center-cropped resampling (bit-exact with the video bridge CPU kernel).
    #[default]
    Nearest,
    /// Fixed-point `wide::i32x8` 8.8 weighted bilinear row/column resampling.
    Bilinear,
}

/// Source packed `RGB8` frame, destination dimensions, and sample format for YUV encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RgbYuvEncodeRequest<'a> {
    /// Tightly packed `RGB8` bytes (`src_width × src_height × 3` bytes minimum).
    pub rgb: &'a [u8],
    /// Source width in pixels.
    pub src_width: u32,
    /// Source height in pixels.
    pub src_height: u32,
    /// Destination YUV width in pixels.
    pub dst_width: u32,
    /// Destination YUV height in pixels.
    pub dst_height: u32,
    /// Output sample format (`Sdr8` or 10-bit `Log10` `P010`).
    pub format: YuvSampleFormat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QuarterRotation {
    Deg0,
    Deg90,
    Deg180,
    Deg270,
}

impl QuarterRotation {
    fn from_degrees(degrees: i32) -> Result<Self, YuvLogError> {
        match degrees.rem_euclid(360) {
            0 => Ok(Self::Deg0),
            90 => Ok(Self::Deg90),
            180 => Ok(Self::Deg180),
            270 => Ok(Self::Deg270),
            _ => Err(YuvLogError::InvalidDimensions(format!(
                "rotation_degrees must be a multiple of 90, got {degrees}"
            ))),
        }
    }

    #[inline]
    const fn is_transposed(self) -> bool {
        matches!(self, Self::Deg90 | Self::Deg270)
    }

    #[inline]
    const fn source_pixel_index(self, ux: usize, uy: usize, src_w: usize, src_h: usize) -> usize {
        let (sx, sy) = match self {
            Self::Deg0 => (ux, uy),
            Self::Deg90 => (uy, src_h - 1 - ux),
            Self::Deg180 => (src_w - 1 - ux, src_h - 1 - uy),
            Self::Deg270 => (src_w - 1 - uy, ux),
        };
        sy * src_w + sx
    }
}

#[derive(Debug)]
enum NearestColumnMap {
    Identity { crop_x: usize },
    Scaled(Vec<usize>),
}

#[derive(Debug)]
enum RgbSamplerKind {
    UnrotatedNearest {
        crop_y: usize,
        crop_h: usize,
        cols: NearestColumnMap,
    },
    OrientedNearest {
        rotation: QuarterRotation,
        x_lut: Vec<usize>,
        y_lut: Vec<usize>,
    },
    Bilinear {
        rotation: QuarterRotation,
        luts: Arc<BilinearAxisLuts>,
    },
}

/// Safe `wide::i32x8` [`YuvRowEncoder`] over a packed `RGB8` frame.
#[derive(Debug)]
pub struct RgbYuvRowEncoder<'a> {
    rgb_pixels: &'a [[u8; RGB_CHANNELS]],
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
    format: YuvSampleFormat,
    sampler: RgbSamplerKind,
}

impl<'a> RgbYuvRowEncoder<'a> {
    /// Validates `request` and constructs a `0°` nearest-neighbor encoder matching the video
    /// bridge CPU kernel bit-for-bit.
    ///
    /// # Errors
    ///
    /// Returns [`YuvLogError::InvalidDimensions`] for zero or overflowing dimensions, and
    /// [`YuvLogError::BufferMismatch`] when `request.rgb` is shorter than `src_width × src_height × 3`.
    pub fn new(request: &RgbYuvEncodeRequest<'a>) -> Result<Self, YuvLogError> {
        Self::new_with_options(request, 0, YuvResampleMode::Nearest)
    }

    /// Validates `request`, clockwise `rotation_degrees` (`0`, `90`, `180`, or `270`), and
    /// [`YuvResampleMode`], returning a ready [`RgbYuvRowEncoder`].
    ///
    /// # Errors
    ///
    /// Returns [`YuvLogError::InvalidDimensions`] for zero/overflowing dimensions or non-90°
    /// rotations, and [`YuvLogError::BufferMismatch`] when `request.rgb` is undersized.
    pub fn new_with_options(
        request: &RgbYuvEncodeRequest<'a>,
        rotation_degrees: i32,
        resample: YuvResampleMode,
    ) -> Result<Self, YuvLogError> {
        let rotation = QuarterRotation::from_degrees(rotation_degrees)?;
        let (src_w, src_h) = (request.src_width as usize, request.src_height as usize);
        let (dst_w, dst_h) = (request.dst_width as usize, request.dst_height as usize);
        if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
            return Err(YuvLogError::InvalidDimensions(format!(
                "RGB->YUV dimensions must be positive (src={src_w}x{src_h}, dst={dst_w}x{dst_h})"
            )));
        }
        let required_pixels = src_w.checked_mul(src_h).ok_or_else(|| {
            YuvLogError::InvalidDimensions("source RGB pixel count overflow".to_owned())
        })?;
        let required_bytes = required_pixels.checked_mul(RGB_CHANNELS).ok_or_else(|| {
            YuvLogError::InvalidDimensions("source RGB byte count overflow".to_owned())
        })?;
        let (rgb_pixels, _) = request.rgb.as_chunks::<RGB_CHANNELS>();
        if rgb_pixels.len() < required_pixels {
            return Err(YuvLogError::BufferMismatch(format!(
                "RGB8 buffer length {} is shorter than required {required_bytes} bytes",
                request.rgb.len()
            )));
        }

        let (uw, uh) = if rotation.is_transposed() {
            (src_h, src_w)
        } else {
            (src_w, src_h)
        };
        let (crop_x, crop_y, crop_w, crop_h) = compute_aspect_crop_window(uw, uh, dst_w, dst_h);
        let sampler = match (rotation, resample) {
            (QuarterRotation::Deg0, YuvResampleMode::Nearest) => {
                let cols = if crop_w == dst_w {
                    NearestColumnMap::Identity { crop_x }
                } else {
                    NearestColumnMap::Scaled(
                        (0..dst_w)
                            .map(|dx| (crop_x + dx * crop_w / dst_w).min(src_w - 1))
                            .collect(),
                    )
                };
                RgbSamplerKind::UnrotatedNearest {
                    crop_y,
                    crop_h,
                    cols,
                }
            }
            (_, YuvResampleMode::Nearest) => RgbSamplerKind::OrientedNearest {
                rotation,
                x_lut: (0..dst_w)
                    .map(|dx| (crop_x + dx * crop_w / dst_w).min(uw - 1))
                    .collect(),
                y_lut: (0..dst_h)
                    .map(|dy| (crop_y + dy * crop_h / dst_h).min(uh - 1))
                    .collect(),
            },
            (_, YuvResampleMode::Bilinear) => {
                let to_u32 = |val: usize, label: &str| {
                    u32::try_from(val).map_err(|_| {
                        YuvLogError::InvalidDimensions(format!("{label} {val} exceeds u32::MAX"))
                    })
                };
                let luts = cached_bilinear_axis_luts(
                    (to_u32(uw, "upright width")?, to_u32(uh, "upright height")?),
                    (request.dst_width, request.dst_height),
                    (
                        to_u32(crop_x, "crop_x")?,
                        to_u32(crop_w, "crop_w")?,
                        to_u32(crop_y, "crop_y")?,
                        to_u32(crop_h, "crop_h")?,
                    ),
                );
                RgbSamplerKind::Bilinear { rotation, luts }
            }
        };

        Ok(Self {
            rgb_pixels,
            src_w,
            src_h,
            dst_w,
            dst_h,
            format: request.format,
            sampler,
        })
    }

    #[inline]
    fn bilinear_pixel(
        &self,
        rotation: QuarterRotation,
        xt: BilinearTap,
        yt: BilinearTap,
    ) -> [i32; 3] {
        let p00 =
            self.rgb_pixels[rotation.source_pixel_index(xt.idx0, yt.idx0, self.src_w, self.src_h)];
        let p10 =
            self.rgb_pixels[rotation.source_pixel_index(xt.idx1, yt.idx0, self.src_w, self.src_h)];
        let p01 =
            self.rgb_pixels[rotation.source_pixel_index(xt.idx0, yt.idx1, self.src_w, self.src_h)];
        let p11 =
            self.rgb_pixels[rotation.source_pixel_index(xt.idx1, yt.idx1, self.src_w, self.src_h)];
        let (fx, fy) = (xt.frac.cast_signed(), yt.frac.cast_signed());
        let (ifx, ify) = (BILINEAR_FP_ONE - fx, BILINEAR_FP_ONE - fy);
        let (w00, w10, w01, w11) = (ifx * ify, fx * ify, ifx * fy, fx * fy);
        std::array::from_fn(|ch| {
            let acc = i32::from(p00[ch]) * w00
                + i32::from(p10[ch]) * w10
                + i32::from(p01[ch]) * w01
                + i32::from(p11[ch]) * w11
                + BILINEAR_WEIGHT_ROUND;
            (acc >> BILINEAR_WEIGHT_BITS).clamp(0, MAX_CHANNEL_I32)
        })
    }

    #[inline]
    fn bilinear_pixels_simd(
        &self,
        rotation: QuarterRotation,
        luts: &BilinearAxisLuts,
        dy: usize,
        dx_base: usize,
        step: usize,
    ) -> (SimdLanes, SimdLanes, SimdLanes) {
        let yt = luts.y_lut[dy];
        let fy = i32x8::splat(yt.frac.cast_signed());
        let ify = i32x8::splat(BILINEAR_FP_ONE - yt.frac.cast_signed());
        let taps: [BilinearTap; SIMD_LANES] =
            std::array::from_fn(|lane| luts.x_lut[dx_base + lane * step]);
        let fx = i32x8::from(taps.map(|t| t.frac.cast_signed()));
        let ifx = i32x8::splat(BILINEAR_FP_ONE) - fx;
        let (w00, w10, w01, w11) = (ifx * ify, fx * ify, ifx * fy, fx * fy);
        let round = i32x8::splat(BILINEAR_WEIGHT_ROUND);
        let ceil = i32x8::splat(MAX_CHANNEL_I32);
        let p00: [[u8; 3]; SIMD_LANES] = taps.map(|t| {
            self.rgb_pixels[rotation.source_pixel_index(t.idx0, yt.idx0, self.src_w, self.src_h)]
        });
        let p10: [[u8; 3]; SIMD_LANES] = taps.map(|t| {
            self.rgb_pixels[rotation.source_pixel_index(t.idx1, yt.idx0, self.src_w, self.src_h)]
        });
        let p01: [[u8; 3]; SIMD_LANES] = taps.map(|t| {
            self.rgb_pixels[rotation.source_pixel_index(t.idx0, yt.idx1, self.src_w, self.src_h)]
        });
        let p11: [[u8; 3]; SIMD_LANES] = taps.map(|t| {
            self.rgb_pixels[rotation.source_pixel_index(t.idx1, yt.idx1, self.src_w, self.src_h)]
        });
        let interp = |ch: usize| -> SimdLanes {
            let c00 = i32x8::from(p00.map(|p| i32::from(p[ch])));
            let c10 = i32x8::from(p10.map(|p| i32::from(p[ch])));
            let c01 = i32x8::from(p01.map(|p| i32::from(p[ch])));
            let c11 = i32x8::from(p11.map(|p| i32::from(p[ch])));
            ((c00 * w00 + c10 * w10 + c01 * w01 + c11 * w11 + round) >> BILINEAR_WEIGHT_BITS)
                .max(i32x8::ZERO)
                .min(ceil)
                .to_array()
        };
        (interp(0), interp(1), interp(2))
    }

    #[inline]
    pub(super) fn sample_pixel(&self, dy: usize, dx: usize) -> [i32; 3] {
        match &self.sampler {
            RgbSamplerKind::UnrotatedNearest {
                crop_y,
                crop_h,
                cols,
            } => {
                let row = (crop_y + dy * crop_h / self.dst_h).min(self.src_h - 1) * self.src_w;
                let sx = match cols {
                    NearestColumnMap::Identity { crop_x } => crop_x + dx,
                    NearestColumnMap::Scaled(lut) => lut[dx],
                };
                self.rgb_pixels[row + sx].map(i32::from)
            }
            RgbSamplerKind::OrientedNearest {
                rotation,
                x_lut,
                y_lut,
            } => {
                let idx = rotation.source_pixel_index(x_lut[dx], y_lut[dy], self.src_w, self.src_h);
                self.rgb_pixels[idx].map(i32::from)
            }
            RgbSamplerKind::Bilinear { rotation, luts } => {
                self.bilinear_pixel(*rotation, luts.x_lut[dx], luts.y_lut[dy])
            }
        }
    }

    #[inline]
    pub(super) fn sample_rgb_2x2_avg(&self, uv_row: usize, uv_col: usize) -> [i32; 3] {
        let y0 = uv_row * CHROMA_SUBSAMPLING;
        let y1 = (y0 + 1).min(self.dst_h - 1);
        let x0 = uv_col * CHROMA_SUBSAMPLING;
        let x1 = (x0 + 1).min(self.dst_w - 1);
        let p00 = self.sample_pixel(y0, x0);
        let p10 = self.sample_pixel(y0, x1);
        let p01 = self.sample_pixel(y1, x0);
        let p11 = self.sample_pixel(y1, x1);
        std::array::from_fn(|ch| {
            (p00[ch] + p10[ch] + p01[ch] + p11[ch] + BOX_AVG_ROUND) >> BOX_AVG_SHIFT
        })
    }

    #[inline]
    fn avg_2x2_lanes(a: SimdLanes, b: SimdLanes, c: SimdLanes, d: SimdLanes) -> SimdLanes {
        ((i32x8::from(a)
            + i32x8::from(b)
            + i32x8::from(c)
            + i32x8::from(d)
            + i32x8::splat(BOX_AVG_ROUND))
            >> BOX_AVG_SHIFT)
            .to_array()
    }

    #[inline]
    fn sample_pixels_simd(
        &self,
        dy: usize,
        dx_base: usize,
        step: usize,
    ) -> (SimdLanes, SimdLanes, SimdLanes) {
        match &self.sampler {
            RgbSamplerKind::Bilinear { rotation, luts } => {
                self.bilinear_pixels_simd(*rotation, luts, dy, dx_base, step)
            }
            RgbSamplerKind::UnrotatedNearest {
                crop_y,
                crop_h,
                cols,
            } => {
                let row = (crop_y + dy * crop_h / self.dst_h).min(self.src_h - 1) * self.src_w;
                let mut r = [0_i32; SIMD_LANES];
                let mut g = [0_i32; SIMD_LANES];
                let mut b = [0_i32; SIMD_LANES];
                for lane in 0..SIMD_LANES {
                    let dx = dx_base + lane * step;
                    let sx = match cols {
                        NearestColumnMap::Identity { crop_x } => crop_x + dx,
                        NearestColumnMap::Scaled(lut) => lut[dx],
                    };
                    let [pr, pg, pb] = self.rgb_pixels[row + sx].map(i32::from);
                    r[lane] = pr;
                    g[lane] = pg;
                    b[lane] = pb;
                }
                (r, g, b)
            }
            RgbSamplerKind::OrientedNearest {
                rotation,
                x_lut,
                y_lut,
            } => {
                let uy = y_lut[dy];
                let mut r = [0_i32; SIMD_LANES];
                let mut g = [0_i32; SIMD_LANES];
                let mut b = [0_i32; SIMD_LANES];
                for lane in 0..SIMD_LANES {
                    let ux = x_lut[dx_base + lane * step];
                    let idx = rotation.source_pixel_index(ux, uy, self.src_w, self.src_h);
                    let [pr, pg, pb] = self.rgb_pixels[idx].map(i32::from);
                    r[lane] = pr;
                    g[lane] = pg;
                    b[lane] = pb;
                }
                (r, g, b)
            }
        }
    }

    #[inline]
    fn sample_rgb_2x2_avg_simd(
        &self,
        y0: usize,
        y1: usize,
        dx_base: usize,
    ) -> (SimdLanes, SimdLanes, SimdLanes) {
        let (r00, g00, b00) = self.sample_pixels_simd(y0, dx_base, CHROMA_SUBSAMPLING);
        let (r10, g10, b10) = self.sample_pixels_simd(y0, dx_base + 1, CHROMA_SUBSAMPLING);
        let ((r01, g01, b01), (r11, g11, b11)) = if y1 == y0 {
            ((r00, g00, b00), (r10, g10, b10))
        } else {
            (
                self.sample_pixels_simd(y1, dx_base, CHROMA_SUBSAMPLING),
                self.sample_pixels_simd(y1, dx_base + 1, CHROMA_SUBSAMPLING),
            )
        };
        (
            Self::avg_2x2_lanes(r00, r10, r01, r11),
            Self::avg_2x2_lanes(g00, g10, g01, g11),
            Self::avg_2x2_lanes(b00, b10, b01, b11),
        )
    }

    fn encode_chroma_samples(
        &self,
        uv_row: usize,
        mut write: impl FnMut(usize, usize, &[u8], &[u8]),
    ) {
        let chroma_cols = self.dst_w.div_ceil(CHROMA_SUBSAMPLING);
        let full_pairs = self.dst_w / CHROMA_SUBSAMPLING;
        let simd_blocks = full_pairs / SIMD_LANES;
        let y0 = uv_row * CHROMA_SUBSAMPLING;
        let y1 = (y0 + 1).min(self.dst_h - 1);
        for blk in 0..simd_blocks {
            let uv_col_base = blk * SIMD_LANES;
            let (r, g, b) = self.sample_rgb_2x2_avg_simd(y0, y1, uv_col_base * CHROMA_SUBSAMPLING);
            let (u_block, v_block) = self.format.encode_chroma_blocks(&r, &g, &b);
            write(uv_col_base, SIMD_LANES, &u_block, &v_block);
        }
        for uv_col in (simd_blocks * SIMD_LANES)..chroma_cols {
            let rgb = self.sample_rgb_2x2_avg(uv_row, uv_col);
            let [u, v] = self.format.encode_chroma_sample(rgb);
            write(uv_col, 1, u.bytes(), v.bytes());
        }
    }
}

impl YuvRowEncoder for RgbYuvRowEncoder<'_> {
    fn dst_w(&self) -> usize {
        self.dst_w
    }

    fn dst_h(&self) -> usize {
        self.dst_h
    }

    fn format(&self) -> YuvSampleFormat {
        self.format
    }

    fn luma_row(&self, dy: usize, y_row: &mut [u8], pixel_stride: usize) {
        const LUMA_BURST_SAMPLES: usize = 256;
        const LUMA_BURST_BYTES: usize = LUMA_BURST_SAMPLES * 2;
        let bps = self.format.bytes_per_sample();
        let simd_blocks = self.dst_w / SIMD_LANES;
        if pixel_stride == bps
            && let Some(out) = y_row.get_mut(..self.dst_w * bps)
        {
            let mut stage = [0_u8; LUMA_BURST_BYTES];
            let blocks_per_burst = LUMA_BURST_SAMPLES / SIMD_LANES;
            for burst_blk in (0..simd_blocks).step_by(blocks_per_burst) {
                let end_blk = (burst_blk + blocks_per_burst).min(simd_blocks);
                let count_blk = end_blk - burst_blk;
                let block_bytes = SIMD_LANES * bps;
                for i in 0..count_blk {
                    let dx_base = (burst_blk + i) * SIMD_LANES;
                    let (r, g, b) = self.sample_pixels_simd(dy, dx_base, 1);
                    let block = self.format.encode_luma_block(&r, &g, &b);
                    stage[i * block_bytes..(i + 1) * block_bytes]
                        .copy_from_slice(&block[..block_bytes]);
                }
                let dst_off = burst_blk * block_bytes;
                let total = count_blk * block_bytes;
                out[dst_off..dst_off + total].copy_from_slice(&stage[..total]);
            }
            for dx in (simd_blocks * SIMD_LANES)..self.dst_w {
                let sample = self.format.encode_luma_sample(self.sample_pixel(dy, dx));
                write_sample(out, dx * bps, sample);
            }
            return;
        }
        for blk in 0..simd_blocks {
            let dx_base = blk * SIMD_LANES;
            let (r, g, b) = self.sample_pixels_simd(dy, dx_base, 1);
            let block = self.format.encode_luma_block(&r, &g, &b);
            write_block(
                y_row,
                dx_base * pixel_stride,
                pixel_stride,
                bps,
                &block,
                SIMD_LANES,
            );
        }
        for dx in (simd_blocks * SIMD_LANES)..self.dst_w {
            let sample = self.format.encode_luma_sample(self.sample_pixel(dy, dx));
            write_sample(y_row, dx * pixel_stride, sample);
        }
    }

    fn chroma_row(&self, uv_row: usize, out: ChromaRowMut<'_>) {
        let bps = self.format.bytes_per_sample();
        match out {
            ChromaRowMut::Interleaved(row, placement) => {
                let pair = CHROMA_SUBSAMPLING * bps;
                let packed_order = placement.packed_pair_order(bps);
                let base_offset = placement.u_offset.min(placement.v_offset);
                self.encode_chroma_samples(uv_row, |uv_col, lanes, u, v| {
                    if let Some(cr_first) = packed_order {
                        let mut interleaved = [0_u8; 2 * SAMPLE_BLOCK_BYTES];
                        let (first, second) = if cr_first { (v, u) } else { (u, v) };
                        for lane in 0..lanes {
                            for byte in 0..bps {
                                interleaved[lane * pair + byte] = first[lane * bps + byte];
                                interleaved[lane * pair + bps + byte] = second[lane * bps + byte];
                            }
                        }
                        write_block(
                            row,
                            base_offset + uv_col * pair,
                            pair,
                            pair,
                            &interleaved,
                            lanes,
                        );
                    } else {
                        write_block(
                            row,
                            placement.u_offset + uv_col * placement.u_pixel_stride,
                            placement.u_pixel_stride,
                            bps,
                            u,
                            lanes,
                        );
                        write_block(
                            row,
                            placement.v_offset + uv_col * placement.v_pixel_stride,
                            placement.v_pixel_stride,
                            bps,
                            v,
                            lanes,
                        );
                    }
                });
            }
            ChromaRowMut::Planar {
                u: u_out,
                v: v_out,
                u_pixel_stride,
                v_pixel_stride,
            } => {
                self.encode_chroma_samples(uv_row, |uv_col, lanes, u, v| {
                    write_block(
                        u_out,
                        uv_col * u_pixel_stride,
                        u_pixel_stride,
                        bps,
                        u,
                        lanes,
                    );
                    write_block(
                        v_out,
                        uv_col * v_pixel_stride,
                        v_pixel_stride,
                        bps,
                        v,
                        lanes,
                    );
                });
            }
        }
    }
}
