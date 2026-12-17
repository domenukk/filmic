//! Separable 3D Fritsch-Carlson (`SIAM J. Numer. Anal. 17(2), 1980`) Monotone Piecewise Cubic
//! Hermite (`PCHIP`) and simplex tetrahedral 3D LUT interpolation (scalar + `wide::f32x8` SIMD).

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use crate::{
    aces::{
        aces_cct_decode_rgb, aces_cct_encode_rgb, ap1_to_srgb_linear, apple_log_decode,
        apple_log_encode, iec_61966_2_1_eotf, iec_61966_2_1_oetf, linear_rec2020_to_srgb,
        linear_srgb_to_rec2020, srgb_linear_to_ap1,
    },
    cube::{LUT_TEXEL_COMPONENTS, LutColorSpace, LutInterpolationMode},
};

const RGB_CHANNELS: usize = 3;
const SIMD_LANES: usize = 8;
const SLOPE_PROD_MIN: f32 = 1.0e-30;
const MIN_LUT_DIM: usize = 2;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_LUT_BLOCKS: usize = 8_192;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const PARALLEL_LUT_CHUNK_PIXELS: usize = 1_024;

/// Computes the 1D Fritsch-Carlson monotone harmonic-mean tangent from adjacent unit-grid secants
/// `d_left = y_0 - y_{-1}` and `d_right = y_1 - y_0`, clamping to `0.0` at local extrema.
#[inline]
#[must_use]
pub fn fc_monotone_slope_scalar(d_left: f32, d_right: f32) -> f32 {
    let prod = d_left * d_right;
    if prod <= SLOPE_PROD_MIN {
        0.0
    } else {
        (2.0 * prod) / (d_left + d_right)
    }
}

/// Evaluates [`fc_monotone_slope_scalar`] across 8 `f32` lanes simultaneously (`wide::f32x8`).
#[inline]
#[must_use]
pub fn fc_monotone_slope_simd(d_left: f32x8, d_right: f32x8) -> f32x8 {
    let prod = d_left * d_right;
    let active = prod.simd_gt(f32x8::splat(SLOPE_PROD_MIN));
    let safe_denom = active.bitselect(d_left + d_right, f32x8::ONE);
    let harmonic = (f32x8::splat(2.0) * prod) / safe_denom;
    active.bitselect(harmonic, f32x8::ZERO)
}

/// Evaluates 1D Fritsch-Carlson monotone cubic Hermite interpolation at `t in [0.0, 1.0]` over
/// the 4-point stencil `p = [y_{-1}, y_0, y_1, y_2]`, using one-sided secants at grid boundaries.
#[inline]
#[must_use]
pub fn pchip_1d_scalar(p: [f32; 4], t: f32, at_lo: bool, at_hi: bool) -> f32 {
    let d0 = p[2] - p[1];
    let dm1 = if at_lo { d0 } else { p[1] - p[0] };
    let d1 = if at_hi { d0 } else { p[3] - p[2] };
    let m0 = fc_monotone_slope_scalar(dm1, d0);
    let m1 = fc_monotone_slope_scalar(d0, d1);
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    h00 * p[1] + h10 * m0 + h01 * p[2] + h11 * m1
}

/// Evaluates [`pchip_1d_scalar`] across 8 `f32` lanes simultaneously (`wide::f32x8`).
#[inline]
#[must_use]
pub fn pchip_1d_simd(p: [f32x8; 4], t: f32x8, at_lo_mask: f32x8, at_hi_mask: f32x8) -> f32x8 {
    let d0 = p[2] - p[1];
    let dm1 = at_lo_mask.simd_gt(f32x8::ZERO).bitselect(d0, p[1] - p[0]);
    let d1 = at_hi_mask.simd_gt(f32x8::ZERO).bitselect(d0, p[3] - p[2]);
    let m0 = fc_monotone_slope_simd(dm1, d0);
    let m1 = fc_monotone_slope_simd(d0, d1);
    let two = f32x8::splat(2.0);
    let three = f32x8::splat(3.0);
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = two * t3 - three * t2 + f32x8::ONE;
    let h10 = t3 - two * t2 + t;
    let h01 = three * t2 - two * t3;
    let h11 = t3 - t2;
    h00 * p[1] + h10 * m0 + h01 * p[2] + h11 * m1
}

#[inline]
fn fetch_packed_lut_texel(lut_data: &[f32], dim: usize, x: usize, y: usize, z: usize) -> [f32; 3] {
    let base = ((z * dim + y) * dim + x) * LUT_TEXEL_COMPONENTS;
    if base + 2 < lut_data.len() {
        [lut_data[base], lut_data[base + 1], lut_data[base + 2]]
    } else {
        [0.0, 0.0, 0.0]
    }
}

/// Samples a packed `dim^3` `RGBA32F` 3D LUT at unit `[0.0, 1.0]^3` coordinates via tetrahedral interpolation.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "LUT dimensions (<= 128) and clamped [0, dim-1] coordinates fit in f32 and usize"
)]
pub fn sample_packed_lut_tetrahedral(lut_data: &[f32], dim: usize, rgb: [f32; 3]) -> [f32; 3] {
    if dim < MIN_LUT_DIM || lut_data.len() < dim * dim * dim * LUT_TEXEL_COMPONENTS {
        return rgb;
    }
    let max_i = dim - 1;
    let scale = max_i as f32;
    let sx = rgb[0].clamp(0.0, 1.0) * scale;
    let sy = rgb[1].clamp(0.0, 1.0) * scale;
    let sz = rgb[2].clamp(0.0, 1.0) * scale;
    let bx = (sx.floor() as usize).min(max_i);
    let by = (sy.floor() as usize).min(max_i);
    let bz = (sz.floor() as usize).min(max_i);
    let (fx, fy, fz) = (sx - bx as f32, sy - by as f32, sz - bz as f32);

    let fetch = |ox: usize, oy: usize, oz: usize| {
        fetch_packed_lut_texel(
            lut_data,
            dim,
            (bx + ox).min(max_i),
            (by + oy).min(max_i),
            (bz + oz).min(max_i),
        )
    };
    let v000 = fetch(0, 0, 0);
    let v111 = fetch(1, 1, 1);
    let (c1, c2, w0, w1, w2, w3) = if fx > fy {
        if fy > fz {
            (
                fetch(1, 0, 0),
                fetch(1, 1, 0),
                1.0 - fx,
                fx - fy,
                fy - fz,
                fz,
            )
        } else if fx > fz {
            (
                fetch(1, 0, 0),
                fetch(1, 0, 1),
                1.0 - fx,
                fx - fz,
                fz - fy,
                fy,
            )
        } else {
            (
                fetch(0, 0, 1),
                fetch(1, 0, 1),
                1.0 - fz,
                fz - fx,
                fx - fy,
                fy,
            )
        }
    } else if fz > fy {
        (
            fetch(0, 0, 1),
            fetch(0, 1, 1),
            1.0 - fz,
            fz - fy,
            fy - fx,
            fx,
        )
    } else if fz > fx {
        (
            fetch(0, 1, 0),
            fetch(0, 1, 1),
            1.0 - fy,
            fy - fz,
            fz - fx,
            fx,
        )
    } else {
        (
            fetch(0, 1, 0),
            fetch(1, 1, 0),
            1.0 - fy,
            fy - fx,
            fx - fz,
            fz,
        )
    };
    std::array::from_fn(|ch| {
        let out = v000[ch] * w0 + c1[ch] * w1 + c2[ch] * w2 + v111[ch] * w3;
        if out.is_finite() { out } else { 0.0 }
    })
}

#[inline]
fn pchip_axis_coord(val: f32, max_idx: usize) -> (usize, f32, bool, bool) {
    let max_cell = max_idx.saturating_sub(1);
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped LUT cell coordinates in 0..=127 fit in f32 and usize"
    )]
    let (base, frac) = {
        let scaled = val.clamp(0.0, 1.0) * (max_idx as f32);
        let b = (scaled.floor() as usize).min(max_cell);
        let t = (scaled - (b as f32)).clamp(0.0, 1.0);
        (b, t)
    };
    (base, frac, base == 0, base >= max_cell)
}

#[inline]
fn stencil_indices_4(base: usize, max_idx: usize) -> [usize; 4] {
    [
        base.saturating_sub(1),
        base.min(max_idx),
        (base + 1).min(max_idx),
        (base + 2).min(max_idx),
    ]
}

/// Samples a packed `dim^3` `RGBA32F` 3D LUT at unit `[0.0, 1.0]^3` coordinates via separable
/// 3D Fritsch-Carlson Monotone PCHIP interpolation (`C^1` smooth, zero overshoot).
#[must_use]
pub fn sample_packed_lut_pchip(lut_data: &[f32], dim: usize, rgb: [f32; 3]) -> [f32; 3] {
    if dim < MIN_LUT_DIM || lut_data.len() < dim * dim * dim * LUT_TEXEL_COMPONENTS {
        return rgb;
    }
    let max_idx = dim - 1;
    let (bx, tx, lo_x, hi_x) = pchip_axis_coord(rgb[0], max_idx);
    let (by, ty, lo_y, hi_y) = pchip_axis_coord(rgb[1], max_idx);
    let (bz, tz, lo_z, hi_z) = pchip_axis_coord(rgb[2], max_idx);
    let ix = stencil_indices_4(bx, max_idx);
    let iy = stencil_indices_4(by, max_idx);
    let iz = stencil_indices_4(bz, max_idx);

    let mut vz = [[0.0_f32; 4]; RGB_CHANNELS];
    for (kz, &z_i) in iz.iter().enumerate() {
        let mut vy = [[0.0_f32; 4]; RGB_CHANNELS];
        for (ky, &y_i) in iy.iter().enumerate() {
            let p0 = fetch_packed_lut_texel(lut_data, dim, ix[0], y_i, z_i);
            let p1 = fetch_packed_lut_texel(lut_data, dim, ix[1], y_i, z_i);
            let p2 = fetch_packed_lut_texel(lut_data, dim, ix[2], y_i, z_i);
            let p3 = fetch_packed_lut_texel(lut_data, dim, ix[3], y_i, z_i);
            for ch in 0..RGB_CHANNELS {
                vy[ch][ky] = pchip_1d_scalar([p0[ch], p1[ch], p2[ch], p3[ch]], tx, lo_x, hi_x);
            }
        }
        for ch in 0..RGB_CHANNELS {
            vz[ch][kz] = pchip_1d_scalar(vy[ch], ty, lo_y, hi_y);
        }
    }
    std::array::from_fn(|ch| {
        let out = pchip_1d_scalar(vz[ch], tz, lo_z, hi_z);
        if out.is_finite() { out } else { 0.0 }
    })
}

/// Evaluates [`sample_packed_lut_pchip`] across 8 RGB pixels simultaneously (`wide::f32x8`).
#[must_use]
pub fn sample_packed_lut_pchip_block_simd(
    lut_data: &[f32],
    dim: usize,
    red: f32x8,
    green: f32x8,
    blue: f32x8,
) -> [f32x8; 3] {
    if dim < MIN_LUT_DIM || lut_data.len() < dim * dim * dim * LUT_TEXEL_COMPONENTS {
        return [red, green, blue];
    }
    let max_idx = dim - 1;
    let r_arr = red.to_array();
    let g_arr = green.to_array();
    let b_arr = blue.to_array();

    let mut red_idx_lanes = [[0usize; 4]; SIMD_LANES];
    let mut green_idx_lanes = [[0usize; 4]; SIMD_LANES];
    let mut blue_idx_lanes = [[0usize; 4]; SIMD_LANES];
    let mut frac_red = [0.0_f32; SIMD_LANES];
    let mut frac_green = [0.0_f32; SIMD_LANES];
    let mut frac_blue = [0.0_f32; SIMD_LANES];
    let (mut lo_red, mut hi_red) = ([0.0_f32; SIMD_LANES], [0.0_f32; SIMD_LANES]);
    let (mut lo_green, mut hi_green) = ([0.0_f32; SIMD_LANES], [0.0_f32; SIMD_LANES]);
    let (mut lo_blue, mut hi_blue) = ([0.0_f32; SIMD_LANES], [0.0_f32; SIMD_LANES]);

    for lane in 0..SIMD_LANES {
        let (bx, fx, lox, hix) = pchip_axis_coord(r_arr[lane], max_idx);
        let (by, fy, loy, hiy) = pchip_axis_coord(g_arr[lane], max_idx);
        let (bz, fz, loz, hiz) = pchip_axis_coord(b_arr[lane], max_idx);
        red_idx_lanes[lane] = stencil_indices_4(bx, max_idx);
        green_idx_lanes[lane] = stencil_indices_4(by, max_idx);
        blue_idx_lanes[lane] = stencil_indices_4(bz, max_idx);
        frac_red[lane] = fx;
        frac_green[lane] = fy;
        frac_blue[lane] = fz;
        lo_red[lane] = f32::from(u8::from(lox));
        hi_red[lane] = f32::from(u8::from(hix));
        lo_green[lane] = f32::from(u8::from(loy));
        hi_green[lane] = f32::from(u8::from(hiy));
        lo_blue[lane] = f32::from(u8::from(loz));
        hi_blue[lane] = f32::from(u8::from(hiz));
    }

    let (frac_red_v, lo_red_v, hi_red_v) = (
        f32x8::from(frac_red),
        f32x8::from(lo_red),
        f32x8::from(hi_red),
    );
    let (frac_green_v, lo_green_v, hi_green_v) = (
        f32x8::from(frac_green),
        f32x8::from(lo_green),
        f32x8::from(hi_green),
    );
    let (frac_blue_v, lo_blue_v, hi_blue_v) = (
        f32x8::from(frac_blue),
        f32x8::from(lo_blue),
        f32x8::from(hi_blue),
    );

    let mut vz = [[f32x8::ZERO; 4]; RGB_CHANNELS];
    for kz in 0..4 {
        let mut vy = [[f32x8::ZERO; 4]; RGB_CHANNELS];
        for ky in 0..4 {
            let mut px = [[f32x8::ZERO; 4]; RGB_CHANNELS];
            for kx in 0..4 {
                let mut sample_red = [0.0_f32; SIMD_LANES];
                let mut sample_green = [0.0_f32; SIMD_LANES];
                let mut sample_blue = [0.0_f32; SIMD_LANES];
                for lane in 0..SIMD_LANES {
                    let c = fetch_packed_lut_texel(
                        lut_data,
                        dim,
                        red_idx_lanes[lane][kx],
                        green_idx_lanes[lane][ky],
                        blue_idx_lanes[lane][kz],
                    );
                    sample_red[lane] = c[0];
                    sample_green[lane] = c[1];
                    sample_blue[lane] = c[2];
                }
                px[0][kx] = f32x8::from(sample_red);
                px[1][kx] = f32x8::from(sample_green);
                px[2][kx] = f32x8::from(sample_blue);
            }
            for ch in 0..RGB_CHANNELS {
                vy[ch][ky] = pchip_1d_simd(px[ch], frac_red_v, lo_red_v, hi_red_v);
            }
        }
        for ch in 0..RGB_CHANNELS {
            vz[ch][kz] = pchip_1d_simd(vy[ch], frac_green_v, lo_green_v, hi_green_v);
        }
    }
    std::array::from_fn(|ch| pchip_1d_simd(vz[ch], frac_blue_v, lo_blue_v, hi_blue_v))
}

/// Evaluates a packed `dim^3` 3D LUT in `space` (`PostDisplay`, `SceneLinearRec2020`, `AcesCctAp1`,
/// or `AppleLogBt2020`) using `interp` (`Tetrahedral` or `MonotonePchip`).
#[must_use]
pub fn evaluate_lut_in_space_cpu(
    color_enc: [f32; 3],
    working_is_rec2020: bool,
    lut_data: &[f32],
    dim: usize,
    space: LutColorSpace,
    interp: LutInterpolationMode,
) -> [f32; 3] {
    let sample = |u: [f32; 3]| match interp {
        LutInterpolationMode::Tetrahedral => sample_packed_lut_tetrahedral(lut_data, dim, u),
        LutInterpolationMode::MonotonePchip => sample_packed_lut_pchip(lut_data, dim, u),
    };
    match space {
        LutColorSpace::PostDisplay => {
            if working_is_rec2020 {
                let lin_2020 = color_enc.map(iec_61966_2_1_eotf);
                let clamped_srgb = linear_rec2020_to_srgb(lin_2020).map(|v| v.clamp(0.0, 1.0));
                let lut_lin_srgb =
                    sample(clamped_srgb.map(iec_61966_2_1_oetf)).map(iec_61966_2_1_eotf);
                let delta_2020 = linear_srgb_to_rec2020([
                    lut_lin_srgb[0] - clamped_srgb[0],
                    lut_lin_srgb[1] - clamped_srgb[1],
                    lut_lin_srgb[2] - clamped_srgb[2],
                ]);
                std::array::from_fn(|i| {
                    iec_61966_2_1_oetf((lin_2020[i] + delta_2020[i]).clamp(0.0, 1.0))
                })
            } else {
                sample(color_enc)
            }
        }
        LutColorSpace::SceneLinearRec2020 => {
            let lin_2020 = if working_is_rec2020 {
                color_enc.map(iec_61966_2_1_eotf)
            } else {
                linear_srgb_to_rec2020(color_enc.map(iec_61966_2_1_eotf))
            };
            let lut_2020 = sample(lin_2020.map(|v| v.clamp(0.0, 1.0)));
            let out_lin = if working_is_rec2020 {
                lut_2020
            } else {
                linear_rec2020_to_srgb(lut_2020)
            };
            out_lin.map(|v| iec_61966_2_1_oetf(v.clamp(0.0, 1.0)))
        }
        LutColorSpace::AcesCctAp1 => {
            let lin_srgb = if working_is_rec2020 {
                linear_rec2020_to_srgb(color_enc.map(iec_61966_2_1_eotf))
            } else {
                color_enc.map(iec_61966_2_1_eotf)
            };
            let cct_in = aces_cct_encode_rgb(srgb_linear_to_ap1(lin_srgb).map(|v| v.max(0.0)))
                .map(|v| v.clamp(0.0, 1.0));
            let lin_srgb_out = ap1_to_srgb_linear(aces_cct_decode_rgb(sample(cct_in)));
            let out_lin = if working_is_rec2020 {
                linear_srgb_to_rec2020(lin_srgb_out)
            } else {
                lin_srgb_out
            };
            out_lin.map(|v| iec_61966_2_1_oetf(v.clamp(0.0, 1.0)))
        }
        LutColorSpace::AppleLogBt2020 => {
            let lin_2020 = if working_is_rec2020 {
                color_enc.map(iec_61966_2_1_eotf)
            } else {
                linear_srgb_to_rec2020(color_enc.map(iec_61966_2_1_eotf))
            };
            let alog_in = lin_2020.map(|v| apple_log_encode(v).clamp(0.0, 1.0));
            let lin_2020_out = sample(alog_in).map(apple_log_decode);
            let out_lin = if working_is_rec2020 {
                lin_2020_out
            } else {
                linear_rec2020_to_srgb(lin_2020_out)
            };
            out_lin.map(|v| iec_61966_2_1_oetf(v.clamp(0.0, 1.0)))
        }
    }
}

/// Evaluates [`sample_packed_lut_pchip_block_simd`] across an entire unit-domain RGB plane in place.
pub fn apply_lut_pchip_plane_in_place_simd(plane: &mut [[f32; 3]], lut_data: &[f32], dim: usize) {
    let process_chunk = |chunk: &mut [[f32; 3]]| {
        if chunk.len() == SIMD_LANES {
            let red = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| chunk[i][0]));
            let green = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| chunk[i][1]));
            let blue = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| chunk[i][2]));
            let [or, og, ob] = sample_packed_lut_pchip_block_simd(lut_data, dim, red, green, blue);
            let (ra, ga, ba) = (or.to_array(), og.to_array(), ob.to_array());
            for i in 0..SIMD_LANES {
                chunk[i] = [ra[i], ga[i], ba[i]];
            }
        } else {
            for px in chunk.iter_mut() {
                *px = sample_packed_lut_pchip(lut_data, dim, *px);
            }
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if plane.len() >= MIN_PARALLEL_LUT_BLOCKS * SIMD_LANES {
        plane
            .par_chunks_mut(PARALLEL_LUT_CHUNK_PIXELS)
            .for_each(|band| band.chunks_mut(SIMD_LANES).for_each(process_chunk));
        return;
    }
    plane.chunks_mut(SIMD_LANES).for_each(process_chunk);
}

/// Evaluates branchless sorting-network tetrahedral 3D LUT interpolation across 8 RGB pixels
/// simultaneously using `wide::f32x8` SIMD.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "LUT dimensions (<= 128) and clamped [0, dim-1] coordinates fit in f32 and usize"
)]
pub fn sample_packed_lut_tetrahedral_block_simd(
    lut_data: &[f32],
    dim: usize,
    red: f32x8,
    green: f32x8,
    blue: f32x8,
) -> [f32x8; 3] {
    if dim < MIN_LUT_DIM || lut_data.len() < dim * dim * dim * LUT_TEXEL_COMPONENTS {
        return [red, green, blue];
    }
    let max_i = dim - 1;
    let scale = f32x8::splat(max_i as f32);
    let red_scaled = (red.max(f32x8::ZERO).min(f32x8::ONE) * scale).to_array();
    let green_scaled = (green.max(f32x8::ZERO).min(f32x8::ONE) * scale).to_array();
    let blue_scaled = (blue.max(f32x8::ZERO).min(f32x8::ONE) * scale).to_array();

    let mut v000 = [[0.0_f32; SIMD_LANES]; RGB_CHANNELS];
    let mut vc1 = [[0.0_f32; SIMD_LANES]; RGB_CHANNELS];
    let mut vc2 = [[0.0_f32; SIMD_LANES]; RGB_CHANNELS];
    let mut v111 = [[0.0_f32; SIMD_LANES]; RGB_CHANNELS];
    let mut w0_arr = [0.0_f32; SIMD_LANES];
    let mut w1_arr = [0.0_f32; SIMD_LANES];
    let mut w2_arr = [0.0_f32; SIMD_LANES];
    let mut w3_arr = [0.0_f32; SIMD_LANES];

    for lane in 0..SIMD_LANES {
        let base_r = (red_scaled[lane].floor() as usize).min(max_i);
        let base_g = (green_scaled[lane].floor() as usize).min(max_i);
        let base_b = (blue_scaled[lane].floor() as usize).min(max_i);
        let frac_r = red_scaled[lane] - base_r as f32;
        let frac_g = green_scaled[lane] - base_g as f32;
        let frac_b = blue_scaled[lane] - base_b as f32;

        // Branchless 3-comparator sorting network matching all 6 tetrahedra + tie boundaries.
        let r_gt_g = frac_r > frac_g;
        let g_gt_b = frac_g > frac_b;
        let r_gt_b = frac_r > frac_b;
        let b_gt_g = frac_b > frac_g;
        let b_gt_r = frac_b > frac_r;

        let step1_r = usize::from(r_gt_g && r_gt_b);
        let step1_g = usize::from(!r_gt_g && !b_gt_g);
        let step1_b = 1 - step1_r - step1_g;

        let step2_r = usize::from(r_gt_g || !b_gt_r);
        let step2_g = usize::from(!r_gt_g || g_gt_b);
        let step2_b = 2 - step2_r - step2_g;

        let hi = frac_r.max(frac_g).max(frac_b);
        let lo = frac_r.min(frac_g).min(frac_b);
        let mid = (frac_r + frac_g + frac_b) - hi - lo;
        w0_arr[lane] = 1.0 - hi;
        w1_arr[lane] = hi - mid;
        w2_arr[lane] = mid - lo;
        w3_arr[lane] = lo;

        let next_r = (base_r + 1).min(max_i);
        let next_g = (base_g + 1).min(max_i);
        let next_b = (base_b + 1).min(max_i);
        let t000 = fetch_packed_lut_texel(lut_data, dim, base_r, base_g, base_b);
        let tc1 = fetch_packed_lut_texel(
            lut_data,
            dim,
            base_r + step1_r * (next_r - base_r),
            base_g + step1_g * (next_g - base_g),
            base_b + step1_b * (next_b - base_b),
        );
        let tc2 = fetch_packed_lut_texel(
            lut_data,
            dim,
            base_r + step2_r * (next_r - base_r),
            base_g + step2_g * (next_g - base_g),
            base_b + step2_b * (next_b - base_b),
        );
        let t111 = fetch_packed_lut_texel(lut_data, dim, next_r, next_g, next_b);
        for ch in 0..RGB_CHANNELS {
            v000[ch][lane] = t000[ch];
            vc1[ch][lane] = tc1[ch];
            vc2[ch][lane] = tc2[ch];
            v111[ch][lane] = t111[ch];
        }
    }

    let w0 = f32x8::from(w0_arr);
    let w1 = f32x8::from(w1_arr);
    let w2 = f32x8::from(w2_arr);
    let w3 = f32x8::from(w3_arr);
    std::array::from_fn(|ch| {
        f32x8::from(v000[ch]).mul_add(
            w0,
            f32x8::from(vc1[ch]).mul_add(
                w1,
                f32x8::from(vc2[ch]).mul_add(w2, f32x8::from(v111[ch]) * w3),
            ),
        )
    })
}

/// Evaluates [`sample_packed_lut_tetrahedral_block_simd`] across an entire unit-domain RGB plane
/// in place, parallelizing across Rayon chunks when the `rayon` feature is enabled.
pub fn apply_lut_tetrahedral_plane_in_place_simd(
    plane: &mut [[f32; 3]],
    lut_data: &[f32],
    dim: usize,
) {
    let process_chunk = |chunk: &mut [[f32; 3]]| {
        if chunk.len() == SIMD_LANES {
            let red = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| chunk[i][0]));
            let green = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| chunk[i][1]));
            let blue = f32x8::from(std::array::from_fn::<f32, SIMD_LANES, _>(|i| chunk[i][2]));
            let [or, og, ob] =
                sample_packed_lut_tetrahedral_block_simd(lut_data, dim, red, green, blue);
            let (ra, ga, ba) = (or.to_array(), og.to_array(), ob.to_array());
            for i in 0..SIMD_LANES {
                chunk[i] = [ra[i], ga[i], ba[i]];
            }
        } else {
            for px in chunk.iter_mut() {
                *px = sample_packed_lut_tetrahedral(lut_data, dim, *px);
            }
        }
    };
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if plane.len() >= MIN_PARALLEL_LUT_BLOCKS * SIMD_LANES {
        plane
            .par_chunks_mut(PARALLEL_LUT_CHUNK_PIXELS)
            .for_each(|band| band.chunks_mut(SIMD_LANES).for_each(process_chunk));
        return;
    }
    plane.chunks_mut(SIMD_LANES).for_each(process_chunk);
}
