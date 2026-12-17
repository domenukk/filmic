use super::*;
use crate::{
    native_video_bridge::{YuvWritePlane, encode_rgb_to_yuv_planes},
    video_pipeline::{decode_log_rgb10_pixel_to_srgb8, log_decode_lut},
};

const W: u32 = 16;
const H: u32 = 8;
const ROTATION_0: u16 = 0;
const ROTATION_90: u16 = 90;
const ROTATION_180: u16 = 180;
const ROTATION_270: u16 = 270;

/// Test image whose colours are constant over every 2×2 block (so 4:2:0 chroma subsampling is
/// lossless) and span saturated, mid-tone, and near-black/white values.
fn block_constant_rgb() -> Vec<u8> {
    let palette: [[u8; 3]; 8] = [
        [235, 40, 30],
        [20, 200, 60],
        [30, 60, 220],
        [128, 128, 128],
        [250, 250, 245],
        [12, 10, 14],
        [200, 160, 90],
        [90, 140, 180],
    ];
    let mut rgb = Vec::with_capacity((W * H) as usize * RGB_CHANNELS);
    for y in 0..H as usize {
        for x in 0..W as usize {
            rgb.extend_from_slice(&palette[(x / 2 + y / 2 * 3) % palette.len()]);
        }
    }
    rgb
}

/// Encodes `rgb` with the recorder's own encoder into packed planes.
fn encode(rgb: &[u8], format: YuvSampleFormat) -> (Vec<u8>, Vec<u8>, usize) {
    let bps = format.bytes_per_sample();
    let y_stride = W as usize * bps;
    let uv_stride = W as usize * bps; // interleaved U/V pairs
    let mut y_plane = vec![0_u8; y_stride * H as usize];
    let mut uv_plane = vec![0_u8; uv_stride * H as usize / 2];
    let request = YuvEncodeRequest {
        rgb,
        src_width: W,
        src_height: H,
        dst_width: W,
        dst_height: H,
        format,
    };
    assert!(encode_rgb_to_yuv_planes(
        &request,
        &mut YuvWritePlane {
            data: &mut y_plane,
            row_stride: y_stride,
            pixel_stride: bps,
        },
        &mut YuvWritePlane {
            data: &mut uv_plane,
            row_stride: uv_stride,
            pixel_stride: 2 * bps,
        },
        None,
    ));
    (y_plane, uv_plane, bps)
}

fn decode(
    y_plane: &[u8],
    uv_plane: &[u8],
    bps: usize,
    bits: DecodedSampleBits,
    full_range: bool,
) -> Vec<u8> {
    let format = DecodedFrameFormat {
        width: W,
        height: H,
        bits,
        matrix: DecodedYuvMatrix::Bt709,
        full_range,
        transfer: DecodedTransfer::Sdr,
        rotation_degrees: ROTATION_0,
    };
    let mut rgb = vec![0_u8; (W * H) as usize * RGB_CHANNELS];
    assert!(decoded_yuv420_to_rgb_into(
        YuvPlane {
            data: y_plane,
            row_stride: W as usize * bps,
            pixel_stride: bps,
        },
        YuvPlane {
            data: uv_plane,
            row_stride: W as usize * bps,
            pixel_stride: 2 * bps,
        },
        YuvPlane {
            data: &uv_plane[bps..],
            row_stride: W as usize * bps,
            pixel_stride: 2 * bps,
        },
        &format,
        &mut rgb,
    ));
    rgb
}

fn assert_close(actual: &[u8], expected: &[u8], tolerance: u8, label: &str) {
    for (i, (&a, &e)) in actual.iter().zip(expected).enumerate() {
        assert!(
            a.abs_diff(e) <= tolerance,
            "{label}: byte {i} decoded {a}, expected {e} (±{tolerance})"
        );
    }
}

#[test]
fn log_p010_full_range_bt709_round_trips_through_the_recorder_encoder() {
    let rgb = block_constant_rgb();
    let (y, uv, bps) = encode(&rgb, YuvSampleFormat::Log10);
    let decoded = decode(&y, &uv, bps, DecodedSampleBits::TenInSixteen, true);
    assert_close(&decoded, &rgb, 3, "P010 full-range BT.709");
}

#[test]
fn sdr_nv12_limited_range_bt709_round_trips_through_the_recorder_encoder() {
    let rgb = block_constant_rgb();
    let (y, uv, bps) = encode(&rgb, YuvSampleFormat::Sdr8);
    let decoded = decode(&y, &uv, bps, DecodedSampleBits::Eight, false);
    assert_close(&decoded, &rgb, 3, "NV12 limited-range BT.709");
}

#[test]
fn wrong_range_or_matrix_visibly_shifts_colours() {
    // Guards the colour-tag plumbing: decoding the full-range Log negative as limited range
    // (or BT.601) must not silently look "close enough".
    let rgb = block_constant_rgb();
    let (y, uv, bps) = encode(&rgb, YuvSampleFormat::Log10);
    let wrong_range = decode(&y, &uv, bps, DecodedSampleBits::TenInSixteen, false);
    let max_err = wrong_range
        .iter()
        .zip(&rgb)
        .map(|(&a, &e)| a.abs_diff(e))
        .max()
        .unwrap_or(0);
    assert!(
        max_err > 10,
        "range mismatch should be visible, max error {max_err}"
    );
}

#[test]
fn undersized_planes_or_destination_are_rejected_without_panicking() {
    let format = DecodedFrameFormat {
        width: W,
        height: H,
        bits: DecodedSampleBits::TenInSixteen,
        matrix: DecodedYuvMatrix::Bt709,
        full_range: true,
        transfer: DecodedTransfer::Sdr,
        rotation_degrees: ROTATION_0,
    };
    let short = vec![0_u8; 8];
    let plane = |data| YuvPlane {
        data,
        row_stride: W as usize * 2,
        pixel_stride: 2,
    };
    let mut rgb = vec![0_u8; (W * H) as usize * RGB_CHANNELS];
    assert!(!decoded_yuv420_to_rgb_into(
        plane(&short),
        plane(&short),
        plane(&short),
        &format,
        &mut rgb
    ));
    let y = vec![0_u8; (W * H) as usize * 2];
    let uv = vec![0_u8; (W * H) as usize];
    let mut tiny = vec![0_u8; 3];
    assert!(!decoded_yuv420_to_rgb_into(
        plane(&y),
        YuvPlane {
            data: &uv,
            row_stride: W as usize * 2,
            pixel_stride: 4,
        },
        YuvPlane {
            data: &uv[2..],
            row_stride: W as usize * 2,
            pixel_stride: 4,
        },
        &format,
        &mut tiny
    ));
}

#[test]
fn develops_a_decoded_frame_straight_into_encoder_planes() {
    let rgb = block_constant_rgb();
    let (y, uv, bps) = encode(&rgb, YuvSampleFormat::Log10);
    let format = DecodedFrameFormat {
        width: W,
        height: H,
        bits: DecodedSampleBits::TenInSixteen,
        matrix: DecodedYuvMatrix::Bt709,
        full_range: true,
        transfer: DecodedTransfer::Sdr,
        rotation_degrees: ROTATION_0,
    };
    let mut out_y = vec![0_u8; (W * H) as usize];
    let mut out_uv = vec![0_u8; (W * H) as usize / 2];
    let planes = RawYuvPlanes {
        y: crate::native_video_bridge::RawYuvPlane {
            ptr: out_y.as_mut_ptr(),
            len: out_y.len(),
            row_stride: W as usize,
            pixel_stride: 1,
        },
        u: crate::native_video_bridge::RawYuvPlane {
            ptr: out_uv.as_mut_ptr(),
            len: out_uv.len(),
            row_stride: W as usize,
            pixel_stride: 2,
        },
        v: None,
    };
    // SAFETY: `planes` points into the live, exclusively owned `out_y` / `out_uv` vectors.
    let ok = unsafe {
        develop_decoded_frame_into_planes(
            [
                YuvPlane {
                    data: &y,
                    row_stride: W as usize * bps,
                    pixel_stride: bps,
                },
                YuvPlane {
                    data: &uv,
                    row_stride: W as usize * bps,
                    pixel_stride: 2 * bps,
                },
                YuvPlane {
                    data: &uv[bps..],
                    row_stride: W as usize * bps,
                    pixel_stride: 2 * bps,
                },
            ],
            &format,
            "",
            Some("Kodachrome64"),
            0,
            (W, H, YuvSampleFormat::Sdr8),
            planes,
        )
    };
    assert!(ok);
    assert!(
        out_y.iter().all(|&b| (16..=235).contains(&b)),
        "limited-range SDR luma"
    );
    assert!(
        out_y.iter().any(|&b| b != out_y[0]),
        "graded frame keeps image content"
    );
}

#[test]
fn hlg10_bt2020_video_range_p010_matches_reference_log_lut_decode() {
    // Odd width exercises both the 8-wide SIMD HLG10 blocks and the scalar tail.
    const HW: u32 = 19;
    const HH: u32 = 6;
    const P010_BPS: usize = 2;
    const CHROMA_PAIR_BYTES: usize = 4;
    let (w, h) = (HW as usize, HH as usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));

    let luma_codes: [u16; 6] = [64, 240, 480, 620, 810, 940];
    let chroma_pairs: [(u16, u16); 4] = [(512, 512), (440, 620), (600, 430), (500, 540)];
    let mut y_plane = Vec::with_capacity(w * h * P010_BPS);
    for row in 0..h {
        for col in 0..w {
            let y_code = luma_codes[(row + col) % luma_codes.len()];
            y_plane.extend_from_slice(&(y_code << P010_SAMPLE_SHIFT).to_le_bytes());
        }
    }
    let mut uv_plane = Vec::with_capacity(cw * ch * CHROMA_PAIR_BYTES);
    for crow in 0..ch {
        for ccol in 0..cw {
            let (cb, cr) = chroma_pairs[(crow + ccol) % chroma_pairs.len()];
            uv_plane.extend_from_slice(&(cb << P010_SAMPLE_SHIFT).to_le_bytes());
            uv_plane.extend_from_slice(&(cr << P010_SAMPLE_SHIFT).to_le_bytes());
        }
    }

    let format = DecodedFrameFormat {
        width: HW,
        height: HH,
        bits: DecodedSampleBits::TenInSixteen,
        matrix: DecodedYuvMatrix::from_android_color_standard(ANDROID_COLOR_STANDARD_BT2020),
        full_range: false,
        transfer: DecodedTransfer::from_android_color_transfer(ANDROID_COLOR_TRANSFER_HLG),
        rotation_degrees: ROTATION_0,
    };
    let mut actual = vec![0_u8; w * h * RGB_CHANNELS];
    assert!(decoded_yuv420_to_rgb_into(
        YuvPlane {
            data: &y_plane,
            row_stride: w * P010_BPS,
            pixel_stride: P010_BPS,
        },
        YuvPlane {
            data: &uv_plane,
            row_stride: cw * CHROMA_PAIR_BYTES,
            pixel_stride: CHROMA_PAIR_BYTES,
        },
        YuvPlane {
            data: &uv_plane[P010_BPS..],
            row_stride: cw * CHROMA_PAIR_BYTES,
            pixel_stride: CHROMA_PAIR_BYTES,
        },
        &format,
        &mut actual,
    ));

    let lut = log_decode_lut(LogTransferKind::Hlg10Bt2020);
    let mut expected = Vec::with_capacity(w * h * RGB_CHANNELS);
    for row in 0..h {
        for col in 0..w {
            let y_code = luma_codes[(row + col) % luma_codes.len()];
            let (cb, cr) = chroma_pairs[(row / 2 + col / 2) % chroma_pairs.len()];
            let rgb10 =
                crate::native_video_bridge::develop_session::ycbcr10_video_to_rgb10(y_code, cb, cr);
            expected.extend_from_slice(&decode_log_rgb10_pixel_to_srgb8(
                rgb10,
                LogTransferKind::Hlg10Bt2020,
                lut,
            ));
        }
    }
    assert_close(&actual, &expected, 1, "HLG10 BT.2020 P010 video-range");
}

fn corner_marker_rgb(red: [u8; 3], green: [u8; 3], blue: [u8; 3], white: [u8; 3]) -> Vec<u8> {
    let mut src_rgb = vec![128_u8; (W * H) as usize * RGB_CHANNELS];
    let set_block = |buf: &mut [u8], bx: usize, by: usize, color: [u8; 3]| {
        for dy in 0..2 {
            for dx in 0..2 {
                let idx = ((by + dy) * W as usize + (bx + dx)) * RGB_CHANNELS;
                buf[idx..idx + RGB_CHANNELS].copy_from_slice(&color);
            }
        }
    };
    set_block(&mut src_rgb, 0, 0, red);
    set_block(&mut src_rgb, (W as usize) - 2, 0, green);
    set_block(&mut src_rgb, 0, (H as usize) - 2, blue);
    set_block(&mut src_rgb, (W as usize) - 2, (H as usize) - 2, white);
    src_rgb
}

fn assert_four_corners(
    buf: &[u8],
    width: u32,
    height: u32,
    expected_corners: [[u8; 3]; 4],
    label: &str,
) {
    const CORNER_TOLERANCE: u8 = 4;
    let pixel = |x: u32, y: u32| -> [u8; 3] {
        let idx = ((y * width + x) as usize) * RGB_CHANNELS;
        [buf[idx], buf[idx + 1], buf[idx + 2]]
    };
    let [top_left, top_right, bottom_left, bottom_right] = expected_corners;
    assert_close(
        &pixel(0, 0),
        &top_left,
        CORNER_TOLERANCE,
        &format!("{label} top-left"),
    );
    assert_close(
        &pixel(width - 1, 0),
        &top_right,
        CORNER_TOLERANCE,
        &format!("{label} top-right"),
    );
    assert_close(
        &pixel(0, height - 1),
        &bottom_left,
        CORNER_TOLERANCE,
        &format!("{label} bottom-left"),
    );
    assert_close(
        &pixel(width - 1, height - 1),
        &bottom_right,
        CORNER_TOLERANCE,
        &format!("{label} bottom-right"),
    );
}

#[test]
fn quarter_turn_rotations_orient_sensor_frames_upright_without_stretching() {
    let [red, green, blue, white] = [[230, 35, 30], [30, 215, 45], [35, 55, 225], [245, 245, 245]];
    let src_rgb = corner_marker_rgb(red, green, blue, white);

    let (y, uv, bps) = encode(&src_rgb, YuvSampleFormat::Log10);
    let decode_rot = |rotation_degrees: u16| -> (u32, u32, Vec<u8>) {
        let format = DecodedFrameFormat {
            width: W,
            height: H,
            bits: DecodedSampleBits::TenInSixteen,
            matrix: DecodedYuvMatrix::Bt709,
            full_range: true,
            transfer: DecodedTransfer::Sdr,
            rotation_degrees,
        };
        let (uw, uh) = format.upright_dimensions();
        let mut out = vec![0_u8; (uw * uh) as usize * RGB_CHANNELS];
        assert!(decoded_yuv420_to_rgb_into(
            YuvPlane {
                data: &y,
                row_stride: W as usize * bps,
                pixel_stride: bps,
            },
            YuvPlane {
                data: &uv,
                row_stride: W as usize * bps,
                pixel_stride: 2 * bps,
            },
            YuvPlane {
                data: &uv[bps..],
                row_stride: W as usize * bps,
                pixel_stride: 2 * bps,
            },
            &format,
            &mut out,
        ));
        (uw, uh, out)
    };

    // 90° CW: 16×8 -> 8×16; top-left=blue, top-right=red, bottom-left=white, bottom-right=green.
    let (w90, h90, rgb90) = decode_rot(ROTATION_90);
    assert_eq!((w90, h90), (H, W));
    assert_four_corners(&rgb90, w90, h90, [blue, red, white, green], "90° CW");

    // 180° CW: 16×8 -> 16×8; top-left=white, top-right=blue, bottom-left=green, bottom-right=red.
    let (w180, h180, rgb180) = decode_rot(ROTATION_180);
    assert_eq!((w180, h180), (W, H));
    assert_four_corners(&rgb180, w180, h180, [white, blue, green, red], "180°");

    // 270° CW: 16×8 -> 8×16; top-left=green, top-right=white, bottom-left=red, bottom-right=blue.
    let (w270, h270, rgb270) = decode_rot(ROTATION_270);
    assert_eq!((w270, h270), (H, W));
    assert_four_corners(&rgb270, w270, h270, [green, white, red, blue], "270° CW");
}

fn scalar_reference_rgb(
    y: YuvPlane<'_>,
    u: YuvPlane<'_>,
    v: YuvPlane<'_>,
    format: &DecodedFrameFormat,
) -> Vec<u8> {
    let (width, height) = (format.width as usize, format.height as usize);
    let conv = YcbcrToRgb::new(format);
    let bits = format.bits;
    let mut out = vec![0_u8; width * height * RGB_CHANNELS];
    for row in 0..height {
        let luma_base = row * y.row_stride;
        let (u_base, v_base) = ((row / 2) * u.row_stride, (row / 2) * v.row_stride);
        for col in 0..width {
            let chroma_col = col / 2;
            let px = conv.convert(
                bits.read(y.data, luma_base + col * y.pixel_stride),
                bits.read(u.data, u_base + chroma_col * u.pixel_stride),
                bits.read(v.data, v_base + chroma_col * v.pixel_stride),
            );
            let dst_idx = (row * width + col) * RGB_CHANNELS;
            out[dst_idx..dst_idx + RGB_CHANNELS].copy_from_slice(&px);
        }
    }
    out
}

#[test]
fn neon_8bit_matches_scalar_reference_across_matrices_ranges_and_layouts() {
    const TW: u32 = 53;
    const TH: u32 = 19;
    let (w, h) = (TW as usize, TH as usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));

    let mut seed = 0xD3C0_DE08_u32;
    let mut next_u8 = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        u8::try_from(seed >> 24).unwrap_or(0)
    };

    let y8: Vec<u8> = (0..w * h).map(|_| next_u8()).collect();
    let blue_planar: Vec<u8> = (0..cw * ch).map(|_| next_u8()).collect();
    let red_planar: Vec<u8> = (0..cw * ch).map(|_| next_u8()).collect();
    let mut nv12_uv = Vec::with_capacity(cw * ch * 2);
    let mut nv21_vu = Vec::with_capacity(cw * ch * 2);
    for (&cb_b, &cr_b) in blue_planar.iter().zip(&red_planar) {
        nv12_uv.extend_from_slice(&[cb_b, cr_b]);
        nv21_vu.extend_from_slice(&[cr_b, cb_b]);
    }

    let y_plane = YuvPlane {
        data: &y8,
        row_stride: w,
        pixel_stride: 1,
    };
    let layouts = [
        (
            "I420",
            YuvPlane {
                data: &blue_planar,
                row_stride: cw,
                pixel_stride: 1,
            },
            YuvPlane {
                data: &red_planar,
                row_stride: cw,
                pixel_stride: 1,
            },
        ),
        (
            "NV12",
            YuvPlane {
                data: &nv12_uv,
                row_stride: cw * 2,
                pixel_stride: 2,
            },
            YuvPlane {
                data: &nv12_uv[1..],
                row_stride: cw * 2,
                pixel_stride: 2,
            },
        ),
        (
            "NV21",
            YuvPlane {
                data: &nv21_vu[1..],
                row_stride: cw * 2,
                pixel_stride: 2,
            },
            YuvPlane {
                data: &nv21_vu,
                row_stride: cw * 2,
                pixel_stride: 2,
            },
        ),
    ];

    for matrix in [
        DecodedYuvMatrix::Bt601,
        DecodedYuvMatrix::Bt709,
        DecodedYuvMatrix::Bt2020,
    ] {
        for full_range in [false, true] {
            let fmt = DecodedFrameFormat {
                width: TW,
                height: TH,
                bits: DecodedSampleBits::Eight,
                matrix,
                full_range,
                transfer: DecodedTransfer::Sdr,
                rotation_degrees: ROTATION_0,
            };
            for (label, u_plane, v_plane) in layouts {
                let expected = scalar_reference_rgb(y_plane, u_plane, v_plane, &fmt);
                let mut actual = vec![0_u8; expected.len()];
                assert!(decoded_yuv420_to_rgb_into(
                    y_plane,
                    u_plane,
                    v_plane,
                    &fmt,
                    &mut actual,
                ));
                assert_close(
                    &actual,
                    &expected,
                    1,
                    &format!("8-bit {label} {matrix:?} full={full_range}"),
                );
            }
        }
    }
}

#[test]
fn neon_10bit_matches_scalar_reference_across_matrices_ranges_and_layouts() {
    const TW: u32 = 53;
    const TH: u32 = 19;
    let (w, h) = (TW as usize, TH as usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));

    let mut seed = 0xD3C0_DE10_u32;
    let mut next_p010 = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let code10 = u16::try_from((seed >> 16) * 1024 / 65_536).unwrap_or(0);
        (code10 << P010_SAMPLE_SHIFT).to_le_bytes()
    };

    let y10: Vec<u8> = (0..w * h).flat_map(|_| next_p010()).collect();
    let blue10_planar: Vec<u8> = (0..cw * ch).flat_map(|_| next_p010()).collect();
    let red10_planar: Vec<u8> = (0..cw * ch).flat_map(|_| next_p010()).collect();
    let mut p010_uv = Vec::with_capacity(cw * ch * 4);
    for (u_w, v_w) in blue10_planar
        .as_chunks::<{ crate::constants::BYTES_PER_U16 }>()
        .0
        .iter()
        .zip(
            red10_planar
                .as_chunks::<{ crate::constants::BYTES_PER_U16 }>()
                .0
                .iter(),
        )
    {
        p010_uv.extend_from_slice(u_w);
        p010_uv.extend_from_slice(v_w);
    }

    let y_plane = YuvPlane {
        data: &y10,
        row_stride: w * 2,
        pixel_stride: 2,
    };
    let layouts = [
        (
            "P010-planar",
            YuvPlane {
                data: &blue10_planar,
                row_stride: cw * 2,
                pixel_stride: 2,
            },
            YuvPlane {
                data: &red10_planar,
                row_stride: cw * 2,
                pixel_stride: 2,
            },
        ),
        (
            "P010-interleaved",
            YuvPlane {
                data: &p010_uv,
                row_stride: cw * 4,
                pixel_stride: 4,
            },
            YuvPlane {
                data: &p010_uv[2..],
                row_stride: cw * 4,
                pixel_stride: 4,
            },
        ),
    ];

    for matrix in [
        DecodedYuvMatrix::Bt601,
        DecodedYuvMatrix::Bt709,
        DecodedYuvMatrix::Bt2020,
    ] {
        for full_range in [false, true] {
            let fmt = DecodedFrameFormat {
                width: TW,
                height: TH,
                bits: DecodedSampleBits::TenInSixteen,
                matrix,
                full_range,
                transfer: DecodedTransfer::Sdr,
                rotation_degrees: ROTATION_0,
            };
            for (label, u_plane, v_plane) in layouts {
                let expected = scalar_reference_rgb(y_plane, u_plane, v_plane, &fmt);
                let mut actual = vec![0_u8; expected.len()];
                assert!(decoded_yuv420_to_rgb_into(
                    y_plane,
                    u_plane,
                    v_plane,
                    &fmt,
                    &mut actual,
                ));
                assert_close(
                    &actual,
                    &expected,
                    1,
                    &format!("10-bit {label} {matrix:?} full={full_range}"),
                );
            }
        }
    }
}

#[test]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "small synthetic test frame dimensions fit inside f32 mantissa"
)]
fn simd_reframe_bilinear_matches_scalar_reference_including_odd_tail() {
    // 37x19 exercises 4 full 8-wide SIMD blocks plus a 5-pixel scalar tail.
    const RW: u32 = 37;
    const RH: u32 = 19;
    let (w, h) = (RW as usize, RH as usize);
    let mut src = vec![0_u8; w * h * RGB_CHANNELS];
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * RGB_CHANNELS;
            src[idx] = u8::try_from((x * 7 + y * 5) % 256).unwrap_or(0);
            src[idx + 1] = u8::try_from((x * 3 + y * 11 + 40) % 256).unwrap_or(0);
            src[idx + 2] = u8::try_from((x * 13 + y * 2 + 90) % 256).unwrap_or(0);
        }
    }

    let reframe = VideoFrameReframe {
        crop_zoom: 1.65,
        pan_x: -0.35,
        pan_y: 0.42,
    };
    let clean = reframe.sanitized();
    let inv_zoom = 1.0 / clean.crop_zoom;
    let x0 = HALF * (RW as f32) * (1.0 - inv_zoom) * (1.0 + clean.pan_x);
    let y0 = HALF * (RH as f32) * (1.0 - inv_zoom) * (1.0 + clean.pan_y);
    let max_x = (w - 1) as f32;
    let max_y = (h - 1) as f32;

    let mut expected = vec![0_u8; src.len()];
    for dy in 0..h {
        let sy = (y0 + ((dy as f32) + HALF) * inv_zoom - HALF).clamp(0.0, max_y);
        let y_lo = (sy.floor() as usize).min(h - 1);
        let y_hi = (y_lo + 1).min(h - 1);
        let fy = sy - (y_lo as f32);
        let rem_row = 1.0 - fy;
        for dx in 0..w {
            let sx = (x0 + ((dx as f32) + HALF) * inv_zoom - HALF).clamp(0.0, max_x);
            let x_lo = (sx.floor() as usize).min(w - 1);
            let x_hi = (x_lo + 1).min(w - 1);
            let fx = sx - (x_lo as f32);
            let rem_col = 1.0 - fx;
            let dst_o = (dy * w + dx) * RGB_CHANNELS;
            for ch in 0..RGB_CHANNELS {
                let top = f32::from(src[(y_lo * w + x_lo) * RGB_CHANNELS + ch]).mul_add(
                    rem_col,
                    f32::from(src[(y_lo * w + x_hi) * RGB_CHANNELS + ch]) * fx,
                );
                let bot = f32::from(src[(y_hi * w + x_lo) * RGB_CHANNELS + ch]).mul_add(
                    rem_col,
                    f32::from(src[(y_hi * w + x_hi) * RGB_CHANNELS + ch]) * fx,
                );
                let val = top.mul_add(rem_row, bot * fy).clamp(0.0, BYTE_MAX);
                expected[dst_o + ch] = (val + HALF) as u8;
            }
        }
    }

    let mut actual = src;
    apply_reframe_bilinear_rgb8_in_place(&mut actual, RW, RH, reframe);
    assert_eq!(
        actual, expected,
        "SIMD bilinear reframe must match scalar reference bit-for-bit"
    );
}
