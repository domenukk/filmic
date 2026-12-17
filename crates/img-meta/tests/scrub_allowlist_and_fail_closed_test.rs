//! Strict-allowlist and fail-closed contract tests for `img_meta::scrub_*` across JPEG (including
//! MPF gain-map streams and trailing `MotionPhoto` data), PNG, WebP, JPEG XL, LE/BE TIFF & DNG
//! (`DNGPrivateData`, `GPSInfo`, `InteroperabilityIFD`, `MakerNote`, `Make`/`Model`, serials),
//! and streaming ISO-BMFF/`QuickTime` (`MP4`/`MOV`, 64-bit `largesize`, `v0`/`v1` timestamps,
//! `udta`, `meta`/`keys`/`ilst`, `uuid`, `prft`, and confined temporary staging).

use img_meta::{
    ImgMetaError, delete_staged_share_file, extract_jpeg_comments, inject_jpeg_comment,
    inspect_exif, sanitize_staged_display_name, scrub_dng_bytes_for_share,
    scrub_isobmff_bytes_for_share, scrub_jpeg_for_share, scrub_jxl_for_share,
    scrub_media_metadata_for_share, scrub_png_for_share, scrub_webp_for_share,
    stage_scrubbed_video_file_for_share, stage_scrubbed_video_file_in_dir,
    sweep_expired_staged_share_files_in_dir,
};

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn mp4_box(fourcc: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let total = u32::try_from(8 + payload.len()).expect("box fits u32");
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(&fourcc);
    out.extend_from_slice(payload);
    out
}

fn mp4_box64(fourcc: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let total = (16 + payload.len()) as u64;
    let mut out = Vec::with_capacity(16 + payload.len());
    out.extend_from_slice(&1_u32.to_be_bytes());
    out.extend_from_slice(&fourcc);
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

#[test]
fn isobmff_allowlist_wipes_every_non_structural_box_and_preserves_hdr_and_mdat() {
    let ftyp = mp4_box(*b"ftyp", b"qt  \x00\x00\x02\x00qt  ");
    // v1 mvhd with 64-bit non-zero creation & modification timestamps + preserved timescale/duration.
    let mut mvhd_v1_payload = vec![1_u8, 0, 0, 0];
    mvhd_v1_payload.extend_from_slice(&0x0000_0000_DE82_1234_u64.to_be_bytes());
    mvhd_v1_payload.extend_from_slice(&0x0000_0000_DE82_5678_u64.to_be_bytes());
    mvhd_v1_payload.extend_from_slice(&600_u32.to_be_bytes());
    mvhd_v1_payload.extend_from_slice(&1200_u64.to_be_bytes());
    let mvhd = mp4_box(*b"mvhd", &mvhd_v1_payload);

    // Simulated trak with tkhd (v0 timestamp), mdia/minf/stbl (HDR colr + mdcv preserved), and trak/udta secret.
    let mut tkhd_v0 = vec![0_u8, 0, 0, 3];
    tkhd_v0.extend_from_slice(&0xDE82_9999_u32.to_be_bytes());
    tkhd_v0.extend_from_slice(&0xDE82_AAAA_u32.to_be_bytes());
    tkhd_v0.extend_from_slice(&1_u32.to_be_bytes());
    let tkhd = mp4_box(*b"tkhd", &tkhd_v0);
    let colr = mp4_box(*b"colr", b"nclx\x00\x09\x00\x12\x00\x09\x80");
    let stbl = mp4_box(*b"stbl", &colr);
    let minf = mp4_box(*b"minf", &stbl);
    let mdia = mp4_box(*b"mdia", &minf);
    let trak_udta = mp4_box(
        *b"udta",
        &mp4_box(*b"GPMF", b"GOPRO_GPS_47.3769_SERIAL_999"),
    );
    let trak = mp4_box(*b"trak", &[tkhd, mdia, trak_udta].concat());

    // moov/udta with ©xyz, ©nam, ©mak, ©mod, ID32, and moov/meta with originating.signature.
    let udta_children = [
        mp4_box(*b"\xA9xyz", b"+47.3769+008.5417/"),
        mp4_box(*b"\xA9nam", b"Home_Street_2026.mov"),
        mp4_box(*b"\xA9mak", b"CameraMakerCorp"),
        mp4_box(*b"\xA9mod", b"ModelX-Pro"),
        mp4_box(*b"ID32", b"ID3_PRIVATE_OWNER"),
    ]
    .concat();
    let udta = mp4_box64(*b"udta", &udta_children);
    let meta = mp4_box(
        *b"meta",
        b"\0\0\0\0com.apple.photos.originating.signature=UUID-SECRET-7777",
    );
    let vendor_uuid = mp4_box(*b"uuid", b"0123456789ABCDEFSONY_USMT_GPS_SECRET");
    let prft = mp4_box(*b"prft", b"\0\0\0\0\0\0\0\x01NTP_WALL_CLOCK_SECRET");
    let moov = mp4_box(*b"moov", &[mvhd, trak, udta, meta].concat());
    let mdat_payload = b"H265_BITSTREAM_EXACT_BYTES_0123456789";
    let mdat = mp4_box64(*b"mdat", mdat_payload);

    let full = [ftyp, moov, vendor_uuid, prft, mdat].concat();
    let scrubbed = scrub_isobmff_bytes_for_share(&full).expect("scrub rich MP4/MOV");

    // 1. Exact byte length and untouched mdat + HDR BT.2100 HLG colr box.
    assert_eq!(scrubbed.len(), full.len());
    assert!(contains_bytes(&scrubbed, mdat_payload));
    assert!(contains_bytes(
        &scrubbed,
        b"nclx\x00\x09\x00\x12\x00\x09\x80"
    ));

    // 2. Every single metadata, vendor, UUID, title, make/model, signature, GPMF, and NTP secret is gone.
    for forbidden in [
        b"47.3769".as_slice(),
        b"008.5417",
        b"Home_Street_2026",
        b"CameraMakerCorp",
        b"ModelX-Pro",
        b"ID3_PRIVATE_OWNER",
        b"originating.signature",
        b"UUID-SECRET-7777",
        b"SONY_USMT_GPS_SECRET",
        b"GOPRO_GPS_47.3769",
        b"NTP_WALL_CLOCK_SECRET",
    ] {
        assert!(
            !contains_bytes(&scrubbed, forbidden),
            "leaked forbidden payload: {:?}",
            core::str::from_utf8(forbidden)
        );
    }

    // 3. v1 mvhd 64-bit timestamps zeroed while timescale (600) remains intact.
    assert_eq!(&scrubbed[40..56], &[0_u8; 16]);
    assert_eq!(&scrubbed[56..60], &600_u32.to_be_bytes());
}

#[test]
fn dng_allowlist_strips_private_data_make_model_gps_interop_and_vendor_tags_in_le_and_be() {
    // Build a big-endian Classic TIFF/DNG with StripOffsets, StripByteCounts, Orientation,
    // DNGPrivateData (0xC634), Make (0x010F), GPSInfo (0x8825), and unknown vendor tag (0xFE01).
    let mut dng = vec![0_u8; 256];
    dng[0..4].copy_from_slice(&[b'M', b'M', 0x00, 0x2A]);
    dng[4..8].copy_from_slice(&8_u32.to_be_bytes()); // IFD0 at offset 8
    let entry_count = 7_u16;
    dng[8..10].copy_from_slice(&entry_count.to_be_bytes());
    let write_entry = |buf: &mut [u8], idx: usize, tag: u16, ty: u16, cnt: u32, val: u32| {
        let o = 10 + idx * 12;
        buf[o..o + 2].copy_from_slice(&tag.to_be_bytes());
        buf[o + 2..o + 4].copy_from_slice(&ty.to_be_bytes());
        buf[o + 4..o + 8].copy_from_slice(&cnt.to_be_bytes());
        buf[o + 8..o + 12].copy_from_slice(&val.to_be_bytes());
    };
    write_entry(&mut dng, 0, 0x010F, 2, 12, 120); // Make -> "SecretMake\0\0"
    write_entry(&mut dng, 1, 0x0111, 4, 1, 224); // StripOffsets -> 224 (KEEP)
    write_entry(&mut dng, 2, 0x0112, 3, 1, 6 << 16); // Orientation = 6 (KEEP)
    write_entry(&mut dng, 3, 0x0117, 4, 1, 16); // StripByteCounts = 16 (KEEP)
    write_entry(&mut dng, 4, 0x8825, 4, 1, 180); // GPSInfo IFD -> 180 (SCRUB + WIPE)
    write_entry(&mut dng, 5, 0xC634, 1, 18, 136); // DNGPrivateData -> "MAKERNOTE_SERIAL_1"
    write_entry(&mut dng, 6, 0xFE01, 2, 12, 160); // Unknown vendor tag -> "VENDOR_LEAK\0"
    dng[120..132].copy_from_slice(b"SecretMake\0\0");
    dng[136..154].copy_from_slice(b"MAKERNOTE_SERIAL_1");
    dng[160..172].copy_from_slice(b"VENDOR_LEAK\0");
    // GPS sub-IFD at 180 with 1 out-of-line entry at 200.
    dng[180..182].copy_from_slice(&1_u16.to_be_bytes());
    dng[182..184].copy_from_slice(&0x0002_u16.to_be_bytes());
    dng[184..186].copy_from_slice(&5_u16.to_be_bytes());
    dng[186..190].copy_from_slice(&1_u32.to_be_bytes());
    dng[190..194].copy_from_slice(&200_u32.to_be_bytes());
    dng[200..208].copy_from_slice(b"GPS_DATA");
    let cfa_pixels = *b"RAW_CFA_PIXELS!!";
    dng[224..240].copy_from_slice(&cfa_pixels);

    let scrubbed = scrub_dng_bytes_for_share(&dng).expect("scrub BE DNG");
    assert_eq!(scrubbed.len(), dng.len());
    // Exactly 3 allowlisted tags remain: StripOffsets, Orientation, StripByteCounts.
    assert_eq!(u16::from_be_bytes([scrubbed[8], scrubbed[9]]), 3);
    assert_eq!(&scrubbed[224..240], &cfa_pixels);
    for forbidden in [
        b"SecretMake".as_slice(),
        b"MAKERNOTE_SERIAL_1",
        b"VENDOR_LEAK",
        b"GPS_DATA",
    ] {
        assert!(!contains_bytes(&scrubbed, forbidden));
    }
    assert!(inspect_exif(&scrubbed).gps.is_none());
}

#[test]
fn jpeg_allowlist_strips_c2pa_ducky_vendor_and_motionphoto_tail_while_keeping_icc() {
    let mut raw_jpg = Vec::new();
    let enc = jpeg_encoder::Encoder::new(&mut raw_jpg, 90);
    enc.encode(&[128_u8; 8 * 8 * 3], 8, 8, jpeg_encoder::ColorType::Rgb)
        .expect("encode jpeg");
    // Inject APP2 ICC_PROFILE, APP1 EXIF, APP11 JUMBF/C2PA, APP12 Ducky, APP15 vendor, COM, and tail.
    let make_seg = |marker: u8, body: &[u8]| -> Vec<u8> {
        let len = u16::try_from(body.len() + 2).expect("seg len");
        let mut s = vec![0xFF, marker];
        s.extend_from_slice(&len.to_be_bytes());
        s.extend_from_slice(body);
        s
    };
    let mut rich = Vec::new();
    rich.extend_from_slice(&raw_jpg[..2]);
    rich.extend_from_slice(&make_seg(0xE2, b"ICC_PROFILE\0\x01\x01sRGB_KEEP"));
    rich.extend_from_slice(&make_seg(0xE1, b"Exif\0\0GPS_SECRET"));
    rich.extend_from_slice(&make_seg(0xEB, b"JP\0\0C2PA_SIGNER_NAME"));
    rich.extend_from_slice(&make_seg(0xEC, b"Ducky\0\x01QUALITY_SECRET"));
    rich.extend_from_slice(&make_seg(0xEF, b"VENDOR_APP15_SERIAL"));
    rich.extend_from_slice(&raw_jpg[2..]);
    let mut with_com = inject_jpeg_comment(&rich, "AUTHOR_COMMENT_SECRET");
    with_com.extend_from_slice(b"\0\0\0\x18ftypmp42MOTION_PHOTO_GPS");

    let clean = scrub_jpeg_for_share(&with_com).expect("scrub jpeg");
    assert!(contains_bytes(&clean, b"ICC_PROFILE\0\x01\x01sRGB_KEEP"));
    assert_eq!(extract_jpeg_comments(&clean), Vec::<String>::new());
    for forbidden in [
        b"GPS_SECRET".as_slice(),
        b"C2PA_SIGNER_NAME",
        b"Ducky",
        b"VENDOR_APP15_SERIAL",
        b"AUTHOR_COMMENT_SECRET",
        b"MOTION_PHOTO_GPS",
    ] {
        assert!(!contains_bytes(&clean, forbidden));
    }
    assert!(image::load_from_memory(&clean).is_ok());
}

#[test]
fn fail_closed_errors_on_corrupt_truncated_bigtiff_proprietary_and_staging_failures() {
    // 1. Empty, random, BigTIFF, Canon CR3, Fujifilm RAF, truncated JPEG/PNG/WebP/JXL/DNG/MP4 all Err!
    let bad_inputs: &[&[u8]] = &[
        b"",
        b"not a media file at all",
        b"II+\0\x08\0\0\0\0\0\0\0\0\0\0\0",
        b"MM\0+\0\x08\0\0\0\0\0\0\0\0\0\0",
        b"FUJIFILMCCD-RAW 0201FF123456X-T5",
        &[0xFF, 0xD8, 0xFF, 0xE1, 0xFF, 0xFF],
        b"\x89PNG\r\n\x1A\n\0\0\0\x0DIHDRtrunc",
        b"RIFF\xFF\0\0\0WEBP",
        b"\0\0\0\x0CJXL \r\n\x87\n\0\0\0\xFFjumb",
        b"II*\0\xFF\xFF\0\0",
        b"\0\0\0\xFFftypisom",
    ];
    for sample in bad_inputs {
        assert!(
            scrub_media_metadata_for_share(sample).is_err(),
            "must fail closed on malformed/unsupported sample: {sample:?}"
        );
    }
    assert!(matches!(
        scrub_dng_bytes_for_share(b"II+\0\x08\0\0\0"),
        Err(ImgMetaError::UnsupportedFeature(_))
    ));
    assert!(scrub_png_for_share(b"\x89PNG\r\n\x1A\n").is_err());
    assert!(scrub_webp_for_share(b"RIFF\x04\0\0\0WEBP").is_err());
    assert!(scrub_jxl_for_share(b"\0\0\0\x0CJXL \r\n\x87\n").is_err());

    // 2. Staging fails closed on missing or corrupt MP4 and leaves ZERO partial files on disk.
    let tmp = std::env::temp_dir().join(format!("img_meta_scrub_test_{}", std::process::id()));
    drop(std::fs::remove_dir_all(&tmp));
    std::fs::create_dir_all(&tmp).expect("mkdir");
    let stage_dir = tmp.join("staging");
    let corrupt_src = tmp.join("corrupt.mp4");
    std::fs::write(&corrupt_src, b"\0\0\0\xFFftypisom_TRUNCATED_GPS_47.3769").expect("write");
    assert!(
        stage_scrubbed_video_file_in_dir(&corrupt_src, "corrupt.mp4", &stage_dir).is_err(),
        "corrupt MP4 staging must fail closed"
    );
    let leftover = std::fs::read_dir(&stage_dir).expect("read_dir").count();
    assert_eq!(leftover, 0, "failed staging must leave zero partial files");
    assert!(stage_scrubbed_video_file_for_share(&tmp.join("missing.mp4"), "x.mp4").is_err());

    // 3. Path traversal sanitization, outside-staging delete guard, and expiry sweep.
    assert_eq!(
        sanitize_staged_display_name("../../evil/clip.mp4"),
        "clip.mp4"
    );
    assert_eq!(sanitize_staged_display_name(r"..\nested\.."), "clip.mp4");
    let long_name = format!("{}.webm", "a".repeat(160));
    let sanitized_long = sanitize_staged_display_name(&long_name);
    assert!(sanitized_long.len() <= 120);
    assert!(
        std::path::Path::new(&sanitized_long)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("webm")),
        "extension must survive >120B truncation, got {sanitized_long}"
    );
    assert!(!delete_staged_share_file(&corrupt_src).expect("guard"));
    assert_eq!(
        sweep_expired_staged_share_files_in_dir(&stage_dir, core::time::Duration::from_secs(60))
            .expect("sweep"),
        0
    );
    std::fs::remove_dir_all(&tmp).expect("cleanup");
}

fn ebml_vint_size(len: usize) -> Vec<u8> {
    let n = len as u64;
    if n < 0x7F {
        vec![0x80 | u8::try_from(n).expect("u8")]
    } else if n < 0x3FFF {
        let v = 0x4000_u16 | u16::try_from(n).expect("u16");
        v.to_be_bytes().to_vec()
    } else {
        let v = 0x1000_0000_u32 | u32::try_from(n).expect("u32");
        v.to_be_bytes().to_vec()
    }
}

fn ebml_elem(id: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(id.len() + 4 + payload.len());
    out.extend_from_slice(id);
    out.extend_from_slice(&ebml_vint_size(payload.len()));
    out.extend_from_slice(payload);
    out
}

#[test]
fn webm_allowlist_scrubs_metadata_and_demuxes_cleanly_with_matroska_demuxer() {
    let ebml_hdr = ebml_elem(
        &[0x1A, 0x45, 0xDF, 0xA3],
        &[
            ebml_elem(&[0x42, 0x86], &[1]),
            ebml_elem(&[0x42, 0xF7], &[1]),
            ebml_elem(&[0x42, 0xF2], &[4]),
            ebml_elem(&[0x42, 0xF3], &[8]),
            ebml_elem(&[0x42, 0x82], b"webm"),
            ebml_elem(&[0x42, 0x87], &[4]),
            ebml_elem(&[0x42, 0x85], &[2]),
        ]
        .concat(),
    );
    let info = ebml_elem(
        &[0x15, 0x49, 0xA9, 0x66],
        &[
            ebml_elem(&[0x2A, 0xD7, 0xB1], &1_000_000_u32.to_be_bytes()),
            ebml_elem(&[0x44, 0x61], &789_000_000_000_i64.to_be_bytes()), // DateUTC
            ebml_elem(&[0x4D, 0x80], b"Chrome_Muxer_SECRET"),             // MuxingApp
            ebml_elem(&[0x57, 0x41], b"Filmic_Web_SECRET"),               // WritingApp
            ebml_elem(&[0x7B, 0xA9], b"PRIVATE_TITLE_ZURICH"),            // Title
            ebml_elem(&[0x73, 0xA4], b"0123456789ABCDEF"),                // SegmentUID
        ]
        .concat(),
    );
    let video_el = ebml_elem(
        &[0xE0],
        &[
            ebml_elem(&[0xB0], &64_u16.to_be_bytes()),
            ebml_elem(&[0xBA], &64_u16.to_be_bytes()),
        ]
        .concat(),
    );
    let track_entry = ebml_elem(
        &[0xAE],
        &[
            ebml_elem(&[0xD7], &[1]),
            ebml_elem(&[0x73, 0xC5], &42_u64.to_be_bytes()), // TrackUID (dropped)
            ebml_elem(&[0x83], &[1]),                        // TrackType=video
            ebml_elem(&[0x86], b"V_VP9"),                    // CodecID
            ebml_elem(&[0x53, 0x6E], b"CAMERA_TRACK_NAME_SECRET"), // Name (dropped)
            video_el,
        ]
        .concat(),
    );
    let tracks = ebml_elem(&[0x16, 0x54, 0xAE, 0x6B], &track_entry);
    let tags = ebml_elem(&[0x12, 0x54, 0xC3, 0x67], b"GPS_47.3769N_8.5417E_TAG");
    let void_slack = ebml_elem(&[0xEC], b"OLD_VOID_SLACK_SECRET");
    let cluster = ebml_elem(
        &[0x1F, 0x43, 0xB6, 0x75],
        &ebml_elem(&[0xE7], &[0]), // Timestamp=0
    );
    let seg_body = [info, tracks, tags, void_slack, cluster].concat();
    let fixed_webm = [
        ebml_hdr.clone(),
        ebml_elem(&[0x18, 0x53, 0x80, 0x67], &seg_body),
    ]
    .concat();

    // Unknown-size streaming Segment (MediaRecorder style: 0x01FFFFFFFFFFFFFF)
    let mut streaming_webm = ebml_hdr;
    streaming_webm.extend_from_slice(&[0x18, 0x53, 0x80, 0x67]);
    streaming_webm.extend_from_slice(&[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
    streaming_webm.extend_from_slice(&seg_body);

    for raw in [fixed_webm, streaming_webm] {
        let clean = img_meta::scrub_video_bytes_for_share(&raw).expect("scrub webm");
        assert_eq!(clean.len(), raw.len());
        for forbidden in [
            b"Chrome_Muxer_SECRET".as_slice(),
            b"Filmic_Web_SECRET",
            b"PRIVATE_TITLE_ZURICH",
            b"0123456789ABCDEF",
            b"CAMERA_TRACK_NAME_SECRET",
            b"GPS_47.3769N_8.5417E_TAG",
            b"OLD_VOID_SLACK_SECRET",
        ] {
            assert!(!contains_bytes(&clean, forbidden));
        }
        let mkv = matroska_demuxer::MatroskaFile::open(std::io::Cursor::new(&clean))
            .expect("demux scrubbed webm");
        assert!(mkv.info().date_utc().is_none());
        assert!(mkv.info().title().is_none());
        assert_eq!(mkv.info().muxing_app(), "");
        assert_eq!(mkv.info().writing_app(), "");
        assert_eq!(mkv.tracks().len(), 1);
        assert_eq!(mkv.tracks()[0].codec_id(), "V_VP9");
        assert!(mkv.tracks()[0].name().is_none());
    }
}

fn test_mp4_box(fourcc: [u8; 4], body: &[u8]) -> Vec<u8> {
    let len = u32::try_from(8 + body.len()).expect("len");
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&fourcc);
    out.extend_from_slice(body);
    out
}

fn test_mp4_single_sample_track(
    subtype: [u8; 4],
    handler_name: &[u8],
    chunk_off: u32,
    sample_len: u32,
) -> Vec<u8> {
    let mut hdlr_body = Vec::from([0_u8; 4]);
    hdlr_body.extend_from_slice(b"mhlr");
    hdlr_body.extend_from_slice(&subtype);
    hdlr_body.extend_from_slice(b"appl\0\0\0\0\0\0\0\0");
    hdlr_body.extend_from_slice(handler_name);
    let hdlr = test_mp4_box(*b"hdlr", &hdlr_body);
    let chunk_offsets_box = test_mp4_box(
        *b"stco",
        &[
            0_u32.to_be_bytes(),
            1_u32.to_be_bytes(),
            chunk_off.to_be_bytes(),
        ]
        .concat(),
    );
    let sample_to_chunk_box = test_mp4_box(
        *b"stsc",
        &[
            0_u32.to_be_bytes(),
            1_u32.to_be_bytes(),
            1_u32.to_be_bytes(),
            1_u32.to_be_bytes(),
            1_u32.to_be_bytes(),
        ]
        .concat(),
    );
    let sample_size_box = test_mp4_box(
        *b"stsz",
        &[
            0_u32.to_be_bytes(),
            sample_len.to_be_bytes(),
            1_u32.to_be_bytes(),
        ]
        .concat(),
    );
    let stbl = test_mp4_box(
        *b"stbl",
        &[chunk_offsets_box, sample_to_chunk_box, sample_size_box].concat(),
    );
    test_mp4_box(
        *b"trak",
        &test_mp4_box(*b"mdia", &[hdlr, test_mp4_box(*b"minf", &stbl)].concat()),
    )
}

#[test]
fn isobmff_scrubs_free_slack_hdlr_name_and_timed_metadata_tracks() {
    let ftyp = test_mp4_box(*b"ftyp", b"isom\0\0\x02\0isommp41");
    let free_slack = test_mp4_box(*b"free", b"OLD_UNZEROED_UDTA_SLACK");
    let mdat_header_off = u32::try_from(ftyp.len() + free_slack.len()).expect("off");
    let video_sample_off = mdat_header_off + 8;
    let video_sample = b"VIDEO_FRAME_KEEP";
    let gpmd_sample_off = video_sample_off + u32::try_from(video_sample.len()).expect("vlen");
    let gpmd_sample = b"GPMD_GPS_47.3769N";
    let mdat = test_mp4_box(
        *b"mdat",
        &[video_sample.as_slice(), gpmd_sample.as_slice()].concat(),
    );
    let video_trak = test_mp4_single_sample_track(
        *b"vide",
        b"Apple Core Media Video Handler\0",
        video_sample_off,
        u32::try_from(video_sample.len()).expect("len"),
    );
    let gpmd_trak = test_mp4_single_sample_track(
        *b"gpmd",
        b"GoPro MET Telemetry\0",
        gpmd_sample_off,
        u32::try_from(gpmd_sample.len()).expect("len"),
    );
    let moov = test_mp4_box(*b"moov", &[video_trak, gpmd_trak].concat());
    let raw = [ftyp, free_slack, mdat, moov].concat();

    let clean = scrub_isobmff_bytes_for_share(&raw).expect("scrub mp4");
    assert_eq!(clean.len(), raw.len());
    assert!(contains_bytes(&clean, video_sample));
    assert!(contains_bytes(&clean, b"vide"));
    for forbidden in [
        b"OLD_UNZEROED_UDTA_SLACK".as_slice(),
        b"Apple Core Media Video Handler",
        b"GoPro MET Telemetry",
        b"GPMD_GPS_47.3769N",
        b"appl",
    ] {
        assert!(!contains_bytes(&clean, forbidden));
    }
}

#[test]
fn jpeg_inter_scan_com_jfif_thumbnail_and_tiff_malformed_gps_and_thumb_preview() {
    // 1. Multi-scan JPEG with inter-scan COM + JFIF embedded RGB thumbnail.
    let mut jfif = Vec::from(*b"JFIF\0\x01\x01\x00\x00\x01\x00\x01\x01\x01");
    jfif.extend_from_slice(b"RGB"); // 1x1 thumbnail
    let seg = |m: u8, body: &[u8]| -> Vec<u8> {
        let len = u16::try_from(body.len() + 2).expect("len");
        [&[0xFF, m][..], &len.to_be_bytes(), body].concat()
    };
    let mut multi_scan = vec![0xFF, 0xD8];
    multi_scan.extend_from_slice(&seg(0xE0, &jfif));
    multi_scan.extend_from_slice(&seg(0xDA, &[1, 1, 0, 0, 63, 0]));
    multi_scan.extend_from_slice(&[0x12, 0x34, 0xFF, 0x00, 0x56]); // entropy bytes
    multi_scan.extend_from_slice(&seg(0xFE, b"INTER_SCAN_SECRET_COMMENT"));
    multi_scan.extend_from_slice(&seg(0xDA, &[1, 1, 0, 1, 63, 0]));
    multi_scan.extend_from_slice(&[0x78, 0x9A, 0xFF, 0xD9]);
    let scrubbed_jpg = scrub_jpeg_for_share(&multi_scan).expect("scrub progressive jpeg");
    assert!(!contains_bytes(&scrubbed_jpg, b"INTER_SCAN_SECRET_COMMENT"));
    assert!(!contains_bytes(&scrubbed_jpg, b"RGB"));

    // 2. TIFF with malformed GPSInfo pointer must fail closed.
    let mut bad_tiff = Vec::from(*b"II*\0\x08\0\0\0");
    bad_tiff.extend_from_slice(&1_u16.to_le_bytes()); // 1 entry
    bad_tiff.extend_from_slice(&0x8825_u16.to_le_bytes()); // GPSInfo
    bad_tiff.extend_from_slice(&4_u16.to_le_bytes()); // LONG
    bad_tiff.extend_from_slice(&1_u32.to_le_bytes());
    bad_tiff.extend_from_slice(&0x0000_9999_u32.to_le_bytes()); // out-of-bounds offset
    bad_tiff.extend_from_slice(&0_u32.to_le_bytes());
    assert!(scrub_dng_bytes_for_share(&bad_tiff).is_err());

    // 3. TIFF embedded JPEG preview (0x0201/0x0202) gets recursively scrubbed in place.
    let mut thumb = Vec::new();
    jpeg_encoder::Encoder::new(&mut thumb, 85)
        .encode(&[64_u8; 4 * 4 * 3], 4, 4, jpeg_encoder::ColorType::Rgb)
        .expect("thumb");
    let dirty_thumb = inject_jpeg_comment(&thumb, "THUMB_EMBEDDED_SECRET");
    let thumb_off = 8_u32 + 2 + 2 * 12 + 4;
    let mut tiff_with_thumb = Vec::from(*b"II*\0\x08\0\0\0");
    tiff_with_thumb.extend_from_slice(&2_u16.to_le_bytes());
    tiff_with_thumb.extend_from_slice(&0x0201_u16.to_le_bytes());
    tiff_with_thumb.extend_from_slice(&4_u16.to_le_bytes());
    tiff_with_thumb.extend_from_slice(&1_u32.to_le_bytes());
    tiff_with_thumb.extend_from_slice(&thumb_off.to_le_bytes());
    tiff_with_thumb.extend_from_slice(&0x0202_u16.to_le_bytes());
    tiff_with_thumb.extend_from_slice(&4_u16.to_le_bytes());
    tiff_with_thumb.extend_from_slice(&1_u32.to_le_bytes());
    tiff_with_thumb
        .extend_from_slice(&u32::try_from(dirty_thumb.len()).expect("len").to_le_bytes());
    tiff_with_thumb.extend_from_slice(&0_u32.to_le_bytes());
    tiff_with_thumb.extend_from_slice(&dirty_thumb);
    let clean_tiff = scrub_dng_bytes_for_share(&tiff_with_thumb).expect("scrub tiff thumb");
    assert_eq!(clean_tiff.len(), tiff_with_thumb.len());
    assert!(!contains_bytes(&clean_tiff, b"THUMB_EMBEDDED_SECRET"));
}

fn build_meta_keys_box(entries: &[([u8; 4], &[u8])]) -> Vec<u8> {
    let mut body = vec![0_u8, 0, 0, 0];
    body.extend_from_slice(&u32::try_from(entries.len()).expect("len").to_be_bytes());
    for (ns, val) in entries {
        let sz = u32::try_from(8 + val.len()).expect("key size");
        body.extend_from_slice(&sz.to_be_bytes());
        body.extend_from_slice(ns);
        body.extend_from_slice(val);
    }
    mp4_box(*b"keys", &body)
}

fn build_ilst_index_item(index_one_based: u32, payload: &[u8]) -> Vec<u8> {
    let data = mp4_box(
        *b"data",
        &[&[0_u8, 0, 0, 1, 0, 0, 0, 0][..], payload].concat(),
    );
    mp4_box(index_one_based.to_be_bytes(), &data)
}

fn build_rich_location_mp4_fixture(creation_ts: u32, mod_ts: u32) -> Vec<u8> {
    let ftyp = mp4_box(*b"ftyp", b"qt  \x00\x00\x02\x00qt  ");
    let mut mvhd_body = vec![0_u8, 0, 0, 0];
    mvhd_body.extend_from_slice(&creation_ts.to_be_bytes());
    mvhd_body.extend_from_slice(&mod_ts.to_be_bytes());
    mvhd_body.extend_from_slice(&600_u32.to_be_bytes());
    mvhd_body.extend_from_slice(&1800_u32.to_be_bytes());
    let mvhd = mp4_box(*b"mvhd", &mvhd_body);

    let mdat_off = u32::try_from(ftyp.len()).expect("off");
    let video_sample_off = mdat_off + 8;
    let video_sample = b"HDR_HEVC_VIDEO_FRAME_KEEP_012345";
    let audio_sample_off = video_sample_off + u32::try_from(video_sample.len()).expect("vlen");
    let audio_sample = b"AAC_AUDIO_FRAME_KEEP_6789";
    let gpmd_sample_off = audio_sample_off + u32::try_from(audio_sample.len()).expect("alen");
    let gpmd_sample = b"GPMD_GPS_47.3769N_8.5417E";
    let camm_sample_off = gpmd_sample_off + u32::try_from(gpmd_sample.len()).expect("glen");
    let camm_sample = b"CAMM_GPS_ALT_408M_SECRET";
    let nmea_sample_off = camm_sample_off + u32::try_from(camm_sample.len()).expect("clen");
    let nmea_sample = b"$GPGGA,123519,4807.038,N,01131.000,E";
    let mdat = mp4_box(
        *b"mdat",
        &[
            video_sample.as_slice(),
            audio_sample.as_slice(),
            gpmd_sample.as_slice(),
            camm_sample.as_slice(),
            nmea_sample.as_slice(),
        ]
        .concat(),
    );

    let mut video_trak_inner = Vec::new();
    let mut tkhd_body = vec![0_u8, 0, 0, 3];
    tkhd_body.extend_from_slice(&creation_ts.to_be_bytes());
    tkhd_body.extend_from_slice(&mod_ts.to_be_bytes());
    tkhd_body.extend_from_slice(&1_u32.to_be_bytes());
    video_trak_inner.extend_from_slice(&mp4_box(*b"tkhd", &tkhd_body));
    let video_base_trak = test_mp4_single_sample_track(
        *b"vide",
        b"Filmic Video\0",
        video_sample_off,
        u32::try_from(video_sample.len()).expect("vlen"),
    );
    video_trak_inner.extend_from_slice(&video_base_trak[8..]);
    let color_atoms = [
        mp4_box(*b"colr", b"nclx\x00\x09\x00\x12\x00\x09\x80"),
        mp4_box(*b"clli", &[0x03, 0xE8, 0x01, 0x90]),
        mp4_box(*b"mdcv", b"BT2020_MASTERING_KEEP_24"),
    ]
    .concat();
    video_trak_inner.extend_from_slice(&mp4_box(*b"edts", &color_atoms));
    let trak_udta = mp4_box(
        *b"udta",
        &[
            mp4_box(*b"\xA9xyz", b"+47.3769+008.5417/"),
            mp4_box(*b"\xA9cmt", b"KEEP_TRAK_CAPTION"),
        ]
        .concat(),
    );
    video_trak_inner.extend_from_slice(&trak_udta);
    let video_trak = mp4_box(*b"trak", &video_trak_inner);

    let sound_trak = test_mp4_single_sample_track(
        *b"soun",
        b"Filmic Audio\0",
        audio_sample_off,
        u32::try_from(audio_sample.len()).expect("alen"),
    );
    let gpmd_trak = test_mp4_single_sample_track(
        *b"gpmd",
        b"GoPro Telemetry\0",
        gpmd_sample_off,
        u32::try_from(gpmd_sample.len()).expect("glen"),
    );
    let camm_trak = test_mp4_single_sample_track(
        *b"camm",
        b"Camera Motion Metadata\0",
        camm_sample_off,
        u32::try_from(camm_sample.len()).expect("clen"),
    );
    let nmea_trak = test_mp4_single_sample_track(
        *b"nmea",
        b"NMEA GPS\0",
        nmea_sample_off,
        u32::try_from(nmea_sample.len()).expect("nlen"),
    );

    let (moov_udta, iso_meta, qt_meta) = build_location_udta_and_meta_boxes();
    let moov = mp4_box(
        *b"moov",
        &[
            mvhd, video_trak, sound_trak, gpmd_trak, camm_trak, nmea_trak, moov_udta, iso_meta,
            qt_meta,
        ]
        .concat(),
    );
    [ftyp, mdat, moov].concat()
}

fn build_location_udta_and_meta_boxes() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let udta_children = [
        mp4_box(*b"\xA9xyz", b"+47.3769+008.5417+408.0/"),
        mp4_box(*b"loci", b"\0\0\0\0LOCI_ZURICH_SECRET"),
        mp4_box(*b"xyz ", b"XYZ_SPACE_SECRET"),
        mp4_box(*b"GPS ", b"GPS_UPPER_SECRET"),
        mp4_box(*b"gps ", b"GPS_LOWER_SECRET"),
        mp4_box(*b"\xA9nam", b"KEEP_CLIP_TITLE_2026"),
        mp4_box(*b"\xA9day", b"2026-12-04T20:00:00Z"),
        mp4_box(*b"\xA9too", b"Filmic Engine 1.0"),
        mp4_box(*b"\xA9cmt", b"KEEP_MOVIE_COMMENT"),
        vec![0_u8, 0, 0, 0],
    ]
    .concat();
    let moov_udta = mp4_box(*b"udta", &udta_children);

    let iso_keys = build_meta_keys_box(&[
        (*b"mdta", b"com.apple.quicktime.location.ISO6709"),
        (*b"mdta", b"com.apple.quicktime.title"),
        (
            *b"mdta",
            b"com.apple.quicktime.location.accuracy.horizontal",
        ),
        (*b"mdta", b"com.android.location"),
        (*b"mdta", b"com.filmic.recipe_name"),
    ]);
    let iso_ilst = mp4_box(
        *b"ilst",
        &[
            build_ilst_index_item(1, b"+47.3769+008.5417/"),
            build_ilst_index_item(2, b"KEEP_ISO_META_TITLE"),
            build_ilst_index_item(3, b"HORIZONTAL_ACCURACY_3.5M"),
            build_ilst_index_item(4, b"ANDROID_GPS_SECRET"),
            build_ilst_index_item(5, b"KEEP_RECIPE_CHROME64"),
        ]
        .concat(),
    );
    let iso_hdlr = mp4_box(*b"hdlr", b"\0\0\0\0\0\0\0\0mdta\0\0\0\0\0\0\0\0\0\0\0\0\0");
    let iso_meta = mp4_box(
        *b"meta",
        &[&[0_u8, 0, 0, 0][..], &iso_hdlr, &iso_keys, &iso_ilst].concat(),
    );

    let qt_keys = build_meta_keys_box(&[
        (*b"mdta", b"com.custom.GPSCoordinates"),
        (*b"mdta", b"com.custom.Software"),
    ]);
    let qt_ilst = mp4_box(
        *b"ilst",
        &[
            build_ilst_index_item(1, b"QT_NON_FULLBOX_GPS_SECRET"),
            build_ilst_index_item(2, b"KEEP_QT_SOFTWARE_TAG"),
        ]
        .concat(),
    );
    let qt_meta = mp4_box(*b"meta", &[iso_hdlr, qt_keys, qt_ilst].concat());
    (moov_udta, iso_meta, qt_meta)
}

#[test]
fn isobmff_location_only_scrubs_iso_and_qt_meta_udta_and_gps_tracks_preserving_media_and_captions()
{
    let creation_ts = 0xDE82_1111_u32;
    let mod_ts = 0xDE82_2222_u32;
    let raw = build_rich_location_mp4_fixture(creation_ts, mod_ts);

    let clean = img_meta::scrub_video_location_only_bytes(&raw).expect("location-only scrub");
    assert_eq!(clean.len(), raw.len(), "file byte length must stay exact");

    for forbidden in [
        b"47.3769".as_slice(),
        b"008.5417",
        b"LOCI_ZURICH_SECRET",
        b"XYZ_SPACE_SECRET",
        b"GPS_UPPER_SECRET",
        b"GPS_LOWER_SECRET",
        b"HORIZONTAL_ACCURACY_3.5M",
        b"ANDROID_GPS_SECRET",
        b"QT_NON_FULLBOX_GPS_SECRET",
        b"GPMD_GPS_47.3769N_8.5417E",
        b"CAMM_GPS_ALT_408M_SECRET",
        b"$GPGGA,123519",
    ] {
        assert!(
            !contains_bytes(&clean, forbidden),
            "location-only scrub leaked {:?}",
            core::str::from_utf8(forbidden)
        );
    }

    for preserved in [
        b"HDR_HEVC_VIDEO_FRAME_KEEP_012345".as_slice(),
        b"AAC_AUDIO_FRAME_KEEP_6789",
        b"vide",
        b"soun",
        &creation_ts.to_be_bytes(),
        &mod_ts.to_be_bytes(),
        b"nclx\x00\x09\x00\x12\x00\x09\x80",
        b"BT2020_MASTERING_KEEP_24",
        b"KEEP_TRAK_CAPTION",
        b"KEEP_CLIP_TITLE_2026",
        b"2026-12-04T20:00:00Z",
        b"Filmic Engine 1.0",
        b"KEEP_MOVIE_COMMENT",
        b"KEEP_ISO_META_TITLE",
        b"KEEP_RECIPE_CHROME64",
        b"KEEP_QT_SOFTWARE_TAG",
    ] {
        assert!(
            contains_bytes(&clean, preserved),
            "location-only scrub dropped preserved bytes: {preserved:?}"
        );
    }

    let dir = std::env::temp_dir().join(format!("img_meta_loc_file_{}", std::process::id()));
    drop(std::fs::remove_dir_all(&dir));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let src_path = dir.join("clip.mov");
    let dst_path = dir.join("clip_clean.mov");
    std::fs::write(&src_path, &raw).expect("write src");
    img_meta::scrub_video_location_only_file(&src_path, &dst_path).expect("distinct file scrub");
    assert_eq!(std::fs::read(&dst_path).expect("read dst"), clean);
    assert_eq!(std::fs::read(&src_path).expect("read src"), raw);
    img_meta::scrub_video_location_only_file(&src_path, &src_path).expect("in-place file scrub");
    assert_eq!(std::fs::read(&src_path).expect("read in-place"), clean);
    let bad_path = dir.join("bad.mp4");
    std::fs::write(&bad_path, b"\0\0\0\xFFftypisom_TRUNC").expect("write bad");
    assert!(img_meta::scrub_video_location_only_file(&bad_path, &bad_path).is_err());
    assert_eq!(std::fs::read_dir(&dir).expect("read_dir").count(), 3);
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

fn build_le_tiff_with_gps_xmp_and_apex_shutter(pixels: &[u8]) -> Vec<u8> {
    let mut tiff = vec![0_u8; 512];
    tiff[0..4].copy_from_slice(b"II*\0");
    tiff[4..8].copy_from_slice(&8_u32.to_le_bytes());
    tiff[8..10].copy_from_slice(&6_u16.to_le_bytes());
    let put = |buf: &mut [u8], base: usize, idx: usize, tag: u16, ft: u16, cnt: u32, val: u32| {
        let o = base + 2 + idx * 12;
        buf[o..o + 2].copy_from_slice(&tag.to_le_bytes());
        buf[o + 2..o + 4].copy_from_slice(&ft.to_le_bytes());
        buf[o + 4..o + 8].copy_from_slice(&cnt.to_le_bytes());
        buf[o + 8..o + 12].copy_from_slice(&val.to_le_bytes());
    };
    let make = b"Leica\0";
    let xmp_orig =
        b"<rdf:Description filmic:GpsIso6709=\"+47.37+008.54/\" filmic:RecipeName=\"Keep\"/>";
    tiff[120..120 + make.len()].copy_from_slice(make);
    tiff[140..140 + xmp_orig.len()].copy_from_slice(xmp_orig);
    tiff[256..256 + pixels.len()].copy_from_slice(pixels);

    put(
        &mut tiff,
        8,
        0,
        0x010F,
        2,
        u32::try_from(make.len()).expect("len"),
        120,
    );
    put(&mut tiff, 8, 1, 0x0111, 4, 1, 256);
    put(
        &mut tiff,
        8,
        2,
        0x0117,
        4,
        1,
        u32::try_from(pixels.len()).expect("len"),
    );
    put(
        &mut tiff,
        8,
        3,
        0x02BC,
        1,
        u32::try_from(xmp_orig.len()).expect("len"),
        140,
    );
    put(&mut tiff, 8, 4, 0x8769, 4, 1, 300);
    put(&mut tiff, 8, 5, 0x8825, 4, 1, 360);

    // ExifIFD at 300: ShutterSpeedValue (0x9201, SRATIONAL = 8 / 1 -> 2^-8 = 1/256 s).
    tiff[300..302].copy_from_slice(&1_u16.to_le_bytes());
    put(&mut tiff, 300, 0, 0x9201, 10, 1, 330);
    tiff[330..334].copy_from_slice(&8_i32.to_le_bytes());
    tiff[334..338].copy_from_slice(&1_i32.to_le_bytes());

    // GPSInfoIFD at 360: LatRef='N', Lat=47/1, LonRef='E', Lon=8/1.
    tiff[360..362].copy_from_slice(&4_u16.to_le_bytes());
    put(
        &mut tiff,
        360,
        0,
        0x0001,
        2,
        2,
        u32::from_le_bytes([b'N', 0, 0, 0]),
    );
    put(&mut tiff, 360, 1, 0x0002, 5, 3, 420);
    put(
        &mut tiff,
        360,
        2,
        0x0003,
        2,
        2,
        u32::from_le_bytes([b'E', 0, 0, 0]),
    );
    put(&mut tiff, 360, 3, 0x0004, 5, 3, 450);
    for (off, deg) in [(420_usize, 47_u32), (450_usize, 8_u32)] {
        tiff[off..off + 4].copy_from_slice(&deg.to_le_bytes());
        tiff[off + 4..off + 8].copy_from_slice(&1_u32.to_le_bytes());
        tiff[off + 8..off + 12].copy_from_slice(&0_u32.to_le_bytes());
        tiff[off + 12..off + 16].copy_from_slice(&1_u32.to_le_bytes());
        tiff[off + 16..off + 20].copy_from_slice(&0_u32.to_le_bytes());
        tiff[off + 20..off + 24].copy_from_slice(&1_u32.to_le_bytes());
    }
    tiff
}

#[test]
fn tiff_gps_only_and_shutter_speed_apex_fallback_preserve_camera_exif_and_zero_gps_slack() {
    let pixels = b"PIXEL_STRIP_KEEP";
    let tiff = build_le_tiff_with_gps_xmp_and_apex_shutter(pixels);

    let before = inspect_exif(&tiff);
    assert_eq!(before.make.as_deref(), Some("Leica"));
    assert!((before.shutter_speed_s.expect("APEX Tv") - (1.0 / 256.0)).abs() < 1e-6);
    assert!(before.gps.is_some());

    let clean = img_meta::scrub_tiff_gps_and_rewrite_xmp(&tiff, |old_xmp| {
        let s = core::str::from_utf8(old_xmp).expect("utf8");
        Some(
            s.replace(" filmic:GpsIso6709=\"+47.37+008.54/\"", "")
                .into_bytes(),
        )
    })
    .expect("gps-only tiff scrub");

    assert_eq!(clean.len(), tiff.len());
    assert_eq!(&clean[256..256 + pixels.len()], pixels);
    assert!(!contains_bytes(&clean, b"+47.37+008.54"));
    assert_eq!(
        &clean[420..474],
        &[0_u8; 54],
        "GPS DMS values must be zeroed"
    );
    let after = inspect_exif(&clean);
    assert!(after.gps.is_none());
    assert_eq!(after.make.as_deref(), Some("Leica"));
    assert!((after.shutter_speed_s.expect("preserved APEX Tv") - (1.0 / 256.0)).abs() < 1e-6);
    let xmp_after = img_meta::extract_tiff_ifd0_tag_bytes(&clean, 0x02BC, 4096)
        .expect("read xmp")
        .expect("xmp present");
    assert_eq!(xmp_after, b"<rdf:Description filmic:RecipeName=\"Keep\"/>");
}
