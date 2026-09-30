//! Tiled GPU compute planner and stitcher (`S2`) for high-resolution 48 MP–200 MP RAW/RGB frames.
//!
//! Splits frames whose `RGBA_F32` (`16` bytes/pixel) intermediate storage buffers would exceed
//! `max_storage_buffer_binding_size` into overlapping padded tiles with even-aligned origins
//! (`padded_x % 2 == 0`, `padded_y % 2 == 0`) so 2×2 RGGB Bayer phase parity is preserved.

use gpu_compute::{DeviceError, Result};

use crate::{
    constants::{BYTES_PER_U16, RGB_CHANNELS},
    gpu_compute_kernels::{FilmicComputePipeline, TOTAL_PIPELINE_HALO_RADIUS},
    recipe::FilmRecipe,
};

/// Bytes per `RGBA_F32` (`[f32; 4]`) pixel in intermediate GPU storage buffers.
pub const RGBA_F32_BYTES_PER_PIXEL: u64 = 16;

/// Workgroup alignment multiple (`32` pixels = `2 × 16` workgroups and even Bayer pairs).
pub const TILE_WORKGROUP_ALIGNMENT: u32 = 32;

/// Minimum interior step (`2` pixels = one 2×2 Bayer quad side).
const MIN_INTERIOR_STEP: u32 = 2;

/// Geometry of a single tile within a [`TileGridPlan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileRect {
    /// Full-frame X origin of the valid non-overlapping interior region.
    pub interior_x: u32,
    /// Full-frame Y origin of the valid non-overlapping interior region.
    pub interior_y: u32,
    /// Width of the valid non-overlapping interior region.
    pub interior_w: u32,
    /// Height of the valid non-overlapping interior region.
    pub interior_h: u32,
    /// Full-frame X origin of the halo-padded input tile (always even: `padded_x % 2 == 0`).
    pub padded_x: u32,
    /// Full-frame Y origin of the halo-padded input tile (always even: `padded_y % 2 == 0`).
    pub padded_y: u32,
    /// Width of the halo-padded tile dispatched to the GPU.
    pub padded_w: u32,
    /// Height of the halo-padded tile dispatched to the GPU.
    pub padded_h: u32,
}

impl TileRect {
    /// Returns the byte size of this tile's `RGBA_F32` (`16` bytes/pixel) GPU storage buffer.
    #[must_use]
    pub const fn rgba_f32_buffer_bytes(&self) -> u64 {
        (self.padded_w as u64)
            .saturating_mul(self.padded_h as u64)
            .saturating_mul(RGBA_F32_BYTES_PER_PIXEL)
    }
}

/// Complete tiling partition of a `frame_width × frame_height` frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileGridPlan {
    /// Full-frame width in pixels.
    pub frame_width: u32,
    /// Full-frame height in pixels.
    pub frame_height: u32,
    /// Maximum padded tile dimension (`padded_w <= max_tile_side` and `padded_h <= max_tile_side`).
    pub max_tile_side: u32,
    /// Even-rounded spatial halo radius (`(halo_radius + 1) & !1`).
    pub halo_radius: u32,
    /// Row-major list of tiles partitioning `frame_width × frame_height`.
    pub tiles: Vec<TileRect>,
}

/// Returns `true` when a full-frame `RGBA_F32` storage buffer exceeds `max_storage_buffer_binding_size`.
#[must_use]
pub const fn requires_tiling(
    width: u32,
    height: u32,
    max_storage_buffer_binding_size: u64,
) -> bool {
    let total_bytes = (width as u64)
        .saturating_mul(height as u64)
        .saturating_mul(RGBA_F32_BYTES_PER_PIXEL);
    total_bytes > max_storage_buffer_binding_size
}

/// Computes a [`TileGridPlan`] whose padded tiles each fit within `max_storage_buffer_binding_size`
/// at `RGBA_F32` (`16` bytes/pixel), rounding `max_tile_side` down to a multiple of `32` and
/// rounding `halo_radius` up to an even integer so 2×2 RGGB Bayer phase parity is preserved.
#[must_use]
pub fn plan_tiles_from_binding_limit(
    width: u32,
    height: u32,
    max_storage_buffer_binding_size: u64,
    halo_radius: u32,
) -> TileGridPlan {
    let even_halo = (halo_radius.saturating_add(1)) & !1;
    let max_pixels = (max_storage_buffer_binding_size / RGBA_F32_BYTES_PER_PIXEL).max(1);
    let raw_side_u64 = max_pixels.isqrt();
    let raw_side = u32::try_from(raw_side_u64).unwrap_or(u32::MAX);
    let aligned_side = (raw_side / TILE_WORKGROUP_ALIGNMENT) * TILE_WORKGROUP_ALIGNMENT;
    let min_viable_side = even_halo
        .saturating_mul(2)
        .saturating_add(TILE_WORKGROUP_ALIGNMENT);
    let max_tile_side = aligned_side.max(min_viable_side.min(TILE_WORKGROUP_ALIGNMENT));
    plan_tiles_with_max_side(width, height, max_tile_side, even_halo)
}

/// Partitions a `width × height` frame into [`TileRect`]s where every padded tile side is at most
/// `max_tile_side` and every padded origin `(padded_x, padded_y)` is even.
#[must_use]
pub fn plan_tiles_with_max_side(
    width: u32,
    height: u32,
    max_tile_side: u32,
    halo_radius: u32,
) -> TileGridPlan {
    let even_halo = (halo_radius.saturating_add(1)) & !1;
    if width == 0 || height == 0 {
        return TileGridPlan {
            frame_width: width,
            frame_height: height,
            max_tile_side,
            halo_radius: even_halo,
            tiles: Vec::new(),
        };
    }

    if width <= max_tile_side && height <= max_tile_side {
        return TileGridPlan {
            frame_width: width,
            frame_height: height,
            max_tile_side,
            halo_radius: even_halo,
            tiles: vec![TileRect {
                interior_x: 0,
                interior_y: 0,
                interior_w: width,
                interior_h: height,
                padded_x: 0,
                padded_y: 0,
                padded_w: width,
                padded_h: height,
            }],
        };
    }

    let max_interior_step =
        (max_tile_side.saturating_sub(even_halo.saturating_mul(2)) & !1).max(MIN_INTERIOR_STEP);

    let mut tiles = Vec::new();
    let mut interior_y = 0u32;
    while interior_y < height {
        let remaining_h = height - interior_y;
        let interior_h = if remaining_h <= max_interior_step {
            remaining_h
        } else {
            max_interior_step
        };
        let padded_y = interior_y.saturating_sub(even_halo) & !1;
        let padded_end_y = interior_y
            .saturating_add(interior_h)
            .saturating_add(even_halo)
            .min(height);
        let padded_h = padded_end_y.saturating_sub(padded_y);

        let mut interior_x = 0u32;
        while interior_x < width {
            let remaining_w = width - interior_x;
            let interior_w = if remaining_w <= max_interior_step {
                remaining_w
            } else {
                max_interior_step
            };
            let padded_x = interior_x.saturating_sub(even_halo) & !1;
            let padded_end_x = interior_x
                .saturating_add(interior_w)
                .saturating_add(even_halo)
                .min(width);
            let padded_w = padded_end_x.saturating_sub(padded_x);

            tiles.push(TileRect {
                interior_x,
                interior_y,
                interior_w,
                interior_h,
                padded_x,
                padded_y,
                padded_w,
                padded_h,
            });

            interior_x = interior_x.saturating_add(interior_w);
        }
        interior_y = interior_y.saturating_add(interior_h);
    }

    TileGridPlan {
        frame_width: width,
        frame_height: height,
        max_tile_side,
        halo_radius: even_halo,
        tiles,
    }
}

/// Clamps a coordinate into `0..limit` using even-step reflection so 2×2 Bayer phase parity
/// `(coord & 1)` is preserved whenever `limit >= 2`.
#[inline]
#[must_use]
pub const fn clamp_bayer_coord(coord: u32, limit: u32) -> u32 {
    if limit == 0 {
        return 0;
    }
    if coord < limit {
        return coord;
    }
    let max_valid = limit - 1;
    if (max_valid & 1) == (coord & 1) {
        max_valid
    } else {
        max_valid.saturating_sub(1)
    }
}

/// Extracts a padded Bayer tile (`8-bit` or `16-bit LE`) from `raw_bytes`, preserving 2×2 RGGB
/// Bayer phase parity on any out-of-bounds halo coordinates.
#[must_use]
pub fn extract_padded_bayer_tile(
    raw_bytes: &[u8],
    frame_width: u32,
    frame_height: u32,
    tile: &TileRect,
) -> Vec<u8> {
    let full_pixels = (frame_width as usize).saturating_mul(frame_height as usize);
    let bytes_per_sample = if raw_bytes.len() >= full_pixels.saturating_mul(BYTES_PER_U16) {
        BYTES_PER_U16
    } else {
        1
    };
    let tile_pixels = (tile.padded_w as usize).saturating_mul(tile.padded_h as usize);
    let mut out = vec![0u8; tile_pixels.saturating_mul(bytes_per_sample)];
    if frame_width == 0 || frame_height == 0 || tile.padded_w == 0 || tile.padded_h == 0 {
        return out;
    }

    let row_in_bounds = tile.padded_x.saturating_add(tile.padded_w) <= frame_width;
    let dst_row_bytes = (tile.padded_w as usize).saturating_mul(bytes_per_sample);
    let src_row_bytes = (frame_width as usize).saturating_mul(bytes_per_sample);

    for ty in 0..tile.padded_h {
        let src_y = clamp_bayer_coord(tile.padded_y.saturating_add(ty), frame_height) as usize;
        let dst_row_start = (ty as usize).saturating_mul(dst_row_bytes);
        if row_in_bounds {
            let src_start = src_y
                .saturating_mul(src_row_bytes)
                .saturating_add((tile.padded_x as usize).saturating_mul(bytes_per_sample));
            let src_end = src_start.saturating_add(dst_row_bytes);
            if src_end <= raw_bytes.len() {
                out[dst_row_start..dst_row_start + dst_row_bytes]
                    .copy_from_slice(&raw_bytes[src_start..src_end]);
                continue;
            }
        }
        for tx in 0..tile.padded_w {
            let src_x = clamp_bayer_coord(tile.padded_x.saturating_add(tx), frame_width) as usize;
            let src_idx = (src_y * (frame_width as usize) + src_x) * bytes_per_sample;
            let dst_idx = dst_row_start + (tx as usize) * bytes_per_sample;
            if src_idx + bytes_per_sample <= raw_bytes.len() {
                out[dst_idx..dst_idx + bytes_per_sample]
                    .copy_from_slice(&raw_bytes[src_idx..src_idx + bytes_per_sample]);
            }
        }
    }
    out
}

/// Extracts a padded 8-bit RGB tile (`3` bytes/pixel) from `rgb_bytes`.
#[must_use]
pub fn extract_padded_rgb_tile(
    rgb_bytes: &[u8],
    frame_width: u32,
    frame_height: u32,
    tile: &TileRect,
) -> Vec<u8> {
    let tile_pixels = (tile.padded_w as usize).saturating_mul(tile.padded_h as usize);
    let mut out = vec![0u8; tile_pixels.saturating_mul(RGB_CHANNELS)];
    if frame_width == 0 || frame_height == 0 || tile.padded_w == 0 || tile.padded_h == 0 {
        return out;
    }

    let row_in_bounds = tile.padded_x.saturating_add(tile.padded_w) <= frame_width;
    let dst_row_bytes = (tile.padded_w as usize).saturating_mul(RGB_CHANNELS);
    let src_row_bytes = (frame_width as usize).saturating_mul(RGB_CHANNELS);

    for ty in 0..tile.padded_h {
        let src_y = tile
            .padded_y
            .saturating_add(ty)
            .min(frame_height.saturating_sub(1)) as usize;
        let dst_row_start = (ty as usize).saturating_mul(dst_row_bytes);
        if row_in_bounds {
            let src_start = src_y
                .saturating_mul(src_row_bytes)
                .saturating_add((tile.padded_x as usize).saturating_mul(RGB_CHANNELS));
            let src_end = src_start.saturating_add(dst_row_bytes);
            if src_end <= rgb_bytes.len() {
                out[dst_row_start..dst_row_start + dst_row_bytes]
                    .copy_from_slice(&rgb_bytes[src_start..src_end]);
                continue;
            }
        }
        for tx in 0..tile.padded_w {
            let src_x = tile
                .padded_x
                .saturating_add(tx)
                .min(frame_width.saturating_sub(1)) as usize;
            let src_idx = (src_y * (frame_width as usize) + src_x) * RGB_CHANNELS;
            let dst_idx = dst_row_start + (tx as usize) * RGB_CHANNELS;
            if src_idx + RGB_CHANNELS <= rgb_bytes.len() {
                out[dst_idx..dst_idx + RGB_CHANNELS]
                    .copy_from_slice(&rgb_bytes[src_idx..src_idx + RGB_CHANNELS]);
            }
        }
    }
    out
}

/// Copies the non-overlapping interior `[interior_x..interior_x + interior_w, interior_y..interior_y + interior_h]`
/// from a graded `tile_rgb` (`padded_w × padded_h × 3`) into the full-frame `dst_rgb` (`frame_width × frame_height × 3`).
pub fn copy_tile_interior_rgb(
    dst_rgb: &mut [u8],
    frame_width: u32,
    tile_rgb: &[u8],
    tile: &TileRect,
) {
    let local_x = tile.interior_x.saturating_sub(tile.padded_x) as usize;
    let local_y = tile.interior_y.saturating_sub(tile.padded_y) as usize;
    let copy_row_bytes = (tile.interior_w as usize).saturating_mul(RGB_CHANNELS);
    let tile_row_bytes = (tile.padded_w as usize).saturating_mul(RGB_CHANNELS);
    let dst_row_bytes = (frame_width as usize).saturating_mul(RGB_CHANNELS);

    for iy in 0..(tile.interior_h as usize) {
        let src_row_start = (local_y + iy)
            .saturating_mul(tile_row_bytes)
            .saturating_add(local_x.saturating_mul(RGB_CHANNELS));
        let dst_row_start = ((tile.interior_y as usize) + iy)
            .saturating_mul(dst_row_bytes)
            .saturating_add((tile.interior_x as usize).saturating_mul(RGB_CHANNELS));
        let src_end = src_row_start.saturating_add(copy_row_bytes);
        let dst_end = dst_row_start.saturating_add(copy_row_bytes);
        if src_end <= tile_rgb.len() && dst_end <= dst_rgb.len() {
            dst_rgb[dst_row_start..dst_end].copy_from_slice(&tile_rgb[src_row_start..src_end]);
        }
    }
}

impl FilmicComputePipeline {
    /// Develops a raw Bayer frame (`8-bit` or `16-bit LE`) by partitioning it into halo-padded
    /// tiles that each fit within `max_storage_buffer_binding_size`, running the GPU compute
    /// pipeline on every tile with full-frame UV/grain coordinates, and stitching the interior
    /// regions into a full-resolution 8-bit sRGB output buffer.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are zero or GPU execution fails on any tile.
    pub fn develop_raw_tiled(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        max_storage_buffer_binding_size: u64,
    ) -> Result<Vec<u8>> {
        if width == 0 || height == 0 {
            return Err(DeviceError::Backend {
                message: format!("invalid frame dimensions {width}x{height} for develop_raw_tiled"),
            });
        }
        let plan = plan_tiles_from_binding_limit(
            width,
            height,
            max_storage_buffer_binding_size,
            TOTAL_PIPELINE_HALO_RADIUS,
        );
        let total_rgb_bytes = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(RGB_CHANNELS);
        let mut full_out = vec![0u8; total_rgb_bytes];

        for tile in &plan.tiles {
            let padded_raw = extract_padded_bayer_tile(raw_bytes, width, height, tile);
            let graded_tile = self.process_padded_bayer_tile(
                &padded_raw,
                tile,
                (width, height),
                recipe,
                lut_floats,
            )?;
            copy_tile_interior_rgb(&mut full_out, width, &graded_tile, tile);
        }
        Ok(full_out)
    }

    /// Grades a pre-demosaiced 8-bit RGB frame by partitioning it into halo-padded tiles that
    /// each fit within `max_storage_buffer_binding_size`, running the GPU compute pipeline on
    /// every tile with full-frame UV/grain coordinates, and stitching the interior regions into
    /// a full-resolution 8-bit sRGB output buffer.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are zero or GPU execution fails on any tile.
    pub fn grade_rgba_tiled(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        max_storage_buffer_binding_size: u64,
    ) -> Result<Vec<u8>> {
        if width == 0 || height == 0 {
            return Err(DeviceError::Backend {
                message: format!("invalid frame dimensions {width}x{height} for grade_rgba_tiled"),
            });
        }
        let plan = plan_tiles_from_binding_limit(
            width,
            height,
            max_storage_buffer_binding_size,
            TOTAL_PIPELINE_HALO_RADIUS,
        );
        let total_rgb_bytes = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(RGB_CHANNELS);
        let mut full_out = vec![0u8; total_rgb_bytes];

        for tile in &plan.tiles {
            let padded_rgb = extract_padded_rgb_tile(rgb_bytes, width, height, tile);
            let graded_tile = self.process_padded_rgb_tile(
                &padded_rgb,
                tile,
                (width, height),
                recipe,
                lut_floats,
            )?;
            copy_tile_interior_rgb(&mut full_out, width, &graded_tile, tile);
        }
        Ok(full_out)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpu_compute::ComputeDevice;

    use super::*;
    use crate::{
        constants::DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        gpu_compute_kernels::{
            BLUR_HALO_RADIUS, DEMOSAIC_HALO_RADIUS, DENOISE_HALO_RADIUS, GRADE_HALO_RADIUS,
        },
        presets::{FilmStockId, get_preset_lut_33},
        scopes::{
            SyntheticScenePreset, generate_synthetic_bayer_16bit_le, generate_synthetic_rgb_frame,
        },
    };

    const FRAME_48MP_W: u32 = 8000;
    const FRAME_48MP_H: u32 = 6000;
    const FORCED_TILE_SIDE: u32 = 64;
    const FORCED_BINDING_LIMIT: u64 =
        (FORCED_TILE_SIDE as u64) * (FORCED_TILE_SIDE as u64) * RGBA_F32_BYTES_PER_PIXEL;
    const PARITY_TEST_W: u32 = 128;
    const PARITY_TEST_H: u32 = 96;
    const MAX_ALLOWED_LSB_DIFF: u8 = 1;

    #[test]
    fn test_halo_constants_and_48mp_tile_plan_invariants() {
        assert_eq!(DEMOSAIC_HALO_RADIUS, 2);
        assert_eq!(DENOISE_HALO_RADIUS, 3);
        assert_eq!(BLUR_HALO_RADIUS, 4);
        assert_eq!(GRADE_HALO_RADIUS, 2);
        assert_eq!(TOTAL_PIPELINE_HALO_RADIUS, 11);
        assert!(requires_tiling(
            FRAME_48MP_W,
            FRAME_48MP_H,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE
        ));

        let plan = plan_tiles_from_binding_limit(
            FRAME_48MP_W,
            FRAME_48MP_H,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
            TOTAL_PIPELINE_HALO_RADIUS,
        );
        assert_eq!(plan.frame_width, FRAME_48MP_W);
        assert_eq!(plan.frame_height, FRAME_48MP_H);
        assert_eq!(plan.halo_radius, 12);
        assert_eq!(plan.max_tile_side % TILE_WORKGROUP_ALIGNMENT, 0);
        assert!(plan.tiles.len() > 1);

        let mut total_interior_pixels = 0u64;
        for tile in &plan.tiles {
            assert_eq!(tile.interior_x % 2, 0, "interior_x must be even");
            assert_eq!(tile.interior_y % 2, 0, "interior_y must be even");
            assert_eq!(
                tile.padded_x % 2,
                0,
                "padded_x must be even for RGGB CFA parity"
            );
            assert_eq!(
                tile.padded_y % 2,
                0,
                "padded_y must be even for RGGB CFA parity"
            );
            assert!(tile.padded_w <= plan.max_tile_side);
            assert!(tile.padded_h <= plan.max_tile_side);
            assert!(
                tile.rgba_f32_buffer_bytes() <= DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
                "tile buffer {} exceeds 128 MiB",
                tile.rgba_f32_buffer_bytes()
            );
            total_interior_pixels += u64::from(tile.interior_w) * u64::from(tile.interior_h);
        }
        assert_eq!(
            total_interior_pixels,
            u64::from(FRAME_48MP_W) * u64::from(FRAME_48MP_H)
        );
    }

    const PARITY_TEST_ISO: u32 = 400;
    const PARITY_TEST_SHUTTER_S: f32 = 1.0 / 125.0;
    const PARITY_TEST_FOCUS_M: f32 = 1.2;
    const EXPECTED_MIN_TILES_128X96: usize = 12;

    #[cfg(not(target_arch = "wasm32"))]
    fn assert_tiled_rgb_parity(pipeline: &FilmicComputePipeline, lut_33: &[f32]) {
        let rgb_in = generate_synthetic_rgb_frame(
            SyntheticScenePreset::ColorCheckerStudio,
            PARITY_TEST_W,
            PARITY_TEST_H,
            PARITY_TEST_ISO,
            PARITY_TEST_SHUTTER_S,
            PARITY_TEST_FOCUS_M,
            0.0,
        );
        let rgb_recipe = FilmRecipe {
            is_raw: 0,
            contrast: 1.15,
            saturation: 1.1,
            clarity: 0.35,
            sharpening: 0.4,
            halation_amount: 0.3,
            vignette_amount: 0.4,
            grain_amount: 0.25,
            denoise_luma: 0.25,
            denoise_chroma: 0.25,
            ..FilmRecipe::default()
        };
        let untiled_rgb = pipeline
            .process_rgb(
                &rgb_in,
                PARITY_TEST_W,
                PARITY_TEST_H,
                &rgb_recipe,
                Some(lut_33),
            )
            .expect("untiled process_rgb should succeed");
        let tiled_rgb = pipeline
            .grade_rgba_tiled(
                &rgb_in,
                PARITY_TEST_W,
                PARITY_TEST_H,
                &rgb_recipe,
                Some(lut_33),
                FORCED_BINDING_LIMIT,
            )
            .expect("grade_rgba_tiled should succeed");
        assert_eq!(untiled_rgb.len(), tiled_rgb.len());
        let max_rgb_diff = untiled_rgb
            .iter()
            .zip(tiled_rgb.iter())
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        assert!(
            max_rgb_diff <= MAX_ALLOWED_LSB_DIFF,
            "grade_rgba_tiled max diff {max_rgb_diff} exceeds {MAX_ALLOWED_LSB_DIFF} LSB"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn assert_tiled_raw_parity(pipeline: &FilmicComputePipeline, lut_33: &[f32]) {
        let raw_16 = generate_synthetic_bayer_16bit_le(
            SyntheticScenePreset::ColorCheckerStudio,
            PARITY_TEST_W,
            PARITY_TEST_H,
            PARITY_TEST_ISO,
            PARITY_TEST_SHUTTER_S,
            PARITY_TEST_FOCUS_M,
            0.0,
        );
        let raw_recipe = FilmRecipe {
            is_raw: 1,
            denoise_luma: 0.35,
            denoise_chroma: 0.2,
            clarity: 0.3,
            sharpening: 0.35,
            halation_amount: 0.25,
            local_tonemap_strength: 0.3,
            vignette_amount: 0.35,
            grain_amount: 0.2,
            chromatic_aberration_amount: 0.02,
            ..FilmRecipe::default()
        };
        let untiled_raw = pipeline
            .process(
                &raw_16,
                PARITY_TEST_W,
                PARITY_TEST_H,
                &raw_recipe,
                Some(lut_33),
            )
            .expect("untiled process should succeed");
        let tiled_raw = pipeline
            .develop_raw_tiled(
                &raw_16,
                PARITY_TEST_W,
                PARITY_TEST_H,
                &raw_recipe,
                Some(lut_33),
                FORCED_BINDING_LIMIT,
            )
            .expect("develop_raw_tiled should succeed");
        assert_eq!(untiled_raw.len(), tiled_raw.len());
        let max_raw_diff = untiled_raw
            .iter()
            .zip(tiled_raw.iter())
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        assert!(
            max_raw_diff <= MAX_ALLOWED_LSB_DIFF,
            "develop_raw_tiled max diff {max_raw_diff} exceeds {MAX_ALLOWED_LSB_DIFF} LSB"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_tiled_gpu_parity_matches_untiled_within_one_lsb() {
        let Ok(ctx) = gpu_compute::vulkan::Context::new() else {
            return;
        };
        let device: Arc<dyn ComputeDevice> = Arc::new(ctx);
        let pipeline =
            FilmicComputePipeline::new(device).expect("FilmicComputePipeline should initialize");

        let plan = plan_tiles_from_binding_limit(
            PARITY_TEST_W,
            PARITY_TEST_H,
            FORCED_BINDING_LIMIT,
            TOTAL_PIPELINE_HALO_RADIUS,
        );
        assert_eq!(plan.max_tile_side, FORCED_TILE_SIDE);
        assert!(
            plan.tiles.len() >= EXPECTED_MIN_TILES_128X96,
            "128x96 must split into multiple 64x64 tiles"
        );

        let lut_33 = get_preset_lut_33(FilmStockId::Kodachrome64)
            .expect("Kodachrome64 should have 33^3 LUT");

        assert_tiled_rgb_parity(&pipeline, &lut_33);
        assert_tiled_raw_parity(&pipeline, &lut_33);
    }
}
