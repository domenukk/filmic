//! Strongly-typed GPU uniform configuration for `stage3_lens_warp.tmpl.wgsl` — fused Stage-3 DNG
//! `FixVignetteRadial`, `WarpRectilinear`/`WarpFisheye`, Camera-to-Rec.2020 matrix, crop, and
//! TIFF orientation (`1..=8`) pass.

use bytemuck::{Pod, Zeroable};
use dng_io::{
    DngFixVignetteRadialOpcode, DngStage3LensSpec, DngWarpFisheyeOpcode, DngWarpRectilinearOpcode,
    encode_dng_opcode_list_stream, parse_dng_opcode_slice,
};
use gpu_compute::ShaderType;

use crate::capture::transform::{PixelRect, PixelSize, TiffOrientation};

const INSCRIBED_EDGE_SAMPLES: usize = 32;
const INSCRIBED_BISECTION_STEPS: usize = 18;
const INSCRIBED_SCALE_MIN: f64 = 0.5;
const INSCRIBED_SCALE_SAFETY: f64 = 0.999_5;

/// Warp mode discriminator matching `WARP_MODE_*` constants in `stage3_lens_warp.tmpl.wgsl`.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage3WarpMode {
    None = 0,
    Rectilinear1Plane = 1,
    Rectilinear3Plane = 2,
    Fisheye1Plane = 3,
    Fisheye3Plane = 4,
}

/// Optional single-pass Stage-3 DNG lens opcodes (`FixVignetteRadial` + at most one warp).
#[derive(Debug, Clone, Copy, Default)]
pub struct Stage3LensOpcodes<'a> {
    /// Optional radial vignette gain polynomial (`DNG Opcode 3`).
    pub vignette: Option<&'a DngFixVignetteRadialOpcode>,
    /// Optional rectilinear radial/tangential warp (`DNG Opcode 1`).
    pub rectilinear: Option<&'a DngWarpRectilinearOpcode>,
    /// Optional fisheye radial warp (`DNG Opcode 2`).
    pub fisheye: Option<&'a DngWarpFisheyeOpcode>,
}

/// Optional Camera-to-Rec.2020 color transform fused into [`Stage3LensWarpUniforms`].
#[derive(Debug, Clone, Copy)]
pub struct Stage3ColorMatrix {
    /// Row-major `3×3` Camera-RGB to `Linear Rec.2020 (D65)` matrix.
    pub cam_to_rec2020_d65: [[f32; 3]; 3],
    /// Linear baseline exposure gain applied after the color matrix.
    pub baseline_exposure_gain: f32,
}

/// GPU uniform block matching `struct Stage3LensWarpUniforms` in `stage3_lens_warp.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct Stage3LensWarpUniforms {
    /// `[src_w, src_h, out_w, out_h]`.
    pub dims: [u32; 4],
    /// `[crop_x, crop_y, crop_w, crop_h]` in unoriented source coordinates.
    pub crop_rect: [u32; 4],
    /// `[orientation_tag (1..=8), warp_mode, vignette_enabled, apply_matrix]`.
    pub flags: [u32; 4],
    /// `[warp_xc, warp_yc, warp_m, inscribed_scale]`.
    pub warp_geom: [f32; 4],
    /// `[vig_xc, vig_yc, inv_vig_m2, 0.0]`.
    pub vig_geom: [f32; 4],
    /// `[vig_k0, vig_k1, vig_k2, vig_k3]`.
    pub vig_k0_k3: [f32; 4],
    /// `[vig_k4, baseline_exposure_gain, 0.0, 0.0]`.
    pub vig_k4_gain: [f32; 4],
    /// Radial coefficients `[kr0, kr1, kr2, kr3]` for plane 0 (or shared single plane).
    pub warp_r0: [f32; 4],
    /// Radial coefficients `[kr0, kr1, kr2, kr3]` for plane 1.
    pub warp_r1: [f32; 4],
    /// Radial coefficients `[kr0, kr1, kr2, kr3]` for plane 2.
    pub warp_r2: [f32; 4],
    /// Tangential coefficients `[kt0, kt1, 0.0, 0.0]` for plane 0.
    pub warp_t0: [f32; 4],
    /// Tangential coefficients `[kt0, kt1, 0.0, 0.0]` for plane 1.
    pub warp_t1: [f32; 4],
    /// Tangential coefficients `[kt0, kt1, 0.0, 0.0]` for plane 2.
    pub warp_t2: [f32; 4],
    /// Row 0 of `cam_to_rec2020_d65` (`xyz`).
    pub cam_to_rec2020_row0: [f32; 4],
    /// Row 1 of `cam_to_rec2020_d65` (`xyz`).
    pub cam_to_rec2020_row1: [f32; 4],
    /// Row 2 of `cam_to_rec2020_d65` (`xyz`).
    pub cam_to_rec2020_row2: [f32; 4],
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "DNG polynomial double coefficients are narrowed to IEEE-754 f32 for GPU uniforms"
)]
#[inline]
const fn f64_to_f32(v: f64) -> f32 {
    v as f32
}

fn center_and_max_radius((cx, cy): (f64, f64), width: u32, height: u32) -> (f64, f64, f64) {
    let wf = f64::from(width);
    let hf = f64::from(height);
    let (x0, y0) = (cx * wf, cy * hf);
    let m = x0
        .abs()
        .max((wf - x0).abs())
        .hypot(y0.abs().max((hf - y0).abs()))
        .max(1.0);
    (x0, y0, m)
}

fn eval_warp_scalar_f64(
    x: f64,
    y: f64,
    (xc, yc, m): (f64, f64, f64),
    scale: f64,
    coeffs: &[f64; 6],
) -> (f64, f64) {
    let dx = (x - xc) * (scale / m);
    let dy = (y - yc) * (scale / m);
    let dx2 = dx * dx;
    let dy2 = dy * dy;
    let r2 = dx2 + dy2;
    let [kr0, kr1, kr2, kr3, kt0, kt1] = *coeffs;
    let f_rad = kr0 + r2 * (kr1 + r2 * (kr2 + r2 * kr3));
    let two_xy = 2.0 * dx * dy;
    let hw = f_rad * dx + kt0 * two_xy + kt1 * (r2 + 2.0 * dx2);
    let vw = f_rad * dy + kt1 * two_xy + kt0 * (r2 + 2.0 * dy2);
    (xc + m * hw, yc + m * vw)
}

fn compute_inscribed_scale(op: &DngWarpRectilinearOpcode, width: u32, height: u32) -> f32 {
    if width < 4 || height < 4 || op.plane_coeffs.is_empty() {
        return 1.0;
    }
    let geom = center_and_max_radius(op.optical_center, width, height);
    let wf = f64::from(width);
    let hf = f64::from(height);
    let (lo_x, hi_x, lo_y, hi_y) = (0.5_f64, wf - 0.5, 0.5_f64, hf - 0.5);
    let denom = f64::from(u32::try_from(INSCRIBED_EDGE_SAMPLES).unwrap_or(1));
    let all_inside = |scale: f64| -> bool {
        for coeffs in &op.plane_coeffs {
            for i in 0..=INSCRIBED_EDGE_SAMPLES {
                let t = f64::from(u32::try_from(i).unwrap_or(0)) / denom;
                let tx = lo_x + t * (hi_x - lo_x);
                let ty = lo_y + t * (hi_y - lo_y);
                for (px, py) in [(tx, lo_y), (tx, hi_y), (lo_x, ty), (hi_x, ty)] {
                    let (sx, sy) = eval_warp_scalar_f64(px, py, geom, scale, coeffs);
                    if !sx.is_finite()
                        || !sy.is_finite()
                        || sx < lo_x
                        || sx > hi_x
                        || sy < lo_y
                        || sy > hi_y
                    {
                        return false;
                    }
                }
            }
        }
        true
    };
    if all_inside(1.0) {
        return 1.0;
    }
    let (mut lo, mut hi) = (INSCRIBED_SCALE_MIN, 1.0_f64);
    if !all_inside(lo) {
        return f64_to_f32(lo);
    }
    for _ in 0..INSCRIBED_BISECTION_STEPS {
        let mid = f64::midpoint(lo, hi);
        if all_inside(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    f64_to_f32((lo * INSCRIBED_SCALE_SAFETY).clamp(INSCRIBED_SCALE_MIN, 1.0))
}

#[inline]
const fn radial_vec4(coeffs: &[f64; 4]) -> [f32; 4] {
    [
        f64_to_f32(coeffs[0]),
        f64_to_f32(coeffs[1]),
        f64_to_f32(coeffs[2]),
        f64_to_f32(coeffs[3]),
    ]
}

#[inline]
const fn rect_radial_vec4(coeffs: &[f64; 6]) -> [f32; 4] {
    [
        f64_to_f32(coeffs[0]),
        f64_to_f32(coeffs[1]),
        f64_to_f32(coeffs[2]),
        f64_to_f32(coeffs[3]),
    ]
}

#[inline]
const fn rect_tangential_vec4(coeffs: &[f64; 6]) -> [f32; 4] {
    [f64_to_f32(coeffs[4]), f64_to_f32(coeffs[5]), 0.0, 0.0]
}

const _: () = assert!(
    size_of::<Stage3LensWarpUniforms>()
        == size_of::<
            crate::shaders::shader_bindings::embedded::stage3_lens_warp::Stage3LensWarpUniforms,
        >(),
    "Stage3LensWarpUniforms size must match WGSL reflection"
);

impl Stage3LensWarpUniforms {
    fn identity_base(src_size: PixelSize, crop: PixelRect, orientation: TiffOrientation) -> Self {
        let out_size = orientation.display_size(crop.size());
        Self {
            dims: [
                src_size.width,
                src_size.height,
                out_size.width,
                out_size.height,
            ],
            crop_rect: [crop.x, crop.y, crop.width, crop.height],
            flags: [
                u32::from(orientation.tag_value()),
                Stage3WarpMode::None as u32,
                0,
                0,
            ],
            warp_geom: [0.0, 0.0, 1.0, 1.0],
            vig_geom: [0.0, 0.0, 0.0, 0.0],
            vig_k0_k3: [0.0; 4],
            vig_k4_gain: [0.0, 1.0, 0.0, 0.0],
            warp_r0: [1.0, 0.0, 0.0, 0.0],
            warp_r1: [1.0, 0.0, 0.0, 0.0],
            warp_r2: [1.0, 0.0, 0.0, 0.0],
            warp_t0: [0.0; 4],
            warp_t1: [0.0; 4],
            warp_t2: [0.0; 4],
            cam_to_rec2020_row0: [1.0, 0.0, 0.0, 0.0],
            cam_to_rec2020_row1: [0.0, 1.0, 0.0, 0.0],
            cam_to_rec2020_row2: [0.0, 0.0, 1.0, 0.0],
        }
    }

    fn apply_vignette(&mut self, src_size: PixelSize, vig: &DngFixVignetteRadialOpcode) {
        let (vx, vy, vm) =
            center_and_max_radius(vig.optical_center, src_size.width, src_size.height);
        self.flags[2] = 1;
        self.vig_geom = [
            f64_to_f32(vx),
            f64_to_f32(vy),
            f64_to_f32(1.0 / (vm * vm)),
            0.0,
        ];
        self.vig_k0_k3 = [
            f64_to_f32(vig.coeffs[0]),
            f64_to_f32(vig.coeffs[1]),
            f64_to_f32(vig.coeffs[2]),
            f64_to_f32(vig.coeffs[3]),
        ];
        self.vig_k4_gain[0] = f64_to_f32(vig.coeffs[4]);
    }

    fn apply_rectilinear(
        &mut self,
        src_size: PixelSize,
        op: &DngWarpRectilinearOpcode,
    ) -> Option<()> {
        let (wx, wy, wm) =
            center_and_max_radius(op.optical_center, src_size.width, src_size.height);
        let scale = compute_inscribed_scale(op, src_size.width, src_size.height);
        self.warp_geom = [f64_to_f32(wx), f64_to_f32(wy), f64_to_f32(wm), scale];
        match op.plane_coeffs.as_slice() {
            [p0] => {
                self.flags[1] = Stage3WarpMode::Rectilinear1Plane as u32;
                self.warp_r0 = rect_radial_vec4(p0);
                self.warp_t0 = rect_tangential_vec4(p0);
            }
            [p0, p1, p2] => {
                self.flags[1] = Stage3WarpMode::Rectilinear3Plane as u32;
                self.warp_r0 = rect_radial_vec4(p0);
                self.warp_r1 = rect_radial_vec4(p1);
                self.warp_r2 = rect_radial_vec4(p2);
                self.warp_t0 = rect_tangential_vec4(p0);
                self.warp_t1 = rect_tangential_vec4(p1);
                self.warp_t2 = rect_tangential_vec4(p2);
            }
            _ => return None,
        }
        Some(())
    }

    fn apply_fisheye(&mut self, src_size: PixelSize, op: &DngWarpFisheyeOpcode) -> Option<()> {
        let (wx, wy, wm) =
            center_and_max_radius(op.optical_center, src_size.width, src_size.height);
        self.warp_geom = [f64_to_f32(wx), f64_to_f32(wy), f64_to_f32(wm), 1.0];
        match op.plane_coeffs.as_slice() {
            [p0] => {
                self.flags[1] = Stage3WarpMode::Fisheye1Plane as u32;
                self.warp_r0 = radial_vec4(p0);
            }
            [p0, p1, p2] => {
                self.flags[1] = Stage3WarpMode::Fisheye3Plane as u32;
                self.warp_r0 = radial_vec4(p0);
                self.warp_r1 = radial_vec4(p1);
                self.warp_r2 = radial_vec4(p2);
            }
            _ => return None,
        }
        Some(())
    }

    const fn apply_color_matrix(&mut self, cm: Stage3ColorMatrix) {
        self.flags[3] = 1;
        self.vig_k4_gain[1] = cm.baseline_exposure_gain;
        self.cam_to_rec2020_row0 = [
            cm.cam_to_rec2020_d65[0][0],
            cm.cam_to_rec2020_d65[0][1],
            cm.cam_to_rec2020_d65[0][2],
            0.0,
        ];
        self.cam_to_rec2020_row1 = [
            cm.cam_to_rec2020_d65[1][0],
            cm.cam_to_rec2020_d65[1][1],
            cm.cam_to_rec2020_d65[1][2],
            0.0,
        ];
        self.cam_to_rec2020_row2 = [
            cm.cam_to_rec2020_d65[2][0],
            cm.cam_to_rec2020_d65[2][1],
            cm.cam_to_rec2020_d65[2][2],
            0.0,
        ];
    }

    /// Builds GPU uniforms directly from optional single vignette, rectilinear/fisheye warp,
    /// camera-to-Rec.2020 matrix, crop rectangle, and TIFF orientation.
    #[must_use]
    pub fn build(
        src_size: PixelSize,
        crop: PixelRect,
        orientation: TiffOrientation,
        opcodes: Stage3LensOpcodes<'_>,
        color_matrix: Option<Stage3ColorMatrix>,
    ) -> Option<Self> {
        if !crop.fits_within(src_size) {
            return None;
        }
        let active_rect = opcodes.rectilinear.filter(|op| !op.is_identity());
        let active_fish = opcodes.fisheye.filter(|op| !op.plane_coeffs.is_empty());
        if active_rect.is_some() && active_fish.is_some() {
            return None;
        }
        let mut uniforms = Self::identity_base(src_size, crop, orientation);
        if let Some(vig) = opcodes.vignette.filter(|op| !op.is_identity()) {
            uniforms.apply_vignette(src_size, vig);
        }
        if let Some(op) = active_rect {
            uniforms.apply_rectilinear(src_size, op)?;
        } else if let Some(op) = active_fish {
            uniforms.apply_fisheye(src_size, op)?;
        }
        if let Some(cm) = color_matrix {
            uniforms.apply_color_matrix(cm);
        }
        Some(uniforms)
    }

    /// Converts a [`DngStage3LensSpec`] into single-pass GPU uniforms when it contains at most one
    /// radial vignette and at most one geometric warp (`WarpRectilinear` or `WarpFisheye`).
    #[must_use]
    pub fn try_from_stage3_lens(
        spec: &DngStage3LensSpec,
        apply_lens_warp: bool,
        src_size: PixelSize,
        crop: PixelRect,
        orientation: TiffOrientation,
        color_matrix: Option<Stage3ColorMatrix>,
    ) -> Option<Self> {
        if !apply_lens_warp || spec.is_empty() {
            return Self::build(
                src_size,
                crop,
                orientation,
                Stage3LensOpcodes::default(),
                color_matrix,
            );
        }
        let entries = spec.encode_opcode_entries(0);
        let blob = encode_dng_opcode_list_stream(&entries);
        let parsed = parse_dng_opcode_slice(&blob);
        if parsed.fix_vignette_radial.len() > 1
            || parsed.warp_rectilinear.len() > 1
            || parsed.warp_fisheye.len() > 1
            || (!parsed.warp_rectilinear.is_empty() && !parsed.warp_fisheye.is_empty())
        {
            return None;
        }
        Self::build(
            src_size,
            crop,
            orientation,
            Stage3LensOpcodes {
                vignette: parsed.fix_vignette_radial.first(),
                rectilinear: parsed.warp_rectilinear.first(),
                fisheye: parsed.warp_fisheye.first(),
            },
            color_matrix,
        )
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::sync::Arc;

    use dng_io::{
        DngFixVignetteRadialOpcode, DngStage3LensSpec, DngWarpFisheyeOpcode,
        DngWarpRectilinearOpcode,
    };
    use gpu_compute::{CommandStream, ComputeDevice, TypedBuffer};

    use super::*;
    use crate::{
        capture::transform::orient_region,
        gpu_compute_kernels::{FilmicKernels, RgbaPixel},
        pipeline::negative::transform_camera_rgb_to_linear_rec2020_in_place_simd,
    };

    fn make_synthetic_scene(w: u32, h: u32) -> Vec<[f32; 3]> {
        let mut out = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "small synthetic test dimensions fit exact f32 mantissa"
                )]
                let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
                out.push([
                    0.15 + 1.4 * u + 0.35 * (u * 13.0).sin() * (v * 9.0).cos(),
                    0.20 + 1.1 * v + 0.25 * (u * 7.0 + v * 11.0).cos(),
                    0.12 + 0.9 * (1.0 - u) + 0.30 * (v * 15.0).sin(),
                ]);
            }
        }
        out
    }

    fn dispatch_stage3_gpu(
        device: &Arc<dyn ComputeDevice>,
        kernels: &FilmicKernels,
        src: &[[f32; 3]],
        uniforms: &Stage3LensWarpUniforms,
    ) -> Vec<[f32; 3]> {
        let rgba_in: Vec<RgbaPixel> = src.iter().map(|&[r, g, b]| [r, g, b, 1.0]).collect();
        let out_w = uniforms.dims[2];
        let out_h = uniforms.dims[3];
        let out_px = (out_w * out_h) as usize;
        let in_buf =
            TypedBuffer::<RgbaPixel>::storage_from(device, &rgba_in).expect("upload stage3 input");
        let out_buf = TypedBuffer::<RgbaPixel>::storage(device, out_px).expect("alloc stage3 out");
        let u_buf = TypedBuffer::<Stage3LensWarpUniforms>::uniform_from(device, &[*uniforms])
            .expect("upload stage3 uniforms");
        let kernel = kernels
            .stage3_lens_warp
            .kernel()
            .expect("compile stage3_lens_warp");
        let mut stream = CommandStream::recording(Arc::clone(device)).expect("record stream");
        stream
            .dispatch(
                kernel.as_ref(),
                kernel.grid(uniforms.crop_rect[2], uniforms.crop_rect[3]),
                &[&in_buf, &out_buf, &u_buf],
            )
            .expect("dispatch stage3_lens_warp");
        stream.submit_and_wait().expect("submit_and_wait");
        drop(stream);
        out_buf
            .with_slice(|pixels| {
                pixels[..out_px]
                    .iter()
                    .map(|&[r, g, b, _]| [r, g, b])
                    .collect()
            })
            .expect("read stage3 output")
    }

    fn assert_close_rgb(label: &str, gpu: &[[f32; 3]], cpu: &[[f32; 3]], tol: f32) {
        assert_eq!(gpu.len(), cpu.len(), "{label}: output length mismatch");
        let max_err = gpu
            .iter()
            .zip(cpu.iter())
            .flat_map(|(a, b)| (0..3).map(move |c| (a[c] - b[c]).abs()))
            .fold(0.0_f32, f32::max);
        assert!(
            max_err <= tol,
            "{label}: GPU vs CPU Stage-3 max diff {max_err:.6} exceeds tolerance {tol}"
        );
    }

    fn verify_fisheye_stage3_parity(
        device: &Arc<dyn ComputeDevice>,
        kernels: &FilmicKernels,
        src_size: PixelSize,
        src: &[[f32; 3]],
        vig: &DngFixVignetteRadialOpcode,
    ) {
        let fish = DngWarpFisheyeOpcode {
            plane_coeffs: vec![[1.0, 0.08, -0.02, 0.005]],
            optical_center: (0.5, 0.5),
        };
        let fish_spec = DngStage3LensSpec::from_slices(&[*vig], &[], &[fish]);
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
            TiffOrientation::RightTop,
        )
        .expect("cpu fish orient");
        let fish_uniforms = Stage3LensWarpUniforms::try_from_stage3_lens(
            &fish_spec,
            true,
            src_size,
            PixelRect::full(src_size),
            TiffOrientation::RightTop,
            None,
        )
        .expect("fisheye uniforms");
        let gpu_fish = dispatch_stage3_gpu(device, kernels, src, &fish_uniforms);
        assert_close_rgb("fisheye1p+vig+RightTop", &gpu_fish, &cpu_fish_out, 5.0e-4);
    }

    #[test]
    fn gpu_stage3_lens_warp_matches_cpu_rectilinear_vignette_matrix_crop_and_all_orientations() {
        let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
            return;
        };
        let device = pipeline.device_arc();
        let kernels = pipeline.kernels();

        let src_size = PixelSize {
            width: 64,
            height: 48,
        };
        let src = make_synthetic_scene(src_size.width, src_size.height);
        let vig = DngFixVignetteRadialOpcode {
            coeffs: [0.35, -0.12, 0.08, 0.0, 0.0],
            optical_center: (0.48, 0.52),
        };
        let rect_3p = DngWarpRectilinearOpcode {
            plane_coeffs: vec![
                [1.0, -0.04, 0.015, 0.0, 0.002, -0.001],
                [1.0, -0.035, 0.012, 0.0, 0.001, -0.001],
                [1.0, -0.03, 0.010, 0.0, 0.000, -0.002],
            ],
            optical_center: (0.51, 0.49),
        };
        let spec = DngStage3LensSpec::from_slices(&[vig], &[rect_3p], &[]);
        let cm = Stage3ColorMatrix {
            cam_to_rec2020_d65: [
                [1.12, -0.08, -0.04],
                [-0.05, 1.09, -0.04],
                [0.01, -0.11, 1.10],
            ],
            baseline_exposure_gain: 1.35,
        };
        let crop = PixelRect {
            x: 6,
            y: 4,
            width: 52,
            height: 40,
        };

        let mut cpu_base = src.clone();
        spec.apply_to_rgb_f32(
            src_size.width as usize,
            src_size.height as usize,
            &mut cpu_base,
        );
        transform_camera_rgb_to_linear_rec2020_in_place_simd(
            &mut cpu_base,
            &cm.cam_to_rec2020_d65,
            cm.baseline_exposure_gain,
        );
        dng_io::guard_out_of_locus_rec2020_in_place_simd(&mut cpu_base);

        for orient in TiffOrientation::ALL {
            let (cpu_out, _) =
                orient_region(&cpu_base, 1, src_size, crop, orient).expect("cpu orient_region");
            let uniforms = Stage3LensWarpUniforms::try_from_stage3_lens(
                &spec,
                true,
                src_size,
                crop,
                orient,
                Some(cm),
            )
            .expect("stage3 uniforms");
            let gpu_out = dispatch_stage3_gpu(&device, kernels, &src, &uniforms);
            assert_close_rgb(
                &format!("rect3p+vig+{orient:?}"),
                &gpu_out,
                &cpu_out,
                5.0e-4,
            );
        }

        verify_fisheye_stage3_parity(&device, kernels, src_size, &src, &vig);
    }
}
