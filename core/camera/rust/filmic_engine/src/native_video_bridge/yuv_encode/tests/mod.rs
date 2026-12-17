use yuv_log::{P010_BYTES_PER_SAMPLE, saturate_u8, saturate_u16};

use super::*;
use crate::{constants::RGB_CHANNELS, native_video_bridge::build_structured_test_pattern_rgb};

mod fused_yuv420;
mod zoom_crop_framing;

const SRC_W: u32 = 24;
const SRC_H: u32 = 18;
const DST_W: u32 = 16;
const DST_H: u32 = 8;
const W: usize = DST_W as usize;
const H: usize = DST_H as usize;
const MID_GRAY: u8 = 128;
const MID_GRAY_Y8: u8 = 126;
const NEUTRAL_UV8: u8 = 128;
const MID_GRAY_Y10_LE: [u8; 2] = [0x80, 0x80];
const NEUTRAL_UV10_LE: [u8; 2] = [0x00, 0x80];
const COLOR_COMPONENT_MAX_10BIT: i32 = 1023;
const GOLDEN_NV12_BUFFER: &str = "35e15adf5867996645c10f39f0f258f62e9e7458d61c5c24d486f28fa510e4cc";
const GOLDEN_P010_BUFFER: &str = "7c6c700a95bf8b7ddfd23f8990a28b3877241231d6bea57532298a7b7693effa";
const GOLDEN_I420_PLANES: [&str; 3] = [
    "e79ea1ee8b59bad9788632fd40659e78e88a4bc1ea6db692681518760d3a5104",
    "d020121d9b9258e15b097eefd9d4f6a71d01b7ee4423dbc6bed52ce5d1684dd4",
    "24a8847d33cf6b40f190b7773dac5cf5b9fa248650eb5834f6eb27f273c9b0b1",
];
const GOLDEN_NV12_INTERLEAVED: [&str; 2] = [
    "e79ea1ee8b59bad9788632fd40659e78e88a4bc1ea6db692681518760d3a5104",
    "c1b2fe2e824c579e60db624c8d43a0fbbb64218bf754decb8111e026f38c5fd6",
];
const GOLDEN_P010_INTERLEAVED: [&str; 2] = [
    "1e10ad84dc601e769bbc56a5f3ce476da2ab3317a38951cc5a9d26d03ce952dd",
    "a781784988d439e1cc35cec059edbbae562babb1b3cc29c106f06b4effffeebc",
];

fn request(rgb: &[u8], format: YuvSampleFormat) -> YuvEncodeRequest<'_> {
    YuvEncodeRequest {
        rgb,
        src_width: SRC_W,
        src_height: SRC_H,
        dst_width: DST_W,
        dst_height: DST_H,
        format,
    }
}

fn digest(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

#[test]
fn mid_gray_encodes_to_reference_sdr_and_p010_samples() {
    let rgb = vec![MID_GRAY; SRC_W as usize * SRC_H as usize * RGB_CHANNELS];
    let mut nv12 = vec![0_u8; YuvSampleFormat::Sdr8.semi_planar_frame_bytes(W, H)];
    let written =
        encode_rgb_to_yuv_buffer(&request(&rgb, YuvSampleFormat::Sdr8), nv12.len(), &mut nv12);
    assert_eq!(written, nv12.len());
    let (luma, chroma) = nv12.split_at(W * H);
    assert!(luma.iter().all(|&y| y == MID_GRAY_Y8));
    assert!(chroma.iter().all(|&c| c == NEUTRAL_UV8));

    let mut p010 = vec![0_u8; YuvSampleFormat::Log10.semi_planar_frame_bytes(W, H)];
    let written = encode_rgb_to_yuv_buffer(
        &request(&rgb, YuvSampleFormat::Log10),
        p010.len(),
        &mut p010,
    );
    assert_eq!(written, p010.len());
    let (luma, chroma) = p010.split_at(W * H * P010_BYTES_PER_SAMPLE);
    assert!(
        luma.as_chunks::<P010_BYTES_PER_SAMPLE>()
            .0
            .iter()
            .all(|s| *s == MID_GRAY_Y10_LE)
    );
    assert!(
        chroma
            .as_chunks::<P010_BYTES_PER_SAMPLE>()
            .0
            .iter()
            .all(|s| *s == NEUTRAL_UV10_LE)
    );
}

#[test]
fn saturating_conversions_clamp_out_of_range_values() {
    assert_eq!(saturate_u8(-1), u8::MIN);
    assert_eq!(saturate_u8(i32::from(u8::MAX) + 1), u8::MAX);
    assert_eq!(saturate_u8(i32::from(MID_GRAY)), MID_GRAY);
    assert_eq!(saturate_u16(-1), u16::MIN);
    assert_eq!(saturate_u16(i32::from(u16::MAX) + 1), u16::MAX);
    assert_eq!(saturate_u16(COLOR_COMPONENT_MAX_10BIT), 1023);
}

#[test]
fn invalid_requests_write_nothing() {
    let rgb = build_structured_test_pattern_rgb(SRC_W, SRC_H);
    let mut out = vec![0_u8; YuvSampleFormat::Sdr8.semi_planar_frame_bytes(W, H)];
    let short = request(&rgb[..rgb.len() - 1], YuvSampleFormat::Sdr8);
    assert_eq!(encode_rgb_to_yuv_buffer(&short, out.len(), &mut out), 0);
    let empty = YuvEncodeRequest {
        dst_width: 0,
        ..request(&rgb, YuvSampleFormat::Sdr8)
    };
    assert_eq!(encode_rgb_to_yuv_buffer(&empty, out.len(), &mut out), 0);
    assert!(out.iter().all(|&b| b == 0));
}

/// Digests of every plane layout for the structured test pattern; every layout must stay
/// bit-identical. Re-pinned when the encoder switched from BT.601 to BT.709 weights (see
/// `sdr_encoder_output_decodes_correctly_as_bt709_not_bt601` for the semantic check).
#[test]
fn all_plane_layouts_match_pre_refactor_golden_digests() {
    let rgb = build_structured_test_pattern_rgb(SRC_W, SRC_H);
    for (format, expected) in [
        (YuvSampleFormat::Sdr8, GOLDEN_NV12_BUFFER),
        (YuvSampleFormat::Log10, GOLDEN_P010_BUFFER),
    ] {
        let mut buf = vec![0_u8; format.semi_planar_frame_bytes(W, H)];
        let written = encode_rgb_to_yuv_buffer(&request(&rgb, format), buf.len(), &mut buf);
        assert_eq!(written, buf.len());
        assert_eq!(digest(&buf), expected, "{format:?} contiguous buffer");
    }

    let mut y = vec![0_u8; W * H];
    let mut u = vec![0_u8; (W / 2) * (H / 2)];
    let mut v = vec![0_u8; (W / 2) * (H / 2)];
    assert!(encode_rgb_to_yuv_planes(
        &request(&rgb, YuvSampleFormat::Sdr8),
        &mut YuvWritePlane {
            data: &mut y,
            row_stride: W,
            pixel_stride: 1,
        },
        &mut YuvWritePlane {
            data: &mut u,
            row_stride: W / 2,
            pixel_stride: 1,
        },
        Some(&mut YuvWritePlane {
            data: &mut v,
            row_stride: W / 2,
            pixel_stride: 1,
        }),
    ));
    assert_eq!([digest(&y), digest(&u), digest(&v)], GOLDEN_I420_PLANES);

    for (format, expected) in [
        (YuvSampleFormat::Sdr8, GOLDEN_NV12_INTERLEAVED),
        (YuvSampleFormat::Log10, GOLDEN_P010_INTERLEAVED),
    ] {
        let bps = format.bytes_per_sample();
        let mut y = vec![0_u8; W * H * bps];
        let mut uv = vec![0_u8; W * (H / 2) * bps];
        assert!(encode_rgb_to_yuv_planes(
            &request(&rgb, format),
            &mut YuvWritePlane {
                data: &mut y,
                row_stride: W * bps,
                pixel_stride: bps,
            },
            &mut YuvWritePlane {
                data: &mut uv,
                row_stride: W * bps,
                pixel_stride: 2,
            },
            None,
        ));
        assert_eq!(
            [digest(&y), digest(&uv)],
            expected,
            "{format:?} semi-planar"
        );

        let mut y = vec![0_u8; W * H * bps];
        let mut uv = vec![0_u8; W * (H / 2) * bps];
        let base = uv.as_mut_ptr();
        let plane_len = uv.len() - bps;
        let planes = RawYuvPlanes {
            y: RawYuvPlane {
                ptr: y.as_mut_ptr(),
                len: y.len(),
                row_stride: W * bps,
                pixel_stride: bps,
            },
            u: RawYuvPlane {
                ptr: base,
                len: plane_len,
                row_stride: W * bps,
                pixel_stride: 2 * bps,
            },
            v: Some(RawYuvPlane {
                ptr: base.wrapping_add(bps),
                len: plane_len,
                row_stride: W * bps,
                pixel_stride: 2 * bps,
            }),
        };
        // SAFETY: All planes point into live `y`/`uv` buffers within their lengths.
        assert!(unsafe { encode_rgb_to_yuv_planes_raw(&request(&rgb, format), planes) });
        assert_eq!(
            [digest(&y), digest(&uv)],
            expected,
            "{format:?} overlapping U/V"
        );
    }
}

/// BT.709 luma/chroma constants used to decode the encoder's output the way players do.
const BT709_KR: f32 = 0.2126;
const BT709_KB: f32 = 0.0722;
/// BT.601 constants, used only to show the output is *not* BT.601-encoded.
const BT601_KR: f32 = 0.299;
const BT601_KB: f32 = 0.114;
/// 8-bit limited-range luma / chroma excursions.
const LIMITED_Y_SPAN: f32 = 219.0;
const LIMITED_C_SPAN: f32 = 224.0;
const LIMITED_Y_FLOOR: f32 = 16.0;
const C_CENTER: f32 = 128.0;
const FULL_SCALE: f32 = 255.0;
/// Largest per-channel round-trip error (8-bit code values) through a BT.709 decode.
const MAX_BT709_ROUNDTRIP_ERR: f32 = 2.0;
/// Smallest worst-channel error a BT.601 decode must show on saturated primaries.
const MIN_BT601_MISMATCH_ERR: f32 = 8.0;

/// Decodes one limited-range `Y′CbCr` triple to RGB (0–255) with luma weights `kr`/`kb`.
fn decode_limited(y: u8, cb: u8, cr: u8, kr: f32, kb: f32) -> [f32; 3] {
    let kg = 1.0 - kr - kb;
    let yy = (f32::from(y) - LIMITED_Y_FLOOR) * FULL_SCALE / LIMITED_Y_SPAN;
    let pb = (f32::from(cb) - C_CENTER) * FULL_SCALE / LIMITED_C_SPAN;
    let pr = (f32::from(cr) - C_CENTER) * FULL_SCALE / LIMITED_C_SPAN;
    let r = yy + 2.0 * (1.0 - kr) * pr;
    let b = yy + 2.0 * (1.0 - kb) * pb;
    let g = (yy - kr * r - kb * b) / kg;
    [r, g, b]
}

/// The SDR encoder writes BT.709 `Y′CbCr`, matching the `COLOR_STANDARD_BT709` / `colr` tag the
/// recorder puts on the stream, so a standards-compliant BT.709 decode reproduces the input.
#[test]
fn sdr_encoder_output_decodes_correctly_as_bt709_not_bt601() {
    const SOLID: usize = 4;
    let colours: [[u8; 3]; 7] = [
        [175, 54, 60],   // ColorChecker red
        [70, 148, 73],   // ColorChecker green
        [56, 61, 150],   // ColorChecker blue
        [231, 199, 31],  // ColorChecker yellow
        [194, 150, 130], // light skin
        [255, 0, 0],
        [0, 255, 0],
    ];
    let mut worst_601 = 0.0_f32;
    for rgb in colours {
        let frame: Vec<u8> = rgb.repeat(SOLID * SOLID);
        let side = u32::try_from(SOLID).expect("solid side fits u32");
        let req = YuvEncodeRequest {
            rgb: &frame,
            src_width: side,
            src_height: side,
            dst_width: side,
            dst_height: side,
            format: YuvSampleFormat::Sdr8,
        };
        let mut nv12 = vec![0_u8; YuvSampleFormat::Sdr8.semi_planar_frame_bytes(SOLID, SOLID)];
        assert_eq!(
            encode_rgb_to_yuv_buffer_cpu(&req, nv12.len(), &mut nv12),
            nv12.len()
        );
        let (y, cb, cr) = (nv12[0], nv12[SOLID * SOLID], nv12[SOLID * SOLID + 1]);
        let input = rgb.map(f32::from);
        let err = |decoded: [f32; 3]| {
            decoded
                .iter()
                .zip(input)
                .map(|(d, i)| (d.clamp(0.0, FULL_SCALE) - i).abs())
                .fold(0.0_f32, f32::max)
        };
        let err_709 = err(decode_limited(y, cb, cr, BT709_KR, BT709_KB));
        assert!(
            err_709 <= MAX_BT709_ROUNDTRIP_ERR,
            "{rgb:?} -> Y'CbCr ({y}, {cb}, {cr}) decodes with BT.709 error {err_709:.2}"
        );
        worst_601 = worst_601.max(err(decode_limited(y, cb, cr, BT601_KR, BT601_KB)));
    }
    assert!(
        worst_601 >= MIN_BT601_MISMATCH_ERR,
        "output should not also decode cleanly as BT.601 (worst error {worst_601:.2})"
    );
}

fn box_avg_2x2_rgb(
    px: &dyn Fn(usize, usize) -> [i32; 3],
    w: usize,
    h: usize,
    cx: usize,
    cy: usize,
) -> [i32; 3] {
    let x0 = cx * 2;
    let x1 = (x0 + 1).min(w - 1);
    let y0 = cy * 2;
    let y1 = (y0 + 1).min(h - 1);
    let (p00, p10, p01, p11) = (px(x0, y0), px(x1, y0), px(x0, y1), px(x1, y1));
    std::array::from_fn(|ch| (p00[ch] + p10[ch] + p01[ch] + p11[ch] + 2) >> 2)
}

fn assert_unscaled_interleaved_exact(
    req: &YuvEncodeRequest<'_>,
    v_first: bool,
    px: &dyn Fn(usize, usize) -> [i32; 3],
) {
    let (w, h) = (req.dst_width as usize, req.dst_height as usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let bps = req.format.bytes_per_sample();
    let y_stride = w * bps + 7;
    let uv_stride = cw * 2 * bps + 5;
    let sentinel = 0xA5_u8;
    let mut y_buf = vec![sentinel; y_stride * h];
    let mut uv_buf = vec![sentinel; uv_stride * ch];
    let (u_off, v_off) = if v_first { (bps, 0) } else { (0, bps) };
    let planes = RawYuvPlanes {
        y: RawYuvPlane {
            ptr: y_buf.as_mut_ptr(),
            len: y_buf.len(),
            row_stride: y_stride,
            pixel_stride: bps,
        },
        u: RawYuvPlane {
            ptr: uv_buf.as_mut_ptr().wrapping_add(u_off),
            len: uv_buf.len() - u_off,
            row_stride: uv_stride,
            pixel_stride: 2 * bps,
        },
        v: Some(RawYuvPlane {
            ptr: uv_buf.as_mut_ptr().wrapping_add(v_off),
            len: uv_buf.len() - v_off,
            row_stride: uv_stride,
            pixel_stride: 2 * bps,
        }),
    };
    // SAFETY: Planes point into live, exclusively owned `y_buf` and `uv_buf`.
    assert!(unsafe { encode_rgb_to_yuv_planes_raw(req, planes) });

    for dy in 0..h {
        for dx in 0..w {
            let expected = req.format.encode_luma_sample(px(dx, dy));
            let got = &y_buf[dy * y_stride + dx * bps..][..bps];
            assert_eq!(got, expected.bytes(), "luma ({dx},{dy})");
        }
        assert!(
            y_buf[dy * y_stride + w * bps..(dy + 1) * y_stride]
                .iter()
                .all(|&b| b == sentinel),
            "row padding untouched"
        );
    }
    for cy in 0..ch {
        for cx in 0..cw {
            let [eu, ev] = req
                .format
                .encode_chroma_sample(box_avg_2x2_rgb(px, w, h, cx, cy));
            let u_got = &uv_buf[cy * uv_stride + u_off + cx * 2 * bps..][..bps];
            let v_got = &uv_buf[cy * uv_stride + v_off + cx * 2 * bps..][..bps];
            assert_eq!(u_got, eu.bytes(), "U ({cx},{cy})");
            assert_eq!(v_got, ev.bytes(), "V ({cx},{cy})");
        }
    }
}

#[test]
fn unscaled_rgb_row_encoder_is_bit_exact_with_scalar_samples_across_layouts_and_tails() {
    const UW: u32 = 53;
    const UH: u32 = 19;
    let w = UW as usize;
    let rgb = build_structured_test_pattern_rgb(UW, UH);
    let px = |x: usize, y: usize| -> [i32; 3] {
        let idx = (y * w + x) * RGB_CHANNELS;
        [
            i32::from(rgb[idx]),
            i32::from(rgb[idx + 1]),
            i32::from(rgb[idx + 2]),
        ]
    };

    for format in [YuvSampleFormat::Sdr8, YuvSampleFormat::Log10] {
        let req = YuvEncodeRequest {
            rgb: &rgb,
            src_width: UW,
            src_height: UH,
            dst_width: UW,
            dst_height: UH,
            format,
        };
        for v_first in [false, true] {
            assert_unscaled_interleaved_exact(&req, v_first, &px);
        }

        if format == YuvSampleFormat::Sdr8 {
            assert_unscaled_planar_exact(&req, &px);
        }
    }
}

/// Planar 8-bit `I420` output of `req` matches the scalar samples `px(dx, dy)` exactly.
fn assert_unscaled_planar_exact(req: &YuvEncodeRequest<'_>, px: &dyn Fn(usize, usize) -> [i32; 3]) {
    let format = req.format;
    let (w, h) = (req.dst_width as usize, req.dst_height as usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let (y_stride, c_stride) = (w + 5, cw + 3);
    let mut y_buf = vec![0_u8; y_stride * h];
    let mut u_buf = vec![0_u8; c_stride * ch];
    let mut v_buf = vec![0_u8; c_stride * ch];
    assert!(encode_rgb_to_yuv_planes(
        req,
        &mut YuvWritePlane {
            data: &mut y_buf,
            row_stride: y_stride,
            pixel_stride: 1,
        },
        &mut YuvWritePlane {
            data: &mut u_buf,
            row_stride: c_stride,
            pixel_stride: 1,
        },
        Some(&mut YuvWritePlane {
            data: &mut v_buf,
            row_stride: c_stride,
            pixel_stride: 1,
        }),
    ));
    for dy in 0..h {
        for dx in 0..w {
            let expected = format.encode_luma_sample(px(dx, dy));
            assert_eq!(
                &y_buf[dy * y_stride + dx..][..1],
                expected.bytes(),
                "planar luma ({dx},{dy})"
            );
        }
    }
    for cy in 0..ch {
        for cx in 0..cw {
            let [eu, ev] = format.encode_chroma_sample(box_avg_2x2_rgb(px, w, h, cx, cy));
            assert_eq!(
                &u_buf[cy * c_stride + cx..][..1],
                eu.bytes(),
                "planar U ({cx},{cy})"
            );
            assert_eq!(
                &v_buf[cy * c_stride + cx..][..1],
                ev.bytes(),
                "planar V ({cx},{cy})"
            );
        }
    }
}

/// Deterministic `RGB8` frame where every pixel differs from its neighbours, so a sampling
/// window shifted by a single column or row cannot go unnoticed.
fn per_pixel_unique_rgb(width: usize, height: usize) -> Vec<u8> {
    let mut seed = 0x2545_F491_u32;
    (0..width * height * RGB_CHANNELS)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed.to_le_bytes()[3]
        })
        .collect()
}

/// Aspect crops that keep the destination width (`crop_w == dst_w`, e.g. a developed
/// `1440×1920` clip encoded at `1080×1920`) take the contiguous identity column fast path:
/// even and odd horizontal (`crop_x`) and vertical (`crop_y`) offsets must sample exactly the
/// centered window, bit-exact with the scalar samples.
#[test]
fn identity_aspect_crops_sample_the_centered_window_bit_exactly() {
    // (src_w, src_h, dst_w, dst_h, expected crop_x, expected crop_y)
    for (src_w, src_h, dst_w, dst_h, crop_x, crop_y) in [
        (71, 19, 53, 19, 9, 0),
        (70, 19, 53, 19, 8, 0),
        (53, 31, 53, 19, 0, 6),
        (53, 30, 53, 19, 0, 5),
        (40, 23, 33, 23, 3, 0),
    ] {
        assert_eq!(
            compute_aspect_crop_window(src_w, src_h, dst_w, dst_h),
            (crop_x, crop_y, dst_w, dst_h),
            "{src_w}x{src_h} -> {dst_w}x{dst_h} must be an unscaled centered crop"
        );
        let rgb = per_pixel_unique_rgb(src_w, src_h);
        let px = |dx: usize, dy: usize| -> [i32; 3] {
            let idx = ((crop_y + dy) * src_w + crop_x + dx) * RGB_CHANNELS;
            [
                i32::from(rgb[idx]),
                i32::from(rgb[idx + 1]),
                i32::from(rgb[idx + 2]),
            ]
        };
        let to_u32 = |v: usize| u32::try_from(v).expect("test dimensions fit in u32");
        for format in [YuvSampleFormat::Sdr8, YuvSampleFormat::Log10] {
            let req = YuvEncodeRequest {
                rgb: &rgb,
                src_width: to_u32(src_w),
                src_height: to_u32(src_h),
                dst_width: to_u32(dst_w),
                dst_height: to_u32(dst_h),
                format,
            };
            for v_first in [false, true] {
                assert_unscaled_interleaved_exact(&req, v_first, &px);
            }
            if format == YuvSampleFormat::Sdr8 {
                assert_unscaled_planar_exact(&req, &px);
            }
        }
    }
}
