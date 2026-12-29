//! Regression tests for `img-meta` scrubber hardening: >4,096-strip DNG acceptance, `JPEGTables`
//! allowlist tag (`0x015B`), fail-closed IFD chain depth, `hdlr=meta` timed GPS `stsd` scrubbing,
//! `meta` child `xml `/`bxml`/Adobe XMP `uuid` scrubbing, `stbl` non-allowlisted child scrubbing,
//! and `WebM` unknown-size `Cluster` handling.

use img_meta::{
    ImgMetaError, scrub_dng_bytes_for_share, scrub_isobmff_bytes_for_share, scrub_tiff_gps_only,
    scrub_video_location_only_bytes, scrub_webm_bytes_for_share,
};

const STRIP_COUNT_OVER_IFD_LIMIT: usize = 4_500;
const OVER_MAX_IFD_CHAIN_DEPTH: usize = 66;
const TAG_STRIP_OFFSETS: u16 = 0x0111;
const TAG_STRIP_BYTE_COUNTS: u16 = 0x0117;
const TAG_JPEG_TABLES: u16 = 0x015B;
const TAG_BAD_LEGACY_TYPO: u16 = 0x01B5;
const TAG_MAKE: u16 = 0x010F;
const TAG_IMAGE_WIDTH: u16 = 0x0100;
const TAG_IMAGE_LENGTH: u16 = 0x0101;
const TYPE_ASCII: u16 = 2;
const TYPE_LONG: u16 = 4;
const TYPE_UNDEFINED: u16 = 7;

const ADOBE_XMP_UUID: [u8; 16] = [
    0xBE, 0x7A, 0xCF, 0xCB, 0x97, 0xA9, 0x42, 0xE8, 0x9C, 0x71, 0x99, 0x94, 0x91, 0xE3, 0xAF, 0xAC,
];
const OTHER_VENDOR_UUID: [u8; 16] = [
    0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF, 0x00,
];

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn push_ifd_entry_le(buf: &mut Vec<u8>, tag: u16, field_type: u16, count: u32, val_or_off: u32) {
    buf.extend_from_slice(&tag.to_le_bytes());
    buf.extend_from_slice(&field_type.to_le_bytes());
    buf.extend_from_slice(&count.to_le_bytes());
    buf.extend_from_slice(&val_or_off.to_le_bytes());
}

fn mp4_box(fourcc: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let len = u32::try_from(8 + payload.len()).expect("box len");
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&fourcc);
    out.extend_from_slice(payload);
    out
}

fn ebml_vint_size(len: usize) -> Vec<u8> {
    let len_u64 = u64::try_from(len).expect("len");
    for width in 1_u32..=8 {
        let max_val = (1_u64 << (7 * width)) - 2;
        if len_u64 <= max_val {
            let w = usize::try_from(width).expect("w");
            let be = len_u64.to_be_bytes();
            let mut out = be[8 - w..8].to_vec();
            out[0] |= 1_u8 << (8 - width);
            return out;
        }
    }
    panic!("ebml length overflow");
}

fn ebml_elem(id: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(id.len() + 8 + payload.len());
    out.extend_from_slice(id);
    out.extend_from_slice(&ebml_vint_size(payload.len()));
    out.extend_from_slice(payload);
    out
}

fn build_multi_strip_tiff(strip_count: usize) -> Vec<u8> {
    let entry_count = 7_u16;
    let ifd_off = 8_usize;
    let ifd_len = 2 + usize::from(entry_count) * 12 + 4;
    let strip_arr_bytes = strip_count * 4;
    let offsets_off = ifd_off + ifd_len;
    let counts_off = offsets_off + strip_arr_bytes;
    let jpeg_tables = b"JPEGTBL_KEEP_88";
    let jpeg_tables_off = counts_off + strip_arr_bytes;
    let bad_typo_val = b"BAD_01B5_SECRET";
    let bad_typo_off = jpeg_tables_off + jpeg_tables.len();
    let make_val = b"SECRET_MAKE_NAME";
    let make_off = bad_typo_off + bad_typo_val.len();
    let pixels_off = make_off + make_val.len();

    let mut buf = Vec::with_capacity(pixels_off + strip_count * 2);
    buf.extend_from_slice(b"II*\0");
    buf.extend_from_slice(&u32::try_from(ifd_off).expect("u32").to_le_bytes());
    buf.extend_from_slice(&entry_count.to_le_bytes());
    push_ifd_entry_le(&mut buf, TAG_IMAGE_WIDTH, TYPE_LONG, 1, 2);
    push_ifd_entry_le(
        &mut buf,
        TAG_IMAGE_LENGTH,
        TYPE_LONG,
        1,
        u32::try_from(strip_count).expect("u32"),
    );
    push_ifd_entry_le(
        &mut buf,
        TAG_MAKE,
        TYPE_ASCII,
        u32::try_from(make_val.len()).expect("u32"),
        u32::try_from(make_off).expect("u32"),
    );
    push_ifd_entry_le(
        &mut buf,
        TAG_STRIP_OFFSETS,
        TYPE_LONG,
        u32::try_from(strip_count).expect("u32"),
        u32::try_from(offsets_off).expect("u32"),
    );
    push_ifd_entry_le(
        &mut buf,
        TAG_STRIP_BYTE_COUNTS,
        TYPE_LONG,
        u32::try_from(strip_count).expect("u32"),
        u32::try_from(counts_off).expect("u32"),
    );
    push_ifd_entry_le(
        &mut buf,
        TAG_JPEG_TABLES,
        TYPE_UNDEFINED,
        u32::try_from(jpeg_tables.len()).expect("u32"),
        u32::try_from(jpeg_tables_off).expect("u32"),
    );
    push_ifd_entry_le(
        &mut buf,
        TAG_BAD_LEGACY_TYPO,
        TYPE_UNDEFINED,
        u32::try_from(bad_typo_val.len()).expect("u32"),
        u32::try_from(bad_typo_off).expect("u32"),
    );
    buf.extend_from_slice(&0_u32.to_le_bytes());

    for i in 0..strip_count {
        let off = u32::try_from(pixels_off + i * 2).expect("u32");
        buf.extend_from_slice(&off.to_le_bytes());
    }
    for _ in 0..strip_count {
        buf.extend_from_slice(&2_u32.to_le_bytes());
    }
    buf.extend_from_slice(jpeg_tables);
    buf.extend_from_slice(bad_typo_val);
    buf.extend_from_slice(make_val);
    for i in 0..strip_count {
        buf.push(u8::try_from(i % 251).expect("u8"));
        buf.push(0xA5);
    }
    buf
}

#[test]
fn dng_scrubber_accepts_4500_strips_and_fixes_jpegtables_tag() {
    let raw = build_multi_strip_tiff(STRIP_COUNT_OVER_IFD_LIMIT);
    let scrubbed = scrub_dng_bytes_for_share(&raw).expect("4500-strip DNG must scrub cleanly");
    assert_eq!(scrubbed.len(), raw.len());
    assert!(contains_bytes(&scrubbed, b"JPEGTBL_KEEP_88"));
    assert!(!contains_bytes(&scrubbed, b"BAD_01B5_SECRET"));
    assert!(!contains_bytes(&scrubbed, b"SECRET_MAKE_NAME"));

    let pixel_tail_len = STRIP_COUNT_OVER_IFD_LIMIT * 2;
    assert_eq!(
        &scrubbed[scrubbed.len() - pixel_tail_len..],
        &raw[raw.len() - pixel_tail_len..]
    );

    let gps_only = scrub_tiff_gps_only(&raw).expect("4500-strip GPS-only scrub must succeed");
    assert_eq!(gps_only, raw);
}

#[test]
fn dng_scrubber_fails_closed_when_ifd_chain_depth_exceeded() {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"II*\0");
    buf.extend_from_slice(&8_u32.to_le_bytes());
    for i in 0..OVER_MAX_IFD_CHAIN_DEPTH {
        buf.extend_from_slice(&0_u16.to_le_bytes());
        let next = if i + 1 < OVER_MAX_IFD_CHAIN_DEPTH {
            u32::try_from(8 + (i + 1) * 6).expect("u32")
        } else {
            0
        };
        buf.extend_from_slice(&next.to_le_bytes());
    }
    assert!(matches!(
        scrub_dng_bytes_for_share(&buf),
        Err(ImgMetaError::PayloadLimit(_))
    ));
    assert!(matches!(
        scrub_tiff_gps_only(&buf),
        Err(ImgMetaError::PayloadLimit(_))
    ));
}

fn build_single_sample_track(
    handler: [u8; 4],
    stsd_entry_fourcc: [u8; 4],
    sample_offset: u32,
    sample_len: u32,
    extra_stbl_children: &[u8],
) -> Vec<u8> {
    let mut hdlr_body = vec![0_u8; 24];
    hdlr_body[8..12].copy_from_slice(&handler);
    let hdlr = mp4_box(*b"hdlr", &hdlr_body);

    let sample_entry = mp4_box(stsd_entry_fourcc, &[0_u8; 8]);
    let mut desc_body = vec![0_u8; 8];
    desc_body[4..8].copy_from_slice(&1_u32.to_be_bytes());
    desc_body.extend_from_slice(&sample_entry);
    let desc_box = mp4_box(*b"stsd", &desc_body);

    let mut chunk_map_body = vec![0_u8; 8];
    chunk_map_body[4..8].copy_from_slice(&1_u32.to_be_bytes());
    chunk_map_body.extend_from_slice(&1_u32.to_be_bytes());
    chunk_map_body.extend_from_slice(&1_u32.to_be_bytes());
    chunk_map_body.extend_from_slice(&1_u32.to_be_bytes());
    let chunk_map_box = mp4_box(*b"stsc", &chunk_map_body);

    let mut size_table_body = vec![0_u8; 12];
    size_table_body[8..12].copy_from_slice(&1_u32.to_be_bytes());
    size_table_body.extend_from_slice(&sample_len.to_be_bytes());
    let size_table_box = mp4_box(*b"stsz", &size_table_body);

    let mut offset_table_body = vec![0_u8; 8];
    offset_table_body[4..8].copy_from_slice(&1_u32.to_be_bytes());
    offset_table_body.extend_from_slice(&sample_offset.to_be_bytes());
    let offset_table_box = mp4_box(*b"stco", &offset_table_body);

    let mut stbl_body = [desc_box, chunk_map_box, size_table_box, offset_table_box].concat();
    stbl_body.extend_from_slice(extra_stbl_children);
    let stbl = mp4_box(*b"stbl", &stbl_body);
    let minf = mp4_box(*b"minf", &stbl);
    let mdia = mp4_box(*b"mdia", &[hdlr, minf].concat());
    mp4_box(*b"trak", &mdia)
}

#[test]
fn isobmff_location_scrubs_meta_gpmd_stsd_and_xmp_children_and_full_scrubs_stbl_extras() {
    let ftyp = mp4_box(*b"ftyp", b"isom\x00\x00\x02\x00isom");
    let video_sample = b"VIDEO_FRAME_KEEP_1234";
    let gpmd_sample = b"META_GPMD_LAT_47.3769";
    let mebx_sample = b"META_MEBX_LON_08.5417";
    let other_meta_sample = b"META_CHAPTER_KEEP_999";

    let mdat_payload = [
        video_sample.as_slice(),
        gpmd_sample.as_slice(),
        mebx_sample.as_slice(),
        other_meta_sample.as_slice(),
    ]
    .concat();
    let mdat_data_off = u32::try_from(ftyp.len() + 8).expect("u32");
    let video_off = mdat_data_off;
    let gpmd_off = video_off + u32::try_from(video_sample.len()).expect("u32");
    let mebx_off = gpmd_off + u32::try_from(gpmd_sample.len()).expect("u32");
    let other_off = mebx_off + u32::try_from(mebx_sample.len()).expect("u32");
    let mdat = mp4_box(*b"mdat", &mdat_payload);

    let stbl_secret_uuid = mp4_box(*b"uuid", b"STBL_UUID_SECRET_9999");
    let stbl_secret_free = mp4_box(*b"free", b"STBL_FREE_SLACK_8888");
    let vide_trak = build_single_sample_track(
        *b"vide",
        *b"avc1",
        video_off,
        u32::try_from(video_sample.len()).expect("u32"),
        &[stbl_secret_uuid, stbl_secret_free].concat(),
    );
    let gpmd_trak = build_single_sample_track(
        *b"meta",
        *b"gpmd",
        gpmd_off,
        u32::try_from(gpmd_sample.len()).expect("u32"),
        &[],
    );
    let mebx_trak = build_single_sample_track(
        *b"meta",
        *b"mebx",
        mebx_off,
        u32::try_from(mebx_sample.len()).expect("u32"),
        &[],
    );
    let other_meta_trak = build_single_sample_track(
        *b"meta",
        *b"text",
        other_off,
        u32::try_from(other_meta_sample.len()).expect("u32"),
        &[],
    );

    let mut xmp_uuid_payload = ADOBE_XMP_UUID.to_vec();
    xmp_uuid_payload.extend_from_slice(b"exif:GPSLatitude=47N");
    let mut vendor_uuid_payload = OTHER_VENDOR_UUID.to_vec();
    vendor_uuid_payload.extend_from_slice(b"VENDOR_UUID_KEEP_42");
    let xml_box = mp4_box(*b"xml ", b"<xmp>XML_GPS_SECRET</xmp>");
    let bxml_box = mp4_box(*b"bxml", b"BXML_GPS_SECRET");
    let xmp_uuid_box = mp4_box(*b"uuid", &xmp_uuid_payload);
    let vendor_uuid_box = mp4_box(*b"uuid", &vendor_uuid_payload);
    let mut meta_body = vec![0_u8; 4]; // FullBox version/flags
    meta_body.extend_from_slice(&[xml_box, bxml_box, xmp_uuid_box, vendor_uuid_box].concat());
    let meta_box = mp4_box(*b"meta", &meta_body);

    let moov = mp4_box(
        *b"moov",
        &[vide_trak, gpmd_trak, mebx_trak, other_meta_trak, meta_box].concat(),
    );
    let raw = [ftyp, mdat, moov].concat();

    let loc_clean = scrub_video_location_only_bytes(&raw).expect("location scrub");
    assert_eq!(loc_clean.len(), raw.len());
    for forbidden in [
        gpmd_sample.as_slice(),
        mebx_sample.as_slice(),
        b"XML_GPS_SECRET".as_slice(),
        b"BXML_GPS_SECRET".as_slice(),
        b"exif:GPSLatitude=47N".as_slice(),
    ] {
        assert!(!contains_bytes(&loc_clean, forbidden));
    }
    for preserved in [
        video_sample.as_slice(),
        other_meta_sample.as_slice(),
        b"VENDOR_UUID_KEEP_42".as_slice(),
    ] {
        assert!(contains_bytes(&loc_clean, preserved));
    }

    let full_clean = scrub_isobmff_bytes_for_share(&raw).expect("full scrub");
    assert_eq!(full_clean.len(), raw.len());
    assert!(contains_bytes(&full_clean, video_sample));
    assert!(!contains_bytes(&full_clean, b"STBL_UUID_SECRET_9999"));
    assert!(!contains_bytes(&full_clean, b"STBL_FREE_SLACK_8888"));
    assert!(!contains_bytes(&full_clean, b"VENDOR_UUID_KEEP_42"));
    assert!(!contains_bytes(&full_clean, other_meta_sample));
}

#[test]
fn webm_unknown_size_cluster_scrubs_trailing_tags_and_handles_eof() {
    let ebml_hdr = ebml_elem(
        &[0x1A, 0x45, 0xDF, 0xA3],
        &ebml_elem(&[0x42, 0x82], b"webm"),
    );
    let mut unknown_cluster = Vec::new();
    unknown_cluster.extend_from_slice(&[0x1F, 0x43, 0xB6, 0x75]); // Cluster
    unknown_cluster.extend_from_slice(&[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
    unknown_cluster.extend_from_slice(&ebml_elem(&[0xE7], &[0])); // Timestamp=0
    unknown_cluster.extend_from_slice(&ebml_elem(&[0xA3], b"VP9_BLOCK_DATA")); // SimpleBlock

    let tags = ebml_elem(&[0x12, 0x54, 0xC3, 0x67], b"TRAILING_GPS_SECRET");
    let mut with_tags = ebml_hdr.clone();
    with_tags.extend_from_slice(&[0x18, 0x53, 0x80, 0x67]); // Segment
    with_tags.extend_from_slice(&[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
    with_tags.extend_from_slice(&unknown_cluster);
    with_tags.extend_from_slice(&tags);

    let scrubbed = scrub_webm_bytes_for_share(&with_tags).expect("scrub with trailing tags");
    assert_eq!(scrubbed.len(), with_tags.len());
    assert!(contains_bytes(&scrubbed, b"VP9_BLOCK_DATA"));
    assert!(!contains_bytes(&scrubbed, b"TRAILING_GPS_SECRET"));

    let mut at_eof = ebml_hdr.clone();
    at_eof.extend_from_slice(&[0x18, 0x53, 0x80, 0x67]);
    at_eof.extend_from_slice(&[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
    at_eof.extend_from_slice(&unknown_cluster);
    let scrubbed_eof = scrub_webm_bytes_for_share(&at_eof).expect("scrub at eof");
    assert!(contains_bytes(&scrubbed_eof, b"VP9_BLOCK_DATA"));

    let mut malformed = at_eof;
    malformed.extend_from_slice(&ebml_elem(&[0x42, 0x99], b"UNKNOWN_CHILD"));
    assert!(scrub_webm_bytes_for_share(&malformed).is_err());
}
