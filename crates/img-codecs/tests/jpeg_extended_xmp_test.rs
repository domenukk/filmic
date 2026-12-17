//! Gate R behavioral tests for Adobe XMP Specification Part 3 §1.1.3.1 `ExtendedXMP` encoding,
//! chunking (`<= 65,458 B`), MD5 GUID verification, out-of-order reassembly, stale extension
//! stripping, and adversarial bounds safety.

#![cfg(feature = "jpeg")]

use img_codecs::{
    MAX_EXTENDED_XMP_CHUNK_BYTES, MAX_EXTENDED_XMP_TOTAL_BYTES, MAX_STANDARD_JPEG_XMP_BYTES,
    PhotoMetadataPayloads, Rgb8Image, XMP_APP1_HEADER, XMP_EXT_APP1_HEADER, encode_rgb8_jpeg,
    extract_jpeg_xmp_packet, extract_jpeg_xmp_packets_with_extended, splice_jpeg_metadata,
};
use md5::{Digest as _, Md5};

fn sample_jpeg() -> Vec<u8> {
    let pixels = [128_u8; 16 * 16 * 3];
    encode_rgb8_jpeg(
        Rgb8Image {
            pixels: &pixels,
            width: 16,
            height: 16,
        },
        90,
        &PhotoMetadataPayloads::default(),
    )
    .expect("encode base jpeg")
}

fn collect_app1_segments(jpeg: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut off = 2_usize;
    while off + 4 <= jpeg.len() && jpeg[off] == 0xFF {
        let marker = jpeg[off + 1];
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        let len = usize::from(u16::from_be_bytes([jpeg[off + 2], jpeg[off + 3]]));
        let next = off + 2 + len;
        if marker == 0xE1 {
            out.push(&jpeg[off + 4..next]);
        }
        off = next;
    }
    out
}

fn md5_upper_hex(data: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let digest = Md5::digest(data);
    let mut s = String::with_capacity(32);
    for b in digest {
        s.push(char::from(HEX[usize::from(b >> 4)]));
        s.push(char::from(HEX[usize::from(b & 0x0F)]));
    }
    s
}

#[test]
fn small_xmp_emits_single_standard_app1_and_strips_stale_xmp_extension_segments() {
    let base = sample_jpeg();
    let stale_payload = [
        XMP_EXT_APP1_HEADER.as_slice(),
        b"0123456789ABCDEF0123456789ABCDEF",
        &12_u32.to_be_bytes(),
        &0_u32.to_be_bytes(),
        b"STALE_SECRET",
    ]
    .concat();
    let stale_len = u16::try_from(stale_payload.len() + 2).expect("len");
    let mut with_stale = Vec::new();
    with_stale.extend_from_slice(&base[..2]);
    with_stale.extend_from_slice(&[0xFF, 0xE1]);
    with_stale.extend_from_slice(&stale_len.to_be_bytes());
    with_stale.extend_from_slice(&stale_payload);
    with_stale.extend_from_slice(&base[2..]);

    let small_xmp = concat!(
        "<?xpacket begin=\"\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>",
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">",
        "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
        "<rdf:Description rdf:about=\"\" xmlns:filmic=\"https://filmic.camera/ns/1.0/\" ",
        "filmic:RecipeName=\"Small\" filmic:RecipeJson=\"{&quot;name&quot;:&quot;Small&quot;}\"/>",
        "</rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
    );
    assert!(small_xmp.len() <= MAX_STANDARD_JPEG_XMP_BYTES);

    let spliced = splice_jpeg_metadata(
        &with_stale,
        &PhotoMetadataPayloads {
            exif_tiff: None,
            xmp_packet: Some(small_xmp.as_bytes()),
            icc_profile: None,
        },
    )
    .expect("splice small xmp");

    let app1s = collect_app1_segments(&spliced);
    assert_eq!(
        app1s
            .iter()
            .filter(|p| p.starts_with(XMP_APP1_HEADER))
            .count(),
        1
    );
    assert_eq!(
        app1s
            .iter()
            .filter(|p| p.starts_with(XMP_EXT_APP1_HEADER))
            .count(),
        0,
        "stale xmp/extension APP1 segment must be stripped"
    );
    assert!(
        !spliced
            .windows(b"STALE_SECRET".len())
            .any(|w| w == b"STALE_SECRET")
    );
    assert_eq!(
        extract_jpeg_xmp_packet(&spliced).as_deref(),
        Some(small_xmp.as_bytes())
    );
}

#[test]
fn oversized_xmp_splits_into_extended_xmp_chunks_with_md5_guid_and_reassembles_out_of_order() {
    let base = sample_jpeg();
    // > 140 KiB RecipeJson forces 3 ExtendedXMP chunks (> 2 * 65,458 B).
    let huge_payload = "A".repeat(142_000);
    let huge_xmp = format!(
        concat!(
            "<?xpacket begin=\"\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>",
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">",
            "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
            "<rdf:Description rdf:about=\"\" ",
            "xmlns:filmic=\"https://filmic.camera/ns/1.0/\" ",
            "filmic:FormatVersion=\"filmic-recipe-v1\" ",
            "filmic:RecipeName=\"Dense Masks\" ",
            "filmic:RecipeJson=\"{{&quot;blob&quot;:&quot;{blob}&quot;}}\"/>",
            "</rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>"
        ),
        blob = huge_payload
    );
    assert!(huge_xmp.len() > MAX_STANDARD_JPEG_XMP_BYTES * 2);

    let spliced = splice_jpeg_metadata(
        &base,
        &PhotoMetadataPayloads {
            exif_tiff: None,
            xmp_packet: Some(huge_xmp.as_bytes()),
            icc_profile: None,
        },
    )
    .expect("splice extended xmp");
    assert!(image::load_from_memory(&spliced).is_ok());

    let app1s = collect_app1_segments(&spliced);
    let std_seg = app1s
        .iter()
        .find_map(|p| p.strip_prefix(XMP_APP1_HEADER))
        .expect("standard APP1 XMP");
    assert!(
        std_seg.len() <= MAX_STANDARD_JPEG_XMP_BYTES,
        "standard XMP ({} B) must fit <= {MAX_STANDARD_JPEG_XMP_BYTES}",
        std_seg.len()
    );
    let std_str = core::str::from_utf8(std_seg).expect("utf8 std xmp");
    assert!(std_str.contains("xmlns:xmpNote=\"http://ns.adobe.com/xmp/note/\""));
    assert!(std_str.contains("xmpNote:HasExtendedXMP=\""));

    let ext_segs: Vec<&[u8]> = app1s
        .iter()
        .filter_map(|p| p.strip_prefix(XMP_EXT_APP1_HEADER))
        .collect();
    assert!(
        ext_segs.len() >= 3,
        "expected >= 3 ExtendedXMP chunks, got {}",
        ext_segs.len()
    );

    let guid_bytes = &ext_segs[0][0..32];
    let guid_str = core::str::from_utf8(guid_bytes).expect("ascii guid");
    assert!(std_str.contains(&format!("xmpNote:HasExtendedXMP=\"{guid_str}\"")));
    let total_len = u32::from_be_bytes([
        ext_segs[0][32],
        ext_segs[0][33],
        ext_segs[0][34],
        ext_segs[0][35],
    ]) as usize;
    let mut manual_ext = vec![0_u8; total_len];
    for seg in &ext_segs {
        assert_eq!(&seg[0..32], guid_bytes);
        let seg_total = u32::from_be_bytes([seg[32], seg[33], seg[34], seg[35]]) as usize;
        let seg_off = u32::from_be_bytes([seg[36], seg[37], seg[38], seg[39]]) as usize;
        let chunk = &seg[40..];
        assert_eq!(seg_total, total_len);
        assert!(chunk.len() <= MAX_EXTENDED_XMP_CHUNK_BYTES);
        manual_ext[seg_off..seg_off + chunk.len()].copy_from_slice(chunk);
    }
    assert_eq!(
        md5_upper_hex(&manual_ext),
        guid_str,
        "ExtendedXMP GUID must equal uppercase MD5 of full extension bytes"
    );

    let round_tripped = extract_jpeg_xmp_packet(&spliced).expect("extract merged xmp");
    let round_str = core::str::from_utf8(&round_tripped).expect("utf8 merged xmp");
    assert!(round_str.contains("filmic:RecipeName=\"Dense Masks\""));
    assert!(round_str.contains(&huge_payload));

    // Reorder ExtendedXMP chunks in reverse order and confirm out-of-order reassembly matches!
    let mut reversed_jpeg = Vec::new();
    reversed_jpeg.extend_from_slice(&base[..2]);
    let std_len = u16::try_from(2 + XMP_APP1_HEADER.len() + std_seg.len()).expect("std len");
    reversed_jpeg.extend_from_slice(&[0xFF, 0xE1]);
    reversed_jpeg.extend_from_slice(&std_len.to_be_bytes());
    reversed_jpeg.extend_from_slice(XMP_APP1_HEADER);
    reversed_jpeg.extend_from_slice(std_seg);
    for seg in ext_segs.iter().rev() {
        let elen = u16::try_from(2 + XMP_EXT_APP1_HEADER.len() + seg.len()).expect("ext len");
        reversed_jpeg.extend_from_slice(&[0xFF, 0xE1]);
        reversed_jpeg.extend_from_slice(&elen.to_be_bytes());
        reversed_jpeg.extend_from_slice(XMP_EXT_APP1_HEADER);
        reversed_jpeg.extend_from_slice(seg);
    }
    reversed_jpeg.extend_from_slice(&base[2..]);
    assert_eq!(
        extract_jpeg_xmp_packet(&reversed_jpeg).as_deref(),
        Some(round_tripped.as_slice())
    );
}

#[test]
fn adversarial_malformed_extended_xmp_bounds_never_oom_or_panic() {
    let base = sample_jpeg();
    let guid = b"ABCDEF0123456789ABCDEF0123456789";
    let std_xmp = format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:xmpNote=\"http://ns.adobe.com/xmp/note/\" xmpNote:HasExtendedXMP=\"{}\"/></rdf:RDF></x:xmpmeta>",
        core::str::from_utf8(guid).expect("guid")
    );
    let oversized_total = u32::try_from(MAX_EXTENDED_XMP_TOTAL_BYTES + 1024).expect("u32");
    for (decl_total, decl_off) in [
        (oversized_total, 0_u32),
        (u32::MAX, u32::MAX - 4),
        (100_u32, 95_u32), // offset + len (10) > total (100)
        (0_u32, 0_u32),
    ] {
        let mut jpeg = Vec::new();
        jpeg.extend_from_slice(&base[..2]);
        let std_len = u16::try_from(2 + XMP_APP1_HEADER.len() + std_xmp.len()).expect("len");
        jpeg.extend_from_slice(&[0xFF, 0xE1]);
        jpeg.extend_from_slice(&std_len.to_be_bytes());
        jpeg.extend_from_slice(XMP_APP1_HEADER);
        jpeg.extend_from_slice(std_xmp.as_bytes());

        let ext_payload = [
            XMP_EXT_APP1_HEADER.as_slice(),
            guid.as_slice(),
            &decl_total.to_be_bytes(),
            &decl_off.to_be_bytes(),
            b"0123456789",
        ]
        .concat();
        let ext_len = u16::try_from(2 + ext_payload.len()).expect("ext len");
        jpeg.extend_from_slice(&[0xFF, 0xE1]);
        jpeg.extend_from_slice(&ext_len.to_be_bytes());
        jpeg.extend_from_slice(&ext_payload);
        jpeg.extend_from_slice(&base[2..]);

        let packets = extract_jpeg_xmp_packets_with_extended(&jpeg);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0], std_xmp.as_bytes());
    }
}
