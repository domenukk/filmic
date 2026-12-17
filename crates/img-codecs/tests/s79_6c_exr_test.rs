//! Behavioral, chromaticity, sample-format, `OOM`-guard, and adversarial corruption tests for
//! Track `S79.6c` pure-Rust `OpenEXR` (`.exr`) I/O in `img-codecs`.

#![cfg(feature = "exr")]

mod s79_6c_exr_test_support;

use std::io::Cursor;

use exr::{
    compression::Compression,
    image::{
        AnyChannel, AnyChannels, Blocks, Encoding, FlatSamples, Image, Layer, SpecificChannels,
        write::WritableImage as _,
    },
    math::{RoundingMode, Vec2},
    meta::{
        attribute::{IntegerBounds, LineOrder, Text},
        header::{ImageAttributes, LayerAttributes},
    },
    prelude::{SmallVec, f16},
};
use img_codecs::{
    EXR_HALF16_MAX_FINITE, EXR_MAGIC_BYTES, ExrChromaticities, ExrCompressionMode, ExrSampleFormat,
    MAX_EXR_DIMENSION, PhotoEncodeError, decode_exr_to_linear_rgb,
    decode_exr_to_linear_rgb_with_limits, encode_linear_rgb_exr, is_exr,
};
use s79_6c_exr_test_support::{
    build_hdr_signed_scene, craft_deep_flag_parser_differential_exr, craft_deep_multipart_exr,
    craft_dwa_or_htj2k_exr, craft_multipart_14b_zero_gap_desync_exr,
    craft_non_rle_bad_tile_coord_exr, craft_piz_overflow_bit_count_exr, craft_raw_tiled_y_half_exr,
    craft_rle_overshoot_tile_exr, craft_single_part_short_seek_gap_rle_exr,
    encode_rle_mip_or_rip_exr, encode_valid_decreasing_1x2_y_half_exr,
    extract_single_zip16_y_half_chunk, patch_exr_data_window_max, push_exr_attr,
    push_raw_part_header, single_channel_chlist,
};

const TEST_W: u32 = 19;
const TEST_H: u32 = 13;
const SMALL_W: u32 = 8;
const SMALL_H: u32 = 6;
const HALF16_REL_TOL: f32 = 2.0e-3;
const HALF16_ABS_FLOOR: f32 = 1.0e-3;
const OOM_OVERSIZED_DIM: i32 = 70_000;
const OOM_MP_W: i32 = 65_535;
const OOM_MP_H: i32 = 1_025;
const OOM_16K_SIDE: i32 = 16_384;

#[test]
fn exr_roundtrip_float32_and_half16_across_all_compressions_preserves_hdr_and_signed_gamut() {
    let pixels = build_hdr_signed_scene(TEST_W, TEST_H);
    let compressions = [
        ExrCompressionMode::Uncompressed,
        ExrCompressionMode::Zip16,
        ExrCompressionMode::Piz,
    ];

    for compression in compressions {
        let f32_bytes = encode_linear_rgb_exr(
            &pixels,
            TEST_W,
            TEST_H,
            ExrSampleFormat::Float32,
            compression,
            Some(ExrChromaticities::REC2020_D65),
        )
        .expect("Float32 EXR encode");
        assert!(is_exr(&f32_bytes));
        assert_eq!(&f32_bytes[..4], &EXR_MAGIC_BYTES);

        let dec_f32 = decode_exr_to_linear_rgb(&f32_bytes).expect("Float32 EXR decode");
        assert_eq!((dec_f32.width, dec_f32.height), (TEST_W, TEST_H));
        assert_eq!(dec_f32.chromaticities, Some(ExrChromaticities::REC2020_D65));
        assert_eq!(dec_f32.pixels_linear_rgb.len(), pixels.len());
        for (idx, (&got, &exp)) in dec_f32
            .pixels_linear_rgb
            .iter()
            .zip(pixels.iter())
            .enumerate()
        {
            for ch in 0..3 {
                assert_eq!(
                    got[ch].to_bits(),
                    exp[ch].to_bits(),
                    "Float32 {compression:?} bit-exact mismatch at px={idx} ch={ch}: got={} exp={}",
                    got[ch],
                    exp[ch]
                );
            }
        }

        let f16_bytes = encode_linear_rgb_exr(
            &pixels,
            TEST_W,
            TEST_H,
            ExrSampleFormat::Half16,
            compression,
            Some(ExrChromaticities::REC2020_D65),
        )
        .expect("Half16 EXR encode");
        assert!(is_exr(&f16_bytes));

        let dec_f16 = decode_exr_to_linear_rgb(&f16_bytes).expect("Half16 EXR decode");
        assert_eq!((dec_f16.width, dec_f16.height), (TEST_W, TEST_H));
        assert_eq!(dec_f16.chromaticities, Some(ExrChromaticities::REC2020_D65));
        for (idx, (&got, &raw_exp)) in dec_f16
            .pixels_linear_rgb
            .iter()
            .zip(pixels.iter())
            .enumerate()
        {
            for ch in 0..3 {
                assert!(
                    got[ch].is_finite(),
                    "Half16 {compression:?} decoded non-finite at px={idx} ch={ch}: {}",
                    got[ch]
                );
                let exp = raw_exp[ch].clamp(-EXR_HALF16_MAX_FINITE, EXR_HALF16_MAX_FINITE);
                let tol = (exp.abs() * HALF16_REL_TOL).max(HALF16_ABS_FLOOR);
                assert!(
                    (got[ch] - exp).abs() <= tol,
                    "Half16 {compression:?} drift at px={idx} ch={ch}: got={} exp={exp} tol={tol}",
                    got[ch]
                );
            }
        }
        assert!((dec_f16.pixels_linear_rgb[4][0] - EXR_HALF16_MAX_FINITE).abs() <= 1.0);
        assert!((dec_f16.pixels_linear_rgb[4][1] + EXR_HALF16_MAX_FINITE).abs() <= 1.0);
    }
}

#[test]
fn exr_roundtrip_all_five_chromaticity_presets_and_omitted() {
    let pixels = build_hdr_signed_scene(SMALL_W, SMALL_H);
    let presets = [
        Some(ExrChromaticities::REC2020_D65),
        Some(ExrChromaticities::SRGB_REC709_D65),
        Some(ExrChromaticities::DISPLAY_P3_D65),
        Some(ExrChromaticities::ACES_AP0_D60),
        Some(ExrChromaticities::ACES_AP1_D60),
        None,
    ];
    for chrm in presets {
        let bytes = encode_linear_rgb_exr(
            &pixels,
            SMALL_W,
            SMALL_H,
            ExrSampleFormat::Half16,
            ExrCompressionMode::Piz,
            chrm,
        )
        .expect("chromaticity EXR encode");
        let decoded = decode_exr_to_linear_rgb(&bytes).expect("chromaticity EXR decode");
        assert_eq!(decoded.chromaticities, chrm);
    }

    let bad_chrm = ExrChromaticities {
        red: [f32::NAN, 0.292],
        ..ExrChromaticities::REC2020_D65
    };
    let err = encode_linear_rgb_exr(
        &pixels,
        SMALL_W,
        SMALL_H,
        ExrSampleFormat::Float32,
        ExrCompressionMode::Uncompressed,
        Some(bad_chrm),
    )
    .expect_err("non-finite chromaticities must be rejected");
    assert!(matches!(err, PhotoEncodeError::Exr(_)));
}

#[test]
fn exr_decodes_rgba_grayscale_y_uint_tiled_and_sanitizes_non_finite_samples() {
    let rgba_img = Image::from_encoded_channels(
        (6, 4),
        Encoding {
            compression: Compression::ZIP16,
            blocks: Blocks::Tiles(Vec2(4, 4)),
            line_order: LineOrder::Unspecified,
        },
        SpecificChannels::rgba(|Vec2(col, row)| match (col, row) {
            (0, 0) => (8.5_f32, -0.25_f32, 3.0_f32, 0.0_f32),
            (1, 0) => (f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.0_f32),
            _ => (0.5_f32, 1.25_f32, 2.5_f32, 1.0_f32),
        }),
    );
    let mut rgba_buf = Cursor::new(Vec::new());
    rgba_img
        .write()
        .non_parallel()
        .to_buffered(&mut rgba_buf)
        .expect("write tiled RGBA EXR");
    let dec_rgba = decode_exr_to_linear_rgb(&rgba_buf.into_inner()).expect("decode tiled RGBA EXR");
    assert_eq!((dec_rgba.width, dec_rgba.height), (6, 4));
    assert_eq!(dec_rgba.pixels_linear_rgb[0], [8.5, -0.25, 3.0]);
    assert_eq!(dec_rgba.pixels_linear_rgb[1], [0.0, 0.0, 0.0]);
    assert_eq!(dec_rgba.pixels_linear_rgb[2], [0.5, 1.25, 2.5]);

    let y_samples = vec![
        f16::from_f32(-0.5),
        f16::from_f32(0.0),
        f16::from_f32(1.5),
        f16::from_f32(16.0),
        f16::NAN,
        f16::INFINITY,
    ];
    let y_layer = Layer::new(
        (3, 2),
        LayerAttributes::default(),
        Encoding::UNCOMPRESSED,
        AnyChannels::sort(SmallVec::from_vec(vec![AnyChannel::new(
            "Y",
            FlatSamples::F16(y_samples),
        )])),
    );
    let mut y_buf = Cursor::new(Vec::new());
    Image::from_layer(y_layer)
        .write()
        .non_parallel()
        .to_buffered(&mut y_buf)
        .expect("write grayscale Y EXR");
    let dec_y = decode_exr_to_linear_rgb(&y_buf.into_inner()).expect("decode grayscale Y EXR");
    assert_eq!((dec_y.width, dec_y.height), (3, 2));
    assert_eq!(dec_y.pixels_linear_rgb[0], [-0.5, -0.5, -0.5]);
    assert_eq!(dec_y.pixels_linear_rgb[2], [1.5, 1.5, 1.5]);
    assert_eq!(dec_y.pixels_linear_rgb[3], [16.0, 16.0, 16.0]);
    assert_eq!(dec_y.pixels_linear_rgb[4], [0.0, 0.0, 0.0]);
    assert_eq!(dec_y.pixels_linear_rgb[5], [0.0, 0.0, 0.0]);

    let uint_layer = Layer::new(
        (2, 2),
        LayerAttributes::default(),
        Encoding::UNCOMPRESSED,
        AnyChannels::sort(SmallVec::from_vec(vec![
            AnyChannel::new("R", FlatSamples::U32(vec![0, 100, 4096, 65_535])),
            AnyChannel::new("G", FlatSamples::U32(vec![10, 200, 8192, 32_768])),
            AnyChannel::new("B", FlatSamples::U32(vec![20, 300, 16_384, 1_000])),
        ])),
    );
    let mut uint_buf = Cursor::new(Vec::new());
    Image::from_layer(uint_layer)
        .write()
        .non_parallel()
        .to_buffered(&mut uint_buf)
        .expect("write UINT RGB EXR");
    let dec_uint = decode_exr_to_linear_rgb(&uint_buf.into_inner()).expect("decode UINT RGB EXR");
    assert_eq!((dec_uint.width, dec_uint.height), (2, 2));
    assert_eq!(dec_uint.pixels_linear_rgb[0], [0.0, 10.0, 20.0]);
    assert_eq!(dec_uint.pixels_linear_rgb[2], [4096.0, 8192.0, 16_384.0]);
    assert_eq!(dec_uint.pixels_linear_rgb[3], [65_535.0, 32_768.0, 1_000.0]);

    let dirty = [
        [f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
        [2.5, -0.5, 9.0],
    ];
    for fmt in [ExrSampleFormat::Half16, ExrSampleFormat::Float32] {
        let encoded =
            encode_linear_rgb_exr(&dirty, 2, 1, fmt, ExrCompressionMode::Uncompressed, None)
                .expect("dirty encode");
        let dec = decode_exr_to_linear_rgb(&encoded).expect("dirty decode");
        assert_eq!(dec.pixels_linear_rgb[0], [0.0, 0.0, 0.0]);
        assert_eq!(dec.pixels_linear_rgb[1], [2.5, -0.5, 9.0]);
    }
}

#[test]
fn exr_oom_guards_reject_oversized_headers_before_allocating() {
    let pixels = build_hdr_signed_scene(SMALL_W, SMALL_H);
    let valid_zip = encode_linear_rgb_exr(
        &pixels,
        SMALL_W,
        SMALL_H,
        ExrSampleFormat::Half16,
        ExrCompressionMode::Zip16,
        Some(ExrChromaticities::SRGB_REC709_D65),
    )
    .expect("valid zip16 EXR");

    let mut wide_oom = valid_zip.clone();
    assert!(patch_exr_data_window_max(
        &mut wide_oom,
        OOM_OVERSIZED_DIM - 1,
        3
    ));
    let wide_err = decode_exr_to_linear_rgb(&wide_oom).expect_err("oversized width must fail");
    assert_eq!(
        wide_err,
        PhotoEncodeError::DimensionsTooLarge {
            width: 70_000,
            height: 4,
        }
    );

    let mut megapix_oom = valid_zip.clone();
    megapix_oom.resize(1024, 0);
    assert!(patch_exr_data_window_max(
        &mut megapix_oom,
        OOM_MP_W - 1,
        OOM_MP_H - 1
    ));
    let mp_err = decode_exr_to_linear_rgb(&megapix_oom).expect_err("67 MP header must fail");
    assert_eq!(
        mp_err,
        PhotoEncodeError::DimensionsTooLarge {
            width: 65_535,
            height: 1_025,
        }
    );

    let mut chunk_oom = valid_zip.clone();
    assert!(patch_exr_data_window_max(
        &mut chunk_oom,
        OOM_16K_SIDE - 1,
        OOM_16K_SIDE - 1
    ));
    let chunk_err = decode_exr_to_linear_rgb(&chunk_oom).expect_err("16K header must fail");
    assert!(matches!(
        chunk_err,
        PhotoEncodeError::DimensionsTooLarge { .. } | PhotoEncodeError::Exr(_)
    ));

    let tight_err = decode_exr_to_linear_rgb_with_limits(&valid_zip, 4, 16)
        .expect_err("custom tight dimension cap must reject 8x6");
    assert_eq!(
        tight_err,
        PhotoEncodeError::DimensionsTooLarge {
            width: SMALL_W,
            height: SMALL_H,
        }
    );

    assert!(matches!(
        encode_linear_rgb_exr(
            &[],
            0,
            4,
            ExrSampleFormat::Half16,
            ExrCompressionMode::Piz,
            None
        ),
        Err(PhotoEncodeError::Exr(_))
    ));
    assert!(matches!(
        encode_linear_rgb_exr(
            &pixels[..1],
            SMALL_W,
            SMALL_H,
            ExrSampleFormat::Half16,
            ExrCompressionMode::Piz,
            None
        ),
        Err(PhotoEncodeError::BufferMismatch { .. })
    ));
    assert!(matches!(
        encode_linear_rgb_exr(
            &[],
            MAX_EXR_DIMENSION + 1,
            1,
            ExrSampleFormat::Half16,
            ExrCompressionMode::Piz,
            None
        ),
        Err(PhotoEncodeError::DimensionsTooLarge { .. })
    ));
}

#[test]
fn exr_adversarial_corrupt_truncated_and_depth_only_inputs_never_panic() {
    let pixels = build_hdr_signed_scene(SMALL_W, SMALL_H);
    let valid_zip = encode_linear_rgb_exr(
        &pixels,
        SMALL_W,
        SMALL_H,
        ExrSampleFormat::Half16,
        ExrCompressionMode::Zip16,
        Some(ExrChromaticities::SRGB_REC709_D65),
    )
    .expect("valid zip16 EXR");

    let z_only = Image::from_layer(Layer::new(
        (2, 2),
        LayerAttributes::default(),
        Encoding::UNCOMPRESSED,
        AnyChannels::sort(SmallVec::from_vec(vec![AnyChannel::new(
            Text::from("Z"),
            FlatSamples::F32(vec![1.0; 4]),
        )])),
    ));
    let mut z_buf = Cursor::new(Vec::new());
    z_only
        .write()
        .non_parallel()
        .to_buffered(&mut z_buf)
        .expect("write Z-only EXR");
    assert!(matches!(
        decode_exr_to_linear_rgb(&z_buf.into_inner()),
        Err(PhotoEncodeError::Exr(_))
    ));

    assert!(!is_exr(b""));
    assert!(!is_exr(b"PF\n2 2\n-1.0\n"));
    assert!(matches!(
        decode_exr_to_linear_rgb(b""),
        Err(PhotoEncodeError::Exr(_))
    ));
    assert!(matches!(
        decode_exr_to_linear_rgb(b"NOT_AN_EXR_FILE"),
        Err(PhotoEncodeError::Exr(_))
    ));
    for cut in 0..valid_zip.len() {
        let res = decode_exr_to_linear_rgb(&valid_zip[..cut]);
        assert!(res.is_err(), "truncated EXR at byte {cut} must return Err");
    }

    let valid_piz = encode_linear_rgb_exr(
        &pixels,
        SMALL_W,
        SMALL_H,
        ExrSampleFormat::Half16,
        ExrCompressionMode::Piz,
        None,
    )
    .expect("valid piz EXR");
    for cut in 0..valid_piz.len() {
        let res = decode_exr_to_linear_rgb(&valid_piz[..cut]);
        assert!(
            res.is_err(),
            "truncated PIZ EXR at byte {cut} must return Err"
        );
    }
    for flip_idx in (4..valid_piz.len()).step_by(7) {
        let mut mutated = valid_piz.clone();
        mutated[flip_idx] ^= 0xFF;
        if let Ok(decoded) = decode_exr_to_linear_rgb(&mutated) {
            assert!(
                decoded
                    .pixels_linear_rgb
                    .iter()
                    .all(|px| px.iter().all(|val| val.is_finite()))
            );
        }
    }
}

#[test]
fn exr_prescan_blocks_768mib_y_half_oom_bypass_and_truncated_uncompressed_headers() {
    let bomb_8k = craft_raw_tiled_y_half_exr(8_192, 8_192, 8_192, 8_192, 0, 0);
    assert!(bomb_8k.len() < 400);
    let err_8k = decode_exr_to_linear_rgb(&bomb_8k)
        .expect_err("64 MP Y HALF must be blocked by 12 B/px cap");
    assert_eq!(
        err_8k,
        PhotoEncodeError::DimensionsTooLarge {
            width: 8_192,
            height: 8_192,
        }
    );

    // 2048x2048 Y HALF single-tile NO_COMPRESSION (8 MiB == MAX_EXR_TILE_BYTES, 0 pixel bytes):
    // Passes tile cap and output cap, then blocked by offset-table / uncompressed payload guard!
    let bomb_2k_uncomp = craft_raw_tiled_y_half_exr(2_048, 2_048, 2_048, 2_048, 0, 0);
    let err_2k = decode_exr_to_linear_rgb(&bomb_2k_uncomp)
        .expect_err("truncated 2K NO_COMPRESSION EXR must be blocked before allocation");
    assert!(matches!(err_2k, PhotoEncodeError::Exr(_)));
}

#[test]
fn exr_prescan_rejects_inverted_window_tiled_chunk_bombs_and_oversized_headers() {
    const NEEDLE: &[u8] = b"dataWindow\0box2i\0";

    let pixels_11 = build_hdr_signed_scene(11, 11);
    let mut inverted = encode_linear_rgb_exr(
        &pixels_11,
        11,
        11,
        ExrSampleFormat::Half16,
        ExrCompressionMode::Uncompressed,
        None,
    )
    .expect("encode valid 11x11 EXR");
    let pos = inverted
        .windows(NEEDLE.len())
        .position(|win| win == NEEDLE)
        .expect("find dataWindow");
    let box_start = pos + NEEDLE.len() + 4;
    inverted[box_start..box_start + 4].copy_from_slice(&10_i32.to_le_bytes());
    inverted[box_start + 4..box_start + 8].copy_from_slice(&10_i32.to_le_bytes());
    inverted[box_start + 8..box_start + 12].copy_from_slice(&0_i32.to_le_bytes());
    inverted[box_start + 12..box_start + 16].copy_from_slice(&0_i32.to_le_bytes());
    assert!(matches!(
        decode_exr_to_linear_rgb(&inverted),
        Err(PhotoEncodeError::Exr(_))
    ));

    let singular_64k_bomb = craft_raw_tiled_y_half_exr(65_536, 65_536, 1, 1, 0, 3);
    assert!(matches!(
        decode_exr_to_linear_rgb(&singular_64k_bomb),
        Err(PhotoEncodeError::DimensionsTooLarge {
            width: 65_536,
            height: 65_536
        })
    ));
    let ripmap_64k_bomb = craft_raw_tiled_y_half_exr(65_536, 65_536, 1, 1, 2, 3);
    assert!(matches!(
        decode_exr_to_linear_rgb(&ripmap_64k_bomb),
        Err(PhotoEncodeError::DimensionsTooLarge {
            width: 65_536,
            height: 65_536
        })
    ));
    let small_ripmap_chunk_bomb = craft_raw_tiled_y_half_exr(4_096, 4_096, 1, 1, 2, 3);
    assert!(matches!(
        decode_exr_to_linear_rgb(&small_ripmap_chunk_bomb),
        Err(PhotoEncodeError::Exr(_))
    ));

    let mut huge_header = Vec::with_capacity(1_100_000);
    huge_header.extend_from_slice(&EXR_MAGIC_BYTES);
    huge_header.extend_from_slice(&2_u32.to_le_bytes());
    let big_comment = vec![b'A'; 1_050_000];
    push_exr_attr(&mut huge_header, b"comments", b"string", &big_comment);
    huge_header.push(0);
    assert!(matches!(
        decode_exr_to_linear_rgb(&huge_header),
        Err(PhotoEncodeError::Exr(_))
    ));
}

#[test]
fn exr_handles_negative_data_window_origin_and_subnormals() {
    let neg_w = 11_usize;
    let neg_h = 8_usize;
    let neg_layer = Layer::new(
        (neg_w, neg_h),
        LayerAttributes::default().with_position(Vec2(-5, -3)),
        Encoding::SMALL_LOSSLESS,
        SpecificChannels::rgb(|Vec2(col, row)| {
            let r = f32::from(u16::try_from(col).expect("neg col fits u16")) * 0.25 - 0.5;
            let g = f32::from(u16::try_from(row).expect("neg row fits u16")) * 0.5;
            let b = 4.0 + r + g;
            (r, g, b)
        }),
    );
    let mut neg_buf = Cursor::new(Vec::new());
    Image::from_layer(neg_layer)
        .write()
        .non_parallel()
        .to_buffered(&mut neg_buf)
        .expect("write negative-origin EXR");
    let dec_neg = decode_exr_to_linear_rgb(&neg_buf.into_inner()).expect("decode negative-origin");
    assert_eq!((dec_neg.width, dec_neg.height), (11, 8));
    assert_eq!(dec_neg.pixels_linear_rgb[0], [-0.5, 0.0, 3.5]);
    assert_eq!(
        dec_neg.pixels_linear_rgb[neg_w * neg_h - 1],
        [2.0, 3.5, 9.5]
    );

    let subnormal_pos = f32::MIN_POSITIVE * 0.5;
    let subnormal_neg = -subnormal_pos;
    let tiny_pixels = [
        [subnormal_pos, subnormal_neg, -0.0_f32],
        [1.0e-40_f32, -1.0e-40_f32, 0.0_f32],
    ];
    let sub_f32 = encode_linear_rgb_exr(
        &tiny_pixels,
        2,
        1,
        ExrSampleFormat::Float32,
        ExrCompressionMode::Uncompressed,
        None,
    )
    .expect("encode Float32 subnormals");
    let dec_sub_f32 = decode_exr_to_linear_rgb(&sub_f32).expect("decode Float32 subnormals");
    assert_eq!(
        dec_sub_f32.pixels_linear_rgb[0][0].to_bits(),
        subnormal_pos.to_bits()
    );
    assert_eq!(
        dec_sub_f32.pixels_linear_rgb[0][1].to_bits(),
        subnormal_neg.to_bits()
    );
    assert_eq!(
        dec_sub_f32.pixels_linear_rgb[0][2].to_bits(),
        (-0.0_f32).to_bits()
    );
    let sub_f16 = encode_linear_rgb_exr(
        &tiny_pixels,
        2,
        1,
        ExrSampleFormat::Half16,
        ExrCompressionMode::Piz,
        None,
    )
    .expect("encode Half16 subnormals");
    let dec_sub_f16 = decode_exr_to_linear_rgb(&sub_f16).expect("decode Half16 subnormals");
    assert!(
        dec_sub_f16
            .pixels_linear_rgb
            .iter()
            .all(|px| px.iter().all(|v| v.is_finite()))
    );
}

#[test]
fn exr_handles_parallel_256x256_and_multipart_z_plus_rgb() {
    let par_side = 256_u32;
    let par_pixels = build_hdr_signed_scene(par_side, par_side);
    let par_bytes = encode_linear_rgb_exr(
        &par_pixels,
        par_side,
        par_side,
        ExrSampleFormat::Float32,
        ExrCompressionMode::Zip16,
        Some(ExrChromaticities::DISPLAY_P3_D65),
    )
    .expect("parallel 256x256 Float32 Zip16 encode");
    let dec_par = decode_exr_to_linear_rgb(&par_bytes).expect("parallel 256x256 decode");
    assert_eq!((dec_par.width, dec_par.height), (par_side, par_side));
    assert_eq!(
        dec_par.chromaticities,
        Some(ExrChromaticities::DISPLAY_P3_D65)
    );
    assert_eq!(dec_par.pixels_linear_rgb.len(), par_pixels.len());
    assert_eq!(dec_par.pixels_linear_rgb[0], par_pixels[0]);
    assert_eq!(dec_par.pixels_linear_rgb[4], par_pixels[4]);
    assert_eq!(
        dec_par.pixels_linear_rgb[par_pixels.len() - 1],
        par_pixels[par_pixels.len() - 1]
    );

    let depth_layer = Layer::new(
        (4, 3),
        LayerAttributes::named("depth"),
        Encoding::UNCOMPRESSED,
        AnyChannels::sort(SmallVec::from_vec(vec![AnyChannel::new(
            Text::from("Z"),
            FlatSamples::F32(vec![10.0; 12]),
        )])),
    );
    let beauty_layer = Layer::new(
        (4, 3),
        LayerAttributes::named("beauty"),
        Encoding::SMALL_LOSSLESS,
        AnyChannels::sort(SmallVec::from_vec(vec![
            AnyChannel::new(Text::from("R"), FlatSamples::F32(vec![2.5; 12])),
            AnyChannel::new(Text::from("G"), FlatSamples::F32(vec![-0.25; 12])),
            AnyChannel::new(Text::from("B"), FlatSamples::F32(vec![7.75; 12])),
        ])),
    );
    let multi_img = Image::from_layers(
        ImageAttributes::new(IntegerBounds::from_dimensions((4, 3))),
        SmallVec::from_vec(vec![depth_layer, beauty_layer]),
    );
    let mut multi_buf = Cursor::new(Vec::new());
    multi_img
        .write()
        .non_parallel()
        .to_buffered(&mut multi_buf)
        .expect("write multi-part Z+RGB EXR");
    let dec_multi =
        decode_exr_to_linear_rgb(&multi_buf.into_inner()).expect("decode multi-part Z+RGB EXR");
    assert_eq!((dec_multi.width, dec_multi.height), (4, 3));
    assert_eq!(dec_multi.pixels_linear_rgb.len(), 12);
    let expected_bits = [2.5_f32, -0.25, 7.75].map(f32::to_bits);
    assert!(
        dec_multi
            .pixels_linear_rgb
            .iter()
            .all(|px| px.map(f32::to_bits) == expected_bits)
    );
}

#[test]
fn exr_prescan_blocks_compressed_6400x6400_and_multipart_oom_bombs() {
    for comp in [1_u8, 3_u8, 4_u8] {
        let bomb_zero_payload = craft_raw_tiled_y_half_exr(6_400, 6_400, 6_400, 6_400, 0, comp);
        assert!(bomb_zero_payload.len() < 400);
        assert!(decode_exr_to_linear_rgb(&bomb_zero_payload).is_err());

        let mut bomb_bogus_off = bomb_zero_payload.clone();
        let off_start = bomb_bogus_off.len() - 8;
        bomb_bogus_off[off_start..].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(decode_exr_to_linear_rgb(&bomb_bogus_off).is_err());

        // 2048x2048 Y HALF single-tile (8 MiB == MAX_EXR_TILE_BYTES): empty / tiny garbage chunk.
        let bomb_2k = craft_raw_tiled_y_half_exr(2_048, 2_048, 2_048, 2_048, 0, comp);
        assert!(decode_exr_to_linear_rgb(&bomb_2k).is_err());
        let mut bomb_2k_tiny_chunk = bomb_2k;
        bomb_2k_tiny_chunk.extend_from_slice(&[0_u8; 16]);
        bomb_2k_tiny_chunk.extend_from_slice(&16_i32.to_le_bytes());
        bomb_2k_tiny_chunk.extend_from_slice(&[0xAB_u8; 16]);
        assert!(matches!(
            decode_exr_to_linear_rgb(&bomb_2k_tiny_chunk),
            Err(PhotoEncodeError::Exr(_))
        ));
    }

    let mut mp = Vec::new();
    mp.extend_from_slice(&EXR_MAGIC_BYTES);
    let mp_flags: u32 = 2 | (1 << 12);
    mp.extend_from_slice(&mp_flags.to_le_bytes());
    let z_ch = single_channel_chlist(b"Z", 2);
    let y_ch = single_channel_chlist(b"Y", 1);
    push_raw_part_header(&mut mp, Some(b"depth"), &z_ch, (4, 4), None, 3, None);
    push_raw_part_header(
        &mut mp,
        Some(b"beauty"),
        &y_ch,
        (2_048, 2_048),
        Some((2_048, 2_048)),
        3,
        None,
    );
    mp.push(0);
    let past_eof = u64::try_from(mp.len() + 16).expect("offset fits u64");
    mp.extend_from_slice(&past_eof.to_le_bytes());
    mp.extend_from_slice(&past_eof.to_le_bytes());
    assert!(mp.len() < 900);
    assert!(matches!(
        decode_exr_to_linear_rgb(&mp),
        Err(PhotoEncodeError::Exr(_))
    ));
}

#[test]
fn exr_prescan_blocks_oversized_single_tile_and_truncated_preview_attribute() {
    // 1a. Single-tile 4096x4096 RGB FLOAT (192 MiB > 8 MiB MAX_EXR_TILE_BYTES) -> DimensionsTooLarge.
    let mut rgb_ch = Vec::new();
    for ch_name in [b"B".as_slice(), b"G".as_slice(), b"R".as_slice()] {
        rgb_ch.extend_from_slice(ch_name);
        rgb_ch.push(0);
        rgb_ch.extend_from_slice(&2_i32.to_le_bytes());
        rgb_ch.push(0);
        rgb_ch.extend_from_slice(&[0_u8; 3]);
        rgb_ch.extend_from_slice(&1_i32.to_le_bytes());
        rgb_ch.extend_from_slice(&1_i32.to_le_bytes());
    }
    rgb_ch.push(0);
    let mut giant_tile = Vec::new();
    giant_tile.extend_from_slice(&EXR_MAGIC_BYTES);
    let tiled_flags: u32 = 2 | (1 << 9);
    giant_tile.extend_from_slice(&tiled_flags.to_le_bytes());
    push_raw_part_header(
        &mut giant_tile,
        None,
        &rgb_ch,
        (4_096, 4_096),
        Some((4_096, 4_096)),
        3,
        None,
    );
    assert_eq!(
        decode_exr_to_linear_rgb(&giant_tile),
        Err(PhotoEncodeError::DimensionsTooLarge {
            width: 4_096,
            height: 4_096,
        })
    );

    // 1b. Single-tile 4096x4096 Y HALF ZIP16 (32 MiB > 8 MiB MAX_EXR_TILE_BYTES) -> DimensionsTooLarge.
    let y_half_4k_tile = craft_raw_tiled_y_half_exr(4_096, 4_096, 4_096, 4_096, 0, 3);
    assert_eq!(
        decode_exr_to_linear_rgb(&y_half_4k_tile),
        Err(PhotoEncodeError::DimensionsTooLarge {
            width: 4_096,
            height: 4_096,
        })
    );

    // 2. Compact EXR with truncated 8-byte `preview` declaring 10000x10000 -> Err.
    let mut bad_preview = [0_u8; 8];
    bad_preview[0..4].copy_from_slice(&10_000_u32.to_le_bytes());
    bad_preview[4..8].copy_from_slice(&10_000_u32.to_le_bytes());
    let mut preview_bomb = Vec::new();
    preview_bomb.extend_from_slice(&EXR_MAGIC_BYTES);
    preview_bomb.extend_from_slice(&2_u32.to_le_bytes());
    let y_ch = single_channel_chlist(b"Y", 1);
    push_raw_part_header(
        &mut preview_bomb,
        None,
        &y_ch,
        (4, 4),
        None,
        3,
        Some((b"preview", b"preview", &bad_preview)),
    );
    assert!(preview_bomb.len() < 400);
    assert!(matches!(
        decode_exr_to_linear_rgb(&preview_bomb),
        Err(PhotoEncodeError::Exr(_))
    ));
}

#[test]
fn exr_blocks_duplicate_and_overlapping_chunk_offsets_while_allowing_decreasing_line_order() {
    // 1. Tiled 6400x6400 (1600x1600 tiles -> 5.12 MiB tile <= 8 MiB) repeating ONE valid ZIP16
    //    tile offset 16x -> rejected by total chunk span & strict non-overlap check!
    let tile_chunk = extract_single_zip16_y_half_chunk(1_600, 1_600, true);
    let mut dup_tiled = Vec::new();
    dup_tiled.extend_from_slice(&EXR_MAGIC_BYTES);
    let tiled_flags: u32 = 2 | (1 << 9);
    dup_tiled.extend_from_slice(&tiled_flags.to_le_bytes());
    let y_ch = single_channel_chlist(b"Y", 1);
    push_raw_part_header(
        &mut dup_tiled,
        None,
        &y_ch,
        (6_400, 6_400),
        Some((1_600, 1_600)),
        3,
        None,
    );
    let tile_chunk_off = u64::try_from(dup_tiled.len() + 16 * 8).expect("offset fits u64");
    for _ in 0..16 {
        dup_tiled.extend_from_slice(&tile_chunk_off.to_le_bytes());
    }
    dup_tiled.extend_from_slice(&tile_chunk);
    assert!(matches!(
        decode_exr_to_linear_rgb(&dup_tiled),
        Err(PhotoEncodeError::Exr(_))
    ));

    // 2. Scanline 4096x4096 Y HALF ZIP16 repeating ONE real 16-line chunk offset 256x -> Err.
    let scan_chunk = extract_single_zip16_y_half_chunk(4_096, 16, false);
    let mut dup_scan = Vec::new();
    dup_scan.extend_from_slice(&EXR_MAGIC_BYTES);
    dup_scan.extend_from_slice(&2_u32.to_le_bytes());
    push_raw_part_header(&mut dup_scan, None, &y_ch, (4_096, 4_096), None, 3, None);
    let scan_chunk_off = u64::try_from(dup_scan.len() + 256 * 8).expect("offset fits u64");
    for _ in 0..256 {
        dup_scan.extend_from_slice(&scan_chunk_off.to_le_bytes());
    }
    dup_scan.extend_from_slice(&scan_chunk);
    assert!(matches!(
        decode_exr_to_linear_rgb(&dup_scan),
        Err(PhotoEncodeError::Exr(_))
    ));

    // 3. Tiny overlapping offset where cumulative span <= file_len (padded tail) -> Err.
    let mut tiny_overlap = Vec::new();
    tiny_overlap.extend_from_slice(&EXR_MAGIC_BYTES);
    tiny_overlap.extend_from_slice(&2_u32.to_le_bytes());
    push_raw_part_header(&mut tiny_overlap, None, &y_ch, (4, 2), None, 0, None);
    let shared_off = u64::try_from(tiny_overlap.len() + 2 * 8).expect("offset fits u64");
    tiny_overlap.extend_from_slice(&shared_off.to_le_bytes());
    tiny_overlap.extend_from_slice(&shared_off.to_le_bytes());
    // Write 1 valid uncompressed 4-px Y HALF scanline (8-byte hdr + 8-byte data) + 64 B padding.
    tiny_overlap.extend_from_slice(&0_i32.to_le_bytes());
    tiny_overlap.extend_from_slice(&8_i32.to_le_bytes());
    tiny_overlap.extend_from_slice(&[0_u8; 8]);
    tiny_overlap.extend_from_slice(&[0_u8; 64]);
    assert!(matches!(
        decode_exr_to_linear_rgb(&tiny_overlap),
        Err(PhotoEncodeError::Exr(_))
    ));

    // 4. Valid `LineOrder::Decreasing` EXR (non-monotonic but disjoint spans) decodes cleanly!
    for compression in [Compression::Uncompressed, Compression::ZIP16] {
        let dec_img = Image::from_encoded_channels(
            (TEST_W as usize, TEST_H as usize),
            Encoding {
                compression,
                blocks: Blocks::ScanLines,
                line_order: LineOrder::Decreasing,
            },
            SpecificChannels::rgb(|Vec2(col, row)| {
                let c = f32::from(u16::try_from(col).expect("col fits u16"));
                let r = f32::from(u16::try_from(row).expect("row fits u16"));
                (c * 0.5, r * 0.25, 2.0 + c - r)
            }),
        );
        let mut raw = Cursor::new(Vec::new());
        dec_img
            .write()
            .non_parallel()
            .to_buffered(&mut raw)
            .expect("write LineOrder::Decreasing EXR");
        let decoded =
            decode_exr_to_linear_rgb(&raw.into_inner()).expect("decode LineOrder::Decreasing EXR");
        assert_eq!((decoded.width, decoded.height), (TEST_W, TEST_H));
        assert_eq!(decoded.pixels_linear_rgb[0], [0.0, 0.0, 2.0]);
        assert_eq!(
            decoded.pixels_linear_rgb[(TEST_W as usize) * (TEST_H as usize) - 1],
            [9.0, 3.0, 8.0]
        );
    }
}

#[test]
fn exr_blocks_dwaa_dwab_and_htj2k_without_panicking_or_allocating() {
    let cases = [
        // DWAA (8) scanline with 128 MiB unknown_uncompressed_size
        craft_dwa_or_htj2k_exr(8, false, 128 * 1024 * 1024, 0),
        // DWAA (8) scanline with dc_count = i64::MAX (panicked upstream `exr 1.74.3`!)
        craft_dwa_or_htj2k_exr(8, false, 0, i64::MAX),
        // DWAB (9) scanline with i64::MAX unknown_uncompressed_size
        craft_dwa_or_htj2k_exr(9, false, i64::MAX, i64::MAX),
        // Tiled DWAA (8) (previously bypassed scanline-only comp_code check!)
        craft_dwa_or_htj2k_exr(8, true, 128 * 1024 * 1024, i64::MAX),
        // HTJ2K256 (10) & HTJ2K32 (11), scanline and tiled
        craft_dwa_or_htj2k_exr(10, false, 0, 0),
        craft_dwa_or_htj2k_exr(11, true, 0, 0),
    ];
    for payload in &cases {
        assert!(matches!(
            decode_exr_to_linear_rgb(payload),
            Err(PhotoEncodeError::Exr(_))
        ));
    }
}

#[test]
fn exr_all_zero_and_512x512_tiled_and_scanline_roundtrips_succeed() {
    let modes = [
        Compression::Uncompressed,
        Compression::RLE,
        Compression::ZIP1,
        Compression::ZIP16,
        Compression::PIZ,
        Compression::PXR24,
        Compression::B44,
        Compression::B44A,
    ];
    for &(w, h) in &[
        (1_usize, 1_usize),
        (17_usize, 19_usize),
        (256_usize, 256_usize),
    ] {
        for compression in modes {
            let img = Image::from_encoded_channels(
                (w, h),
                Encoding {
                    compression,
                    blocks: Blocks::ScanLines,
                    line_order: LineOrder::Increasing,
                },
                SpecificChannels::rgb(|_| (f16::ZERO, f16::ZERO, f16::ZERO)),
            );
            let mut raw = Cursor::new(Vec::new());
            img.write()
                .non_parallel()
                .to_buffered(&mut raw)
                .expect("write all-zero EXR");
            let decoded = decode_exr_to_linear_rgb(&raw.into_inner()).unwrap_or_else(|err| {
                panic!("all-zero {w}x{h} {compression:?} must decode cleanly: {err}")
            });
            assert_eq!(decoded.pixels_linear_rgb.len(), w * h);
            let zero_bits = [0.0_f32; 3].map(f32::to_bits);
            assert!(
                decoded
                    .pixels_linear_rgb
                    .iter()
                    .all(|px| px.map(f32::to_bits) == zero_bits),
                "all-zero {w}x{h} {compression:?} had non-zero pixel"
            );
        }
    }

    // Valid 512x512 tiled (256x256 tiles) & scanline round-trips stay cleanly inside 8 MiB tile cap.
    let side = 512_usize;
    for blocks in [Blocks::Tiles(Vec2(256, 256)), Blocks::ScanLines] {
        let img = Image::from_encoded_channels(
            (side, side),
            Encoding {
                compression: Compression::ZIP16,
                blocks,
                line_order: LineOrder::Increasing,
            },
            SpecificChannels::rgb(|Vec2(col, row)| {
                let c = f32::from(u16::try_from(col).expect("col fits u16")) / 512.0;
                let r = f32::from(u16::try_from(row).expect("row fits u16")) / 512.0;
                (c * 4.0, r * 2.0, 0.5)
            }),
        );
        let mut raw = Cursor::new(Vec::new());
        img.write()
            .to_buffered(&mut raw)
            .expect("write 512x512 ZIP16 EXR");
        let decoded = decode_exr_to_linear_rgb(&raw.into_inner()).expect("decode 512x512 EXR");
        assert_eq!((decoded.width, decoded.height), (512, 512));
        assert_eq!(decoded.pixels_linear_rgb[0], [0.0, 0.0, 0.5]);
        assert!(
            (decoded.pixels_linear_rgb[side * side - 1][0] - (511.0 / 512.0) * 4.0).abs() < 1e-5
        );
    }
}

#[test]
fn exr_rejects_deep_flag_parser_differential_and_deep_part_types() {
    // 1. Single-part 6400x6400 Y HALF ZIP16 with version_flags = 2 | (1 << 11) and no `type` attr.
    let diff_bomb = craft_deep_flag_parser_differential_exr();
    assert!(matches!(
        decode_exr_to_linear_rgb(&diff_bomb),
        Err(PhotoEncodeError::Exr(_))
    ));

    // 2. Multi-part with deep flag or explicit `deepscanline` / `deeptile` part type.
    for (deep_flag, part_type) in [
        (true, b"scanlineimage".as_slice()),
        (false, b"deepscanline".as_slice()),
        (false, b"deeptile".as_slice()),
        (true, b"deeptile".as_slice()),
    ] {
        let deep_mp = craft_deep_multipart_exr(deep_flag, part_type);
        assert!(matches!(
            decode_exr_to_linear_rgb(&deep_mp),
            Err(PhotoEncodeError::Exr(_))
        ));
    }
}

#[test]
fn exr_blocks_rle_overshoot_bombs_before_upstream_unpack_expansion() {
    // 1. 512x512 Y HALF single-tile RLE (524,288 B expected) with misaligned `[126, 0]` + `[127, 0]`
    //    overshoot tokens (`> 524,288 B`, would expand 64x in upstream `exr 1.74.3`).
    let rle_bomb_512 = craft_rle_overshoot_tile_exr(512, 1, 1, 2_048);
    assert!(matches!(
        decode_exr_to_linear_rgb(&rle_bomb_512),
        Err(PhotoEncodeError::Exr(_))
    ));

    // 2. 128x128 64-channel FLOAT single-tile RLE (4 MiB expected, non-parallel!) with overshoot.
    let rle_bomb_64ch = craft_rle_overshoot_tile_exr(128, 64, 2, 16_384);
    assert!(matches!(
        decode_exr_to_linear_rgb(&rle_bomb_64ch),
        Err(PhotoEncodeError::Exr(_))
    ));
}

#[test]
fn exr_valid_rle_scanline_and_tiled_singular_mip_rip_roundtrip_cleanly() {
    // 1. Scanline RLE: 1x1, odd 17x19, 256x256 random incompressible (raw fallback) + all-zero.
    for &(w, h, incompressible) in &[
        (1_usize, 1_usize, false),
        (17_usize, 19_usize, false),
        (256_usize, 256_usize, true),
        (256_usize, 256_usize, false),
    ] {
        let img = Image::from_encoded_channels(
            (w, h),
            Encoding {
                compression: Compression::RLE,
                blocks: Blocks::ScanLines,
                line_order: LineOrder::Increasing,
            },
            SpecificChannels::rgb(|Vec2(col, row): Vec2<usize>| {
                if incompressible {
                    // Deterministic high-entropy floats that do not shrink under RLE (raw fallback).
                    let h32 = u32::try_from(
                        (col.wrapping_mul(2_654_435_761) ^ row.wrapping_mul(2_246_822_519))
                            & 0xFFFF_FFFF,
                    )
                    .expect("masked hash fits u32");
                    let r = f32::from(u16::try_from(h32 & 0xFFFF).expect("16-bit")) * 0.001;
                    let g = f32::from(u16::try_from((h32 >> 16) & 0xFFFF).expect("16-bit")) * 0.001;
                    let b = r * 0.5 + g * 0.25 + 0.125;
                    (r, g, b)
                } else {
                    (0.0_f32, 0.0_f32, 0.0_f32)
                }
            }),
        );
        let mut raw = Cursor::new(Vec::new());
        img.write()
            .non_parallel()
            .to_buffered(&mut raw)
            .expect("write valid scanline RLE EXR");
        let decoded = decode_exr_to_linear_rgb(&raw.into_inner()).expect("decode scanline RLE EXR");
        assert_eq!((decoded.width as usize, decoded.height as usize), (w, h));
        assert_eq!(decoded.pixels_linear_rgb.len(), w * h);
    }

    // 2. Tiled RLE Singular (odd 13x19 with 4x4 tiles -> partial edge tiles!).
    let singular_tile = Image::from_encoded_channels(
        (13, 19),
        Encoding {
            compression: Compression::RLE,
            blocks: Blocks::Tiles(Vec2(4, 4)),
            line_order: LineOrder::Unspecified,
        },
        SpecificChannels::rgb(|Vec2(col, row)| {
            let r = f32::from(u16::try_from(col).expect("col fits u16")) * 0.125;
            let g = f32::from(u16::try_from(row).expect("row fits u16")) * 0.25;
            (r, g, 3.0)
        }),
    );
    let mut sing_buf = Cursor::new(Vec::new());
    singular_tile
        .write()
        .non_parallel()
        .to_buffered(&mut sing_buf)
        .expect("write singular tiled RLE EXR");
    let dec_sing = decode_exr_to_linear_rgb(&sing_buf.into_inner()).expect("decode singular RLE");
    assert_eq!((dec_sing.width, dec_sing.height), (13, 19));
    assert_eq!(dec_sing.pixels_linear_rgb[0], [0.0, 0.0, 3.0]);
    assert_eq!(dec_sing.pixels_linear_rgb[13 * 19 - 1], [1.5, 4.5, 3.0]);

    // 3. Tiled RLE MipMap & RipMap on odd 13x19 dims with both RoundingMode::Down and Up.
    let expected_bits = [1.5_f32, -0.25, 4.25].map(f32::to_bits);
    for ripmap in [false, true] {
        for rounding in [RoundingMode::Down, RoundingMode::Up] {
            let raw = encode_rle_mip_or_rip_exr(13, 19, 4, ripmap, rounding);
            let decoded = decode_exr_to_linear_rgb(&raw).expect("decode odd RLE MipMap/RipMap EXR");
            assert_eq!((decoded.width, decoded.height), (13, 19));
            assert!(
                decoded
                    .pixels_linear_rgb
                    .iter()
                    .all(|px| px.map(f32::to_bits) == expected_bits)
            );
        }
    }
}

#[test]
fn exr_blocks_short_seek_desync_gaps_and_multipart_14b_desync_while_allowing_decreasing_1x2() {
    // 1. Single-part 12-byte gap before Chunk 0, before Chunk 1, or both -> blocked before exr!
    for &(gap0, gap1) in &[(12_usize, 0_usize), (0, 12), (12, 12)] {
        let desync = craft_single_part_short_seek_gap_rle_exr(gap0, gap1);
        assert!(matches!(
            decode_exr_to_linear_rgb(&desync),
            Err(PhotoEncodeError::Exr(_))
        ));
    }

    // 2. Zero-gap, zero-trailing-byte 2-part (14 B Part 0) and 3-part (14 B + 18 B) desync -> Err.
    for three_parts in [false, true] {
        let multipart_desync = craft_multipart_14b_zero_gap_desync_exr(three_parts);
        assert!(matches!(
            decode_exr_to_linear_rgb(&multipart_desync),
            Err(PhotoEncodeError::Exr(_))
        ));
    }

    // 3. Valid `LineOrder::Decreasing` 1x2 Y HALF (`10`-byte chunks, sorted `delta == 0`) -> Ok!
    let valid_dec = encode_valid_decreasing_1x2_y_half_exr();
    let decoded = decode_exr_to_linear_rgb(&valid_dec).expect("decode decreasing 1x2 Y HALF EXR");
    assert_eq!((decoded.width, decoded.height), (1, 2));
    assert_eq!(
        decoded.pixels_linear_rgb,
        vec![[1.25, 1.25, 1.25], [3.5, 3.5, 3.5]]
    );
}

#[test]
fn exr_blocks_non_rle_oob_tile_coords_and_piz_bit_count_overflow() {
    let bad_tile = craft_non_rle_bad_tile_coord_exr();
    assert!(matches!(
        decode_exr_to_linear_rgb(&bad_tile),
        Err(PhotoEncodeError::Exr(_))
    ));

    let bad_piz = craft_piz_overflow_bit_count_exr();
    assert!(matches!(
        decode_exr_to_linear_rgb(&bad_piz),
        Err(PhotoEncodeError::Exr(_))
    ));

    s79_6c_exr_test_support::assert_blocks_misaligned_scanline_and_inverted_piz_huffman();
}
