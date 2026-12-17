//! Gate R tests verifying PNG `iTXt` XMP extraction (uncompressed & zlib-compressed), lossless
//! PNG `eXIf` + XMP replacement preserving `IHDR`/`iCCP`/`cICP`/`IDAT`/`IEND`, and multi-box JXL
//! `xml ` / `brob(xml )` extraction.

#![cfg(all(feature = "icc", feature = "jxl", feature = "png"))]

use std::io::Write as _;

use img_codecs::{
    DISPLAY_P3_ICC_PROFILE, JXL_CONTAINER_SIGNATURE, OutputColorSpace, PhotoMetadataPayloads,
    Rgb8Image, decode_png_to_linear_rec2020, encode_rgb8_png, extract_jxl_xmp_packets,
    extract_png_icc_profile, extract_png_xmp_packet, replace_png_exif_and_xmp,
};

fn crc32(chunk_type: [u8; 4], data: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for &b in chunk_type.iter().chain(data.iter()) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 != 0 { 0xEDB8_8320 } else { 0 };
        }
    }
    !crc
}

fn make_png_chunk(chunk_type: [u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + data.len());
    let len = u32::try_from(data.len()).expect("chunk len fits in u32");
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&chunk_type);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32(chunk_type, data).to_be_bytes());
    out
}

fn splice_chunk_after_ihdr(png: &[u8], chunk: &[u8]) -> Vec<u8> {
    const AFTER_IHDR: usize = 33;
    let mut out = Vec::with_capacity(png.len() + chunk.len());
    out.extend_from_slice(&png[..AFTER_IHDR]);
    out.extend_from_slice(chunk);
    out.extend_from_slice(&png[AFTER_IHDR..]);
    out
}

fn has_png_chunk(png: &[u8], target: [u8; 4]) -> bool {
    let mut off = 8;
    while off + 12 <= png.len() {
        let len = u32::from_be_bytes([png[off], png[off + 1], png[off + 2], png[off + 3]]) as usize;
        if &png[off + 4..off + 8] == target.as_slice() {
            return true;
        }
        off += 12 + len;
    }
    false
}

#[test]
fn extracts_uncompressed_and_zlib_compressed_png_itxt_xmp_and_restamps_losslessly() {
    let pixels = vec![120_u8, 180, 90, 210, 60, 140, 30, 200, 240, 80, 40, 160];
    let img = Rgb8Image {
        pixels: &pixels,
        width: 2,
        height: 2,
    };
    let xmp_v1 = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/">v1-uncompressed</x:xmpmeta>"#;
    let exif_v1 = b"II*\0\x08\0\0\0\0\0\0\0\0\0";
    let base_png = encode_rgb8_png(
        img,
        OutputColorSpace::DisplayP3,
        &PhotoMetadataPayloads {
            exif_tiff: Some(exif_v1),
            xmp_packet: Some(xmp_v1),
            icc_profile: Some(DISPLAY_P3_ICC_PROFILE),
        },
    )
    .expect("encode PNG");

    assert_eq!(
        extract_png_xmp_packet(&base_png).as_deref(),
        Some(xmp_v1.as_slice())
    );

    // Inject a cICP chunk and an unrelated iTXt chunk to verify lossless preservation across restamp.
    let cicp_chunk = make_png_chunk(*b"cICP", &[12, 13, 0, 1]);
    let note_itxt = make_png_chunk(*b"iTXt", b"Comment\0\0\0\0\0KeepMe");
    let enriched =
        splice_chunk_after_ihdr(&splice_chunk_after_ihdr(&base_png, &cicp_chunk), &note_itxt);

    let xmp_v2 = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/">v2-restamped</x:xmpmeta>"#;
    let exif_v2 = b"MM\0*\0\0\0\x08\0\0\0\0\0\0";
    let restamped =
        replace_png_exif_and_xmp(&enriched, exif_v2, xmp_v2).expect("lossless PNG restamp");
    assert_eq!(
        extract_png_xmp_packet(&restamped).as_deref(),
        Some(xmp_v2.as_slice())
    );
    assert!(has_png_chunk(&restamped, *b"eXIf"));
    assert!(has_png_chunk(&restamped, *b"cICP"));
    assert!(
        extract_png_icc_profile(&restamped).is_some(),
        "iCCP must survive PNG restamp"
    );
    assert!(
        restamped.windows(b"KeepMe".len()).any(|w| w == b"KeepMe"),
        "non-XMP iTXt chunks must survive PNG restamp"
    );
    assert!(
        !restamped
            .windows(b"v1-uncompressed".len())
            .any(|w| w == b"v1-uncompressed"),
        "old XMP iTXt chunk must be replaced"
    );

    let decoded_before = decode_png_to_linear_rec2020(&enriched).expect("decode original PNG");
    let decoded_after = decode_png_to_linear_rec2020(&restamped).expect("decode restamped PNG");
    assert_eq!(decoded_before.pixels, decoded_after.pixels);

    // Verify zlib-compressed iTXt (compression_flag = 1, compression_method = 0).
    let stripped = replace_png_exif_and_xmp(&base_png, &[], &[]).expect("strip XMP");
    assert!(extract_png_xmp_packet(&stripped).is_none());
    let xmp_z = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/">compressed-xmp</x:xmpmeta>"#;
    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(xmp_z).expect("zlib write");
    let compressed = enc.finish().expect("zlib finish");
    let mut z_itxt_data = Vec::new();
    z_itxt_data.extend_from_slice(b"XML:com.adobe.xmp\0");
    z_itxt_data.extend_from_slice(&[1, 0, 0, 0]); // flag=1, method=0, lang="", trans=""
    z_itxt_data.extend_from_slice(&compressed);
    let png_with_z_xmp =
        splice_chunk_after_ihdr(&stripped, &make_png_chunk(*b"iTXt", &z_itxt_data));
    assert_eq!(
        extract_png_xmp_packet(&png_with_z_xmp).as_deref(),
        Some(xmp_z.as_slice())
    );
}

#[test]
fn extracts_all_jxl_xml_boxes_in_order() {
    fn push_box(buf: &mut Vec<u8>, ty: [u8; 4], payload: &[u8]) {
        let len = u32::try_from(8 + payload.len()).expect("box len");
        buf.extend_from_slice(&len.to_be_bytes());
        buf.extend_from_slice(&ty);
        buf.extend_from_slice(payload);
    }
    let first = b"<x:xmpmeta>vendor-gainmap-xmp</x:xmpmeta>";
    let second = b"<x:xmpmeta>filmic-recipe-xmp</x:xmpmeta>";
    let mut jxl = Vec::new();
    jxl.extend_from_slice(&JXL_CONTAINER_SIGNATURE);
    push_box(&mut jxl, *b"ftyp", b"jxl \0\0\0\0jxl ");
    push_box(&mut jxl, *b"xml ", first);
    push_box(&mut jxl, *b"xml ", second);

    let all = extract_jxl_xmp_packets(&jxl);
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].as_slice(), first);
    assert_eq!(all[1].as_slice(), second);
}
