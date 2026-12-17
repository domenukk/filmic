//! Differential A/B oracle test suite for `img-codecs` cross-validating JPEG, WebP (`libwebp` +
//! `image-webp` `VP8X`), JPEG XL (`jixel` + `jxl` 8-bit/16-bit/wide-gamut), Display-P3 ICC
//! detection & `f32x8` SIMD gamut transforms, ISO 21496-1 gain-map muxing, and zero-reencode
//! EXIF/XMP re-stamping against `image`, `kamadak-exif`, and `img-meta`.

use img_codecs::{
    CodecError, DISPLAY_P3_ICC_PROFILE, DisplayP3TransferCurve, JxlMetadata, JxlSourcePrimaries,
    JxlTransferCurve, OutputColorSpace, PhotoDeliveryFormat, PhotoEncodeError, PhotoEncodeRequest,
    PhotoMetadataPayloads, Rgb8Image, SRGB_ICC_PROFILE, WebpMetadata,
    convert_display_p3_rgb8_to_srgb_in_place, convert_float_frame_to_rec2020_simd,
    convert_srgb_rgb8_to_display_p3_in_place, decode_bmp_to_rgb8, decode_jxl_raw_rgb8,
    decode_jxl_to_linear_rec2020, decode_png_to_linear_rec2020, decode_tiff_to_linear_rec2020,
    detect_embedded_display_p3_profile, encode_rgb8_photo, encode_rgb8_photo_with_headroom,
    encode_rgb8_to_bmp, encode_rgb8_webp_lossless, encode_rgb16_jxl_slice, extract_jpeg_exif_tiff,
    extract_jpeg_xmp_packet, extract_jxl_exif_tiff, extract_jxl_xmp_packet, extract_webp_exif_tiff,
    extract_webp_xmp_packet, has_jxl_gain_map_box, replace_jpeg_exif_and_xmp,
    replace_jxl_exif_and_xmp, replace_webp_exif_and_xmp, transform_icc_rgb8_to_linear_rec2020,
};

fn build_exif_with_orientation(orientation: u16) -> Vec<u8> {
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"II*\0");
    tiff.extend_from_slice(&8_u32.to_le_bytes());
    tiff.extend_from_slice(&1_u16.to_le_bytes());
    tiff.extend_from_slice(&0x0112_u16.to_le_bytes());
    tiff.extend_from_slice(&3_u16.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    let ob = orientation.to_le_bytes();
    tiff.extend_from_slice(&[ob[0], ob[1], 0, 0]);
    tiff.extend_from_slice(&0_u32.to_le_bytes());
    tiff
}

fn verify_exif_via_kamadak(tiff: &[u8], expected_orient: u32) {
    let reader = exif::Reader::new().read_raw(tiff.to_vec()).unwrap();
    let got = reader
        .get_field(exif::Tag::Orientation, exif::In::PRIMARY)
        .unwrap()
        .value
        .get_uint(0);
    assert_eq!(got, Some(expected_orient));
}

#[test]
fn ab_jpeg_webp_and_jxl_encode_icc_restamp_and_decode_against_image_kamadak_and_img_meta() {
    let (width, height) = (24_u32, 16_u32);
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.push(u8::try_from((x * 240) / width).unwrap());
            pixels.push(u8::try_from((y * 240) / height).unwrap());
            pixels.push(140);
        }
    }
    let img = Rgb8Image {
        pixels: &pixels,
        width,
        height,
    };
    let exif1 = build_exif_with_orientation(6);
    let exif2 = build_exif_with_orientation(3);
    let xmp1 = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">v1</x:xmpmeta>";
    let xmp2 = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">v2-updated</x:xmpmeta>";
    let meta = PhotoMetadataPayloads {
        exif_tiff: Some(&exif1),
        xmp_packet: Some(xmp1),
        icc_profile: Some(DISPLAY_P3_ICC_PROFILE),
    };

    // 1. JPEG: encode -> detect P3 ICC -> kamadak-exif -> image decode -> lossless restamp.
    let jpg = encode_rgb8_photo(
        img,
        &PhotoEncodeRequest {
            format: PhotoDeliveryFormat::Jpeg,
            quality: 95,
            metadata: meta,
        },
    )
    .unwrap();
    assert_eq!(
        detect_embedded_display_p3_profile(&jpg),
        Some(DisplayP3TransferCurve::SrgbPiecewise)
    );
    verify_exif_via_kamadak(&extract_jpeg_exif_tiff(&jpg).unwrap(), 6);
    assert_eq!(
        extract_jpeg_xmp_packet(&jpg).as_deref(),
        Some(xmp1.as_slice())
    );
    let jpg_re = replace_jpeg_exif_and_xmp(&jpg, &exif2, xmp2).unwrap();
    verify_exif_via_kamadak(&extract_jpeg_exif_tiff(&jpg_re).unwrap(), 3);
    assert_eq!(
        extract_jpeg_xmp_packet(&jpg_re).as_deref(),
        Some(xmp2.as_slice())
    );
    assert_eq!(
        detect_embedded_display_p3_profile(&jpg_re),
        Some(DisplayP3TransferCurve::SrgbPiecewise)
    );
    assert_eq!(
        image::load_from_memory(&jpg).unwrap().to_rgb8().into_raw(),
        image::load_from_memory(&jpg_re)
            .unwrap()
            .to_rgb8()
            .into_raw(),
        "lossless JPEG restamp must preserve decoded pixels bit-for-bit"
    );

    // 2. WebP (lossy libwebp + lossless image-webp VP8L in VP8X) -> image + kamadak + img-meta.
    let webp = encode_rgb8_photo(
        img,
        &PhotoEncodeRequest {
            format: PhotoDeliveryFormat::Webp,
            quality: 95,
            metadata: meta,
        },
    )
    .unwrap();
    assert_eq!(
        detect_embedded_display_p3_profile(&webp),
        Some(DisplayP3TransferCurve::SrgbPiecewise)
    );
    verify_exif_via_kamadak(&extract_webp_exif_tiff(&webp).unwrap(), 6);
    let webp_re = replace_webp_exif_and_xmp(&webp, &exif2, xmp2).unwrap();
    verify_exif_via_kamadak(&extract_webp_exif_tiff(&webp_re).unwrap(), 3);
    assert_eq!(
        extract_webp_xmp_packet(&webp_re).as_deref(),
        Some(xmp2.as_slice())
    );
    assert_eq!(img_meta::inspect_exif(&webp_re).orientation, Some(3));
    assert_eq!(
        image::load_from_memory(&webp).unwrap().to_rgb8().into_raw(),
        image::load_from_memory(&webp_re)
            .unwrap()
            .to_rgb8()
            .into_raw(),
    );

    let vp8l = encode_rgb8_webp_lossless(&pixels, width, height, WebpMetadata::default()).unwrap();
    assert_eq!(
        image::load_from_memory(&vp8l).unwrap().to_rgb8().into_raw(),
        pixels
    );
    verify_lossless_jxl_roundtrip_and_restamp(img, meta, &exif2, xmp2);
}

fn verify_lossless_jxl_roundtrip_and_restamp(
    img: Rgb8Image<'_>,
    meta: PhotoMetadataPayloads<'_>,
    exif2: &[u8],
    xmp2: &[u8],
) {
    let jxl_bytes = encode_rgb8_photo(
        img,
        &PhotoEncodeRequest {
            format: PhotoDeliveryFormat::Jxl,
            quality: 100,
            metadata: meta,
        },
    )
    .unwrap();
    let (dec_rgb, dec_p3) = decode_jxl_raw_rgb8(&jxl_bytes).unwrap();
    assert_eq!(dec_rgb.pixels, img.pixels);
    assert_eq!(dec_p3, Some(DisplayP3TransferCurve::SrgbPiecewise));
    let jxl_re = replace_jxl_exif_and_xmp(&jxl_bytes, exif2, xmp2).unwrap();
    verify_exif_via_kamadak(&extract_jxl_exif_tiff(&jxl_re).unwrap(), 3);
    assert_eq!(extract_jxl_xmp_packet(&jxl_re).as_deref(), Some(xmp2));
    assert_eq!(decode_jxl_raw_rgb8(&jxl_re).unwrap().0.pixels, img.pixels);
}

#[test]
fn ab_jxl_16bit_wide_gamut_p3_simd_and_iso21496_gain_maps() {
    // 1. 16-bit Display-P3 JXL -> Linear Rec.2020 preserves out-of-sRGB P3 red (linear sRGB G < 0).
    let p3_red_16 = [65_535_u16, 0, 0].repeat(8 * 8);
    let jxl16 = encode_rgb16_jxl_slice(
        &p3_red_16,
        8,
        8,
        100,
        OutputColorSpace::DisplayP3,
        JxlMetadata::default(),
    )
    .unwrap();
    let lin = decode_jxl_to_linear_rec2020(&jxl16).unwrap();
    assert!(lin.is_wide_gamut);
    assert!((lin.pixels[0][0] - 0.753_8).abs() < 0.01);
    assert!((lin.pixels[0][1] - 0.045_7).abs() < 0.01);

    // 2. Display-P3 <-> sRGB SIMD round-trip on in-gamut patch (odd pixel count = 13).
    let orig = [160_u8, 130, 110].repeat(13);
    let mut buf = orig.clone();
    convert_srgb_rgb8_to_display_p3_in_place(&mut buf);
    convert_display_p3_rgb8_to_srgb_in_place(&mut buf, DisplayP3TransferCurve::SrgbPiecewise);
    assert!(orig.iter().zip(&buf).all(|(&a, &b)| a.abs_diff(b) <= 1));

    // 3. Exact dyadic SMPTE ST 2084 PQ EOTF: PQ(0.58068888) = 203 cd/m^2 = 1.0 diffuse white.
    let pq_white = convert_float_frame_to_rec2020_simd(
        &[0.580_688_9, 0.580_688_9, 0.580_688_9],
        false,
        JxlTransferCurve::Pq,
        JxlSourcePrimaries::Rec2020,
        4.0,
    );
    assert!((pq_white[0][0] - 1.0).abs() < 5.0e-4);

    // 4. Shoulder-only ISO 21496-1 Ultra HDR JPEG & JXL `jhgm`.
    let hi_rgb = [250_u8, 248, 240].repeat(16 * 16);
    let hi_img = Rgb8Image {
        pixels: &hi_rgb,
        width: 16,
        height: 16,
    };
    let jxl_hdr = encode_rgb8_photo_with_headroom(
        hi_img,
        &PhotoEncodeRequest {
            format: PhotoDeliveryFormat::Jxl,
            quality: 92,
            metadata: PhotoMetadataPayloads::default(),
        },
        OutputColorSpace::DisplayP3,
        1.0,
    )
    .unwrap();
    assert!(has_jxl_gain_map_box(&jxl_hdr));

    let pure_sdr_jxl = encode_rgb8_photo_with_headroom(
        hi_img,
        &PhotoEncodeRequest {
            format: PhotoDeliveryFormat::Jxl,
            quality: 92,
            metadata: PhotoMetadataPayloads::default(),
        },
        OutputColorSpace::Srgb,
        0.0,
    )
    .unwrap();
    assert!(!has_jxl_gain_map_box(&pure_sdr_jxl));
}

#[test]
fn ab_oetf_4096_lut_and_bmp_codec_roundtrip_odd_stride() {
    // 4096-entry O(1) OETF LUT matches exact IEC 61966-2-1 formula across [0, 1].
    let u8_lut = img_codecs::srgb_linear_to_u8_lut_4096();
    let f32_lut = img_codecs::srgb_linear_to_f32_lut_4096();
    for step in 0..=4_095_u16 {
        let lin = f32::from(step) / 4_095.0;
        let exact = img_codecs::iec_61966_2_1_oetf(lin);
        assert!((f32_lut[usize::from(step)] - exact).abs() < 1.0e-6);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped [0, 255] rounded f32 fits in u8"
        )]
        let exact_u8 = (exact * 255.0).round() as u8;
        assert!(u8_lut[usize::from(step)].abs_diff(exact_u8) <= 1);
    }

    // Odd-width 13x7 BMP requires 1-byte row padding (13*3 = 39 -> 40 bytes/row).
    let (w, h) = (13_u32, 7_u32);
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            rgb.push(u8::try_from((x * 19 + y * 7) % 256).unwrap());
            rgb.push(u8::try_from((x * 5 + y * 31) % 256).unwrap());
            rgb.push(u8::try_from((x * 11 + y * 13) % 256).unwrap());
        }
    }
    let bmp = encode_rgb8_to_bmp(&rgb, w, h).unwrap();
    let (decoded, dw, dh) = decode_bmp_to_rgb8(&bmp).unwrap();
    assert_eq!((dw, dh), (w, h));
    assert_eq!(decoded, rgb);
}

#[test]
fn typed_codec_encode_validation_errors_reject_invalid_inputs() {
    let valid_rgb = [128_u8; 4 * 4 * 3];
    let valid_img = Rgb8Image {
        pixels: &valid_rgb,
        width: 4,
        height: 4,
    };
    let short_img = Rgb8Image {
        pixels: &[10, 20, 30],
        width: 4,
        height: 4,
    };

    // InvalidQuality (tested via both PhotoEncodeError and CodecError alias).
    assert!(matches!(
        encode_rgb8_photo(
            valid_img,
            &PhotoEncodeRequest {
                format: PhotoDeliveryFormat::Jpeg,
                quality: 0,
                metadata: PhotoMetadataPayloads::default(),
            }
        ),
        Err(PhotoEncodeError::InvalidQuality(0))
    ));
    assert!(matches!(
        encode_rgb8_photo(
            valid_img,
            &PhotoEncodeRequest {
                format: PhotoDeliveryFormat::Jxl,
                quality: 101,
                metadata: PhotoMetadataPayloads::default(),
            }
        ),
        Err(CodecError::InvalidQuality(101))
    ));

    // BufferMismatch on photo encode and BMP encode.
    assert!(matches!(
        encode_rgb8_photo(
            short_img,
            &PhotoEncodeRequest {
                format: PhotoDeliveryFormat::Jpeg,
                quality: 90,
                metadata: PhotoMetadataPayloads::default(),
            }
        ),
        Err(PhotoEncodeError::BufferMismatch {
            width: 4,
            height: 4,
            expected: 48,
            actual: 3
        })
    ));
    assert!(matches!(
        encode_rgb8_to_bmp(&[0_u8; 3], 4, 4),
        Err(PhotoEncodeError::BufferMismatch {
            width: 4,
            height: 4,
            expected: 48,
            actual: 3
        })
    ));

    // DimensionsTooLarge on WebP (> 16383).
    assert!(matches!(
        encode_rgb8_webp_lossless(&[], 16_384, 1, WebpMetadata::default()),
        Err(PhotoEncodeError::DimensionsTooLarge {
            width: 16_384,
            height: 1
        })
    ));
}

#[test]
fn typed_codec_decode_container_and_icc_errors_reject_malformed_streams() {
    let exif = build_exif_with_orientation(1);
    let xmp = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>";
    assert!(matches!(
        decode_bmp_to_rgb8(b"NOT_A_BMP"),
        Err(PhotoEncodeError::Bmp(_))
    ));
    assert!(matches!(
        replace_jpeg_exif_and_xmp(b"NOT_A_JPEG", &exif, xmp),
        Err(PhotoEncodeError::Jpeg(_))
    ));
    assert!(matches!(
        replace_webp_exif_and_xmp(b"NOT_A_WEBP", &exif, xmp),
        Err(PhotoEncodeError::Webp(_))
    ));
    assert!(matches!(
        decode_jxl_raw_rgb8(b"NOT_A_JXL"),
        Err(PhotoEncodeError::Jxl(_))
    ));
    assert!(matches!(
        replace_jxl_exif_and_xmp(b"NOT_A_JXL", &exif, xmp),
        Err(PhotoEncodeError::Jxl(_))
    ));
    assert!(matches!(
        decode_png_to_linear_rec2020(b"NOT_A_PNG"),
        Err(PhotoEncodeError::Png(_))
    ));
    assert!(matches!(
        decode_tiff_to_linear_rec2020(b"NOT_A_TIFF"),
        Err(PhotoEncodeError::Tiff(_))
    ));
    assert!(matches!(
        transform_icc_rgb8_to_linear_rec2020(&[1, 2], SRGB_ICC_PROFILE),
        Err(PhotoEncodeError::Icc(_))
    ));
    assert!(matches!(
        transform_icc_rgb8_to_linear_rec2020(&[10, 20, 30], b"NOT_AN_ICC_PROFILE"),
        Err(PhotoEncodeError::Icc(_))
    ));
}
