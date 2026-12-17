//! Zero-unsafe cached-offset tile gather and bit-exact `wide::i32x8` SIMD `YUV_420_888` &
//! `BGRA8888` -> `RGB8` conversion with sensor rotation, horizontal mirroring, and zoom crop.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicU64, Ordering as AtomicOrdering},
};

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::i32x8;

pub(crate) const RGB_CHANNELS: usize = 3;
pub(crate) const RGBA_CHANNELS: usize = 4;
pub(crate) const SIMD_LANES: usize = 8;
pub(crate) const MAX_CHANNEL_I32: i32 = 255;

const RGB_SIMD_CHUNK_BYTES: usize = SIMD_LANES * RGB_CHANNELS;
const SUBSAMPLED_CHROMA_LANES: usize = SIMD_LANES / 2;
const MIN_CROP_FACTOR: f64 = 1.0;
const MAX_CROP_FACTOR: f64 = 16.0;
const CHROMA_OFFSET: i32 = 128;
const UPRIGHT_GATHER_TILE: usize = 32;
const CACHE_SLOTS: usize = 4;
const PREVIEW_POOL_SLOTS: usize = 2;
const MAX_POOLED_PIXELS: usize = 2560 * 1440;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_PIXELS: usize = 786_432;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_ROWS: usize = 64;

/// BT.601 full-range `Cr -> R` coefficient in 16.16 fixed point.
pub const V_TO_R_FP: i32 = 89_830;
/// BT.601 full-range `Cb -> -G` coefficient in 16.16 fixed point.
pub const U_TO_G_FP: i32 = 22_127;
/// BT.601 full-range `Cr -> -G` coefficient in 16.16 fixed point.
pub const V_TO_G_FP: i32 = 45_744;
/// BT.601 full-range `Cb -> B` coefficient in 16.16 fixed point.
pub const U_TO_B_FP: i32 = 113_538;

/// Borrowed `YUV` plane descriptor with byte row and sample strides (handles `I420`, `NV12`, `NV21`, `P010`).
#[derive(Debug, Clone, Copy)]
pub struct YuvPlane<'a> {
    /// Raw plane bytes.
    pub data: &'a [u8],
    /// Byte distance between consecutive rows.
    pub row_stride: usize,
    /// Byte distance between consecutive samples within a row (`1` planar, `2` semi-planar / `P010`, `4` interleaved `P010` UV).
    pub pixel_stride: usize,
}

/// Source frame geometry and target orientation/mirror/crop transform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct YuvToRgbParams {
    /// Source width in pixels.
    pub src_width: u32,
    /// Source height in pixels.
    pub src_height: u32,
    /// Output width in pixels.
    pub target_width: u32,
    /// Output height in pixels.
    pub target_height: u32,
    /// Clockwise sensor rotation in degrees (`0`, `90`, `180`, `270`).
    pub sensor_orientation_degrees: i32,
    /// Whether to mirror the upright image horizontally (front-facing cameras).
    pub mirror_horizontal: bool,
    /// Digital zoom crop factor (`1.0..=16.0`).
    pub crop_factor: f64,
}

impl YuvToRgbParams {
    /// Unrotated, unmirrored, uncropped `1:1` geometry of `width × height`.
    #[must_use]
    pub const fn identity(width: u32, height: u32) -> Self {
        Self {
            src_width: width,
            src_height: height,
            target_width: width,
            target_height: height,
            sensor_orientation_degrees: 0,
            mirror_horizontal: false,
            crop_factor: 1.0,
        }
    }
}

/// Center-crop window `(x, width, y, height)` matching `target_w : target_h` and narrowed by `crop_factor`.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped crop dimensions fit in positive u32"
)]
pub fn center_crop_window_coords(
    upright_w: u32,
    upright_h: u32,
    target_w: u32,
    target_h: u32,
    crop_factor: f64,
) -> (u32, u32, u32, u32) {
    let (sw, sh) = (u64::from(upright_w.max(1)), u64::from(upright_h.max(1)));
    let (dw, dh) = (u64::from(target_w.max(1)), u64::from(target_h.max(1)));
    let (bx, bw, by, bh) = match (sw * dh).cmp(&(sh * dw)) {
        std::cmp::Ordering::Greater => {
            let cw = ((sh * dw) / dh).clamp(1, sw) as u32;
            ((upright_w - cw) / 2, cw, 0, upright_h)
        }
        std::cmp::Ordering::Less => {
            let ch = ((sw * dh) / dw).clamp(1, sh) as u32;
            (0, upright_w, (upright_h - ch) / 2, ch)
        }
        std::cmp::Ordering::Equal => (0, upright_w, 0, upright_h),
    };
    let crop = if crop_factor.is_finite() {
        crop_factor.clamp(MIN_CROP_FACTOR, MAX_CROP_FACTOR)
    } else {
        MIN_CROP_FACTOR
    };
    if crop <= MIN_CROP_FACTOR + 1.0e-4 {
        return (bx, bw, by, bh);
    }
    let zw = ((f64::from(bw) / crop) as u32).clamp(1, bw.max(1));
    let zh = ((f64::from(bh) / crop) as u32).clamp(1, bh.max(1));
    (bx + (bw - zw) / 2, zw, by + (bh - zh) / 2, zh)
}

pub(crate) fn for_each_row_zip<T, F>(buf: &mut [u8], row_stride: usize, items: &[T], op: F)
where
    T: Sync,
    F: Fn(&mut [u8], &T) + Sync + Send,
{
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if buf.len() >= MIN_PARALLEL_PIXELS * RGB_CHANNELS {
        buf.par_chunks_mut(row_stride)
            .with_min_len(MIN_PARALLEL_ROWS)
            .zip(items.par_iter())
            .for_each(|(row, item)| op(row, item));
        return;
    }
    for (row, item) in buf.chunks_mut(row_stride).zip(items.iter()) {
        op(row, item);
    }
}

#[expect(clippy::cast_possible_truncation, reason = "bounded by src_len (u32)")]
fn axis_lut(target_len: u32, src_len: u32, start: u32, span: u32, invert: bool) -> Vec<u32> {
    let max_src = src_len.saturating_sub(1);
    let span_u64 = u64::from(span.clamp(1, src_len.max(1)));
    let start_u64 = u64::from(start.min(max_src));
    let n = u64::from(target_len.max(1));
    (0..target_len)
        .map(|i| {
            let mapped = if invert { target_len - 1 - i } else { i };
            ((start_u64 + (u64::from(mapped) * span_u64) / n) as u32).min(max_src)
        })
        .collect()
}

/// Cached nearest-neighbor source coordinate tables for a [`YuvToRgbParams`] geometry.
#[derive(Debug)]
pub struct OrientedAxisLuts {
    /// Monotonic cache generation identifier.
    pub id: u64,
    /// `true` when source axes are transposed (`90°` or `270°` rotation).
    pub transposed: bool,
    /// Per-destination-column source index table.
    pub x_lut: Vec<u32>,
    /// Per-destination-row source index table.
    pub y_lut: Vec<u32>,
}

static NEXT_LUT_ID: AtomicU64 = AtomicU64::new(1);
static AXIS_LUT_CACHE: Mutex<Vec<(YuvToRgbParams, Arc<OrientedAxisLuts>)>> = Mutex::new(Vec::new());

/// Looks up or builds cached [`OrientedAxisLuts`] for `params`.
#[must_use]
pub fn cached_oriented_axis_luts(params: &YuvToRgbParams) -> Arc<OrientedAxisLuts> {
    let mut cache = AXIS_LUT_CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(pos) = cache.iter().position(|(k, _)| k == params) {
        let entry = cache.remove(pos);
        let luts = Arc::clone(&entry.1);
        cache.insert(0, entry);
        return luts;
    }
    let (tw, th, sw, sh) = (
        params.target_width,
        params.target_height,
        params.src_width,
        params.src_height,
    );
    let rot = params.sensor_orientation_degrees.rem_euclid(360);
    let transposed = rot == 90 || rot == 270;
    let (uw, uh) = if transposed { (sh, sw) } else { (sw, sh) };
    let (cx, cw, cy, ch) = center_crop_window_coords(uw, uh, tw, th, params.crop_factor);
    let m = params.mirror_horizontal;
    let x_lut = match rot {
        90 => axis_lut(tw, sh, cx, cw, !m),
        270 => axis_lut(tw, sh, cx, cw, m),
        180 => axis_lut(tw, sw, cx, cw, !m),
        _ => axis_lut(tw, sw, cx, cw, m),
    };
    let y_lut = match rot {
        90 => axis_lut(th, sw, cy, ch, false),
        180 => axis_lut(th, sh, cy, ch, true),
        270 => axis_lut(th, sw, cy, ch, true),
        _ => axis_lut(th, sh, cy, ch, false),
    };
    let luts = Arc::new(OrientedAxisLuts {
        id: NEXT_LUT_ID.fetch_add(1, AtomicOrdering::Relaxed),
        transposed,
        x_lut,
        y_lut,
    });
    cache.insert(0, (*params, Arc::clone(&luts)));
    cache.truncate(CACHE_SLOTS);
    luts
}

/// Tightly packed upright `YUV` planes produced by [`Yuv420Sampler::gather_upright`].
#[derive(Debug, Default)]
pub struct UprightYuv420 {
    /// Upright luma width in pixels.
    pub width: usize,
    /// Upright luma height in pixels.
    pub height: usize,
    /// `true` if `u`/`v` are `4:2:0` subsampled (`ceil(w/2) × ceil(h/2)`), `false` if `1:1` with luma.
    pub chroma_subsampled: bool,
    /// Packed luma samples.
    pub y: Vec<u8>,
    /// Packed `Cb` (`U`) samples.
    pub u: Vec<u8>,
    /// Packed `Cr` (`V`) samples.
    pub v: Vec<u8>,
}

impl UprightYuv420 {
    /// Samples per row of `u` and `v`.
    #[must_use]
    pub const fn chroma_width(&self) -> usize {
        if self.chroma_subsampled {
            self.width.div_ceil(2)
        } else {
            self.width
        }
    }

    /// Number of rows in `u` and `v`.
    #[must_use]
    pub const fn chroma_height(&self) -> usize {
        if self.chroma_subsampled {
            self.height.div_ceil(2)
        } else {
            self.height
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SamplerKey {
    lut_id: u64,
    dst_w: usize,
    dst_h: usize,
    strides: [(usize, usize); 3],
}

#[derive(Debug)]
struct SamplerOffsets {
    row_y: Vec<usize>,
    row_u: Vec<usize>,
    row_v: Vec<usize>,
    col_y: Vec<usize>,
    col_u: Vec<usize>,
    col_v: Vec<usize>,
    half_row_u: Vec<usize>,
    half_row_v: Vec<usize>,
    half_col_u: Vec<usize>,
    half_col_v: Vec<usize>,
    chroma_subsampled: bool,
    max_y: usize,
    max_u: usize,
    max_v: usize,
}

static SAMPLER_CACHE: Mutex<Vec<(SamplerKey, Arc<SamplerOffsets>)>> = Mutex::new(Vec::new());
static PREVIEW_POOL: Mutex<Vec<UprightYuv420>> = Mutex::new(Vec::new());

fn pairs_intact(offsets: &[usize]) -> bool {
    offsets.chunks(2).all(|p| p.iter().all(|&o| o == p[0]))
}

/// Precomputed zero-multiply byte-offset gatherer for `YUV_420_888` planes.
#[derive(Debug)]
pub struct Yuv420Sampler<'a> {
    y: &'a [u8],
    u: &'a [u8],
    v: &'a [u8],
    offsets: Arc<SamplerOffsets>,
}

impl<'a> Yuv420Sampler<'a> {
    /// Creates a bounds-validated sampler for `dst_w × dst_h`, returning `None` if planes are short.
    #[must_use]
    pub fn new(
        y: YuvPlane<'a>,
        u: YuvPlane<'a>,
        v: YuvPlane<'a>,
        luts: &OrientedAxisLuts,
        dst_w: usize,
        dst_h: usize,
    ) -> Option<Self> {
        let (x_lut, y_lut) = (luts.x_lut.get(..dst_w)?, luts.y_lut.get(..dst_h)?);
        let strides = [
            (y.row_stride, y.pixel_stride),
            (u.row_stride, u.pixel_stride),
            (v.row_stride, v.pixel_stride),
        ];
        let key = SamplerKey {
            lut_id: luts.id,
            dst_w,
            dst_h,
            strides,
        };
        let offsets = {
            let mut cache = SAMPLER_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(pos) = cache.iter().position(|(k, _)| *k == key) {
                let entry = cache.remove(pos);
                let arc = Arc::clone(&entry.1);
                cache.insert(0, entry);
                arc
            } else {
                let axes = |(rs, ps)| if luts.transposed { (ps, rs) } else { (rs, ps) };
                let ((ry, cy), (ru, cu), (rv, cv)) =
                    (axes(strides[0]), axes(strides[1]), axes(strides[2]));
                let lo =
                    |l: &[u32], s: usize| l.iter().map(|&p| p as usize * s).collect::<Vec<_>>();
                let co = |l: &[u32], s: usize| {
                    l.iter().map(|&p| (p as usize >> 1) * s).collect::<Vec<_>>()
                };
                let half = |o: &[usize]| o.iter().step_by(2).copied().collect::<Vec<_>>();
                let mx = |o: &[usize]| o.iter().copied().max().unwrap_or(0);
                let (row_y, col_y) = (lo(y_lut, ry), lo(x_lut, cy));
                let (row_u, col_u) = (co(y_lut, ru), co(x_lut, cu));
                let (row_v, col_v) = (co(y_lut, rv), co(x_lut, cv));
                let built = Arc::new(SamplerOffsets {
                    half_row_u: half(&row_u),
                    half_row_v: half(&row_v),
                    half_col_u: half(&col_u),
                    half_col_v: half(&col_v),
                    chroma_subsampled: pairs_intact(&row_u)
                        && pairs_intact(&row_v)
                        && pairs_intact(&col_u)
                        && pairs_intact(&col_v),
                    max_y: mx(&row_y).saturating_add(mx(&col_y)),
                    max_u: mx(&row_u).saturating_add(mx(&col_u)),
                    max_v: mx(&row_v).saturating_add(mx(&col_v)),
                    row_y,
                    row_u,
                    row_v,
                    col_y,
                    col_u,
                    col_v,
                });
                cache.insert(0, (key, Arc::clone(&built)));
                cache.truncate(CACHE_SLOTS);
                built
            }
        };
        (offsets.max_y < y.data.len()
            && offsets.max_u < u.data.len()
            && offsets.max_v < v.data.len())
        .then_some(Self {
            y: y.data,
            u: u.data,
            v: v.data,
            offsets,
        })
    }

    /// Gathers cache-friendly `32×32` tiles into tightly packed upright planes `out`.
    pub fn gather_upright(&self, dst_w: usize, dst_h: usize, out: &mut UprightYuv420) -> bool {
        let o = &*self.offsets;
        if o.col_y.len() < dst_w || o.row_y.len() < dst_h {
            return false;
        }
        let sub = o.chroma_subsampled
            || (pairs_intact(&o.row_u[..dst_h])
                && pairs_intact(&o.row_v[..dst_h])
                && pairs_intact(&o.col_u[..dst_w])
                && pairs_intact(&o.col_v[..dst_w]));
        out.width = dst_w;
        out.height = dst_h;
        out.chroma_subsampled = sub;
        out.y.resize(dst_w * dst_h, 0);
        gather_plane_tiled(self.y, &o.row_y[..dst_h], &o.col_y[..dst_w], &mut out.y);
        let (cw, ch) = (out.chroma_width(), out.chroma_height());
        out.u.resize(cw * ch, 0);
        out.v.resize(cw * ch, 0);
        if sub {
            gather_plane_tiled(self.u, &o.half_row_u[..ch], &o.half_col_u[..cw], &mut out.u);
            gather_plane_tiled(self.v, &o.half_row_v[..ch], &o.half_col_v[..cw], &mut out.v);
        } else {
            gather_plane_tiled(self.u, &o.row_u[..dst_h], &o.col_u[..dst_w], &mut out.u);
            gather_plane_tiled(self.v, &o.row_v[..dst_h], &o.col_v[..dst_w], &mut out.v);
        }
        true
    }
}

fn gather_plane_tiled(src: &[u8], rows: &[usize], cols: &[usize], dst: &mut [u8]) {
    let width = cols.len();
    if width == 0 {
        return;
    }
    let gather_band = |(band, chunk): (usize, &mut [u8])| {
        let r0 = band * UPRIGHT_GATHER_TILE;
        let band_rows = &rows[r0..r0 + chunk.len() / width];
        let tile_h = band_rows.len();
        let r_span = band_rows
            .first()
            .zip(band_rows.last())
            .map_or(0, |(&a, &b)| a.abs_diff(b));
        for col0 in (0..width).step_by(UPRIGHT_GATHER_TILE) {
            let tc = &cols[col0..(col0 + UPRIGHT_GATHER_TILE).min(width)];
            let tw = tc.len();
            let c_span = tc
                .first()
                .zip(tc.last())
                .map_or(0, |(&a, &b)| a.abs_diff(b));
            if tile_h <= UPRIGHT_GATHER_TILE && r_span < c_span {
                let mut tile = [0_u8; UPRIGHT_GATHER_TILE * UPRIGHT_GATHER_TILE];
                for (c, &co) in tc.iter().enumerate() {
                    for (r, &ro) in band_rows.iter().enumerate() {
                        tile[r * UPRIGHT_GATHER_TILE + c] = src[ro + co];
                    }
                }
                for (r, out_row) in chunk.chunks_mut(width).take(tile_h).enumerate() {
                    out_row[col0..col0 + tw].copy_from_slice(
                        &tile[r * UPRIGHT_GATHER_TILE..r * UPRIGHT_GATHER_TILE + tw],
                    );
                }
            } else {
                for (out_row, &ro) in chunk.chunks_mut(width).zip(band_rows) {
                    for (slot, &co) in out_row[col0..col0 + tw].iter_mut().zip(tc) {
                        *slot = src[ro + co];
                    }
                }
            }
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if dst.len() >= MIN_PARALLEL_PIXELS {
        dst.par_chunks_mut(width * UPRIGHT_GATHER_TILE)
            .with_min_len(4)
            .enumerate()
            .for_each(gather_band);
        return;
    }
    dst.chunks_mut(width * UPRIGHT_GATHER_TILE)
        .enumerate()
        .for_each(gather_band);
}

/// Samples raw `(Y, U, V)` values at source pixel `(sx, sy)` with safe plane-end clamping.
#[inline]
#[must_use]
pub fn sample_yuv420(
    y: &YuvPlane<'_>,
    u: &YuvPlane<'_>,
    v: &YuvPlane<'_>,
    sx: usize,
    sy: usize,
) -> [i32; 3] {
    let yi = (sy * y.row_stride + sx * y.pixel_stride).min(y.data.len() - 1);
    let (cx, cy) = (sx >> 1, sy >> 1);
    let ui = (cy * u.row_stride + cx * u.pixel_stride).min(u.data.len() - 1);
    let vi = (cy * v.row_stride + cx * v.pixel_stride).min(v.data.len() - 1);
    [
        i32::from(y.data[yi]),
        i32::from(u.data[ui]),
        i32::from(v.data[vi]),
    ]
}

/// Maps oriented coordinates `(mapped_x, mapped_y)` back to source `(sx, sy)`.
#[inline]
#[must_use]
pub const fn oriented_source_xy(mapped_x: u32, mapped_y: u32, transposed: bool) -> (usize, usize) {
    if transposed {
        (mapped_y as usize, mapped_x as usize)
    } else {
        (mapped_x as usize, mapped_y as usize)
    }
}

/// BT.601 full-range `YCbCr -> RGB8` scalar conversion (`16.16` fixed point).
#[inline]
#[must_use]
pub fn yuv_to_rgb_scalar([yv, u, v]: [i32; 3]) -> [i32; 3] {
    let (du, dv) = (u - CHROMA_OFFSET, v - CHROMA_OFFSET);
    [
        (yv + ((V_TO_R_FP * dv) >> 16)).clamp(0, MAX_CHANNEL_I32),
        (yv - ((U_TO_G_FP * du + V_TO_G_FP * dv) >> 16)).clamp(0, MAX_CHANNEL_I32),
        (yv + ((U_TO_B_FP * du) >> 16)).clamp(0, MAX_CHANNEL_I32),
    ]
}

/// 8-lane `wide::i32x8` SIMD twin of [`yuv_to_rgb_scalar`], bit-exact across every lane.
#[inline]
#[must_use]
pub fn yuv_to_rgb_simd(luma: i32x8, u: i32x8, v: i32x8) -> (i32x8, i32x8, i32x8) {
    let off = i32x8::splat(CHROMA_OFFSET);
    let ceil = i32x8::splat(MAX_CHANNEL_I32);
    let blue_diff = u - off;
    let red_diff = v - off;
    let r_d: i32x8 = (red_diff * i32x8::splat(V_TO_R_FP)) >> 16_i32;
    let g_d: i32x8 =
        ((blue_diff * i32x8::splat(U_TO_G_FP)) + (red_diff * i32x8::splat(V_TO_G_FP))) >> 16_i32;
    let b_d: i32x8 = (blue_diff * i32x8::splat(U_TO_B_FP)) >> 16_i32;
    (
        (luma + r_d).max(i32x8::ZERO).min(ceil),
        (luma - g_d).max(i32x8::ZERO).min(ceil),
        (luma + b_d).max(i32x8::ZERO).min(ceil),
    )
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped 0..=255 channels fit in u8"
)]
fn decode_upright_row(dy: usize, dst_row: &mut [[u8; 3]], up: &UprightYuv420) {
    let (w, cw) = (up.width, up.chroma_width());
    let cy = if up.chroma_subsampled { dy >> 1 } else { dy };
    let y_s = &up.y[dy * w..(dy + 1) * w];
    let u_s = &up.u[cy * cw..(cy + 1) * cw];
    let v_s = &up.v[cy * cw..(cy + 1) * cw];
    let (dst_blks, dst_tail) = dst_row[..w].as_chunks_mut::<SIMD_LANES>();
    let (y_blks, y_tail) = y_s.as_chunks::<SIMD_LANES>();
    if up.chroma_subsampled {
        let u_blks = u_s.as_chunks::<SUBSAMPLED_CHROMA_LANES>().0;
        let v_blks = v_s.as_chunks::<SUBSAMPLED_CHROMA_LANES>().0;
        for (((ob, yb), ub), vb) in dst_blks.iter_mut().zip(y_blks).zip(u_blks).zip(v_blks) {
            let (r, g, b) = yuv_to_rgb_simd(
                i32x8::from(yb.map(i32::from)),
                i32x8::from(std::array::from_fn(|l| i32::from(ub[l >> 1]))),
                i32x8::from(std::array::from_fn(|l| i32::from(vb[l >> 1]))),
            );
            let (ra, ga, ba) = (r.to_array(), g.to_array(), b.to_array());
            *ob = std::array::from_fn(|l| [ra[l] as u8, ga[l] as u8, ba[l] as u8]);
        }
    } else {
        let u_blks = u_s[..w].as_chunks::<SIMD_LANES>().0;
        let v_blks = v_s[..w].as_chunks::<SIMD_LANES>().0;
        for (((ob, yb), ub), vb) in dst_blks.iter_mut().zip(y_blks).zip(u_blks).zip(v_blks) {
            let (r, g, b) = yuv_to_rgb_simd(
                i32x8::from(yb.map(i32::from)),
                i32x8::from(ub.map(i32::from)),
                i32x8::from(vb.map(i32::from)),
            );
            let (ra, ga, ba) = (r.to_array(), g.to_array(), b.to_array());
            *ob = std::array::from_fn(|l| [ra[l] as u8, ga[l] as u8, ba[l] as u8]);
        }
    }
    let tail_base = dst_blks.len() * SIMD_LANES;
    for (i, (px, &yv)) in dst_tail.iter_mut().zip(y_tail).enumerate() {
        let cx = if up.chroma_subsampled {
            usize::midpoint(tail_base, i)
        } else {
            tail_base + i
        };
        let [r, g, b] = yuv_to_rgb_scalar([i32::from(yv), i32::from(u_s[cx]), i32::from(v_s[cx])]);
        *px = [r as u8, g as u8, b as u8];
    }
}

/// Converts packed [`UprightYuv420`] planes into packed `RGB8` bytes (`width * height * 3`).
pub fn decode_upright_yuv_to_rgb(upright: &UprightYuv420, dst_rgb: &mut [u8]) {
    let (w, h) = (upright.width, upright.height);
    if w == 0 || h == 0 {
        return;
    }
    let dst = &mut dst_rgb.as_chunks_mut::<RGB_CHANNELS>().0[..w * h];
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if w * h >= MIN_PARALLEL_PIXELS {
        dst.par_chunks_mut(w)
            .with_min_len(MIN_PARALLEL_ROWS)
            .enumerate()
            .for_each(|(dy, row)| decode_upright_row(dy, row, upright));
        return;
    }
    for (dy, row) in dst.chunks_mut(w).enumerate() {
        decode_upright_row(dy, row, upright);
    }
}

/// Converts a `YUV_420_888` frame (`I420`, `NV12`, `NV21`, arbitrary strides) into `dst` (`RGB8`)
/// using cached tile gather + `wide::i32x8` SIMD + Rayon.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped 0..=255 channels fit in u8"
)]
pub fn yuv420_to_rgb_cpu_into(
    y: YuvPlane<'_>,
    u: YuvPlane<'_>,
    v: YuvPlane<'_>,
    params: &YuvToRgbParams,
    dst: &mut [u8],
) -> bool {
    let (tw, th) = (params.target_width as usize, params.target_height as usize);
    if tw == 0
        || th == 0
        || params.src_width == 0
        || params.src_height == 0
        || y.data.is_empty()
        || u.data.is_empty()
        || v.data.is_empty()
        || dst.len() < tw * th * RGB_CHANNELS
    {
        return false;
    }
    let row_bytes = tw * RGB_CHANNELS;
    let luts = cached_oriented_axis_luts(params);
    if let Some(sampler) = Yuv420Sampler::new(y, u, v, &luts, tw, th) {
        let mut up = PREVIEW_POOL
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop()
            .unwrap_or_default();
        let ok = sampler.gather_upright(tw, th, &mut up);
        if ok {
            decode_upright_yuv_to_rgb(&up, &mut dst[..row_bytes * th]);
        }
        if up.y.capacity() <= MAX_POOLED_PIXELS {
            let mut pool = PREVIEW_POOL.lock().unwrap_or_else(PoisonError::into_inner);
            if pool.len() < PREVIEW_POOL_SLOTS {
                pool.push(up);
            }
        }
        if ok {
            return true;
        }
    }
    for_each_row_zip(
        &mut dst[..row_bytes * th],
        row_bytes,
        &luts.y_lut,
        |row, &my| {
            let (rc, rr) = row.as_chunks_mut::<RGB_SIMD_CHUNK_BYTES>();
            let (xc, xr) = luts.x_lut.as_chunks::<SIMD_LANES>();
            for (pc, xb) in rc.iter_mut().zip(xc) {
                let (mut yl, mut ul, mut vl) = ([0; 8], [0; 8], [0; 8]);
                for l in 0..SIMD_LANES {
                    let (sx, sy) = oriented_source_xy(xb[l], my, luts.transposed);
                    let [ys, us, vs] = sample_yuv420(&y, &u, &v, sx, sy);
                    (yl[l], ul[l], vl[l]) = (ys, us, vs);
                }
                let (rv, gv, bv) =
                    yuv_to_rgb_simd(i32x8::from(yl), i32x8::from(ul), i32x8::from(vl));
                let (ra, ga, ba) = (rv.to_array(), gv.to_array(), bv.to_array());
                for l in 0..SIMD_LANES {
                    pc[l * 3] = ra[l] as u8;
                    pc[l * 3 + 1] = ga[l] as u8;
                    pc[l * 3 + 2] = ba[l] as u8;
                }
            }
            for (px, &mx) in rr.as_chunks_mut::<RGB_CHANNELS>().0.iter_mut().zip(xr) {
                let (sx, sy) = oriented_source_xy(mx, my, luts.transposed);
                let rgb = yuv_to_rgb_scalar(sample_yuv420(&y, &u, &v, sx, sy));
                *px = [rgb[0] as u8, rgb[1] as u8, rgb[2] as u8];
            }
        },
    );
    true
}

/// Validates whether `src_bgra` (`src_len`, `src_row_stride`) and `dst_len` cover `params`.
#[must_use]
pub fn can_convert_bgra_to_rgb(
    src_len: usize,
    src_row_stride: usize,
    params: &YuvToRgbParams,
    dst_len: usize,
) -> bool {
    valid_bgra_bounds(src_len, src_row_stride, params, dst_len).is_some()
}

fn valid_bgra_bounds(
    src_len: usize,
    src_row_stride: usize,
    params: &YuvToRgbParams,
    dst_len: usize,
) -> Option<(usize, usize)> {
    let (tw, th, sw, sh) = (
        params.target_width,
        params.target_height,
        params.src_width,
        params.src_height,
    );
    if tw == 0 || th == 0 || sw == 0 || sh == 0 {
        return None;
    }
    let min_src_stride = (sw as usize).saturating_mul(RGBA_CHANNELS);
    if src_row_stride < min_src_stride {
        return None;
    }
    let min_src = (sh as usize - 1)
        .saturating_mul(src_row_stride)
        .saturating_add(min_src_stride);
    let dst_row = (tw as usize).saturating_mul(RGB_CHANNELS);
    let min_dst = dst_row.saturating_mul(th as usize);
    (src_len >= min_src && dst_len >= min_dst).then_some((dst_row, min_dst))
}

/// Converts a strided `BGRA8888` buffer into packed `RGB8` honoring rotation, mirroring, and crop.
#[must_use]
pub fn bgra_to_rgb_cpu_into(
    src_bgra: &[u8],
    src_row_stride: usize,
    params: &YuvToRgbParams,
    dst_rgb: &mut [u8],
) -> bool {
    let Some((dst_row, min_dst)) =
        valid_bgra_bounds(src_bgra.len(), src_row_stride, params, dst_rgb.len())
    else {
        return false;
    };
    let unscaled = params.src_width == params.target_width
        && params.src_height == params.target_height
        && params.sensor_orientation_degrees.rem_euclid(360) == 0
        && !params.mirror_horizontal
        && (!params.crop_factor.is_finite() || params.crop_factor <= 1.0 + 1.0e-4);
    if unscaled {
        let sw_bytes = (params.target_width as usize) * RGBA_CHANNELS;
        let rows: Vec<usize> = (0..(params.target_height as usize)).collect();
        for_each_row_zip(&mut dst_rgb[..min_dst], dst_row, &rows, |row, &sy| {
            let src_px = src_bgra[sy * src_row_stride..sy * src_row_stride + sw_bytes]
                .as_chunks::<RGBA_CHANNELS>()
                .0;
            let dst_px = row.as_chunks_mut::<RGB_CHANNELS>().0;
            for (d, &[b, g, r, _]) in dst_px.iter_mut().zip(src_px) {
                *d = [r, g, b];
            }
        });
        return true;
    }
    let luts = cached_oriented_axis_luts(params);
    for_each_row_zip(&mut dst_rgb[..min_dst], dst_row, &luts.y_lut, |row, &my| {
        for (px, &mx) in row
            .as_chunks_mut::<RGB_CHANNELS>()
            .0
            .iter_mut()
            .zip(&luts.x_lut)
        {
            let (sx, sy) = oriented_source_xy(mx, my, luts.transposed);
            let idx = sy * src_row_stride + sx * RGBA_CHANNELS;
            *px = [src_bgra[idx + 2], src_bgra[idx + 1], src_bgra[idx]];
        }
    });
    true
}

/// Computes aspect-preserving output dimensions fitting an oriented frame inside `max_width × max_height`
/// without upscaling.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "scaled positive dimensions are clamped to >= 1"
)]
pub fn fit_dimensions_within(
    src_width: u32,
    src_height: u32,
    max_width: u32,
    max_height: u32,
    sensor_orientation_degrees: i32,
) -> (u32, u32) {
    let (sw, sh) = (f64::from(src_width.max(1)), f64::from(src_height.max(1)));
    let (mw, mh) = (f64::from(max_width.max(1)), f64::from(max_height.max(1)));
    let rot = sensor_orientation_degrees.rem_euclid(360);
    let (uw, uh) = if rot == 90 || rot == 270 {
        (sh, sw)
    } else {
        (sw, sh)
    };
    let scale = (mw / uw).min(mh / uh).min(1.0);
    (
        ((uw * scale).round() as u32).max(1),
        ((uh * scale).round() as u32).max(1),
    )
}
