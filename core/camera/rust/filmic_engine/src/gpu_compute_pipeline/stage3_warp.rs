//! Fused GPU Stage-3 DNG lens-warp, vignette, Camera-to-Rec.2020 color matrix, crop, and
//! dihedral TIFF orientation (`1..=8`) dispatch on [`super::FilmicComputePipeline`].

use std::sync::Arc;

use dng_io::DngStage3LensSpec;
use gpu_compute::{CommandStream, DeviceError, Result, TypedBuffer};

use super::{
    FilmicComputePipeline,
    scene_linear::{rgba_f32_to_rgb_f32_unbounded, rgba_f32_to_rgb_f32_unbounded_into},
};
use crate::{
    capture::transform::{PixelRect, PixelSize, TiffOrientation},
    constants::RGB_CHANNELS,
    gpu_compute_kernels::{
        RgbaPixel, Stage3ColorMatrix, Stage3LensWarpUniforms, fill_rgb_plane_floats,
    },
    tiling::requires_tiling,
};

/// Strongly-typed dispatch specification for [`FilmicComputePipeline::apply_stage3_lens_warp_f32`].
#[derive(Debug, Clone, Copy)]
pub struct Stage3WarpDispatchSpec {
    /// Post-demosaic Stage-3 DNG lens opcodes (`FixVignetteRadial`, `WarpRectilinear`, `WarpFisheye`).
    pub lens_spec: DngStage3LensSpec,
    /// Whether geometric lens distortion and radial vignette correction should be applied.
    pub apply_lens_warp: bool,
    /// Dimensions of the unoriented source camera/scene RGB plane.
    pub src_size: PixelSize,
    /// Crop rectangle in unoriented source coordinates.
    pub crop: PixelRect,
    /// Dihedral TIFF orientation (`1..=8`) applied after cropping.
    pub orientation: TiffOrientation,
    /// Optional `Camera-RGB -> Linear Rec.2020 (D65)` matrix and linear baseline exposure gain.
    pub color_matrix: Option<Stage3ColorMatrix>,
}

impl Stage3WarpDispatchSpec {
    /// Returns the number of horizontal GPU strips planned for `self` under `max_binding_bytes`,
    /// or `None` when `self` requires CPU fallback (`WarpRectilinear2`, stacked opcodes, or a
    /// budget smaller than a single strip).
    #[must_use]
    pub fn planned_strip_count(&self, max_binding_bytes: u64) -> Option<usize> {
        if self.apply_lens_warp && self.lens_spec.has_warp_rectilinear2() {
            return None;
        }
        let uniforms = Stage3LensWarpUniforms::try_from_stage3_lens(
            &self.lens_spec,
            self.apply_lens_warp,
            self.src_size,
            self.crop,
            self.orientation,
            self.color_matrix,
        )?;
        plan_stage3_warp_strips(&uniforms, self, max_binding_bytes).map(|s| s.len())
    }
}

const RGBA_PIXEL_BYTES: u64 = size_of::<RgbaPixel>() as u64;
const WARP_MODE_NONE: u32 = 0;
const WARP_MODE_RECTILINEAR_1P: u32 = 1;
const WARP_MODE_RECTILINEAR_3P: u32 = 2;
const WARP_MODE_FISHEYE_1P: u32 = 3;
const WARP_MODE_FISHEYE_3P: u32 = 4;
const STRIP_BOUND_SAMPLES_X: usize = 32;
const STRIP_BOUND_SAMPLES_Y: usize = 8;
/// Lanczos-3 `[-2, +3]` tap radius plus polynomial-curvature margin for strip source bounds.
const STRIP_LANCZOS_MARGIN_ROWS: i32 = 6;
const FISHEYE_CENTER_EPS: f32 = 1.0e-6;

/// Planned horizontal GPU strip for oversized Stage-3 lens warp frames (`> max_binding_bytes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage3WarpStripPlan {
    /// Cropped strip rectangle in unoriented full-source coordinates.
    pub tile_crop: PixelRect,
    /// Inclusive first source row uploaded for this strip.
    pub src_y0: u32,
    /// Exclusive last source row uploaded for this strip.
    pub src_y1: u32,
    /// Output destination `(x0, y0)` in final oriented display coordinates.
    pub dst_origin: (u32, u32),
}

#[expect(
    clippy::cast_precision_loss,
    reason = "sensor image coordinates fit within f32 mantissa precision"
)]
#[inline]
const fn u32_to_f32(v: u32) -> f32 {
    v as f32
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped image row indices safely fit in i32"
)]
#[inline]
fn f32_floor_i32(v: f32, lo: i32, hi: i32) -> i32 {
    if !v.is_finite() {
        return lo;
    }
    let f = f64::from(v).floor();
    if f <= f64::from(lo) {
        lo
    } else if f >= f64::from(hi) {
        hi
    } else {
        f as i32
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped image row indices safely fit in i32"
)]
#[inline]
fn f32_ceil_i32(v: f32, lo: i32, hi: i32) -> i32 {
    if !v.is_finite() {
        return hi;
    }
    let c = f64::from(v).ceil();
    if c <= f64::from(lo) {
        lo
    } else if c >= f64::from(hi) {
        hi
    } else {
        c as i32
    }
}

#[inline]
fn eval_gpu_warp_rectilinear_y(
    x: f32,
    y: f32,
    geom: [f32; 4],
    r_c: [f32; 4],
    t_c: [f32; 4],
) -> f32 {
    let [xc, yc, m, scale] = geom;
    let inv_m = scale / m;
    let dx = (x - xc) * inv_m;
    let dy = (y - yc) * inv_m;
    let dx2 = dx * dx;
    let dy2 = dy * dy;
    let r2 = dx2 + dy2;
    let f_rad = r_c[0] + r2 * (r_c[1] + r2 * (r_c[2] + r2 * r_c[3]));
    let two_xy = 2.0 * dx * dy;
    let vw = f_rad * dy + t_c[1] * two_xy + t_c[0] * (r2 + 2.0 * dy2);
    yc + m * vw - 0.5
}

#[inline]
fn eval_gpu_warp_fisheye_y(src_x: f32, src_y: f32, geom: [f32; 4], r_c: [f32; 4]) -> f32 {
    let [xc, yc, max_r, _] = geom;
    let dx = (src_x - xc) / max_r;
    let dy = (src_y - yc) / max_r;
    let radius = (dx * dx + dy * dy).sqrt();
    if radius <= FISHEYE_CENTER_EPS {
        return yc - 0.5;
    }
    let theta = radius.atan();
    let th2 = theta * theta;
    let warped_r = theta * (r_c[0] + th2 * (r_c[1] + th2 * (r_c[2] + th2 * r_c[3])));
    let scale = (warped_r / radius) * max_r;
    yc + dy * scale - 0.5
}

fn bound_strip_source_rows(
    uniforms: &Stage3LensWarpUniforms,
    tile_crop: PixelRect,
    full_src_h: u32,
) -> (u32, u32) {
    let warp_mode = uniforms.flags[1];
    if warp_mode == WARP_MODE_NONE {
        return (
            tile_crop.y,
            tile_crop.y.saturating_add(tile_crop.height).min(full_src_h),
        );
    }
    let (mut min_fy, mut max_fy) = (f32::INFINITY, f32::NEG_INFINITY);
    let x0 = u32_to_f32(tile_crop.x) + 0.5;
    let x1 = u32_to_f32(tile_crop.x + tile_crop.width - 1) + 0.5;
    let y0 = u32_to_f32(tile_crop.y) + 0.5;
    let y1 = u32_to_f32(tile_crop.y + tile_crop.height - 1) + 0.5;
    let cols_n = STRIP_BOUND_SAMPLES_X.min(tile_crop.width as usize).max(1);
    let rows_n = STRIP_BOUND_SAMPLES_Y.min(tile_crop.height as usize).max(1);
    let inv_cols = 1.0 / u32_to_f32(u32::try_from(cols_n).unwrap_or(1));
    let inv_rows = 1.0 / u32_to_f32(u32::try_from(rows_n).unwrap_or(1));
    let planes: usize = match warp_mode {
        WARP_MODE_RECTILINEAR_3P | WARP_MODE_FISHEYE_3P => 3,
        _ => 1,
    };
    let r_arr = [uniforms.warp_r0, uniforms.warp_r1, uniforms.warp_r2];
    let t_arr = [uniforms.warp_t0, uniforms.warp_t1, uniforms.warp_t2];
    for row_idx in 0..=rows_n {
        let frac_v = u32_to_f32(u32::try_from(row_idx).unwrap_or(0)) * inv_rows;
        let py = y0 + (y1 - y0) * frac_v;
        for col_idx in 0..=cols_n {
            let frac_u = u32_to_f32(u32::try_from(col_idx).unwrap_or(0)) * inv_cols;
            let px = x0 + (x1 - x0) * frac_u;
            for p in 0..planes {
                let fy = match warp_mode {
                    WARP_MODE_RECTILINEAR_1P | WARP_MODE_RECTILINEAR_3P => {
                        eval_gpu_warp_rectilinear_y(px, py, uniforms.warp_geom, r_arr[p], t_arr[p])
                    }
                    WARP_MODE_FISHEYE_1P | WARP_MODE_FISHEYE_3P => {
                        eval_gpu_warp_fisheye_y(px, py, uniforms.warp_geom, r_arr[p])
                    }
                    _ => py - 0.5,
                };
                if fy.is_finite() {
                    min_fy = min_fy.min(fy);
                    max_fy = max_fy.max(fy);
                }
            }
        }
    }
    let hi_i32 = i32::try_from(full_src_h.saturating_sub(1)).unwrap_or(0);
    let need_y0 = f32_floor_i32(min_fy, 0, hi_i32)
        .saturating_sub(STRIP_LANCZOS_MARGIN_ROWS)
        .max(0);
    let need_y1 = f32_ceil_i32(max_fy, 0, hi_i32)
        .saturating_add(STRIP_LANCZOS_MARGIN_ROWS + 1)
        .min(i32::try_from(full_src_h).unwrap_or(i32::MAX));
    // Anchor `src_y0 <= tile_crop.y` so unsigned `crop_rect.y = tile_crop.y - src_y0` is exact.
    let src_y0 = u32::try_from(need_y0).unwrap_or(0).min(tile_crop.y);
    let src_y1 = u32::try_from(need_y1)
        .unwrap_or(full_src_h)
        .max(src_y0.saturating_add(1))
        .min(full_src_h);
    (src_y0, src_y1)
}

const fn oriented_strip_dst_origin(
    orientation: TiffOrientation,
    crop_h: u32,
    sy0: u32,
    sy1: u32,
) -> (u32, u32) {
    match orientation {
        TiffOrientation::TopLeft | TiffOrientation::TopRight => (0, sy0),
        TiffOrientation::BottomRight | TiffOrientation::BottomLeft => (0, crop_h - sy1),
        TiffOrientation::LeftTop | TiffOrientation::LeftBottom => (sy0, 0),
        TiffOrientation::RightTop | TiffOrientation::RightBottom => (crop_h - sy1, 0),
    }
}

/// Plans horizontal Stage-3 GPU strips bounded to `max_binding_bytes`, returning `None` only when
/// even a 1-row strip's source/output `RGBA32F` binding exceeds `max_binding_bytes`.
#[must_use]
pub fn plan_stage3_warp_strips(
    uniforms: &Stage3LensWarpUniforms,
    spec: &Stage3WarpDispatchSpec,
    max_binding_bytes: u64,
) -> Option<Vec<Stage3WarpStripPlan>> {
    let src_row_bytes = u64::from(spec.src_size.width).checked_mul(RGBA_PIXEL_BYTES)?;
    let out_row_bytes = u64::from(spec.crop.width).checked_mul(RGBA_PIXEL_BYTES)?;
    if src_row_bytes == 0
        || out_row_bytes == 0
        || src_row_bytes > max_binding_bytes
        || out_row_bytes > max_binding_bytes
    {
        return None;
    }
    let max_out_rows = u32::try_from((max_binding_bytes / out_row_bytes).max(1))
        .unwrap_or(spec.crop.height)
        .min(spec.crop.height);
    let max_src_rows = u32::try_from((max_binding_bytes / src_row_bytes).max(1))
        .unwrap_or(spec.src_size.height)
        .min(spec.src_size.height);
    let mut initial_step = max_out_rows
        .min(max_src_rows.saturating_sub(24).max(1))
        .max(1);
    if initial_step >= spec.crop.height && spec.crop.height > 1 {
        initial_step = spec.crop.height.div_ceil(2);
    }

    let mut strips = Vec::new();
    let mut sy0 = 0_u32;
    while sy0 < spec.crop.height {
        let rem = spec.crop.height - sy0;
        let mut sh = initial_step.min(rem);
        let chosen = loop {
            let tile_crop = PixelRect {
                x: spec.crop.x,
                y: spec.crop.y + sy0,
                width: spec.crop.width,
                height: sh,
            };
            let (src_y0, src_y1) =
                bound_strip_source_rows(uniforms, tile_crop, spec.src_size.height);
            let strip_src_bytes = u64::from(src_y1 - src_y0).saturating_mul(src_row_bytes);
            let strip_out_bytes = u64::from(sh).saturating_mul(out_row_bytes);
            if strip_src_bytes <= max_binding_bytes && strip_out_bytes <= max_binding_bytes {
                break Some((tile_crop, src_y0, src_y1, sh));
            }
            if sh <= 1 {
                break None;
            }
            sh = (sh / 2).max(1);
        };
        let (tile_crop, src_y0, src_y1, chosen_sh) = chosen?;
        let sy1 = sy0 + chosen_sh;
        strips.push(Stage3WarpStripPlan {
            tile_crop,
            src_y0,
            src_y1,
            dst_origin: oriented_strip_dst_origin(spec.orientation, spec.crop.height, sy0, sy1),
        });
        sy0 = sy1;
    }
    Some(strips)
}

#[derive(Clone, Copy)]
struct Stage3StripBuffers<'a> {
    in_buf: &'a TypedBuffer<RgbaPixel>,
    out_buf: &'a TypedBuffer<RgbaPixel>,
}

impl FilmicComputePipeline {
    fn dispatch_stage3_warp_strip_into(
        &self,
        kernel: &dyn gpu_compute::ComputeKernel,
        src_rgb: &[[f32; RGB_CHANNELS]],
        (src_w, out_size): (u32, PixelSize),
        (base_uniforms, orientation, strip): (
            &Stage3LensWarpUniforms,
            TiffOrientation,
            Stage3WarpStripPlan,
        ),
        bufs: Stage3StripBuffers<'_>,
        full_out: &mut [[f32; RGB_CHANNELS]],
    ) -> Result<()> {
        let strip_src_h = strip.src_y1 - strip.src_y0;
        let src_start = (strip.src_y0 as usize) * (src_w as usize);
        let src_pixels = Self::calculate_pixel_count(src_w, strip_src_h)?;
        let tile_out_size = orientation.display_size(strip.tile_crop.size());
        let out_pixels = Self::calculate_pixel_count(tile_out_size.width, tile_out_size.height)?;

        let mut u = *base_uniforms;
        let y_shift = u32_to_f32(strip.src_y0);
        u.dims = [
            src_w,
            strip_src_h,
            tile_out_size.width,
            tile_out_size.height,
        ];
        u.crop_rect = [
            strip.tile_crop.x,
            strip.tile_crop.y - strip.src_y0,
            strip.tile_crop.width,
            strip.tile_crop.height,
        ];
        u.warp_geom[1] -= y_shift;
        u.vig_geom[1] -= y_shift;

        bufs.in_buf.with_mut_slice(|dst| {
            fill_rgb_plane_floats(
                &mut dst[..src_pixels],
                &src_rgb[src_start..src_start + src_pixels],
            );
        })?;
        let u_buf = TypedBuffer::<Stage3LensWarpUniforms>::uniform_from(&self.device, &[u])?;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        stream.dispatch(
            kernel,
            kernel.grid(strip.tile_crop.width, strip.tile_crop.height),
            &[bufs.in_buf, bufs.out_buf, &u_buf],
        )?;
        self.submit_ephemeral_stream(stream)?;
        drop(u_buf);

        let full_out_w = out_size.width as usize;
        let tw = tile_out_size.width as usize;
        let th = tile_out_size.height as usize;
        let (dx0, dy0) = (strip.dst_origin.0 as usize, strip.dst_origin.1 as usize);
        bufs.out_buf.with_slice(|pixels| {
            if dx0 == 0 && tw == full_out_w {
                let dst_start = dy0 * full_out_w;
                rgba_f32_to_rgb_f32_unbounded_into(
                    &pixels[..out_pixels],
                    &mut full_out[dst_start..dst_start + out_pixels],
                );
            } else {
                for ty in 0..th {
                    let dst_off = (dy0 + ty) * full_out_w + dx0;
                    let src_off = ty * tw;
                    rgba_f32_to_rgb_f32_unbounded_into(
                        &pixels[src_off..src_off + tw],
                        &mut full_out[dst_off..dst_off + tw],
                    );
                }
            }
        })
    }

    fn execute_stage3_warp_strips(
        &self,
        src_rgb: &[[f32; RGB_CHANNELS]],
        spec: &Stage3WarpDispatchSpec,
        uniforms: &Stage3LensWarpUniforms,
        out_size: PixelSize,
        strips: &[Stage3WarpStripPlan],
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        let out_pixels = Self::calculate_pixel_count(out_size.width, out_size.height)?;
        let mut max_src_pixels = 1_usize;
        let mut max_out_pixels = 1_usize;
        for strip in strips {
            let s_px =
                Self::calculate_pixel_count(spec.src_size.width, strip.src_y1 - strip.src_y0)?;
            let o_sz = spec.orientation.display_size(strip.tile_crop.size());
            let o_px = Self::calculate_pixel_count(o_sz.width, o_sz.height)?;
            max_src_pixels = max_src_pixels.max(s_px);
            max_out_pixels = max_out_pixels.max(o_px);
        }
        let kernel = self.kernels.stage3_lens_warp.kernel()?;
        let in_buf = self.arena_checkout_rgba(max_src_pixels)?;
        let out_buf = match self.arena_checkout_rgba(max_out_pixels) {
            Ok(b) => b,
            Err(err) => {
                in_buf.discard_on_error();
                return Err(err);
            }
        };
        let mut full_out = vec![[0.0_f32; RGB_CHANNELS]; out_pixels];
        let run_res = (|| -> Result<()> {
            for &strip in strips {
                self.dispatch_stage3_warp_strip_into(
                    kernel.as_ref(),
                    src_rgb,
                    (spec.src_size.width, out_size),
                    (uniforms, spec.orientation, strip),
                    Stage3StripBuffers {
                        in_buf: &in_buf,
                        out_buf: &out_buf,
                    },
                    &mut full_out,
                )?;
            }
            Ok(())
        })();
        if run_res.is_err() {
            in_buf.discard_on_error();
            out_buf.discard_on_error();
        } else {
            drop((in_buf, out_buf));
        }
        self.trim_scratch_buffers();
        run_res.map(|()| full_out)
    }

    /// Applies fused GPU Stage-3 DNG `FixVignetteRadial`, `WarpRectilinear`/`WarpFisheye`
    /// (`Lanczos-3`), optional `Camera-RGB -> Linear Rec.2020 (D65)` + baseline exposure gain,
    /// crop, and TIFF orientation (`1..=8`) in a single compute dispatch, automatically switching
    /// to inverse-warp-bounded horizontal GPU strip tiling when `src` or `out` exceeds
    /// `max_storage_buffer_binding_size`.
    ///
    /// Returns `Ok(None)` when `spec` requires CPU-only multi-opcode evaluation (e.g., DNG 1.6
    /// `WarpRectilinear2`, stacked Stage-3 opcodes, or a binding limit smaller than one strip).
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] if dimensions/slice lengths are invalid or GPU dispatch/readback fails.
    pub fn apply_stage3_lens_warp_f32(
        &self,
        src_rgb: &[[f32; RGB_CHANNELS]],
        spec: &Stage3WarpDispatchSpec,
    ) -> Result<Option<(Vec<[f32; RGB_CHANNELS]>, PixelSize)>> {
        self.apply_stage3_lens_warp_f32_with_limit(
            src_rgb,
            spec,
            self.effective_max_storage_binding_bytes(),
        )
    }

    /// Variant of [`Self::apply_stage3_lens_warp_f32`] with an explicit storage-binding byte cap.
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] if dimensions/slice lengths are invalid or GPU dispatch/readback fails.
    pub fn apply_stage3_lens_warp_f32_with_limit(
        &self,
        src_rgb: &[[f32; RGB_CHANNELS]],
        spec: &Stage3WarpDispatchSpec,
        max_binding_bytes: u64,
    ) -> Result<Option<(Vec<[f32; RGB_CHANNELS]>, PixelSize)>> {
        Self::ensure_positive_dimensions(spec.src_size.width, spec.src_size.height)?;
        Self::ensure_positive_dimensions(spec.crop.width, spec.crop.height)?;
        if !spec.crop.fits_within(spec.src_size) {
            return Err(DeviceError::Backend {
                message: format!(
                    "Stage-3 warp crop {:?} exceeds source dimensions {:?}",
                    spec.crop, spec.src_size
                ),
            });
        }
        let src_pixels = Self::calculate_pixel_count(spec.src_size.width, spec.src_size.height)?;
        if src_rgb.len() < src_pixels {
            return Err(DeviceError::Backend {
                message: format!(
                    "Stage-3 warp input plane too short: {} pixels for {}x{} (need {src_pixels})",
                    src_rgb.len(),
                    spec.src_size.width,
                    spec.src_size.height
                ),
            });
        }
        if spec.apply_lens_warp && spec.lens_spec.has_warp_rectilinear2() {
            return Ok(None);
        }

        let Some(uniforms) = Stage3LensWarpUniforms::try_from_stage3_lens(
            &spec.lens_spec,
            spec.apply_lens_warp,
            spec.src_size,
            spec.crop,
            spec.orientation,
            spec.color_matrix,
        ) else {
            return Ok(None);
        };

        let out_size = PixelSize {
            width: uniforms.dims[2],
            height: uniforms.dims[3],
        };
        let out_pixels = Self::calculate_pixel_count(out_size.width, out_size.height)?;
        if requires_tiling(spec.src_size.width, spec.src_size.height, max_binding_bytes)
            || requires_tiling(out_size.width, out_size.height, max_binding_bytes)
        {
            let Some(strips) = plan_stage3_warp_strips(&uniforms, spec, max_binding_bytes) else {
                return Ok(None);
            };
            let full_out =
                self.execute_stage3_warp_strips(src_rgb, spec, &uniforms, out_size, &strips)?;
            return Ok(Some((full_out, out_size)));
        }

        let kernel = self.kernels.stage3_lens_warp.kernel()?;
        let in_buf = self.arena_checkout_rgba(src_pixels)?;
        let out_buf = match self.arena_checkout_rgba(out_pixels) {
            Ok(b) => b,
            Err(err) => {
                in_buf.discard_on_error();
                return Err(err);
            }
        };
        let run_res = (|| -> Result<Vec<[f32; RGB_CHANNELS]>> {
            in_buf.with_mut_slice(|dst| {
                fill_rgb_plane_floats(&mut dst[..src_pixels], &src_rgb[..src_pixels]);
            })?;
            let u_buf =
                TypedBuffer::<Stage3LensWarpUniforms>::uniform_from(&self.device, &[uniforms])?;
            // Ephemeral CommandStream keeps temporary uniform buffer out of `self.command_streams`.
            let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
            stream.dispatch(
                kernel.as_ref(),
                kernel.grid(spec.crop.width, spec.crop.height),
                &[&*in_buf, &*out_buf, &u_buf],
            )?;
            self.submit_ephemeral_stream(stream)?;
            drop(u_buf);
            out_buf.with_slice(|pixels| rgba_f32_to_rgb_f32_unbounded(&pixels[..out_pixels]))
        })();
        if run_res.is_err() {
            in_buf.discard_on_error();
            out_buf.discard_on_error();
        } else {
            drop((in_buf, out_buf));
        }
        self.trim_scratch_buffers();
        Ok(Some((run_res?, out_size)))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use dng_io::{
        DngFixVignetteRadialOpcode, DngStage3LensSpec, DngWarpFisheyeOpcode,
        DngWarpRectilinearOpcode,
    };

    use super::*;
    use crate::{
        capture::transform::orient_region,
        pipeline::negative::transform_camera_rgb_to_linear_rec2020_in_place_simd,
    };

    const TEST_SRC_W: u32 = 64;
    const TEST_SRC_H: u32 = 48;
    const TEST_CROP_X: u32 = 6;
    const TEST_CROP_Y: u32 = 4;
    const TEST_CROP_W: u32 = 52;
    const TEST_CROP_H: u32 = 40;
    const PARITY_TOL: f32 = 5.0e-4;
    const TINY_BINDING_LIMIT_BYTES: u64 = 1024;

    #[expect(
        clippy::cast_precision_loss,
        reason = "small synthetic test dimensions fit exact f32 mantissa"
    )]
    fn make_synthetic_scene(w: u32, h: u32) -> Vec<[f32; RGB_CHANNELS]> {
        let mut out = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
                out.push([
                    0.18 + 1.6 * u + 0.35 * (u * 11.0).sin() * (v * 7.0).cos(),
                    0.22 + 1.2 * v + 0.25 * (u * 9.0 + v * 13.0).cos(),
                    -0.02 + 0.9 * (1.0 - u) + 0.30 * (v * 15.0).sin(),
                ]);
            }
        }
        out
    }

    fn assert_close_rgb(label: &str, gpu: &[[f32; 3]], cpu: &[[f32; 3]], tol: f32) {
        assert_eq!(gpu.len(), cpu.len(), "{label}: output length mismatch");
        let max_err = gpu
            .iter()
            .zip(cpu.iter())
            .flat_map(|(a, b)| (0..RGB_CHANNELS).map(move |c| (a[c] - b[c]).abs()))
            .fold(0.0_f32, f32::max);
        assert!(
            max_err <= tol,
            "{label}: GPU vs CPU Stage-3 max diff {max_err:.6} exceeds tolerance {tol}"
        );
    }

    fn assert_fisheye_and_oversized_stage3(
        pipeline: &FilmicComputePipeline,
        src: &[[f32; RGB_CHANNELS]],
        src_size: PixelSize,
        crop: PixelRect,
        vig: DngFixVignetteRadialOpcode,
        rect_spec: &DngStage3LensSpec,
        color_matrix: Stage3ColorMatrix,
    ) {
        let fish = DngWarpFisheyeOpcode {
            plane_coeffs: vec![[1.0, 0.08, -0.02, 0.005]],
            optical_center: (0.5, 0.5),
        };
        let fish_spec = DngStage3LensSpec::from_slices(&[vig], &[], &[fish]);
        let mut cpu_fish = src.to_vec();
        fish_spec.apply_to_rgb_f32(
            src_size.width as usize,
            src_size.height as usize,
            &mut cpu_fish,
        );
        let (cpu_fish_out, _) = orient_region(
            &cpu_fish,
            1,
            src_size,
            PixelRect::full(src_size),
            TiffOrientation::LeftBottom,
        )
        .expect("cpu fish orient");
        let (gpu_fish, _) = pipeline
            .apply_stage3_lens_warp_f32(
                src,
                &Stage3WarpDispatchSpec {
                    lens_spec: fish_spec,
                    apply_lens_warp: true,
                    src_size,
                    crop: PixelRect::full(src_size),
                    orientation: TiffOrientation::LeftBottom,
                    color_matrix: None,
                },
            )
            .expect("fisheye dispatch")
            .expect("single-pass fisheye must run on GPU");
        assert_close_rgb(
            "fisheye+vig+LeftBottom",
            &gpu_fish,
            &cpu_fish_out,
            PARITY_TOL,
        );

        let oversized = pipeline
            .apply_stage3_lens_warp_f32_with_limit(
                src,
                &Stage3WarpDispatchSpec {
                    lens_spec: *rect_spec,
                    apply_lens_warp: true,
                    src_size,
                    crop,
                    orientation: TiffOrientation::TopLeft,
                    color_matrix: Some(color_matrix),
                },
                TINY_BINDING_LIMIT_BYTES,
            )
            .expect("oversized binding check must not error");
        assert!(
            oversized.is_none(),
            "oversized Stage-3 frame must return Ok(None) for clean CPU fallback"
        );
    }

    #[test]
    fn pipeline_stage3_warp_matches_cpu_across_orientations_fisheye_and_oversized_fallback() {
        let Some((device, _backend)) = crate::pipeline::grading::shared_compute_device() else {
            return;
        };
        let pipeline =
            FilmicComputePipeline::new(device).expect("isolated FilmicComputePipeline::new");

        let src_size = PixelSize {
            width: TEST_SRC_W,
            height: TEST_SRC_H,
        };
        let crop = PixelRect {
            x: TEST_CROP_X,
            y: TEST_CROP_Y,
            width: TEST_CROP_W,
            height: TEST_CROP_H,
        };
        let src = make_synthetic_scene(TEST_SRC_W, TEST_SRC_H);
        let vig = DngFixVignetteRadialOpcode {
            coeffs: [0.32, -0.10, 0.06, 0.0, 0.0],
            optical_center: (0.49, 0.51),
        };
        let rect_3p = DngWarpRectilinearOpcode {
            plane_coeffs: vec![
                [1.0, -0.04, 0.015, 0.0, 0.002, -0.001],
                [1.0, -0.035, 0.012, 0.0, 0.001, -0.001],
                [1.0, -0.03, 0.010, 0.0, 0.000, -0.002],
            ],
            optical_center: (0.51, 0.49),
        };
        let lens_spec = DngStage3LensSpec::from_slices(&[vig], &[rect_3p], &[]);
        let color_matrix = Stage3ColorMatrix {
            cam_to_rec2020_d65: [
                [1.10, -0.06, -0.04],
                [-0.04, 1.08, -0.04],
                [0.02, -0.10, 1.08],
            ],
            baseline_exposure_gain: 1.4,
        };

        let mut cpu_base = src.clone();
        lens_spec.apply_to_rgb_f32(TEST_SRC_W as usize, TEST_SRC_H as usize, &mut cpu_base);
        transform_camera_rgb_to_linear_rec2020_in_place_simd(
            &mut cpu_base,
            &color_matrix.cam_to_rec2020_d65,
            color_matrix.baseline_exposure_gain,
        );
        dng_io::guard_out_of_locus_rec2020_in_place_simd(&mut cpu_base);

        let inv_before = pipeline.stream_invalidation_count();
        for orient in TiffOrientation::ALL {
            let (cpu_out, cpu_size) =
                orient_region(&cpu_base, 1, src_size, crop, orient).expect("cpu orient_region");
            let spec = Stage3WarpDispatchSpec {
                lens_spec,
                apply_lens_warp: true,
                src_size,
                crop,
                orientation: orient,
                color_matrix: Some(color_matrix),
            };
            let (gpu_out, gpu_size) = pipeline
                .apply_stage3_lens_warp_f32(&src, &spec)
                .expect("apply_stage3_lens_warp_f32")
                .expect("single-pass Stage-3 dispatch must run on GPU");
            assert_eq!(gpu_size, cpu_size);
            assert_close_rgb(
                &format!("rect3p+{orient:?}"),
                &gpu_out,
                &cpu_out,
                PARITY_TOL,
            );
        }
        assert_eq!(
            pipeline.stream_invalidation_count(),
            inv_before,
            "ephemeral Stage-3 dispatches must not invalidate pooled CommandStreams"
        );
        assert_fisheye_and_oversized_stage3(
            &pipeline,
            &src,
            src_size,
            crop,
            vig,
            &lens_spec,
            color_matrix,
        );
    }
}
