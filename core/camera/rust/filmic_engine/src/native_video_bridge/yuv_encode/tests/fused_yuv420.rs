//! Fused `YUV420 -> YUV420/P010` reference parity tests across orientations, mirroring, zoom crops,
//! planar/semi-planar layouts, and buffer bounds.

use yuv_log::{
    P010_BIT_SHIFT, U_LOG_WEIGHTS, U_SDR_WEIGHTS, V_LOG_WEIGHTS, V_SDR_WEIGHTS, Y_LOG_WEIGHTS,
    Y_SDR_WEIGHTS, YuvWeights,
};

use super::super::*;
use crate::{constants::RGB_CHANNELS, yuv_preview::cached_oriented_axis_luts};

const Y_OFFSET: i32 = 16;
const Y_MIN: i32 = 16;
const Y_MAX: i32 = 235;
const CHROMA_OFFSET: i32 = 128;
const UV_MIN: i32 = 16;
const UV_MAX: i32 = 240;
const LUMA_OFFSET_10BIT: i32 = 0;
const CHROMA_OFFSET_10BIT: i32 = 512;
const COLOR_COMPONENT_MAX_10BIT: i32 = 1023;

/// Deterministic pseudo-random camera planes (`NV21`-style interleaved chroma when
/// `chroma_pixel_stride == 2`, planar `I420` when `1`), with row padding. Luma samples lie in
/// `luma`, chroma samples in `chroma` (inclusive ranges).
fn synthetic_camera_planes(
    width: usize,
    height: usize,
    chroma_pixel_stride: usize,
    luma: (u8, u8),
    chroma: (u8, u8),
) -> (Vec<u8>, usize, Vec<u8>, usize) {
    const PAD: usize = 8;
    let y_stride = width + PAD;
    let c_stride = (width / 2) * chroma_pixel_stride + PAD;
    // Planar layouts need room for two full chroma planes.
    let chroma_planes = 3 - chroma_pixel_stride;
    let mut seed = 0x9E37_79B9_u32;
    let mut next = |(lo, hi): (u8, u8)| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let span = u32::from(hi - lo) + 1;
        lo + u8::try_from((seed >> 24) * span / 256).unwrap_or(0)
    };
    let y = (0..y_stride * height).map(|_| next(luma)).collect();
    let c = (0..c_stride * (height / 2) * chroma_planes + chroma_pixel_stride)
        .map(|_| next(chroma))
        .collect();
    (y, y_stride, c, c_stride)
}

/// Full-range camera samples (out-of-gamut combinations included).
const FULL_RANGE: (u8, u8) = (0, 255);
/// Camera samples that decode inside the RGB cube (`Y` 48..=207, `|Cb′|, |Cr′| ≤ 24`).
const IN_GAMUT_LUMA: (u8, u8) = (48, 207);
const IN_GAMUT_CHROMA: (u8, u8) = (104, 152);

/// Camera frame planes borrowed from [`synthetic_camera_planes`] buffers.
pub(super) struct CameraPlanes<'a> {
    pub(super) y: YuvPlane<'a>,
    pub(super) u: YuvPlane<'a>,
    pub(super) v: YuvPlane<'a>,
}

impl<'a> CameraPlanes<'a> {
    pub(super) fn new(
        src_h: usize,
        chroma_pixel_stride: usize,
        (y_src, y_stride, c_src, c_stride): &'a (Vec<u8>, usize, Vec<u8>, usize),
    ) -> Self {
        let y = YuvPlane {
            data: y_src,
            row_stride: *y_stride,
            pixel_stride: 1,
        };
        // `V` first then `U` one byte later (`NV21`), as Camera2 commonly reports.
        if chroma_pixel_stride == 2 {
            return Self {
                y,
                u: YuvPlane {
                    data: &c_src[1..],
                    row_stride: *c_stride,
                    pixel_stride: 2,
                },
                v: YuvPlane {
                    data: c_src,
                    row_stride: *c_stride,
                    pixel_stride: 2,
                },
            };
        }
        // Planar `I420`: two disjoint planes sharing `c_stride` (from the same random bytes).
        let plane_len = c_stride * (src_h / 2);
        Self {
            y,
            u: YuvPlane {
                data: &c_src[..plane_len],
                row_stride: *c_stride,
                pixel_stride: 1,
            },
            v: YuvPlane {
                data: &c_src[c_src.len() - plane_len..],
                row_stride: *c_stride,
                pixel_stride: 1,
            },
        }
    }
}

/// Destination layout of [`encode_into_layout`]: padded luma rows plus interleaved (`NV12` /
/// `P010`) or planar (`I420`) chroma. Planar rows use the encoder's effective chroma pixel
/// stride (`P010` always advances a whole `U`+`V` pair, see `chroma_pixel_stride`).
#[derive(Clone, Copy, Debug)]
pub(super) struct OutputLayout {
    pub(super) dst_w: usize,
    pub(super) dst_h: usize,
    pub(super) format: YuvSampleFormat,
    pub(super) interleaved: bool,
}

impl OutputLayout {
    fn bps(self) -> usize {
        self.format.bytes_per_sample()
    }

    fn y_row(self) -> usize {
        self.dst_w * self.bps() + 6
    }

    fn uv_row(self) -> usize {
        self.dst_w.div_ceil(2) * 2 * self.bps() + 6
    }

    fn planar_pixel_stride(self) -> usize {
        self.format.chroma_pixel_stride(self.bps())
    }

    fn planar_row(self) -> usize {
        self.dst_w.div_ceil(2) * self.planar_pixel_stride() + 3
    }

    fn chroma_bytes(self) -> usize {
        let rows = self.dst_h.div_ceil(2);
        if self.interleaved {
            self.uv_row() * rows
        } else {
            2 * self.planar_row() * rows
        }
    }

    fn sample(self, bytes: &[u8]) -> i32 {
        match self.format {
            YuvSampleFormat::Sdr8 => i32::from(bytes[0]),
            YuvSampleFormat::Log10 => {
                i32::from(u16::from_le_bytes([bytes[0], bytes[1]]) >> P010_BIT_SHIFT)
            }
        }
    }

    pub(super) fn luma(self, [y_out, _]: &[Vec<u8>; 2], dx: usize, dy: usize) -> i32 {
        self.sample(&y_out[dy * self.y_row() + dx * self.bps()..])
    }

    /// `(U, V)` code values of chroma sample `(cx, cy)`.
    fn chroma(self, [_, c_out]: &[Vec<u8>; 2], cx: usize, cy: usize) -> (i32, i32) {
        let bps = self.bps();
        if self.interleaved {
            let base = cy * self.uv_row() + cx * 2 * bps;
            (
                self.sample(&c_out[base..]),
                self.sample(&c_out[base + bps..]),
            )
        } else {
            let base = cy * self.planar_row() + cx * self.planar_pixel_stride();
            let half = c_out.len() / 2;
            (
                self.sample(&c_out[base..]),
                self.sample(&c_out[half + base..]),
            )
        }
    }
}

/// Runs `encode` into fresh zeroed buffers laid out as `layout`, returning `[luma, chroma]`.
fn encode_into_layout(layout: OutputLayout, encode: &dyn Fn(RawYuvPlanes) -> bool) -> [Vec<u8>; 2] {
    let (bps, y_row, uv_row) = (layout.bps(), layout.y_row(), layout.uv_row());
    let mut y_out = vec![0_u8; y_row * layout.dst_h];
    let mut c_out = vec![0_u8; layout.chroma_bytes()];
    let y = RawYuvPlane {
        ptr: y_out.as_mut_ptr(),
        len: y_out.len(),
        row_stride: y_row,
        pixel_stride: bps,
    };
    let planes = if layout.interleaved {
        RawYuvPlanes {
            y,
            u: RawYuvPlane {
                ptr: c_out.as_mut_ptr(),
                len: c_out.len(),
                row_stride: uv_row,
                pixel_stride: 2 * bps,
            },
            v: Some(RawYuvPlane {
                ptr: c_out.as_mut_ptr().wrapping_add(bps),
                len: c_out.len() - bps,
                row_stride: uv_row,
                pixel_stride: 2 * bps,
            }),
        }
    } else {
        let half = c_out.len() / 2;
        RawYuvPlanes {
            y,
            u: RawYuvPlane {
                ptr: c_out.as_mut_ptr(),
                len: half,
                row_stride: layout.planar_row(),
                pixel_stride: layout.planar_pixel_stride(),
            },
            v: Some(RawYuvPlane {
                ptr: c_out.as_mut_ptr().wrapping_add(half),
                len: half,
                row_stride: layout.planar_row(),
                pixel_stride: layout.planar_pixel_stride(),
            }),
        }
    };
    assert!(encode(planes));
    [y_out, c_out]
}

/// Fused [`encode_yuv420_to_yuv_planes_raw`] output of `camera` in `layout`.
pub(super) fn fused_output(
    camera: &CameraPlanes<'_>,
    params: &YuvToRgbParams,
    layout: OutputLayout,
) -> [Vec<u8>; 2] {
    encode_into_layout(layout, &|planes| {
        // SAFETY: `planes` points into the live, exclusively owned buffers of
        // `encode_into_layout`.
        unsafe {
            encode_yuv420_to_yuv_planes_raw(
                camera.y,
                camera.u,
                camera.v,
                params,
                layout.format,
                planes,
            )
        }
    })
}

/// Former two-pass output: `yuv420_to_rgb_cpu_into` + [`encode_rgb_to_yuv_planes_raw`].
fn two_pass_output(
    camera: &CameraPlanes<'_>,
    params: &YuvToRgbParams,
    layout: OutputLayout,
) -> [Vec<u8>; 2] {
    encode_into_layout(layout, &|planes| {
        let mut rgb = vec![0_u8; layout.dst_w * layout.dst_h * RGB_CHANNELS];
        assert!(crate::yuv_preview::yuv420_to_rgb_cpu_into(
            camera.y, camera.u, camera.v, params, &mut rgb
        ));
        let request = YuvEncodeRequest {
            rgb: &rgb,
            src_width: params.target_width,
            src_height: params.target_height,
            dst_width: params.target_width,
            dst_height: params.target_height,
            format: layout.format,
        };
        // SAFETY: as in `fused_output`.
        unsafe { encode_rgb_to_yuv_planes_raw(&request, planes) }
    })
}

/// Floating-point camera-`Y′CbCr` → encoder-`Y′CbCr` reference of one component: the exact
/// camera decode slopes, the encoder's RGB weights, rounded once and clamped to `range`.
fn reference_component_f64(
    weights: YuvWeights,
    widen: f64,
    offset: i32,
    range: (i32, i32),
    [y, u, v]: [f64; 3],
) -> i32 {
    let slope = |fp: i32| f64::from(fp) / 65_536.0;
    let (du, dv) = (u - 128.0, v - 128.0);
    let red = y + slope(crate::yuv_preview::V_TO_R_FP) * dv;
    let green =
        y - slope(crate::yuv_preview::U_TO_G_FP) * du - slope(crate::yuv_preview::V_TO_G_FP) * dv;
    let blue = y + slope(crate::yuv_preview::U_TO_B_FP) * du;
    let weighted =
        (f64::from(weights.r) * red + f64::from(weights.g) * green + f64::from(weights.b) * blue)
            / 256.0;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "rounded code values are small"
    )]
    let rounded = (widen * weighted).round() as i32;
    (rounded + offset).clamp(range.0, range.1)
}

/// Reference `[Y, U, V]` code values for a floating-point camera sample `yuv` in `format`.
fn reference_yuv_f64(format: YuvSampleFormat, yuv: [f64; 3]) -> [i32; 3] {
    match format {
        YuvSampleFormat::Sdr8 => [
            reference_component_f64(Y_SDR_WEIGHTS, 1.0, Y_OFFSET, (Y_MIN, Y_MAX), yuv),
            reference_component_f64(U_SDR_WEIGHTS, 1.0, CHROMA_OFFSET, (UV_MIN, UV_MAX), yuv),
            reference_component_f64(V_SDR_WEIGHTS, 1.0, CHROMA_OFFSET, (UV_MIN, UV_MAX), yuv),
        ],
        YuvSampleFormat::Log10 => {
            let widen = 1023.0 / 255.0;
            let range = (0, COLOR_COMPONENT_MAX_10BIT);
            [
                reference_component_f64(Y_LOG_WEIGHTS, widen, LUMA_OFFSET_10BIT, range, yuv),
                reference_component_f64(U_LOG_WEIGHTS, widen, CHROMA_OFFSET_10BIT, range, yuv),
                reference_component_f64(V_LOG_WEIGHTS, widen, CHROMA_OFFSET_10BIT, range, yuv),
            ]
        }
    }
}

/// Reference `[Y, U, V]` code values for camera sample `yuv` in `format`.
fn reference_yuv(format: YuvSampleFormat, yuv: [i32; 3]) -> [i32; 3] {
    reference_yuv_f64(format, yuv.map(f64::from))
}

/// Recording geometries: Android back camera 4:3 landscape sensor → 9:16 portrait (odd tails),
/// mirrored front camera, zoom crops (scaled, so chroma is sampled per pixel), and odd sizes.
const GEOMETRIES: [(u32, u32, u32, u32, i32, bool, f64); 7] = [
    (64, 48, 27, 48, 90, false, 1.0),
    (64, 48, 27, 48, 270, true, 1.0),
    (64, 48, 40, 30, 0, false, 1.0),
    (64, 48, 40, 30, 180, true, 2.0),
    (64, 48, 18, 34, 90, true, 1.7),
    (48, 64, 33, 17, 0, true, 1.0),
    (96, 72, 54, 96, 90, false, 1.0),
];

fn geometry_params(
    (sw, sh, tw, th, rot, mirror, crop): (u32, u32, u32, u32, i32, bool, f64),
) -> YuvToRgbParams {
    YuvToRgbParams {
        src_width: sw,
        src_height: sh,
        target_width: tw,
        target_height: th,
        sensor_orientation_degrees: rot,
        mirror_horizontal: mirror,
        crop_factor: crop,
    }
}

/// Every geometry, chroma layout, sample format, and destination layout of the fused camera
/// encode lands within one code value of the floating-point composition, sampled where the
/// preview conversion samples (luma per pixel, chroma at the top-left pixel of each 2×2 block).
#[test]
fn fused_yuv420_encode_matches_float_reference_for_every_geometry() {
    for geometry in GEOMETRIES {
        let params = geometry_params(geometry);
        let (src_w, src_h) = (params.src_width as usize, params.src_height as usize);
        let (dst_w, dst_h) = (params.target_width as usize, params.target_height as usize);
        let luts = cached_oriented_axis_luts(&params);
        for chroma_pixel_stride in [1, 2] {
            let buffers =
                synthetic_camera_planes(src_w, src_h, chroma_pixel_stride, FULL_RANGE, FULL_RANGE);
            let camera = CameraPlanes::new(src_h, chroma_pixel_stride, &buffers);
            let source = |dx: usize, dy: usize| {
                let (sx, sy) = crate::yuv_preview::oriented_source_xy(
                    luts.x_lut[dx],
                    luts.y_lut[dy],
                    luts.transposed,
                );
                crate::yuv_preview::sample_yuv420(&camera.y, &camera.u, &camera.v, sx, sy)
            };
            for format in [YuvSampleFormat::Sdr8, YuvSampleFormat::Log10] {
                for interleaved in [true, false] {
                    let layout = OutputLayout {
                        dst_w,
                        dst_h,
                        format,
                        interleaved,
                    };
                    let out = fused_output(&camera, &params, layout);
                    let context = format!("{params:?} stride={chroma_pixel_stride} {layout:?}");
                    for dy in 0..dst_h {
                        for dx in 0..dst_w {
                            let [expected, _, _] = reference_yuv(format, source(dx, dy));
                            let got = layout.luma(&out, dx, dy);
                            assert!(
                                (got - expected).abs() <= 1,
                                "luma ({dx},{dy}) {got} vs {expected}: {context}"
                            );
                        }
                    }
                    for cy in 0..dst_h.div_ceil(2) {
                        for cx in 0..dst_w.div_ceil(2) {
                            let [_, eu, ev] = reference_yuv(format, source(2 * cx, 2 * cy));
                            let (u, v) = layout.chroma(&out, cx, cy);
                            assert!(
                                (u - eu).abs() <= 1 && (v - ev).abs() <= 1,
                                "chroma ({cx},{cy}) ({u},{v}) vs ({eu},{ev}): {context}"
                            );
                        }
                    }
                }
            }
        }
    }
}

/// On frames whose colours decode inside the RGB cube, the fused encode stays within one 8-bit
/// (four 10-bit) code values of the two-pass `RGB8` round trip on every luma pixel and on every
/// 2×2 chroma block whose four destination pixels share one camera chroma sample; across all 2×2
/// chroma blocks (including scaled/shifted cells spanning distinct camera chroma samples), the
/// two-pass path matches the 2×2 box-averaged floating-point chroma reference.
#[test]
fn fused_yuv420_encode_tracks_rgb_two_pass_on_in_gamut_frames() {
    let mut uniform_chroma_cells = 0_usize;
    for geometry in GEOMETRIES {
        let params = geometry_params(geometry);
        let (src_w, src_h) = (params.src_width as usize, params.src_height as usize);
        let (dst_w, dst_h) = (params.target_width as usize, params.target_height as usize);
        let luts = cached_oriented_axis_luts(&params);
        for chroma_pixel_stride in [1, 2] {
            let buffers = synthetic_camera_planes(
                src_w,
                src_h,
                chroma_pixel_stride,
                IN_GAMUT_LUMA,
                IN_GAMUT_CHROMA,
            );
            let camera = CameraPlanes::new(src_h, chroma_pixel_stride, &buffers);
            let source = |dx: usize, dy: usize| {
                let (sx, sy) = crate::yuv_preview::oriented_source_xy(
                    luts.x_lut[dx],
                    luts.y_lut[dy],
                    luts.transposed,
                );
                crate::yuv_preview::sample_yuv420(&camera.y, &camera.u, &camera.v, sx, sy)
            };
            // Uniform-chroma fused vs two-pass keeps the original 1 (Sdr8) / 4 (Log10) bound;
            // 2×2 RGB box-averaging before 10-bit widening adds up to ±0.5 8-bit rounding (±2
            // 10-bit codes) on top of the 8-bit decode floor, so `Log10` vs float ref is ≤ 6.
            for (format, tolerance, avg_ref_tolerance) in [
                (YuvSampleFormat::Sdr8, 1, 1),
                (YuvSampleFormat::Log10, 4, 6),
            ] {
                for interleaved in [true, false] {
                    let layout = OutputLayout {
                        dst_w,
                        dst_h,
                        format,
                        interleaved,
                    };
                    let fused = fused_output(&camera, &params, layout);
                    let two_pass = two_pass_output(&camera, &params, layout);
                    let context = format!("{params:?} stride={chroma_pixel_stride} {layout:?}");
                    for dy in 0..dst_h {
                        for dx in 0..dst_w {
                            let (a, b) =
                                (layout.luma(&fused, dx, dy), layout.luma(&two_pass, dx, dy));
                            assert!(
                                (a - b).abs() <= tolerance,
                                "luma ({dx},{dy}) {a} vs {b}: {context}"
                            );
                        }
                    }
                    for cy in 0..dst_h.div_ceil(2) {
                        for cx in 0..dst_w.div_ceil(2) {
                            let x0 = 2 * cx;
                            let x1 = (x0 + 1).min(dst_w - 1);
                            let y0 = 2 * cy;
                            let y1 = (y0 + 1).min(dst_h - 1);
                            let (s00, s10, s01, s11) = (
                                source(x0, y0),
                                source(x1, y0),
                                source(x0, y1),
                                source(x1, y1),
                            );
                            let ((au, av), (bu, bv)) = (
                                layout.chroma(&fused, cx, cy),
                                layout.chroma(&two_pass, cx, cy),
                            );
                            if [s10, s01, s11]
                                .iter()
                                .all(|s| s[1] == s00[1] && s[2] == s00[2])
                            {
                                uniform_chroma_cells += 1;
                                assert!(
                                    (au - bu).abs() <= tolerance && (av - bv).abs() <= tolerance,
                                    "uniform chroma ({cx},{cy}) ({au},{av}) vs ({bu},{bv}): {context}"
                                );
                            }
                            let avg_src = std::array::from_fn(|ch| {
                                f64::from(s00[ch] + s10[ch] + s01[ch] + s11[ch]) / 4.0
                            });
                            let expected = reference_yuv_f64(format, avg_src);
                            assert!(
                                (bu - expected[1]).abs() <= avg_ref_tolerance
                                    && (bv - expected[2]).abs() <= avg_ref_tolerance,
                                "2x2 avg chroma ({cx},{cy}) two_pass=({bu},{bv}) vs ref=({},{}): {context}",
                                expected[1],
                                expected[2]
                            );
                        }
                    }
                }
            }
        }
    }
    assert!(
        uniform_chroma_cells > 0,
        "must verify uniform-chroma fused vs two-pass cells"
    );
}

#[test]
fn fused_yuv420_buffer_encode_matches_planes_and_rejects_empty_input() {
    let params = geometry_params((64, 48, 28, 48, 90, false, 1.0));
    let buffers = synthetic_camera_planes(64, 48, 2, FULL_RANGE, FULL_RANGE);
    let camera = CameraPlanes::new(48, 2, &buffers);
    for format in [YuvSampleFormat::Sdr8, YuvSampleFormat::Log10] {
        let frame_bytes = format.semi_planar_frame_bytes(28, 48);
        let mut buf = vec![0_u8; frame_bytes];
        assert_eq!(
            encode_yuv420_to_yuv_buffer(
                camera.y,
                camera.u,
                camera.v,
                &params,
                format,
                frame_bytes,
                &mut buf
            ),
            frame_bytes
        );
        let mut expected = vec![0_u8; frame_bytes];
        let bps = format.bytes_per_sample();
        let (row_bytes, luma_bytes) = (28 * bps, 28 * 48 * bps);
        let base = expected.as_mut_ptr();
        let planes = RawYuvPlanes {
            y: RawYuvPlane {
                ptr: base,
                len: luma_bytes,
                row_stride: row_bytes,
                pixel_stride: bps,
            },
            u: RawYuvPlane {
                ptr: base.wrapping_add(luma_bytes),
                len: frame_bytes - luma_bytes,
                row_stride: row_bytes,
                pixel_stride: 2 * bps,
            },
            v: None,
        };
        // SAFETY: Both planes point into the live, exclusively owned `expected` buffer.
        assert!(unsafe {
            encode_yuv420_to_yuv_planes_raw(camera.y, camera.u, camera.v, &params, format, planes)
        });
        assert_eq!(buf, expected, "{format:?} buffer == semi-planar planes");
    }

    let format = YuvSampleFormat::Log10;
    let frame_bytes = format.semi_planar_frame_bytes(28, 48);
    let mut buf = vec![0_u8; frame_bytes];
    let empty = YuvPlane {
        data: &[],
        row_stride: 64,
        pixel_stride: 1,
    };
    assert_eq!(
        encode_yuv420_to_yuv_buffer(
            empty,
            camera.u,
            camera.v,
            &params,
            format,
            frame_bytes,
            &mut buf
        ),
        0,
        "empty planes must be rejected instead of panicking"
    );
}
