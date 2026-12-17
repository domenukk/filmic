//! Behavioral & oracle verification suite for Track S79.6a (`img-codecs`):
//! 1. ICC v4 Display P3 / sRGB / Linear Rec.2020 `rTRC`/`gTRC`/`bTRC` & `moxcms` transform linking.
//! 2. WebP `quality = 100` lossless `VP8L` 0-LSB highlight gradient fidelity.
//! 3. Pure-Rust `.pfm` (PF/Pf, LE/BE), Radiance `.hdr` (RLE/flat, `f32x8` SIMD vs scalar parity),
//!    IEEE-754 `f32` HDR TIFF, and `f16` PQ / `f32` Linear lossless HDR JPEG XL I/O.

#![cfg(all(feature = "icc", feature = "webp", feature = "tiff", feature = "jxl"))]

use std::io::Cursor;

use img_codecs::{
    DISPLAY_P3_ICC_PROFILE, DISPLAY_P3_TO_SRGB, DetectedIccColorSpace, DisplayP3TransferCurve,
    ICC_BRADFORD_D65_TO_D50, ICC_SRGB_D50_COLORANTS, IccMatrixShaperSpec, IccTransferCurve,
    JxlHdrEncoding, JxlMetadata, OutputColorSpace, PfmColorType, PfmEndianness,
    PhotoDeliveryFormat, PhotoEncodeError, PhotoEncodeRequest, PhotoMetadataPayloads, Rgb8Image,
    Rgb16Image, SRGB_ICC_PROFILE, WEBP_LOSSLESS_QUALITY_THRESHOLD, WebpMetadata,
    build_display_p3_icc_v4, build_linear_rec2020_icc_v4, build_rgb_matrix_shaper_icc_v4,
    build_srgb_icc_v4, classify_icc_color_space, decode_jxl_to_linear_rec2020, decode_pfm,
    decode_radiance_hdr, decode_tiff_to_linear_rec2020, detect_embedded_display_p3_profile,
    encode_linear_rec2020_jxl_hdr, encode_linear_rec2020_tiff_f32, encode_pfm_grayscale,
    encode_pfm_rgb, encode_pfm_rgb_with_endianness, encode_radiance_hdr, encode_rgb8_photo,
    encode_rgb8_png, encode_rgb16_tiff, extract_png_icc_profile, extract_tiff_icc_profile,
    extract_webp_exif_tiff, extract_webp_xmp_packet, iec_61966_2_1_eotf, iec_61966_2_1_oetf,
    quantize_linear_rec2020_to_rgb16, rgbe_decode_pixel_scalar, rgbe_decode_row_simd,
    rgbe_encode_pixel_scalar, rgbe_encode_row_simd, transform_icc_rgb_f32_to_linear_rec2020,
    wrap_webp_extended_container,
};

const ICC_HEADER_BYTES: usize = 128;
const ICC_TAG_ENTRY_BYTES: usize = 12;
const ICC_PARA_TYPE_3_BYTES: u32 = 32;
const ICC_LINK_TOLERANCE: f32 = 1.0e-4;
/// `moxcms::ColorProfile::new_srgb()` derives D50/D65 via `white_point_from_temperature(5003/6504)`
/// rather than exact CIE D65 `(0.3127, 0.3290)` + ICC.1:2022 D50 (`0x0000f6d6, 0x00010000, 0x0000d32d`),
/// introducing up to `~3e-4` offset relative to spec-exact ICC v4 profiles.
const MOXCMS_BUILTIN_D50_TOLERANCE: f32 = 5.0e-4;
const HDR_TIFF_TOLERANCE: f32 = 1.0e-5;
const RGBE_SHARED_EXP_HALF_LSB: f32 = 1.0 / 256.0;
const PQ_JXL_REL_TOLERANCE: f32 = 0.08;
const ODD_WIDTH: u32 = 13;
const ODD_HEIGHT: u32 = 9;
const RLE_HDR_WIDTH: u32 = 19;
const RLE_HDR_HEIGHT: u32 = 11;
const FLAT_HDR_WIDTH: u32 = 5;
const FLAT_HDR_HEIGHT: u32 = 7;
const SIMD_PARITY_LEN: usize = 29;
const WEBP_GRADIENT_W: u32 = 32;
const WEBP_GRADIENT_H: u32 = 16;
const WEBP_LOSSY_QUALITY: u8 = 85;
const JXL_PQ_QUALITY: u8 = 98;
const JXL_LOSSLESS_QUALITY: u8 = 100;

fn parse_icc_tag_table(icc: &[u8]) -> Vec<([u8; 4], u32, u32)> {
    let count = u32::from_be_bytes([icc[128], icc[129], icc[130], icc[131]]) as usize;
    let mut tags = Vec::with_capacity(count);
    for i in 0..count {
        let off = ICC_HEADER_BYTES + 4 + i * ICC_TAG_ENTRY_BYTES;
        let sig = [icc[off], icc[off + 1], icc[off + 2], icc[off + 3]];
        let data_off = u32::from_be_bytes([icc[off + 4], icc[off + 5], icc[off + 6], icc[off + 7]]);
        let data_sz =
            u32::from_be_bytes([icc[off + 8], icc[off + 9], icc[off + 10], icc[off + 11]]);
        tags.push((sig, data_off, data_sz));
    }
    tags
}

#[test]
fn icc_v4_profiles_contain_mandatory_trc_tags_and_link_directly_in_moxcms() {
    // Embedded binaries must match our clean-room ICC v4 builder byte-for-byte.
    assert_eq!(DISPLAY_P3_ICC_PROFILE, build_display_p3_icc_v4().as_slice());
    assert_eq!(SRGB_ICC_PROFILE, build_srgb_icc_v4().as_slice());

    for (label, icc) in [
        ("Display P3", DISPLAY_P3_ICC_PROFILE),
        ("sRGB", SRGB_ICC_PROFILE),
    ] {
        let declared_len = u32::from_be_bytes([icc[0], icc[1], icc[2], icc[3]]) as usize;
        assert_eq!(declared_len, icc.len(), "{label} header size mismatch");
        assert_eq!(
            icc.len() % 4,
            0,
            "{label} profile size must be 4-byte aligned"
        );
        let tags = parse_icc_tag_table(icc);
        let find = |sig: &[u8; 4]| tags.iter().find(|(s, _, _)| s == sig).copied();
        let (_, r_off, r_sz) = find(b"rTRC").expect("missing rTRC");
        let (_, g_off, g_sz) = find(b"gTRC").expect("missing gTRC");
        let (_, b_off, b_sz) = find(b"bTRC").expect("missing bTRC");
        assert_eq!(
            (r_off, r_sz),
            (g_off, g_sz),
            "{label} rTRC/gTRC must share offset"
        );
        assert_eq!(
            (r_off, r_sz),
            (b_off, b_sz),
            "{label} rTRC/bTRC must share offset"
        );
        assert_eq!(
            r_sz, ICC_PARA_TYPE_3_BYTES,
            "{label} para type 3 must be 32 B"
        );
        for (_, off, _) in &tags {
            assert_eq!(off % 4, 0, "{label} tag offset {off} not 4-byte aligned");
        }
        let para = &icc[r_off as usize..(r_off + r_sz) as usize];
        assert_eq!(&para[..4], b"para");
        assert_eq!(u16::from_be_bytes([para[8], para[9]]), 3);
    }

    // Detection and classification still work cleanly on embedded profiles.
    assert_eq!(
        detect_embedded_display_p3_profile(DISPLAY_P3_ICC_PROFILE),
        Some(DisplayP3TransferCurve::SrgbPiecewise)
    );
    assert_eq!(detect_embedded_display_p3_profile(SRGB_ICC_PROFILE), None);
    assert_eq!(
        classify_icc_color_space(DISPLAY_P3_ICC_PROFILE, None).unwrap(),
        DetectedIccColorSpace::DisplayP3
    );
    assert_eq!(
        classify_icc_color_space(SRGB_ICC_PROFILE, None).unwrap(),
        DetectedIccColorSpace::Srgb
    );
}

#[test]
fn icc_v4_profiles_link_directly_in_moxcms_with_sub_1e4_accuracy() {
    // Direct moxcms linking (bypassing any fallback): must succeed for both 8-bit and f32!
    let p3 = moxcms::ColorProfile::new_from_slice(DISPLAY_P3_ICC_PROFILE).unwrap();
    let srgb = moxcms::ColorProfile::new_from_slice(SRGB_ICC_PROFILE).unwrap();
    let ref_srgb = moxcms::ColorProfile::new_srgb();
    assert!(p3.red_trc.is_some() && p3.green_trc.is_some() && p3.blue_trc.is_some());
    assert!(srgb.red_trc.is_some() && srgb.green_trc.is_some() && srgb.blue_trc.is_some());

    let xform_8 = p3
        .create_transform_8bit(
            moxcms::Layout::Rgb,
            &srgb,
            moxcms::Layout::Rgb,
            moxcms::TransformOptions::default(),
        )
        .expect("moxcms 8-bit Display P3 -> sRGB transform must link");
    let mut dst8 = [0_u8; 9];
    xform_8
        .transform(&[0, 0, 0, 128, 128, 128, 255, 255, 255], &mut dst8)
        .unwrap();
    assert_eq!(dst8, [0, 0, 0, 128, 128, 128, 255, 255, 255]);

    // Verify chromaticity + TRC accuracy < 1e-4 against analytical Display P3 -> sRGB matrix!
    let f32_opts = moxcms::TransformOptions {
        prefer_fixed_point: false,
        ..moxcms::TransformOptions::default()
    };
    let xform_f32 = p3
        .create_transform_f32(moxcms::Layout::Rgb, &srgb, moxcms::Layout::Rgb, f32_opts)
        .expect("moxcms f32 Display P3 -> sRGB transform must link");
    let xform_ref = p3
        .create_transform_f32(
            moxcms::Layout::Rgb,
            &ref_srgb,
            moxcms::Layout::Rgb,
            f32_opts,
        )
        .expect("moxcms f32 Display P3 -> built-in sRGB transform must link");
    let patches: &[[f32; 3]] = &[
        [0.0, 0.0, 0.0],
        [0.5, 0.5, 0.5],
        [1.0, 1.0, 1.0],
        [0.75, 0.45, 0.35],
        [0.35, 0.65, 0.80],
    ];
    for &p3_rgb in patches {
        let mut got = [0.0_f32; 3];
        let mut got_ref = [0.0_f32; 3];
        xform_f32.transform(&p3_rgb, &mut got).unwrap();
        xform_ref.transform(&p3_rgb, &mut got_ref).unwrap();
        let lin_p3 = p3_rgb.map(iec_61966_2_1_eotf);
        let exp: [f32; 3] = std::array::from_fn(|r| {
            let v = DISPLAY_P3_TO_SRGB[r][0] * lin_p3[0]
                + DISPLAY_P3_TO_SRGB[r][1] * lin_p3[1]
                + DISPLAY_P3_TO_SRGB[r][2] * lin_p3[2];
            iec_61966_2_1_oetf(v.clamp(0.0, 1.0))
        });
        for ch in 0..3 {
            assert!(
                (got[ch] - exp[ch]).abs() < ICC_LINK_TOLERANCE,
                "p3->srgb patch={p3_rgb:?} ch={ch}: got={} exp={}",
                got[ch],
                exp[ch]
            );
            assert!(
                (got_ref[ch] - exp[ch]).abs() < MOXCMS_BUILTIN_D50_TOLERANCE,
                "p3->ref_srgb patch={p3_rgb:?} ch={ch}: got={} exp={}",
                got_ref[ch],
                exp[ch]
            );
        }
    }

    // Linear Rec.2020 ICC v4 profile preserves unbounded HDR (> 1.0) through ICC CMM!
    let lin_rec2020_icc = build_linear_rec2020_icc_v4();
    assert_eq!(
        classify_icc_color_space(&lin_rec2020_icc, None).unwrap(),
        DetectedIccColorSpace::Rec2020
    );
    let hdr_in = [0.0_f32, 0.18, 1.0, 4.5, 16.25, 58.0];
    let (hdr_out, space) =
        transform_icc_rgb_f32_to_linear_rec2020(&hdr_in, &lin_rec2020_icc).unwrap();
    assert_eq!(space, DetectedIccColorSpace::Rec2020);
    assert!((hdr_out[1][0] - 4.5).abs() < HDR_TIFF_TOLERANCE);
    assert!((hdr_out[1][1] - 16.25).abs() < HDR_TIFF_TOLERANCE);
    assert!((hdr_out[1][2] - 58.0).abs() < HDR_TIFF_TOLERANCE);
}

#[test]
fn webp_quality_100_routes_to_lossless_vp8l_preserving_subtle_highlight_gradient() {
    assert_eq!(WEBP_LOSSLESS_QUALITY_THRESHOLD, 100);
    // Construct a subtle ~2.3 LSB highlight ramp (values 248..=253) that lossy VP8 flattens.
    let mut pixels = Vec::with_capacity((WEBP_GRADIENT_W * WEBP_GRADIENT_H * 3) as usize);
    for y in 0..WEBP_GRADIENT_H {
        for x in 0..WEBP_GRADIENT_W {
            let base = if x < WEBP_GRADIENT_W / 2 {
                249_u8
            } else {
                251_u8 + u8::from((x + y).is_multiple_of(3))
            };
            pixels.extend_from_slice(&[base, base.saturating_sub(1), base]);
        }
    }
    let exif_tiff = b"II*\0\x08\0\0\0\0\0\0\0\0\0";
    let xmp = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">lossless-webp</x:xmpmeta>";
    let img = Rgb8Image {
        pixels: &pixels,
        width: WEBP_GRADIENT_W,
        height: WEBP_GRADIENT_H,
    };
    let meta = PhotoMetadataPayloads {
        exif_tiff: Some(exif_tiff),
        xmp_packet: Some(xmp),
        icc_profile: Some(DISPLAY_P3_ICC_PROFILE),
    };

    let q100 = encode_rgb8_photo(
        img,
        &PhotoEncodeRequest {
            format: PhotoDeliveryFormat::Webp,
            quality: WEBP_LOSSLESS_QUALITY_THRESHOLD,
            metadata: meta,
        },
    )
    .unwrap();
    assert!(
        q100.windows(4).any(|w| w == b"VP8L"),
        "quality=100 WebP must emit a lossless VP8L bitstream"
    );
    let dec_q100 = image::load_from_memory(&q100).unwrap().to_rgb8().into_raw();
    assert_eq!(
        dec_q100, pixels,
        "quality=100 WebP must preserve every highlight pixel with exact 0-LSB fidelity"
    );
    assert_eq!(
        detect_embedded_display_p3_profile(&q100),
        Some(DisplayP3TransferCurve::SrgbPiecewise)
    );
    assert_eq!(
        extract_webp_exif_tiff(&q100).as_deref(),
        Some(exif_tiff.as_slice())
    );
    assert_eq!(
        extract_webp_xmp_packet(&q100).as_deref(),
        Some(xmp.as_slice())
    );

    // Quality < 100 remains on fast lossy VP8 on native platforms.
    let q85 = encode_rgb8_photo(
        img,
        &PhotoEncodeRequest {
            format: PhotoDeliveryFormat::Webp,
            quality: WEBP_LOSSY_QUALITY,
            metadata: meta,
        },
    )
    .unwrap();
    #[cfg(not(target_arch = "wasm32"))]
    assert!(
        q85.windows(4).any(|w| w == b"VP8 "),
        "quality < 100 on native must remain on lossy VP8"
    );
    assert_eq!(
        detect_embedded_display_p3_profile(&q85),
        Some(DisplayP3TransferCurve::SrgbPiecewise)
    );
}

#[test]
fn pfm_rgb_grayscale_endianness_hdr_negative_nan_and_corrupt_guards() {
    let px_count = (ODD_WIDTH * ODD_HEIGHT) as usize;
    let mut rgb = Vec::with_capacity(px_count);
    for i in 0..px_count {
        let t = f32::from(u16::try_from(i).unwrap());
        rgb.push([
            t * 0.25 - 2.5,
            t * 1.5,
            if i % 7 == 0 { 0.0 } else { t * 12.75 },
        ]);
    }
    // Inject NaN and ±Inf at known positions to verify sanitization.
    rgb[1] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];

    for endian in [PfmEndianness::Little, PfmEndianness::Big] {
        let encoded = encode_pfm_rgb_with_endianness(&rgb, ODD_WIDTH, ODD_HEIGHT, endian).unwrap();
        let decoded = decode_pfm(&encoded).unwrap();
        assert_eq!((decoded.width, decoded.height), (ODD_WIDTH, ODD_HEIGHT));
        assert_eq!(decoded.color_type, PfmColorType::Rgb);
        assert_eq!(decoded.endianness, endian);
        assert!((decoded.scale - 1.0).abs() < 1.0e-6);
        assert_eq!(decoded.pixels[1], [0.0, 0.0, 0.0]);
        for i in 0..px_count {
            if i == 1 {
                continue;
            }
            assert_eq!(
                decoded.pixels[i], rgb[i],
                "PFM mismatch at px {i} ({endian:?})"
            );
        }
    }

    // Convenience LE helper matches explicit LE.
    assert_eq!(
        encode_pfm_rgb(&rgb, ODD_WIDTH, ODD_HEIGHT).unwrap(),
        encode_pfm_rgb_with_endianness(&rgb, ODD_WIDTH, ODD_HEIGHT, PfmEndianness::Little).unwrap()
    );

    // Grayscale `Pf` round-trip (BE) with negative & >1.0 HDR values.
    let gray: Vec<f32> = (0..px_count)
        .map(|i| f32::from(u16::try_from(i).unwrap()) * 0.5 - 3.0)
        .collect();
    let pfm_gray = encode_pfm_grayscale(&gray, ODD_WIDTH, ODD_HEIGHT, PfmEndianness::Big).unwrap();
    let dec_gray = decode_pfm(&pfm_gray).unwrap();
    assert_eq!(dec_gray.color_type, PfmColorType::Grayscale);
    assert_eq!(dec_gray.endianness, PfmEndianness::Big);
    for (i, &g) in gray.iter().enumerate() {
        assert_eq!(dec_gray.pixels[i], [g, g, g]);
    }

    // Comment line support in PFM header.
    let mut commented = Vec::from(&b"Pf\n# comment line\n1 1\n-1.0\n"[..]);
    commented.extend_from_slice(&42.25_f32.to_le_bytes());
    let dec_comment = decode_pfm(&commented).unwrap();
    assert_eq!(dec_comment.pixels, vec![[42.25, 42.25, 42.25]]);

    // Reject corrupt / truncated / zero-scale / overflow PFM inputs.
    assert!(matches!(
        decode_pfm(b"P6\n1 1\n-1.0\n"),
        Err(PhotoEncodeError::Pfm(_))
    ));
    assert!(matches!(
        decode_pfm(b"PF\n0 4\n-1.0\n"),
        Err(PhotoEncodeError::Pfm(_))
    ));
    assert!(matches!(
        decode_pfm(b"PF\n2 2\n0.0\n"),
        Err(PhotoEncodeError::Pfm(_))
    ));
    assert!(matches!(
        decode_pfm(b"PF\n2 2\nNaN\n"),
        Err(PhotoEncodeError::Pfm(_))
    ));
    assert!(matches!(
        decode_pfm(b"PF\n2 2\n-1.0\n\0\0\0\0"),
        Err(PhotoEncodeError::Pfm(_))
    ));
    assert!(matches!(
        decode_pfm(b"PF\n65535 65535\n-1.0\n"),
        Err(PhotoEncodeError::DimensionsTooLarge { .. })
    ));
}

#[test]
fn radiance_hdr_rle_uncompressed_simd_parity_exposure_and_malformed_guards() {
    // 1. SIMD vs scalar bit-exact parity across 29 pixels (3 SIMD blocks + 5 tail).
    let test_pixels: Vec<[f32; 3]> = (0..SIMD_PARITY_LEN)
        .map(|i| match i {
            0 => [0.0, 0.0, 0.0],
            1 => [-1.5, f32::NAN, f32::INFINITY],
            2 => [1.0e-35, 0.0, 0.0],
            3 => [1.0e-20, 2.0e-20, 4.0e-20],
            4 => [1.0, 0.0, 0.0],
            5 => [0.18, 0.5, 1.0],
            6 => [4.5, 16.0, 64.0],
            7 => [1.0e12, 2.5e11, 0.0],
            8 => [1.0e38, 5.0e37, 2.0e37],
            9 => [f32::MAX, 1.0, 0.0],
            _ => {
                let s = f32::from(u16::try_from(i).unwrap()) * 0.37;
                [s, s * 2.1, s * 0.13]
            }
        })
        .collect();
    let mut simd_rgbe = vec![[0_u8; 4]; SIMD_PARITY_LEN];
    rgbe_encode_row_simd(&test_pixels, &mut simd_rgbe);
    for (i, (&px, &got)) in test_pixels.iter().zip(&simd_rgbe).enumerate() {
        assert_eq!(
            got,
            rgbe_encode_pixel_scalar(px),
            "RGBE encode SIMD mismatch at {i}"
        );
    }
    let mut simd_lin = vec![[0.0_f32; 3]; SIMD_PARITY_LEN];
    rgbe_decode_row_simd(&simd_rgbe, &mut simd_lin);
    for (i, (&q, &got)) in simd_rgbe.iter().zip(&simd_lin).enumerate() {
        assert_eq!(
            got.map(f32::to_bits),
            rgbe_decode_pixel_scalar(q).map(f32::to_bits),
            "RGBE decode SIMD mismatch at {i}"
        );
    }
}

#[test]
fn radiance_hdr_rle_uncompressed_exposure_and_malformed_guards() {
    // Adaptive RLE round-trip (width = 19 >= 8, mixing long constant runs and gradients).
    let mut rle_scene = Vec::with_capacity((RLE_HDR_WIDTH * RLE_HDR_HEIGHT) as usize);
    for y in 0..RLE_HDR_HEIGHT {
        for x in 0..RLE_HDR_WIDTH {
            if y % 3 == 0 {
                // Constant run exercising RLE repeat encoding.
                rle_scene.push([8.0, 4.0, 2.0]);
            } else if x == 0 && y == 1 {
                rle_scene.push([0.0, -5.0, f32::NAN]);
            } else {
                let v = (f32::from(u16::try_from(x + 1).unwrap()) * 0.4)
                    * (f32::from(u16::try_from(y + 1).unwrap()) * 0.5);
                rle_scene.push([v, v * 0.5, v * 3.25]);
            }
        }
    }
    let hdr_rle = encode_radiance_hdr(&rle_scene, RLE_HDR_WIDTH, RLE_HDR_HEIGHT).unwrap();
    let dec_rle = decode_radiance_hdr(&hdr_rle).unwrap();
    assert_eq!(
        (dec_rle.width, dec_rle.height),
        (RLE_HDR_WIDTH, RLE_HDR_HEIGHT)
    );
    assert!((dec_rle.exposure - 1.0).abs() < 1.0e-6);
    assert_eq!(dec_rle.pixels[RLE_HDR_WIDTH as usize], [0.0, 0.0, 0.0]);
    for (i, (&orig, &got)) in rle_scene.iter().zip(&dec_rle.pixels).enumerate() {
        if i == RLE_HDR_WIDTH as usize {
            continue;
        }
        let max_c = orig[0].max(orig[1]).max(orig[2]).max(0.0);
        // Ward RGBE shares one 8-bit exponent across R/G/B, so half-LSB quantum is max_c / 256.
        let tol = max_c * RGBE_SHARED_EXP_HALF_LSB + 1.0e-5;
        for ch in 0..3 {
            let exp = orig[ch].max(0.0);
            assert!(
                (got[ch] - exp).abs() <= tol,
                "HDR RLE drift at px {i} ch {ch}: got={} exp={exp} (tol={tol})",
                got[ch]
            );
        }
    }

    // 3. Uncompressed scanline round-trip (width = 5 < 8).
    let flat_scene: Vec<[f32; 3]> = (0..(FLAT_HDR_WIDTH * FLAT_HDR_HEIGHT) as usize)
        .map(|i| {
            let v = f32::from(u16::try_from(i).unwrap()) * 0.75;
            [v, v * 0.25, v * 4.0]
        })
        .collect();
    let hdr_flat = encode_radiance_hdr(&flat_scene, FLAT_HDR_WIDTH, FLAT_HDR_HEIGHT).unwrap();
    let dec_flat = decode_radiance_hdr(&hdr_flat).unwrap();
    assert_eq!(
        (dec_flat.width, dec_flat.height),
        (FLAT_HDR_WIDTH, FLAT_HDR_HEIGHT)
    );
    let flat_max = flat_scene[10][0]
        .max(flat_scene[10][1])
        .max(flat_scene[10][2]);
    assert!(
        (dec_flat.pixels[10][2] - flat_scene[10][2]).abs()
            <= flat_max * RGBE_SHARED_EXP_HALF_LSB + 1.0e-5
    );

    // 4. EXPOSURE + `+Y`/`-X` flipped header handling (`#?RGBE` alternate magic).
    let mut exposed =
        Vec::from(&b"#?RGBE\nFORMAT=32-bit_rle_rgbe\nEXPOSURE=2.0\n\n+Y 1 -X 2\n"[..]);
    exposed.extend_from_slice(&rgbe_encode_pixel_scalar([2.0, 4.0, 8.0]));
    exposed.extend_from_slice(&rgbe_encode_pixel_scalar([10.0, 20.0, 40.0]));
    let dec_exp = decode_radiance_hdr(&exposed).unwrap();
    assert!((dec_exp.exposure - 2.0).abs() < 1.0e-6);
    // `-X` reverses pixel order and `EXPOSURE=2.0` divides stored radiance by 2.0.
    assert!((dec_exp.pixels[0][0] - 5.0).abs() < 0.1);
    assert!((dec_exp.pixels[1][0] - 1.0).abs() < 0.05);

    // 5. Reject malformed / truncated / zero-run / overrun RLE inputs.
    assert!(matches!(
        decode_radiance_hdr(b"NOT_HDR\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n"),
        Err(PhotoEncodeError::Hdr(_))
    ));
    assert!(matches!(
        decode_radiance_hdr(b"#?RADIANCE\nFORMAT=32-bit_rle_xyze\n\n-Y 1 +X 1\n"),
        Err(PhotoEncodeError::Hdr(_))
    ));
    // Zero-length RLE run byte (`0`) must be rejected.
    let bad_zero_rle = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 8\n\x02\x02\x00\x08\x00";
    assert!(matches!(
        decode_radiance_hdr(bad_zero_rle),
        Err(PhotoEncodeError::Hdr(_))
    ));
    // RLE repeat count exceeding width (128 + 20 = 148 > width 8) must be rejected.
    let bad_overrun_rle =
        b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 8\n\x02\x02\x00\x08\x94\x80";
    assert!(matches!(
        decode_radiance_hdr(bad_overrun_rle),
        Err(PhotoEncodeError::Hdr(_))
    ));
    // Truncated valid RLE stream must be rejected.
    assert!(matches!(
        decode_radiance_hdr(&hdr_rle[..hdr_rle.len() - 5]),
        Err(PhotoEncodeError::Hdr(_))
    ));
}

#[test]
fn tiff_f32_hdr_export_preserves_unbounded_values_and_roundtrips_cleanly() {
    let px_count = (ODD_WIDTH * ODD_HEIGHT) as usize;
    let mut hdr = Vec::with_capacity(px_count);
    for i in 0..px_count {
        let t = f32::from(u16::try_from(i).unwrap());
        hdr.push([t * 0.35, t * 0.50, t * 0.12]);
    }
    hdr[0] = [0.0, 0.18, 1.0];
    hdr[1] = [4.5, 18.75, 55.25];
    hdr[2] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];

    let xmp = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">tiff32f</x:xmpmeta>";
    let tiff_bytes = encode_linear_rec2020_tiff_f32(
        &hdr,
        ODD_WIDTH,
        ODD_HEIGHT,
        &PhotoMetadataPayloads {
            exif_tiff: None,
            xmp_packet: Some(xmp),
            icc_profile: None,
        },
    )
    .unwrap();

    // 1. Direct `tiff` crate oracle verifies SampleFormat = IEEEFP (DecodingResult::F32).
    let mut raw_dec = tiff::decoder::Decoder::new(Cursor::new(&tiff_bytes)).unwrap();
    assert_eq!(raw_dec.dimensions().unwrap(), (ODD_WIDTH, ODD_HEIGHT));
    let tiff::decoder::DecodingResult::F32(raw_f32) = raw_dec.read_image().unwrap() else {
        panic!("expected IEEE-754 F32 TIFF decoding result");
    };
    assert_eq!(raw_f32.len(), px_count * 3);
    assert_eq!(&raw_f32[3..6], &[4.5_f32, 18.75, 55.25]);
    assert_eq!(&raw_f32[6..9], &[0.0_f32, 0.0, 0.0]);

    // 2. Embedded Linear Rec.2020 ICC profile is present and valid.
    let icc =
        extract_tiff_icc_profile(&tiff_bytes).expect("TIFF32F must embed Linear Rec.2020 ICC");
    assert_eq!(
        classify_icc_color_space(&icc, None).unwrap(),
        DetectedIccColorSpace::Rec2020
    );

    // 3. Round-trip through `decode_tiff_to_linear_rec2020` preserves >1.0 HDR values without clamp!
    let decoded = decode_tiff_to_linear_rec2020(&tiff_bytes).unwrap();
    assert_eq!((decoded.width, decoded.height), (ODD_WIDTH, ODD_HEIGHT));
    assert_eq!(decoded.bit_depth, 32);
    assert!(decoded.is_wide_gamut);
    assert!(decoded.is_hdr);
    for ch in 0..3 {
        assert!((decoded.pixels[0][ch] - hdr[0][ch]).abs() < HDR_TIFF_TOLERANCE);
        assert!((decoded.pixels[1][ch] - hdr[1][ch]).abs() < HDR_TIFF_TOLERANCE);
    }
    assert_eq!(decoded.pixels[2], [0.0, 0.0, 0.0]);
}

#[test]
fn jxl_hdr_f16_pq_and_f32_linear_lossless_preserve_unbounded_hdr_highlights() {
    let (w, h) = (16_u32, 12_u32);
    let px_count = (w * h) as usize;
    let mut hdr = vec![[0.18_f32, 0.18, 0.18]; px_count];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let idx = y * (w as usize) + x;
            hdr[idx] = if x < 4 {
                [0.18, 0.18, 0.18]
            } else if x < 8 {
                [1.0, 1.0, 1.0]
            } else if x < 12 {
                [6.0, 3.0, 1.5]
            } else {
                [18.0, 14.0, 9.0]
            };
        }
    }

    // 1. `f16` PQ BT.2020 HDR JXL round-trip through `decode_jxl_to_linear_rec2020`.
    let jxl_pq = encode_linear_rec2020_jxl_hdr(
        &hdr,
        w,
        h,
        JXL_PQ_QUALITY,
        JxlHdrEncoding::PqF16,
        JxlMetadata::default(),
    )
    .unwrap();
    let dec_pq = decode_jxl_to_linear_rec2020(&jxl_pq).unwrap();
    assert_eq!((dec_pq.width, dec_pq.height), (w, h));
    assert!(dec_pq.is_wide_gamut);
    // Check interior samples of each vertical HDR band (away from 4px block edges):
    let mid_row = (h as usize / 2) * (w as usize);
    for &(col, exp) in &[
        (1_usize, [0.18_f32, 0.18, 0.18]),
        (5, [1.0, 1.0, 1.0]),
        (9, [6.0, 3.0, 1.5]),
        (13, [18.0, 14.0, 9.0]),
    ] {
        let got = dec_pq.pixels[mid_row + col];
        for ch in 0..3 {
            let tol = exp[ch] * PQ_JXL_REL_TOLERANCE + 0.03;
            assert!(
                (got[ch] - exp[ch]).abs() <= tol,
                "JXL PqF16 band col={col} ch={ch}: got={} exp={}",
                got[ch],
                exp[ch]
            );
        }
    }

    // 2. `f32` Linear BT.2020 bit-exact lossless HDR JXL round-trip!
    let mut hdr_with_edge = hdr.clone();
    hdr_with_edge[0] = [0.0, -1.0, f32::NAN];
    let jxl_f32 = encode_linear_rec2020_jxl_hdr(
        &hdr_with_edge,
        w,
        h,
        JXL_LOSSLESS_QUALITY,
        JxlHdrEncoding::LinearF32Lossless,
        JxlMetadata::default(),
    )
    .unwrap();
    let dec_f32 = decode_jxl_to_linear_rec2020(&jxl_f32).unwrap();
    assert_eq!((dec_f32.width, dec_f32.height), (w, h));
    assert!(dec_f32.is_wide_gamut);
    assert_eq!(dec_f32.pixels[0], [0.0, 0.0, 0.0]);
    for i in 1..px_count {
        for ch in 0..3 {
            assert!(
                (dec_f32.pixels[i][ch] - hdr_with_edge[i][ch]).abs() < HDR_TIFF_TOLERANCE,
                "JXL LinearF32Lossless drift at {i} ch {ch}: got={} exp={}",
                dec_f32.pixels[i][ch],
                hdr_with_edge[i][ch]
            );
        }
    }

    // 3. Invalid quality and mismatched length return typed errors.
    assert!(matches!(
        encode_linear_rec2020_jxl_hdr(&hdr, w, h, 0, JxlHdrEncoding::PqF16, JxlMetadata::default()),
        Err(PhotoEncodeError::InvalidQuality(0))
    ));
    assert!(matches!(
        encode_linear_rec2020_jxl_hdr(
            &hdr[..4],
            w,
            h,
            JXL_PQ_QUALITY,
            JxlHdrEncoding::PqF16,
            JxlMetadata::default(),
        ),
        Err(PhotoEncodeError::BufferMismatch { .. })
    ));
}

fn append_cicp_tag_to_icc(base_icc: &[u8], cicp_4: [u8; 4]) -> Vec<u8> {
    let orig_count =
        u32::from_be_bytes([base_icc[128], base_icc[129], base_icc[130], base_icc[131]]) as usize;
    let orig_table_end = ICC_HEADER_BYTES + 4 + orig_count * ICC_TAG_ENTRY_BYTES;
    let new_count = orig_count + 1;
    let new_table_end = ICC_HEADER_BYTES + 4 + new_count * ICC_TAG_ENTRY_BYTES;
    let shift = u32::try_from(ICC_TAG_ENTRY_BYTES).unwrap();
    let data_block = &base_icc[orig_table_end..];
    let cicp_off = u32::try_from(new_table_end + data_block.len()).unwrap();
    let cicp_payload: [u8; 12] = [
        b'c', b'i', b'c', b'p', 0, 0, 0, 0, cicp_4[0], cicp_4[1], cicp_4[2], cicp_4[3],
    ];
    let total_len = new_table_end + data_block.len() + cicp_payload.len();
    let mut out = vec![0_u8; total_len];
    out[..ICC_HEADER_BYTES].copy_from_slice(&base_icc[..ICC_HEADER_BYTES]);
    out[0..4].copy_from_slice(&u32::try_from(total_len).unwrap().to_be_bytes());
    out[128..132].copy_from_slice(&u32::try_from(new_count).unwrap().to_be_bytes());
    for i in 0..orig_count {
        let src_o = ICC_HEADER_BYTES + 4 + i * ICC_TAG_ENTRY_BYTES;
        let off = u32::from_be_bytes([
            base_icc[src_o + 4],
            base_icc[src_o + 5],
            base_icc[src_o + 6],
            base_icc[src_o + 7],
        ]) + shift;
        out[src_o..src_o + 4].copy_from_slice(&base_icc[src_o..src_o + 4]);
        out[src_o + 4..src_o + 8].copy_from_slice(&off.to_be_bytes());
        out[src_o + 8..src_o + 12].copy_from_slice(&base_icc[src_o + 8..src_o + 12]);
    }
    let last_o = ICC_HEADER_BYTES + 4 + orig_count * ICC_TAG_ENTRY_BYTES;
    out[last_o..last_o + 4].copy_from_slice(b"cicp");
    out[last_o + 4..last_o + 8].copy_from_slice(&cicp_off.to_be_bytes());
    out[last_o + 8..last_o + 12].copy_from_slice(&12_u32.to_be_bytes());
    out[new_table_end..new_table_end + data_block.len()].copy_from_slice(data_block);
    out[cicp_off as usize..].copy_from_slice(&cicp_payload);
    out
}

#[test]
fn icc_cmm_respects_non_linear_cicp_pq_on_placeholder_linear_trc_and_linear_srgb_classification() {
    // Regression 1 (P1): ICC v4.4 CICP PQ profile carrying placeholder `curv(0)` TRCs must NOT
    // bypass PQ EOTF via the linear matrix-shaper fast path.
    let linear_rec2020 = build_linear_rec2020_icc_v4();
    let pq_cicp_icc = append_cicp_tag_to_icc(&linear_rec2020, [9, 16, 0, 1]);
    let parsed = moxcms::ColorProfile::new_from_slice(&pq_cicp_icc).unwrap();
    assert!(parsed.cicp.is_some());
    let (decoded, _) =
        transform_icc_rgb_f32_to_linear_rec2020(&[0.5_f32, 0.5, 0.5], &pq_cicp_icc).unwrap();
    // PQ(0.5) ~= 92 nits (~0.0092 of 10,000 nits) — far below linear 0.5!
    assert!(
        decoded[0][0] < 0.05,
        "CICP PQ profile must apply PQ EOTF rather than linear bypass (got {})",
        decoded[0][0]
    );

    // Regression 5 (P2): Linear sRGB (`curv` count 0 on sRGB primaries) must classify as OtherRgb.
    let linear_srgb_icc = build_rgb_matrix_shaper_icc_v4(&IccMatrixShaperSpec {
        description: "Linear sRGB",
        copyright: "No copyright, use freely",
        d50_colorants: ICC_SRGB_D50_COLORANTS,
        chromatic_adaptation: Some(ICC_BRADFORD_D65_TO_D50),
        chromaticities: None,
        transfer: IccTransferCurve::LinearIdentity,
    });
    assert_eq!(
        classify_icc_color_space(&linear_srgb_icc, None).unwrap(),
        DetectedIccColorSpace::OtherRgb
    );
}

#[test]
fn icc_cmm_linear_hdr_simd_and_scalar_tail_match_on_f32_overflow() {
    // Regression 3 (P2): Linear ProPhoto -> Rec.2020 overflows f32 on `[f32::MAX; 3]`.
    // Both SIMD lanes (indices 0..8) and scalar tail (index 8+) must produce identical outputs.
    const PROPHOTO_D50_COLORANTS: [[f32; 3]; 3] = [
        [0.797_67, 0.288_04, 0.0],
        [0.135_19, 0.711_88, 0.0],
        [0.031_34, 0.000_09, 0.824_91],
    ];
    let linear_prophoto = build_rgb_matrix_shaper_icc_v4(&IccMatrixShaperSpec {
        description: "Linear ProPhoto RGB",
        copyright: "No copyright, use freely",
        d50_colorants: PROPHOTO_D50_COLORANTS,
        chromatic_adaptation: None,
        chromaticities: None,
        transfer: IccTransferCurve::LinearIdentity,
    });
    let mut rgb = vec![0.25_f32; 10 * 3];
    // Place `[f32::MAX; 3]` in SIMD lane 0 and in scalar tail pixel 8.
    rgb[0..3].copy_from_slice(&[f32::MAX, f32::MAX, f32::MAX]);
    rgb[8 * 3..8 * 3 + 3].copy_from_slice(&[f32::MAX, f32::MAX, f32::MAX]);
    let (out, space) = transform_icc_rgb_f32_to_linear_rec2020(&rgb, &linear_prophoto).unwrap();
    assert_eq!(space, DetectedIccColorSpace::ProPhotoRgb);
    assert_eq!(
        out[0].map(f32::to_bits),
        out[8].map(f32::to_bits),
        "SIMD lane overflow ({:?}) must match scalar tail ({:?}) bit-for-bit",
        out[0],
        out[8]
    );
    assert!(out.iter().flatten().all(|v| v.is_finite()));
}

#[test]
fn radiance_hdr_rejects_exposure_underflow_oom_headers_and_sanitizes_scaled_inf() {
    // Regression 2a (P1): Cumulative EXPOSURE underflow/overflow must fail with typed Hdr error.
    let mut underflow_hdr = Vec::from(
        &b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\nEXPOSURE=1e-25\nEXPOSURE=1e-25\n\n-Y 1 +X 1\n"[..],
    );
    underflow_hdr.extend_from_slice(&rgbe_encode_pixel_scalar([1.0, 1.0, 1.0]));
    assert!(matches!(
        decode_radiance_hdr(&underflow_hdr),
        Err(PhotoEncodeError::Hdr(_))
    ));

    let mut overflow_hdr = Vec::from(
        &b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\nEXPOSURE=1e25\nEXPOSURE=1e25\n\n-Y 1 +X 1\n"[..],
    );
    overflow_hdr.extend_from_slice(&rgbe_encode_pixel_scalar([1.0, 1.0, 1.0]));
    assert!(matches!(
        decode_radiance_hdr(&overflow_hdr),
        Err(PhotoEncodeError::Hdr(_))
    ));

    // Regression 2b (P1): Valid tiny positive EXPOSURE with huge pixel radiance must never leak Inf/NaN.
    let mut extreme_scale =
        Vec::from(&b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\nEXPOSURE=1e-30\n\n-Y 1 +X 1\n"[..]);
    extreme_scale.extend_from_slice(&rgbe_encode_pixel_scalar([1.0e25, 1.0e25, 1.0e25]));
    let dec_extreme = decode_radiance_hdr(&extreme_scale).unwrap();
    assert!(
        dec_extreme.pixels[0].iter().all(|v| v.is_finite()),
        "EXPOSURE-scaled HDR pixels must remain strictly finite: {:?}",
        dec_extreme.pixels[0]
    );

    // Regression 2c (P1): Crafted huge `-Y 8192 +X 8192` header with tiny payload must fail fast.
    let oom_bomb = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 8192 +X 8192\n\x00\x00\x00\x00";
    assert!(matches!(
        decode_radiance_hdr(oom_bomb),
        Err(PhotoEncodeError::Hdr(_))
    ));
}

#[test]
fn wrap_webp_extended_container_guards_zero_dims_and_pads_odd_image_chunks() {
    // Regression 4 (P2): Zero dimensions must return Err (never underflow-panic on `width - 1`).
    let mut odd_simple = Vec::new();
    odd_simple.extend_from_slice(b"RIFF");
    // RIFF body: "WEBP" (4) + "VP8L" (4) + len=5 (4) + 5 payload bytes = 17 bytes (odd!)
    odd_simple.extend_from_slice(&17_u32.to_le_bytes());
    odd_simple.extend_from_slice(b"WEBP");
    odd_simple.extend_from_slice(b"VP8L");
    odd_simple.extend_from_slice(&5_u32.to_le_bytes());
    odd_simple.extend_from_slice(&[0x2F, 0x00, 0x00, 0x00, 0x00]);

    assert!(matches!(
        wrap_webp_extended_container(&odd_simple, 0, 1, WebpMetadata::default()),
        Err(PhotoEncodeError::Webp(_))
    ));
    assert!(matches!(
        wrap_webp_extended_container(&odd_simple, 1, 0, WebpMetadata::default()),
        Err(PhotoEncodeError::Webp(_))
    ));

    // Odd-length `img` slice (`13` bytes) must receive a single RIFF `0x00` pad byte before EXIF/XMP.
    let exif = b"II*\0\x08\0\0\0\0\0\0\0\0\0";
    let xmp = b"<x:xmpmeta>odd-pad</x:xmpmeta>";
    let wrapped = wrap_webp_extended_container(
        &odd_simple,
        1,
        1,
        WebpMetadata {
            icc_profile: None,
            exif_tiff: Some(exif),
            xmp: Some(xmp),
        },
    )
    .unwrap();
    assert_eq!(
        extract_webp_exif_tiff(&wrapped).as_deref(),
        Some(exif.as_slice())
    );
    assert_eq!(
        extract_webp_xmp_packet(&wrapped).as_deref(),
        Some(xmp.as_slice())
    );
}

fn build_test_exif_tiff_with_make_and_iso(make: &str, iso: u16) -> Vec<u8> {
    let mut make_bytes = make.as_bytes().to_vec();
    make_bytes.push(0);
    // Header(8) + IFD0 count(2) + 2 entries(24) + next(4) = 38 -> Make string at offset 38.
    let make_offset = 38_u32;
    let padded_make_len = (make_bytes.len() + 1) & !1;
    let exif_ifd_offset = make_offset + u32::try_from(padded_make_len).unwrap();
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II*\0");
    tiff.extend_from_slice(&8_u32.to_le_bytes());
    // IFD0: 2 entries (Make=0x010F ASCII, ExifIFD=0x8769 LONG)
    tiff.extend_from_slice(&2_u16.to_le_bytes());
    tiff.extend_from_slice(&0x010F_u16.to_le_bytes());
    tiff.extend_from_slice(&2_u16.to_le_bytes());
    tiff.extend_from_slice(&u32::try_from(make_bytes.len()).unwrap().to_le_bytes());
    tiff.extend_from_slice(&make_offset.to_le_bytes());
    tiff.extend_from_slice(&0x8769_u16.to_le_bytes());
    tiff.extend_from_slice(&4_u16.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    tiff.extend_from_slice(&exif_ifd_offset.to_le_bytes());
    tiff.extend_from_slice(&0_u32.to_le_bytes());
    tiff.extend_from_slice(&make_bytes);
    if !tiff.len().is_multiple_of(2) {
        tiff.push(0);
    }
    // ExifIFD: 1 entry (ISOSpeedRatings=0x8827 SHORT)
    tiff.extend_from_slice(&1_u16.to_le_bytes());
    tiff.extend_from_slice(&0x8827_u16.to_le_bytes());
    tiff.extend_from_slice(&3_u16.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    let iso_le = iso.to_le_bytes();
    tiff.extend_from_slice(&[iso_le[0], iso_le[1], 0, 0]);
    tiff.extend_from_slice(&0_u32.to_le_bytes());
    tiff
}

#[test]
fn tiff_16bit_and_f32_embed_exif_and_png8_embeds_iccp_exif_xmp_with_simd_roundtrip() {
    const W: u32 = 13;
    const H: u32 = 5;
    let exif_tiff = build_test_exif_tiff_with_make_and_iso("FilmicTestMake", 400);
    let xmp = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">filmic</x:xmpmeta>";
    let meta = PhotoMetadataPayloads {
        exif_tiff: Some(&exif_tiff),
        xmp_packet: Some(xmp),
        icc_profile: None,
    };

    // 1. 8-bit PNG embeds iCCP + eXIf + iTXt XMP.
    let rgb8 = vec![120_u8; (W * H * 3) as usize];
    let png8 = encode_rgb8_png(
        Rgb8Image {
            pixels: &rgb8,
            width: W,
            height: H,
        },
        OutputColorSpace::DisplayP3,
        &meta,
    )
    .expect("encode 8-bit PNG");
    assert!(extract_png_icc_profile(&png8).is_some());
    let parsed_png_exif = img_meta::inspect_exif(&png8);
    assert_eq!(parsed_png_exif.make.as_deref(), Some("FilmicTestMake"));
    assert_eq!(parsed_png_exif.iso, Some(400));
    assert!(png8.windows(4).any(|w| w == b"iTXt"));

    // 2. 16-bit TIFF embeds IFD0 + ExifIFD metadata AND roundtrips SIMD u16 <-> linear Rec.2020
    //    for strictly in-sRGB-gamut pixels.
    let mut lin_plane = Vec::with_capacity((W * H) as usize);
    for i in 0..(W * H) as usize {
        let t = f32::from(u16::try_from(i).unwrap()) / f32::from(u16::try_from(W * H - 1).unwrap());
        lin_plane.push([t * 0.4 + 0.25, t * 0.3 + 0.25, (1.0 - t) * 0.3 + 0.25]);
    }
    let rgb16 = quantize_linear_rec2020_to_rgb16(&lin_plane, OutputColorSpace::Srgb);
    let tif16 = encode_rgb16_tiff(
        Rgb16Image {
            samples: &rgb16,
            width: W,
            height: H,
        },
        OutputColorSpace::Srgb,
        &meta,
    )
    .expect("encode 16-bit TIFF with EXIF");
    let parsed_tif16 = img_meta::inspect_exif(&tif16);
    assert_eq!(parsed_tif16.make.as_deref(), Some("FilmicTestMake"));
    assert_eq!(parsed_tif16.iso, Some(400));
    let dec_tif16 = decode_tiff_to_linear_rec2020(&tif16).expect("decode 16-bit TIFF");
    assert_eq!((dec_tif16.width, dec_tif16.height), (W, H));
    for (orig, got) in lin_plane.iter().zip(&dec_tif16.pixels) {
        for ch in 0..3 {
            assert!(
                (orig[ch] - got[ch]).abs() < 1.0e-3,
                "16-bit TIFF SIMD roundtrip drift: orig={} got={}",
                orig[ch],
                got[ch]
            );
        }
    }

    // 3. 32-bit float Linear Rec.2020 TIFF embeds EXIF AND preserves >1.0 HDR values.
    let mut hdr_plane = lin_plane;
    hdr_plane[0] = [3.5, 2.25, 1.75];
    let tif32 = encode_linear_rec2020_tiff_f32(&hdr_plane, W, H, &meta)
        .expect("encode 32-bit float TIFF with EXIF");
    let parsed_tif32 = img_meta::inspect_exif(&tif32);
    assert_eq!(parsed_tif32.make.as_deref(), Some("FilmicTestMake"));
    assert_eq!(parsed_tif32.iso, Some(400));
    let dec_tif32 = decode_tiff_to_linear_rec2020(&tif32).expect("decode 32-bit float TIFF");
    assert!((dec_tif32.pixels[0][0] - 3.5).abs() < 1.0e-5);
}
