use super::*;

/// Mid-grey sample value.
const MID_GREY: u8 = 128;
/// Dark sample value.
const DARK: u8 = 10;
/// Bright sample value.
const BRIGHT: u8 = 240;
/// Largest deviation Lanczos3 ringing may add to a flat or step image here.
const RESAMPLE_TOLERANCE: u8 = 12;
/// Source edge length for the downscale tests.
const SOURCE_EDGE: u32 = 16;
/// Target edge length for the downscale tests.
const TARGET_EDGE: u32 = 8;

fn solid(size: PixelSize, value: u8) -> RgbBuffer {
    RgbBuffer {
        width: size.width,
        height: size.height,
        pixels: vec![value; usize::try_from(size.pixel_count()).expect("fits") * RGB_CHANNELS],
    }
}

fn square(edge: u32) -> PixelSize {
    PixelSize {
        width: edge,
        height: edge,
    }
}

#[test]
fn crop_and_orient_moves_whole_pixels() {
    // 3×2 image whose red channel holds the pixel index; green/blue mirror it.
    let size = PixelSize {
        width: 3,
        height: 2,
    };
    let pixels = (0u8..6).flat_map(|index| [index, index, index]).collect();
    let image = RgbBuffer {
        width: size.width,
        height: size.height,
        pixels,
    };
    let region = PixelRect {
        x: 1,
        y: 0,
        width: 2,
        height: 2,
    };
    // Crop  1 2   then rotate 90° clockwise:  4 1
    //       4 5                               5 2
    let out = crop_and_orient(image, region, TiffOrientation::RightTop).expect("crop");
    assert_eq!((out.width, out.height), (2, 2));
    let reds: Vec<u8> = out
        .pixels
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .map(|p| p[0])
        .collect();
    assert_eq!(reds, vec![4, 1, 5, 2]);
    assert!(
        out.pixels
            .as_chunks::<RGB_CHANNELS>()
            .0
            .iter()
            .all(|p| p[0] == p[1] && p[1] == p[2])
    );
}

#[test]
fn downscale_keeps_flat_fields_and_edge_positions() {
    let flat = downscale_lanczos3(solid(square(SOURCE_EDGE), MID_GREY), square(TARGET_EDGE))
        .expect("downscale");
    assert_eq!((flat.width, flat.height), (TARGET_EDGE, TARGET_EDGE));
    assert!(
        flat.pixels.iter().all(|&v| v.abs_diff(MID_GREY) <= 1),
        "flat field changed"
    );

    // Left half dark, right half bright.
    let mut step = solid(square(SOURCE_EDGE), DARK);
    for (index, pixel) in step
        .pixels
        .as_chunks_mut::<RGB_CHANNELS>()
        .0
        .iter_mut()
        .enumerate()
    {
        if index % SOURCE_EDGE as usize >= (SOURCE_EDGE / 2) as usize {
            pixel.fill(BRIGHT);
        }
    }
    let small = downscale_lanczos3(step, square(TARGET_EDGE)).expect("downscale");
    let row = &small.pixels[..TARGET_EDGE as usize * RGB_CHANNELS];
    let first = row[0];
    let last = row[row.len() - 1];
    assert!(
        first.abs_diff(DARK) <= RESAMPLE_TOLERANCE,
        "left edge {first}"
    );
    assert!(
        last.abs_diff(BRIGHT) <= RESAMPLE_TOLERANCE,
        "right edge {last}"
    );
}

#[test]
fn downscale_refuses_upscaling_and_passes_through_same_size() {
    let source = || solid(square(TARGET_EDGE), MID_GREY);
    let err = downscale_lanczos3(source(), square(SOURCE_EDGE)).expect_err("upscale");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
    let err = downscale_lanczos3(source(), square(0)).expect_err("empty");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
    let same = downscale_lanczos3(source(), square(TARGET_EDGE)).expect("same size");
    assert_eq!(same.pixels, source().pixels);
    let copy = downscaled_lanczos3(&same, square(TARGET_EDGE)).expect("same-size copy");
    assert_eq!(copy.pixels, same.pixels);
    let err = downscaled_lanczos3(&same, square(SOURCE_EDGE)).expect_err("upscale");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
}

#[test]
fn identity_crop_returns_the_same_buffer() {
    let image = solid(square(TARGET_EDGE), MID_GREY);
    let pointer = image.pixels.as_ptr();
    let full = PixelRect::full(square(TARGET_EDGE));
    let out = crop_and_orient(image, full, TiffOrientation::TopLeft).expect("identity");
    assert_eq!(out.pixels.as_ptr(), pointer, "identity crop must not copy");
}

/// Builds a minimal spec-valid ICC v2 RGB matrix profile containing `desc`, `rXYZ`, `gXYZ`,
/// and `bXYZ` tags so Display-P3 vs sRGB detection is tested end-to-end on real JPEG/PNG/WebP containers.
fn build_test_icc_profile(
    description: &str,
    r_xyz: [f32; 3],
    g_xyz: [f32; 3],
    b_xyz: [f32; 3],
) -> Vec<u8> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "test s15Fixed16Number coordinates in [-1, 2] fit in i32"
    )]
    let make_xyz_elem = |xyz: [f32; 3]| -> Vec<u8> {
        let mut elem = Vec::with_capacity(20);
        elem.extend_from_slice(b"XYZ \0\0\0\0");
        for c in xyz {
            let fixed = (c * 65_536.0).round() as i32;
            elem.extend_from_slice(&fixed.to_be_bytes());
        }
        elem
    };

    let mut desc_elem = Vec::new();
    desc_elem.extend_from_slice(b"desc\0\0\0\0");
    let ascii_len = u32::try_from(description.len() + 1).expect("desc len");
    desc_elem.extend_from_slice(&ascii_len.to_be_bytes());
    desc_elem.extend_from_slice(description.as_bytes());
    desc_elem.push(0);
    while !desc_elem.len().is_multiple_of(4) {
        desc_elem.push(0);
    }

    let r_elem = make_xyz_elem(r_xyz);
    let g_elem = make_xyz_elem(g_xyz);
    let b_elem = make_xyz_elem(b_xyz);

    let tags: [([u8; 4], &[u8]); 4] = [
        (*b"desc", &desc_elem),
        (*b"rXYZ", &r_elem),
        (*b"gXYZ", &g_elem),
        (*b"bXYZ", &b_elem),
    ];
    let data_start = 128 + 4 + tags.len() * 12;
    let total_size: usize = data_start + tags.iter().map(|(_, b)| b.len()).sum::<usize>();

    let mut icc = vec![0_u8; 128];
    icc[0..4].copy_from_slice(&u32::try_from(total_size).expect("icc size").to_be_bytes());
    icc[12..16].copy_from_slice(b"mntr");
    icc[16..20].copy_from_slice(b"RGB ");
    icc[20..24].copy_from_slice(b"XYZ ");
    icc[36..40].copy_from_slice(b"acsp");

    icc.extend_from_slice(&u32::try_from(tags.len()).expect("tag count").to_be_bytes());
    let mut cursor = data_start;
    for (sig, elem) in &tags {
        icc.extend_from_slice(sig);
        icc.extend_from_slice(&u32::try_from(cursor).expect("offset").to_be_bytes());
        icc.extend_from_slice(&u32::try_from(elem.len()).expect("len").to_be_bytes());
        cursor += elem.len();
    }
    for (_, elem) in &tags {
        icc.extend_from_slice(elem);
    }
    icc
}

fn inject_png_iccp_chunk(png_bytes: &[u8], profile_name: &str, icc_bytes: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut compressed = Vec::new();
    let mut enc = flate2::write::ZlibEncoder::new(&mut compressed, flate2::Compression::default());
    enc.write_all(icc_bytes).expect("zlib compress icc");
    enc.finish().expect("zlib finish");

    let mut chunk_data = Vec::new();
    chunk_data.extend_from_slice(profile_name.as_bytes());
    chunk_data.push(0); // NUL terminator
    chunk_data.push(0); // compression method = deflate
    chunk_data.extend_from_slice(&compressed);

    // Compute IEEE 802.3 CRC-32 over chunk type + chunk data so `image::load_from_memory` validates the PNG.
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in b"iCCP".iter().chain(chunk_data.iter()) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    crc = !crc;

    // Insert right after 8-byte PNG signature + 25-byte IHDR chunk (`8 + 4 + 4 + 13 + 4 = 33`).
    let insert_pos = 33_usize;
    let mut out = Vec::with_capacity(png_bytes.len() + 12 + chunk_data.len());
    out.extend_from_slice(&png_bytes[..insert_pos]);
    out.extend_from_slice(
        &u32::try_from(chunk_data.len())
            .expect("chunk len")
            .to_be_bytes(),
    );
    out.extend_from_slice(b"iCCP");
    out.extend_from_slice(&chunk_data);
    out.extend_from_slice(&crc.to_be_bytes());
    out.extend_from_slice(&png_bytes[insert_pos..]);
    out
}

fn sample_p3_icc_and_red_green_pixels() -> (Vec<u8>, Vec<u8>) {
    let p3_icc = build_test_icc_profile(
        "Apple Wide Color Sharing Profile",
        [0.515_12, 0.241_20, -0.001_05],
        [0.291_98, 0.692_25, 0.041_89],
        [0.157_10, 0.066_57, 0.784_07],
    );
    let mut pixels = Vec::with_capacity(4 * 2 * RGB_CHANNELS);
    for _y in 0..2 {
        for x in 0..4 {
            if x < 2 {
                pixels.extend_from_slice(&[234, 51, 35]);
            } else {
                pixels.extend_from_slice(&[117, 251, 76]);
            }
        }
    }
    (p3_icc, pixels)
}

#[test]
fn display_p3_png_iccp_converts_accurately_to_srgb_while_srgb_png_stays_bit_identical() {
    use crate::color_science::photo_encoder::SRGB_ICC_PROFILE;

    let (p3_icc, pixels) = sample_p3_icc_and_red_green_pixels();
    let rgb_img = image::RgbImage::from_raw(4, 2, pixels.clone()).expect("4x2 rgb");
    let mut plain_png = Vec::new();
    rgb_img
        .write_to(&mut Cursor::new(&mut plain_png), image::ImageFormat::Png)
        .expect("encode plain PNG");

    let srgb_png = inject_png_iccp_chunk(&plain_png, "sRGB IEC61966-2.1", SRGB_ICC_PROFILE);
    let p3_png = inject_png_iccp_chunk(&plain_png, "Display P3", &p3_icc);

    let decoded_plain = decode_upright_rgb_from_encoded_bytes(&plain_png).expect("decode plain");
    let decoded_srgb = decode_upright_rgb_from_encoded_bytes(&srgb_png).expect("decode sRGB PNG");
    assert_eq!(decoded_srgb.pixels, pixels);
    assert_eq!(decoded_plain.pixels, pixels);

    let decoded_p3_png = decode_upright_rgb_from_encoded_bytes(&p3_png).expect("decode P3 PNG");
    let p3_red_as_srgb = &decoded_p3_png.pixels[0..3];
    assert!(
        p3_red_as_srgb[0] >= 253 && p3_red_as_srgb[1] <= 3 && p3_red_as_srgb[2] <= 3,
        "Display-P3 (234, 51, 35) must convert to pure sRGB Red ~(255, 0, 0), got {p3_red_as_srgb:?}"
    );
    let p3_green_as_srgb = &decoded_p3_png.pixels[2 * RGB_CHANNELS..3 * RGB_CHANNELS];
    assert!(
        p3_green_as_srgb[0] <= 4 && p3_green_as_srgb[1] >= 253 && p3_green_as_srgb[2] <= 4,
        "Display-P3 (117, 251, 76) must convert to pure sRGB Green ~(0, 255, 0), got {p3_green_as_srgb:?}"
    );
}

#[test]
fn display_p3_jpeg_app2_and_webp_iccp_convert_to_srgb_while_srgb_jpeg_stays_bit_identical() {
    use crate::color_science::photo_encoder::{
        PhotoMetadataPayloads, Rgb8Image, SRGB_ICC_PROFILE, encode_rgb8_jpeg, encode_rgb8_webp,
    };

    let (p3_icc, pixels) = sample_p3_icc_and_red_green_pixels();
    let img_ref = Rgb8Image {
        pixels: &pixels,
        width: 4,
        height: 2,
    };
    let srgb_jpeg = encode_rgb8_jpeg(
        img_ref,
        100,
        &PhotoMetadataPayloads {
            exif_tiff: None,
            xmp_packet: None,
            icc_profile: Some(SRGB_ICC_PROFILE),
        },
    )
    .expect("encode sRGB JPEG");
    let raw_srgb_jpeg_decode = image::load_from_memory(&srgb_jpeg)
        .expect("image decode")
        .to_rgb8()
        .into_raw();
    let our_srgb_jpeg_decode =
        decode_upright_rgb_from_encoded_bytes(&srgb_jpeg).expect("our sRGB JPEG decode");
    assert_eq!(our_srgb_jpeg_decode.pixels, raw_srgb_jpeg_decode);

    let p3_jpeg = encode_rgb8_jpeg(
        img_ref,
        100,
        &PhotoMetadataPayloads {
            exif_tiff: None,
            xmp_packet: None,
            icc_profile: Some(&p3_icc),
        },
    )
    .expect("encode Display-P3 JPEG");
    let decoded_p3_jpeg =
        decode_upright_rgb_from_encoded_bytes(&p3_jpeg).expect("decode Display-P3 JPEG");
    let jpeg_red = &decoded_p3_jpeg.pixels[0..3];
    let jpeg_green = &decoded_p3_jpeg.pixels[2 * RGB_CHANNELS..3 * RGB_CHANNELS];
    assert!(
        jpeg_red[0] >= 250 && jpeg_red[1] <= 8 && jpeg_red[2] <= 8,
        "Display-P3 JPEG red must convert to sRGB ~(255, 0, 0), got {jpeg_red:?}"
    );
    assert!(
        jpeg_green[0] <= 10 && jpeg_green[1] >= 250 && jpeg_green[2] <= 10,
        "Display-P3 JPEG green must convert to sRGB ~(0, 255, 0), got {jpeg_green:?}"
    );

    let p3_webp = encode_rgb8_webp(
        img_ref,
        100,
        &PhotoMetadataPayloads {
            exif_tiff: None,
            xmp_packet: None,
            icc_profile: Some(&p3_icc),
        },
    )
    .expect("encode Display-P3 WebP");
    assert_eq!(
        detect_embedded_display_p3_profile(&p3_webp),
        Some(DisplayP3TransferCurve::SrgbPiecewise)
    );
    let decoded_p3_webp =
        decode_upright_rgb_from_encoded_bytes(&p3_webp).expect("decode Display-P3 WebP");
    assert!(
        decoded_p3_webp.pixels[0] >= 245 && decoded_p3_webp.pixels[1] <= 20,
        "Display-P3 WebP red must boost R and suppress G in sRGB, got {:?}",
        &decoded_p3_webp.pixels[0..3]
    );
}

#[test]
fn simd_srgb_to_rec2020_and_p3_encode_match_scalar_reference() {
    // 259 pixels covers full 8-wide SIMD blocks plus non-aligned tail (3 pixels).
    const PIXELS: usize = 259;
    let mut rgb = Vec::with_capacity(PIXELS * RGB_CHANNELS);
    for i in 0..PIXELS {
        let r = u8::try_from(i % 256).expect("mod 256 fits in u8");
        let g = u8::try_from((i * 7 + 13) % 256).expect("mod 256 fits in u8");
        let b = u8::try_from((i * 19 + 71) % 256).expect("mod 256 fits in u8");
        rgb.extend_from_slice(&[r, g, b]);
    }
    let simd_plane = srgb_rgb8_to_linear_rec2020_simd(&rgb);
    let lut = crate::color_science::srgb_u8_to_linear_lut();
    assert_eq!(simd_plane.len(), PIXELS);
    for (idx, (&got, &[r, g, b])) in simd_plane
        .iter()
        .zip(rgb.as_chunks::<RGB_CHANNELS>().0)
        .enumerate()
    {
        let expected = crate::color_science::linear_srgb_to_rec2020([
            lut[usize::from(r)],
            lut[usize::from(g)],
            lut[usize::from(b)],
        ]);
        for ch in 0..RGB_CHANNELS {
            assert!(
                (got[ch] - expected[ch]).abs() < 1.0e-6,
                "SIMD sRGB->Rec2020 mismatch at px={idx} ch={ch}: got={} expected={}",
                got[ch],
                expected[ch]
            );
        }
    }

    let mut p3_simd = vec![0_u8; rgb.len()];
    encode_linear_rec2020_to_display_p3_rgb8_simd(&simd_plane, &mut p3_simd);
    for (idx, (&got_px, &lin20)) in p3_simd
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .zip(&simd_plane)
        .enumerate()
    {
        let p3_lin = crate::color_science::linear_rec2020_to_display_p3(lin20);
        for ch in 0..RGB_CHANNELS {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped [0, 255] fits in u8"
            )]
            let expected = (crate::color_science::iec_61966_2_1_oetf(p3_lin[ch]) * 255.0)
                .clamp(0.0, 255.0)
                .round() as u8;
            assert!(
                got_px[ch].abs_diff(expected) <= 1,
                "SIMD Rec2020->P3 mismatch at px={idx} ch={ch}: got={} expected={expected}",
                got_px[ch]
            );
        }
    }
}
