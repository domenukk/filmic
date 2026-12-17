//! Unit tests for `upright_encode`: all 4 rotations (`0°`/`90°`/`180°`/`270°`), `NV12`/`NV21`/`I420`/
//! `P010` layouts, odd & non-multiple-of-8 widths, bit-exact SIMD vs scalar parity, and typed
//! `YuvLogError` validation.

use super::{
    composed::{
        ChromaSource, ComposedMatrix, DECODE_ONE, LumaSource, PackedChroma, SEGMENT_SAMPLES,
        WEIGHT_ONE, WIDEN_10BIT, encode_chroma_packed, encode_luma_packed,
    },
    weights::{
        CHROMA_OFFSET, CHROMA_OFFSET_10BIT, COLOR_COMPONENT_MAX_10BIT, LUMA_OFFSET_10BIT, UV_MAX,
        UV_MIN, Y_MAX, Y_MIN, Y_OFFSET,
    },
    *,
};
use crate::yuv420_decode::{
    U_TO_B_FP, U_TO_G_FP, V_TO_G_FP, V_TO_R_FP, oriented_source_xy, sample_yuv420,
};

const FORMATS: [YuvSampleFormat; 2] = [YuvSampleFormat::Sdr8, YuvSampleFormat::Log10];

fn prng_bytes(len: usize, seed: u32) -> Vec<u8> {
    let mut state = seed | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state.to_le_bytes()[3]
        })
        .collect()
}

fn decode_sample(format: YuvSampleFormat, bytes: &[u8]) -> i32 {
    match format {
        YuvSampleFormat::Sdr8 => i32::from(bytes[0]),
        YuvSampleFormat::Log10 => {
            i32::from(u16::from_le_bytes([bytes[0], bytes[1]]) >> P010_BIT_SHIFT)
        }
    }
}

fn float_composed_ref(
    weights: YuvWeights,
    widen: f64,
    offset: i32,
    range: (i32, i32),
    yuv: [i32; 3],
) -> i32 {
    let [y, cb, cr] = yuv.map(f64::from);
    let (du, dv) = (cb - 128.0, cr - 128.0);
    let slope = |fp: i32| f64::from(fp) / DECODE_ONE;
    let red = y + slope(V_TO_R_FP) * dv;
    let green = y - slope(U_TO_G_FP) * du - slope(V_TO_G_FP) * dv;
    let blue = y + slope(U_TO_B_FP) * du;
    let weighted =
        (f64::from(weights.r) * red + f64::from(weights.g) * green + f64::from(weights.b) * blue)
            / WEIGHT_ONE;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped YUV code values fit comfortably in i32"
    )]
    let rounded = (widen * weighted).round() as i32 + offset;
    rounded.clamp(range.0, range.1)
}

fn ref_camera_yuv(format: YuvSampleFormat, yuv: [i32; 3]) -> [i32; 3] {
    match format {
        YuvSampleFormat::Sdr8 => [
            float_composed_ref(Y_SDR_WEIGHTS, 1.0, Y_OFFSET, (Y_MIN, Y_MAX), yuv),
            float_composed_ref(U_SDR_WEIGHTS, 1.0, CHROMA_OFFSET, (UV_MIN, UV_MAX), yuv),
            float_composed_ref(V_SDR_WEIGHTS, 1.0, CHROMA_OFFSET, (UV_MIN, UV_MAX), yuv),
        ],
        YuvSampleFormat::Log10 => {
            let r10 = (0, COLOR_COMPONENT_MAX_10BIT);
            [
                float_composed_ref(Y_LOG_WEIGHTS, WIDEN_10BIT, LUMA_OFFSET_10BIT, r10, yuv),
                float_composed_ref(U_LOG_WEIGHTS, WIDEN_10BIT, CHROMA_OFFSET_10BIT, r10, yuv),
                float_composed_ref(V_LOG_WEIGHTS, WIDEN_10BIT, CHROMA_OFFSET_10BIT, r10, yuv),
            ]
        }
    }
}

#[test]
fn composed_matrices_preserve_anchors_and_match_scalar_simd_bit_exactly() {
    for (format, black, grey, white, neutral) in [
        (YuvSampleFormat::Sdr8, 16, 126, 235, 128),
        (YuvSampleFormat::Log10, 0, 514, 1023, 512),
    ] {
        let m = ComposedMatrix::of(format);
        assert_eq!(m.y.apply(0, 128, 128), black);
        assert_eq!(m.y.apply(128, 128, 128), grey);
        assert_eq!(m.y.apply(255, 128, 128), white);
        assert_eq!((m.u.cy, m.v.cy), (0, 0));
        for y in [0, 77, 128, 255] {
            assert_eq!(m.u.apply(y, 128, 128), neutral);
            assert_eq!(m.v.apply(y, 128, 128), neutral);
        }
    }

    for format in FORMATS {
        let bps = format.bytes_per_sample();
        let m = ComposedMatrix::of(format);
        for width in [1_usize, 2, 7, 8, 9, 15, 16, 17, 31, 33, 53] {
            let seed = u32::try_from(width).unwrap_or(0) + 19;
            let y = prng_bytes(width, seed);
            for subsampled in [true, false] {
                let c_len = if subsampled { width.div_ceil(2) } else { width };
                let (cb, cr) = (prng_bytes(c_len, seed * 3), prng_bytes(c_len, seed * 5));
                let luma_src = LumaSource {
                    y: &y,
                    cb: &cb,
                    cr: &cr,
                    subsampled,
                };
                let mut luma_out = vec![0_u8; width * bps];
                encode_luma_packed(m.y, format, luma_src, &mut luma_out);
                let expected_y: Vec<i32> = (0..width)
                    .map(|x| {
                        let c = if subsampled { x / 2 } else { x };
                        m.y.apply(y[x], cb[c], cr[c])
                    })
                    .collect();
                let got_y: Vec<i32> = luma_out
                    .chunks_exact(bps)
                    .map(|s| decode_sample(format, s))
                    .collect();
                assert_eq!(got_y, expected_y, "{format:?} w={width} sub={subsampled}");

                let step = if subsampled { 1 } else { 2 };
                let cols = width.div_ceil(2);
                let chroma_src = ChromaSource {
                    cb: &cb,
                    cr: &cr,
                    step,
                    cols,
                };
                let expected_uv: Vec<(i32, i32)> = (0..cols)
                    .map(|i| {
                        let (b, r) = (cb[i * step], cr[i * step]);
                        (m.u.apply(0, b, r), m.v.apply(0, b, r))
                    })
                    .collect();
                for cr_first in [false, true] {
                    let mut pairs = vec![0_u8; cols * 2 * bps];
                    encode_chroma_packed(
                        &m,
                        format,
                        chroma_src,
                        PackedChroma::Pairs {
                            out: &mut pairs,
                            cr_first,
                        },
                    );
                    let got: Vec<(i32, i32)> = pairs
                        .chunks_exact(2 * bps)
                        .map(|p| {
                            let (a, b) =
                                (decode_sample(format, p), decode_sample(format, &p[bps..]));
                            if cr_first { (b, a) } else { (a, b) }
                        })
                        .collect();
                    assert_eq!(
                        got, expected_uv,
                        "pairs {format:?} w={width} cr_first={cr_first}"
                    );
                }
                let (mut u_p, mut v_p) = (vec![0_u8; cols * bps], vec![0_u8; cols * bps]);
                encode_chroma_packed(
                    &m,
                    format,
                    chroma_src,
                    PackedChroma::Planar {
                        cb: &mut u_p,
                        cr: &mut v_p,
                    },
                );
                let got_planar: Vec<(i32, i32)> = u_p
                    .chunks_exact(bps)
                    .zip(v_p.chunks_exact(bps))
                    .map(|(u, v)| (decode_sample(format, u), decode_sample(format, v)))
                    .collect();
                assert_eq!(got_planar, expected_uv, "planar {format:?} w={width}");
            }
        }
    }
}

fn assert_semi_planar_tracks_float_ref(
    planes: [YuvPlane<'_>; 3],
    params: &YuvToRgbParams,
    format: YuvSampleFormat,
    sample_src: &dyn Fn(usize, usize) -> [i32; 3],
) {
    let (dst_w, dst_h) = (params.target_width as usize, params.target_height as usize);
    let (cw, ch, bps) = (
        dst_w.div_ceil(2),
        dst_h.div_ceil(2),
        format.bytes_per_sample(),
    );
    for order in [SemiPlanarChromaOrder::Uv, SemiPlanarChromaOrder::Vu] {
        let req_bytes = format.semi_planar_frame_bytes(dst_w, dst_h);
        let mut buf = vec![0_u8; req_bytes];
        let written = encode_yuv420_to_semi_planar_buffer(planes, params, format, order, &mut buf)
            .expect("valid YUV420 encode");
        assert_eq!(written, req_bytes);
        let (y_out, uv_out) = buf.split_at(dst_w * dst_h * bps);
        let uv_row_stride = cw * 2 * bps;
        for dy in 0..dst_h {
            for dx in 0..dst_w {
                let [ey, _, _] = ref_camera_yuv(format, sample_src(dx, dy));
                let got = decode_sample(format, &y_out[(dy * dst_w + dx) * bps..]);
                assert!(
                    (got - ey).abs() <= 1,
                    "{format:?} {order:?} Y ({dx},{dy}): {got} vs {ey}"
                );
            }
        }
        for cy in 0..ch {
            for cx in 0..cw {
                let [_, eu, ev] = ref_camera_yuv(format, sample_src(cx * 2, cy * 2));
                let base = cy * uv_row_stride + cx * 2 * bps;
                let a = decode_sample(format, &uv_out[base..]);
                let b = decode_sample(format, &uv_out[base + bps..]);
                let (gu, gv) = match order {
                    SemiPlanarChromaOrder::Uv => (a, b),
                    SemiPlanarChromaOrder::Vu => (b, a),
                };
                assert!(
                    (gu - eu).abs() <= 1 && (gv - ev).abs() <= 1,
                    "{format:?} {order:?} UV ({cx},{cy}): ({gu},{gv}) vs ({eu},{ev})"
                );
            }
        }
    }
}

fn assert_planar_matches_nv12(
    planes: [YuvPlane<'_>; 3],
    params: &YuvToRgbParams,
    format: YuvSampleFormat,
) {
    let (dst_w, dst_h) = (params.target_width as usize, params.target_height as usize);
    let (cw, ch, bps) = (
        dst_w.div_ceil(2),
        dst_h.div_ceil(2),
        format.bytes_per_sample(),
    );
    let luma_row_stride = dst_w * bps + 5;
    let chroma_px_stride = format.chroma_pixel_stride(bps);
    let chroma_row_stride = cw * chroma_px_stride + 3;
    let mut y_p = vec![0_u8; luma_row_stride * dst_h];
    let mut u_p = vec![0_u8; chroma_row_stride * ch];
    let mut v_p = vec![0_u8; chroma_row_stride * ch];
    encode_yuv420_to_yuv_planes(
        planes,
        params,
        format,
        &mut make_yuv_plane(&mut y_p, luma_row_stride, bps),
        &mut ChromaTargetMut::Planar {
            u: make_yuv_plane(&mut u_p, chroma_row_stride, bps),
            v: make_yuv_plane(&mut v_p, chroma_row_stride, bps),
        },
    )
    .expect("planar encode");

    let mut nv12 = vec![0_u8; format.semi_planar_frame_bytes(dst_w, dst_h)];
    encode_yuv420_to_semi_planar_buffer(
        planes,
        params,
        format,
        SemiPlanarChromaOrder::Uv,
        &mut nv12,
    )
    .expect("nv12 encode");
    let (nv12_y, nv12_uv) = nv12.split_at(dst_w * dst_h * bps);
    for dy in 0..dst_h {
        assert_eq!(
            &y_p[dy * luma_row_stride..dy * luma_row_stride + dst_w * bps],
            &nv12_y[dy * dst_w * bps..(dy + 1) * dst_w * bps],
        );
    }
    let uv_rs = cw * 2 * bps;
    for cy in 0..ch {
        for cx in 0..cw {
            let nv_off = cy * uv_rs + cx * 2 * bps;
            let p_off = cy * chroma_row_stride + cx * chroma_px_stride;
            assert_eq!(&u_p[p_off..p_off + bps], &nv12_uv[nv_off..nv_off + bps]);
            assert_eq!(
                &v_p[p_off..p_off + bps],
                &nv12_uv[nv_off + bps..nv_off + 2 * bps]
            );
        }
    }
}

#[test]
fn upright_yuv420_encodes_all_four_rotations_and_nv12_nv21_i420_p010() {
    let geometries: [(u32, u32, u32, u32, i32, bool, f64); 6] = [
        (48, 36, 33, 25, 0, false, 1.0),
        (48, 36, 27, 37, 90, false, 1.0),
        (48, 36, 31, 23, 180, true, 1.5),
        (48, 36, 25, 33, 270, true, 1.0),
        (64, 48, 28, 48, 90, false, 1.0),
        (32, 24, 17, 13, 270, false, 1.25),
    ];

    for (sw, sh, tw, th, rot, mirror, crop) in geometries {
        let (src_w, src_h) = (sw as usize, sh as usize);
        let y_stride = src_w + 6;
        let c_stride = (src_w / 2) * 2 + 4;
        let y_src = prng_bytes(y_stride * src_h, 101 + sw);
        let c_src = prng_bytes(c_stride * (src_h / 2) + 2, 203 + sh);
        let planes = [
            YuvPlane {
                data: &y_src,
                row_stride: y_stride,
                pixel_stride: 1,
            },
            YuvPlane {
                data: &c_src[1..],
                row_stride: c_stride,
                pixel_stride: 2,
            },
            YuvPlane {
                data: &c_src,
                row_stride: c_stride,
                pixel_stride: 2,
            },
        ];
        let params = YuvToRgbParams {
            src_width: sw,
            src_height: sh,
            target_width: tw,
            target_height: th,
            sensor_orientation_degrees: rot,
            mirror_horizontal: mirror,
            crop_factor: crop,
        };
        let luts = cached_oriented_axis_luts(&params);
        let sample_src = |dx: usize, dy: usize| {
            let (sx, sy) = oriented_source_xy(luts.x_lut[dx], luts.y_lut[dy], luts.transposed);
            sample_yuv420(&planes[0], &planes[1], &planes[2], sx, sy)
        };
        for format in FORMATS {
            assert_semi_planar_tracks_float_ref(planes, &params, format, &sample_src);
            assert_planar_matches_nv12(planes, &params, format);
        }
    }
}

fn box_avg_2x2_ref(
    sample: &dyn Fn(usize, usize) -> [i32; 3],
    w: usize,
    h: usize,
    cx: usize,
    cy: usize,
) -> [i32; 3] {
    let x0 = cx * 2;
    let x1 = (x0 + 1).min(w - 1);
    let y0 = cy * 2;
    let y1 = (y0 + 1).min(h - 1);
    let (p00, p10, p01, p11) = (
        sample(y0, x0),
        sample(y0, x1),
        sample(y1, x0),
        sample(y1, x1),
    );
    std::array::from_fn(|channel| {
        (p00[channel] + p10[channel] + p01[channel] + p11[channel] + 2) >> 2
    })
}

#[test]
fn rgb8_encoder_is_bit_exact_with_scalar_across_rotations_resample_modes_and_layouts() {
    const SW: u32 = 35;
    const SH: u32 = 21;
    let rgb = prng_bytes(SW as usize * SH as usize * 3, 777);

    // 1. All 4 rotations x {Nearest, Bilinear} x {Sdr8, Log10} x {NV12, NV21, I420} on odd dims.
    for rot in [0, 90, 180, 270] {
        let (dw, dh) = if rot == 90 || rot == 270 {
            (19_u32, 29_u32)
        } else {
            (29_u32, 19_u32)
        };
        for resample in [YuvResampleMode::Nearest, YuvResampleMode::Bilinear] {
            for format in FORMATS {
                let req = RgbYuvEncodeRequest {
                    rgb: &rgb,
                    src_width: SW,
                    src_height: SH,
                    dst_width: dw,
                    dst_height: dh,
                    format,
                };
                let enc =
                    RgbYuvRowEncoder::new_with_options(&req, rot, resample).expect("valid encoder");
                let (w, h, bps) = (dw as usize, dh as usize, format.bytes_per_sample());
                let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));

                let mut nv12 = vec![0_u8; format.semi_planar_frame_bytes(w, h)];
                let mut nv21 = vec![0_u8; format.semi_planar_frame_bytes(w, h)];
                encode_rgb8_oriented_to_semi_planar_buffer(
                    &req,
                    rot,
                    resample,
                    SemiPlanarChromaOrder::Uv,
                    &mut nv12,
                )
                .expect("nv12");
                encode_rgb8_oriented_to_semi_planar_buffer(
                    &req,
                    rot,
                    resample,
                    SemiPlanarChromaOrder::Vu,
                    &mut nv21,
                )
                .expect("nv21");

                let y_bytes = w * h * bps;
                assert_eq!(&nv12[..y_bytes], &nv21[..y_bytes], "NV12/NV21 luma match");

                // Verify bit-exact parity with scalar `sample_pixel` + `encode_*_sample`.
                for dy in 0..h {
                    for dx in 0..w {
                        let expected = format.encode_luma_sample(enc.sample_pixel(dy, dx));
                        assert_eq!(
                            &nv12[(dy * w + dx) * bps..][..bps],
                            expected.bytes(),
                            "RGB luma rot={rot} {resample:?} {format:?} ({dx},{dy})"
                        );
                    }
                }
                let uv_rs = cw * 2 * bps;
                let sample = |dy: usize, dx: usize| enc.sample_pixel(dy, dx);
                for cy in 0..ch {
                    for cx in 0..cw {
                        let avg_rgb = box_avg_2x2_ref(&sample, w, h, cx, cy);
                        assert_eq!(
                            enc.sample_rgb_2x2_avg(cy, cx),
                            avg_rgb,
                            "2x2 box avg rot={rot} {resample:?} ({cx},{cy})"
                        );
                        let [eu, ev] = format.encode_chroma_sample(avg_rgb);
                        let off = y_bytes + cy * uv_rs + cx * 2 * bps;
                        assert_eq!(&nv12[off..off + bps], eu.bytes());
                        assert_eq!(&nv12[off + bps..off + 2 * bps], ev.bytes());
                        assert_eq!(&nv21[off..off + bps], ev.bytes());
                        assert_eq!(&nv21[off + bps..off + 2 * bps], eu.bytes());
                    }
                }

                // Planar I420 output matches NV12 bit-for-bit.
                let mut y_i420 = vec![0_u8; y_bytes];
                let c_ps = format.chroma_pixel_stride(bps);
                let mut u_i420 = vec![0_u8; cw * c_ps * ch];
                let mut v_i420 = vec![0_u8; cw * c_ps * ch];
                encode_rgb8_oriented_to_yuv_planes(
                    &req,
                    rot,
                    resample,
                    &mut make_yuv_plane(&mut y_i420, w * bps, bps),
                    &mut ChromaTargetMut::Planar {
                        u: make_yuv_plane(&mut u_i420, cw * c_ps, bps),
                        v: make_yuv_plane(&mut v_i420, cw * c_ps, bps),
                    },
                )
                .expect("i420");
                assert_eq!(&y_i420, &nv12[..y_bytes]);
                for cy in 0..ch {
                    for cx in 0..cw {
                        let off = y_bytes + cy * uv_rs + cx * 2 * bps;
                        let po = (cy * cw + cx) * c_ps;
                        assert_eq!(&u_i420[po..po + bps], &nv12[off..off + bps]);
                        assert_eq!(&v_i420[po..po + bps], &nv12[off + bps..off + 2 * bps]);
                    }
                }
            }
        }
    }
}

#[test]
fn rgb8_2x2_box_averaged_chroma_handles_odd_simd_boundaries_and_red_cyan_quad() {
    // Alternating red/cyan 2x2 quad averages to [128, 128, 128] -> exact neutral chroma.
    let red_cyan_2x2 = [
        255_u8, 0, 0, 0, 255, 255, // row 0: red, cyan
        0, 255, 255, 255, 0, 0, // row 1: cyan, red
    ];
    for (format, neutral) in [
        (YuvSampleFormat::Sdr8, CHROMA_OFFSET),
        (YuvSampleFormat::Log10, CHROMA_OFFSET_10BIT),
    ] {
        let req = RgbYuvEncodeRequest {
            rgb: &red_cyan_2x2,
            src_width: 2,
            src_height: 2,
            dst_width: 2,
            dst_height: 2,
            format,
        };
        let bps = format.bytes_per_sample();
        let mut out = vec![0_u8; format.semi_planar_frame_bytes(2, 2)];
        let written = encode_rgb8_to_semi_planar_buffer(&req, SemiPlanarChromaOrder::Uv, &mut out)
            .expect("2x2 red/cyan encode");
        assert_eq!(written, out.len());
        let uv = &out[4 * bps..];
        assert_eq!(decode_sample(format, &uv[..bps]), neutral);
        assert_eq!(decode_sample(format, &uv[bps..]), neutral);
    }

    // Odd/even widths spanning SIMD boundary transitions (15->16->17, 31->32->33) and 1x1 edge.
    for (w, h) in [
        (1_u32, 1_u32),
        (3, 2),
        (2, 3),
        (15, 7),
        (16, 8),
        (17, 9),
        (31, 15),
        (32, 16),
        (33, 17),
    ] {
        let (wu, hu) = (w as usize, h as usize);
        let rgb = prng_bytes(wu * hu * 3, w * 31 + h * 17);
        let px = |y: usize, x: usize| -> [i32; 3] {
            let idx = (y * wu + x) * 3;
            [
                i32::from(rgb[idx]),
                i32::from(rgb[idx + 1]),
                i32::from(rgb[idx + 2]),
            ]
        };
        for format in FORMATS {
            let bps = format.bytes_per_sample();
            let req = RgbYuvEncodeRequest {
                rgb: &rgb,
                src_width: w,
                src_height: h,
                dst_width: w,
                dst_height: h,
                format,
            };
            let mut out = vec![0_u8; format.semi_planar_frame_bytes(wu, hu)];
            assert_eq!(
                encode_rgb8_to_semi_planar_buffer(&req, SemiPlanarChromaOrder::Uv, &mut out)
                    .expect("odd/boundary encode"),
                out.len()
            );
            let (cw, ch) = (wu.div_ceil(2), hu.div_ceil(2));
            let y_bytes = wu * hu * bps;
            let uv_rs = cw * 2 * bps;
            for cy in 0..ch {
                for cx in 0..cw {
                    let avg = box_avg_2x2_ref(&px, wu, hu, cx, cy);
                    let [eu, ev] = format.encode_chroma_sample(avg);
                    let off = y_bytes + cy * uv_rs + cx * 2 * bps;
                    assert_eq!(
                        &out[off..off + bps],
                        eu.bytes(),
                        "{format:?} {w}x{h} U ({cx},{cy})"
                    );
                    assert_eq!(
                        &out[off + bps..off + 2 * bps],
                        ev.bytes(),
                        "{format:?} {w}x{h} V ({cx},{cy})"
                    );
                }
            }
        }
    }
}

#[test]
fn scattered_strided_rows_match_packed_rows_and_never_overrun() {
    const W: usize = SEGMENT_SAMPLES + 37;
    const H: usize = 4;
    for format in FORMATS {
        let bps = format.bytes_per_sample();
        for chroma_subsampled in [true, false] {
            let frame = UprightYuv420 {
                width: W,
                height: H,
                chroma_subsampled,
                y: prng_bytes(W * H, 11),
                u: prng_bytes(W * H, 13),
                v: prng_bytes(W * H, 17),
            };
            let encoder = UprightYuvEncoder::new(&frame, format).expect("valid upright");
            let mut packed = vec![0_u8; W * bps];
            encoder.luma_row(1, &mut packed, bps);
            let stride = 3 * bps;
            let mut strided = vec![0xCC_u8; W * stride];
            encoder.luma_row(1, &mut strided, stride);
            for x in 0..W {
                assert_eq!(
                    &strided[x * stride..x * stride + bps],
                    &packed[x * bps..(x + 1) * bps]
                );
            }
            let mut short = vec![0xAA_u8; (W - 5) * bps];
            encoder.luma_row(1, &mut short, bps);
            assert_eq!(short[..], packed[..short.len()]);
        }
    }
}

fn make_yuv_plane(data: &mut [u8], row_stride: usize, pixel_stride: usize) -> YuvPlaneMut<'_> {
    YuvPlaneMut {
        data,
        row_stride,
        pixel_stride,
    }
}

#[test]
fn rejects_invalid_dimensions_rotations_and_undersized_buffers_with_typed_errors() {
    let rgb = prng_bytes(16 * 8 * 3, 42);
    let mut out = vec![0_u8; YuvSampleFormat::Sdr8.semi_planar_frame_bytes(16, 8)];
    let valid_req = RgbYuvEncodeRequest {
        rgb: &rgb,
        src_width: 16,
        src_height: 8,
        dst_width: 16,
        dst_height: 8,
        format: YuvSampleFormat::Sdr8,
    };
    let zero_dst = RgbYuvEncodeRequest {
        dst_width: 0,
        ..valid_req
    };
    assert!(matches!(
        encode_rgb8_to_semi_planar_buffer(&zero_dst, SemiPlanarChromaOrder::Uv, &mut out),
        Err(YuvLogError::InvalidDimensions(_))
    ));
    assert!(matches!(
        encode_rgb8_oriented_to_semi_planar_buffer(
            &valid_req,
            45,
            YuvResampleMode::Nearest,
            SemiPlanarChromaOrder::Uv,
            &mut out,
        ),
        Err(YuvLogError::InvalidDimensions(_))
    ));
    let short_rgb = RgbYuvEncodeRequest {
        rgb: &rgb[..rgb.len() - 1],
        ..valid_req
    };
    assert!(matches!(
        encode_rgb8_to_semi_planar_buffer(&short_rgb, SemiPlanarChromaOrder::Uv, &mut out),
        Err(YuvLogError::BufferMismatch(_))
    ));
    assert!(matches!(
        encode_rgb8_to_semi_planar_buffer(&valid_req, SemiPlanarChromaOrder::Uv, &mut out[..10]),
        Err(YuvLogError::BufferMismatch(_))
    ));

    let (mut short_y, mut uv) = (vec![0_u8; 8], vec![0_u8; 64]);
    let mut dst_y = make_yuv_plane(&mut short_y, 16, 1);
    let mut dst_uv = ChromaTargetMut::Interleaved {
        data: &mut uv,
        row_stride: 16,
        placement: ChromaPlacement::semi_planar_uv(YuvSampleFormat::Sdr8, 2),
    };
    assert!(matches!(
        encode_rgb8_to_yuv_planes(&valid_req, &mut dst_y, &mut dst_uv),
        Err(YuvLogError::BufferMismatch(_))
    ));

    let empty = YuvPlane {
        data: &[],
        row_stride: 16,
        pixel_stride: 1,
    };
    let params = YuvToRgbParams::identity(16, 8);
    assert!(matches!(
        encode_yuv420_to_semi_planar_buffer(
            [empty, empty, empty],
            &params,
            YuvSampleFormat::Sdr8,
            SemiPlanarChromaOrder::Uv,
            &mut out,
        ),
        Err(YuvLogError::BufferMismatch(_))
    ));
    let bad_upright = UprightYuv420 {
        width: 16,
        height: 8,
        chroma_subsampled: true,
        y: vec![0; 10],
        u: vec![0; 32],
        v: vec![0; 32],
    };
    assert!(matches!(
        encode_upright_yuv_to_semi_planar_buffer(
            &bad_upright,
            YuvSampleFormat::Sdr8,
            SemiPlanarChromaOrder::Uv,
            &mut out,
        ),
        Err(YuvLogError::BufferMismatch(_))
    ));
}
