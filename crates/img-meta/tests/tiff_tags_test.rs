//! Unit and adversarial tests for the LE/BE TIFF IFD tag table parser and capture EXIF walker.

use img_meta::{
    ImgMetaError, MAX_TIFF_IFDS, TiffEndian, TiffIfdScope, TiffParsedTag, TiffTagValue,
    extract_tiff_ifd0_tag_bytes, parse_tiff_capture_exif_fields, parse_tiff_ifd_tags,
};

struct SyntheticTiffBuilder {
    big_endian: bool,
    pool_base: u32,
    buf: Vec<u8>,
    pool: Vec<u8>,
}

impl SyntheticTiffBuilder {
    fn new(big_endian: bool, pool_base: u32) -> Self {
        let mut buf = Vec::new();
        buf.extend_from_slice(if big_endian { b"MM\0*" } else { b"II*\0" });
        let mut b = Self {
            big_endian,
            pool_base,
            buf,
            pool: Vec::new(),
        };
        b.push_u32(8);
        b
    }

    fn u16_bytes(&self, v: u16) -> [u8; 2] {
        if self.big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    }

    fn u32_bytes(&self, v: u32) -> [u8; 4] {
        if self.big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    }

    fn i32_bytes(&self, v: i32) -> [u8; 4] {
        if self.big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    }

    fn f32_bytes(&self, v: f32) -> [u8; 4] {
        if self.big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    }

    fn f64_bytes(&self, v: f64) -> [u8; 8] {
        if self.big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    }

    fn short_inline(&self, v: u16) -> [u8; 4] {
        let s = self.u16_bytes(v);
        [s[0], s[1], 0, 0]
    }

    fn two_shorts_inline(&self, a: u16, b: u16) -> [u8; 4] {
        let sa = self.u16_bytes(a);
        let sb = self.u16_bytes(b);
        [sa[0], sa[1], sb[0], sb[1]]
    }

    fn push_u16(&mut self, v: u16) {
        let bytes = self.u16_bytes(v);
        self.buf.extend_from_slice(&bytes);
    }

    fn push_u32(&mut self, v: u32) {
        let bytes = self.u32_bytes(v);
        self.buf.extend_from_slice(&bytes);
    }

    fn alloc(&mut self, data: &[u8]) -> u32 {
        while !self.pool.len().is_multiple_of(4) {
            self.pool.push(0);
        }
        let off = self.pool_base + u32::try_from(self.pool.len()).unwrap_or(0);
        self.pool.extend_from_slice(data);
        off
    }

    fn alloc_rational(&mut self, num: u32, den: u32) -> u32 {
        let mut raw = Vec::with_capacity(8);
        raw.extend_from_slice(&self.u32_bytes(num));
        raw.extend_from_slice(&self.u32_bytes(den));
        self.alloc(&raw)
    }

    fn alloc_srational(&mut self, num: i32, den: i32) -> u32 {
        let mut raw = Vec::with_capacity(8);
        raw.extend_from_slice(&self.i32_bytes(num));
        raw.extend_from_slice(&self.i32_bytes(den));
        self.alloc(&raw)
    }

    fn write_entry(&mut self, tag: u16, type_id: u16, count: u32, val_or_off: [u8; 4]) {
        self.push_u16(tag);
        self.push_u16(type_id);
        self.push_u32(count);
        self.buf.extend_from_slice(&val_or_off);
    }

    fn pad_to(&mut self, offset: u32) {
        while self.buf.len() < offset as usize {
            self.buf.push(0);
        }
    }

    fn finish(mut self) -> Vec<u8> {
        self.pad_to(self.pool_base);
        self.buf.extend_from_slice(&self.pool);
        self.buf
    }
}

fn find_tag(tags: &[TiffParsedTag], scope: TiffIfdScope, tag: u16) -> &TiffParsedTag {
    tags.iter()
        .find(|t| t.scope == scope && t.tag == tag)
        .unwrap_or_else(|| panic!("missing tag 0x{tag:04X} in scope {scope:?}"))
}

const XMP_TEST_PAYLOAD: &[u8] = b"<x:xmpmeta>test-xmp</x:xmpmeta>";

fn write_exif_ifd(w: &mut SyntheticTiffBuilder, exif_ifd_off: u32) {
    w.pad_to(exif_ifd_off);
    let exp_off = w.alloc_rational(1, 250);
    let fnum_off = w.alloc_rational(28, 10);
    let max_ap_off = w.alloc_rational(20_000, 10_000);
    let fl_off = w.alloc_rational(500, 10);
    let bias_off = w.alloc_srational(-2, 3);
    let dto_off = w.alloc(b"2026:11:20 09:15:30\0");
    let off_tz = w.alloc(b"+02:00\0");
    let lens_off = w.alloc(b"Prime 50mm f/2\0");
    let comment_off = w.alloc(b"ASCII\0\0\0Golden hour street frame\0");
    w.push_u16(14);
    w.write_entry(0x829A, 5, 1, w.u32_bytes(exp_off));
    w.write_entry(0x829D, 5, 1, w.u32_bytes(fnum_off));
    w.write_entry(0x8827, 3, 1, w.short_inline(800));
    w.write_entry(0x9003, 2, 20, w.u32_bytes(dto_off));
    w.write_entry(0x9011, 2, 7, w.u32_bytes(off_tz));
    w.write_entry(0x9204, 10, 1, w.u32_bytes(bias_off));
    w.write_entry(0x9205, 5, 1, w.u32_bytes(max_ap_off));
    w.write_entry(0x920A, 5, 1, w.u32_bytes(fl_off));
    w.write_entry(0x9286, 7, 33, w.u32_bytes(comment_off));
    w.write_entry(0x9291, 2, 4, *b"125\0");
    w.write_entry(0xA001, 3, 1, w.short_inline(1));
    w.write_entry(0xA403, 3, 1, w.short_inline(1));
    w.write_entry(0xA405, 3, 1, w.short_inline(50));
    w.write_entry(0xA434, 2, 15, w.u32_bytes(lens_off));
    w.push_u32(0);
}

fn write_gps_ifd(w: &mut SyntheticTiffBuilder, gps_ifd_off: u32) {
    w.pad_to(gps_ifd_off);
    let mut lat_blob = Vec::new();
    for (n, d) in [(33_u32, 1_u32), (52, 1), (768, 100)] {
        lat_blob.extend_from_slice(&w.u32_bytes(n));
        lat_blob.extend_from_slice(&w.u32_bytes(d));
    }
    let mut lon_blob = Vec::new();
    for (n, d) in [(151_u32, 1_u32), (12, 1), (3348, 100)] {
        lon_blob.extend_from_slice(&w.u32_bytes(n));
        lon_blob.extend_from_slice(&w.u32_bytes(d));
    }
    let lat_off = w.alloc(&lat_blob);
    let lon_off = w.alloc(&lon_blob);
    let alt_off = w.alloc_rational(1550, 100);
    w.push_u16(6);
    w.write_entry(0x0001, 2, 2, *b"S\0\0\0");
    w.write_entry(0x0002, 5, 3, w.u32_bytes(lat_off));
    w.write_entry(0x0003, 2, 2, *b"W\0\0\0");
    w.write_entry(0x0004, 5, 3, w.u32_bytes(lon_off));
    w.write_entry(0x0005, 1, 1, [1, 0, 0, 0]);
    w.write_entry(0x0006, 5, 1, w.u32_bytes(alt_off));
    w.push_u32(0);
}

fn build_full_test_tiff(big_endian: bool) -> Vec<u8> {
    let mut w = SyntheticTiffBuilder::new(big_endian, 700);
    let (sub_ifd_off, exif_ifd_off, gps_ifd_off) = (220_u32, 320_u32, 520_u32);
    let make_off = w.alloc(b"Test Optics Co.\0");
    let model_off = w.alloc(b"Rangefinder X1\0");
    let software_off = w.alloc(b"Filmic Pipeline 1.0\0");
    let dt_ifd0_off = w.alloc(b"2026:11:20 09:15:30\0");
    let shorts_off = w.alloc(
        &[12_u16, 14, 16]
            .into_iter()
            .flat_map(|v| w.u16_bytes(v))
            .collect::<Vec<_>>(),
    );
    let longs_off = w.alloc(
        &[4000_u32, 3000]
            .into_iter()
            .flat_map(|v| w.u32_bytes(v))
            .collect::<Vec<_>>(),
    );
    let doubles_off = w.alloc(
        &[1.25e-5_f64, 2.5e-6]
            .into_iter()
            .flat_map(|v| w.f64_bytes(v))
            .collect::<Vec<_>>(),
    );
    let xmp_off = w.alloc(XMP_TEST_PAYLOAD);

    w.push_u16(13);
    w.write_entry(0x010F, 2, 16, w.u32_bytes(make_off));
    w.write_entry(0x0110, 2, 15, w.u32_bytes(model_off));
    w.write_entry(0x0112, 3, 1, w.short_inline(6));
    w.write_entry(0x0131, 2, 20, w.u32_bytes(software_off));
    w.write_entry(0x0132, 2, 20, w.u32_bytes(dt_ifd0_off));
    w.write_entry(0x014A, 13, 1, w.u32_bytes(sub_ifd_off));
    w.write_entry(0x02BC, 1, 31, w.u32_bytes(xmp_off));
    w.write_entry(0x8769, 4, 1, w.u32_bytes(exif_ifd_off));
    w.write_entry(0x8825, 4, 1, w.u32_bytes(gps_ifd_off));
    w.write_entry(0xC612, 1, 4, [1, 6, 0, 0]);
    w.write_entry(0x0102, 3, 3, w.u32_bytes(shorts_off));
    w.write_entry(0xC68D, 4, 2, w.u32_bytes(longs_off));
    w.write_entry(0xC761, 12, 2, w.u32_bytes(doubles_off));
    w.push_u32(0);

    w.pad_to(sub_ifd_off);
    w.push_u16(3);
    w.write_entry(0x0112, 3, 1, w.short_inline(3));
    w.write_entry(0x828D, 3, 2, w.two_shorts_inline(2, 2));
    w.write_entry(0xC791, 11, 1, w.f32_bytes(2.75_f32));
    w.push_u32(0);

    write_exif_ifd(&mut w, exif_ifd_off);
    write_gps_ifd(&mut w, gps_ifd_off);
    w.finish()
}

fn assert_all_eight_value_types(tags: &[TiffParsedTag]) {
    assert_eq!(
        find_tag(tags, TiffIfdScope::Ifd0, 0x010F).value,
        TiffTagValue::Ascii("Test Optics Co.".to_owned())
    );
    assert_eq!(
        find_tag(tags, TiffIfdScope::Ifd0, 0x0102).value,
        TiffTagValue::Shorts(vec![12, 14, 16])
    );
    assert_eq!(
        find_tag(tags, TiffIfdScope::Ifd0, 0xC68D).value,
        TiffTagValue::Longs(vec![4000, 3000])
    );
    assert_eq!(
        find_tag(tags, TiffIfdScope::Ifd0, 0xC612).value,
        TiffTagValue::Bytes(vec![1, 6, 0, 0])
    );
    assert_eq!(
        find_tag(tags, TiffIfdScope::Ifd0, 0xC761).value,
        TiffTagValue::Doubles(vec![1.25e-5, 2.5e-6])
    );
    assert_eq!(
        find_tag(tags, TiffIfdScope::SubIfd, 0x828D).value,
        TiffTagValue::Shorts(vec![2, 2])
    );
    assert_eq!(
        find_tag(tags, TiffIfdScope::SubIfd, 0xC791).value,
        TiffTagValue::Floats(vec![2.75_f32])
    );
    assert_eq!(
        find_tag(tags, TiffIfdScope::ExifIfd, 0x829A).value,
        TiffTagValue::Rationals(vec![(1, 250)])
    );
    assert_eq!(
        find_tag(tags, TiffIfdScope::ExifIfd, 0x9204).value,
        TiffTagValue::SRationals(vec![(-2, 3)])
    );
    assert_eq!(
        find_tag(tags, TiffIfdScope::GpsIfd, 0x0001).value,
        TiffTagValue::Ascii("S".to_owned())
    );
}

fn assert_capture_fields(tiff: &[u8]) {
    let fields = parse_tiff_capture_exif_fields(tiff).expect("capture EXIF parse");
    assert_eq!(fields.make.as_deref(), Some("Test Optics Co."));
    assert_eq!(fields.model.as_deref(), Some("Rangefinder X1"));
    assert_eq!(fields.lens.as_deref(), Some("Prime 50mm f/2"));
    assert_eq!(fields.exposure_time, Some((1, 250)));
    assert_eq!(fields.f_number, Some((28, 10)));
    assert_eq!(fields.max_aperture_f_number, Some((200, 100)));
    assert_eq!(fields.iso, Some(800));
    assert_eq!(fields.focal_length, Some((500, 10)));
    assert_eq!(fields.focal_length_35mm, Some(50));
    assert_eq!(fields.exposure_bias, Some((-2, 3)));
    assert_eq!(fields.white_balance, Some(1));
    assert_eq!(fields.orientation, Some(6));
    assert_eq!(
        fields.datetime_original.as_deref(),
        Some("2026:11:20 09:15:30")
    );
    assert_eq!(fields.datetime.as_deref(), Some("2026:11:20 09:15:30"));
    assert_eq!(fields.offset_time_original.as_deref(), Some("+02:00"));
    assert_eq!(fields.subsec_time_original.as_deref(), Some("125"));
    assert_eq!(fields.software.as_deref(), Some("Filmic Pipeline 1.0"));
    assert_eq!(
        fields.user_comment.as_deref(),
        Some("Golden hour street frame")
    );
    assert_eq!(fields.color_space, Some(1));
    let gps = fields.gps.expect("GPS coordinates must parse");
    assert!((gps.latitude_deg - (-33.8688)).abs() < 1e-4);
    assert!((gps.longitude_deg - (-151.2093)).abs() < 1e-4);
    assert!((gps.altitude_m.expect("altitude") - (-15.5)).abs() < 1e-4);
}

#[test]
fn parses_all_eight_tiff_value_types_and_scopes_in_le_and_be() {
    for big_endian in [false, true] {
        let tiff = build_full_test_tiff(big_endian);
        let expected_endian = if big_endian {
            TiffEndian::Big
        } else {
            TiffEndian::Little
        };
        assert_eq!(TiffEndian::detect(&tiff).unwrap(), expected_endian);

        let tags = parse_tiff_ifd_tags(&tiff).expect("valid TIFF must parse");
        assert_all_eight_value_types(&tags);

        let xmp_raw =
            extract_tiff_ifd0_tag_bytes(&tiff, 0x02BC, 1024).expect("XMP extraction must succeed");
        assert_eq!(xmp_raw, Some(XMP_TEST_PAYLOAD));
        assert!(matches!(
            extract_tiff_ifd0_tag_bytes(&tiff, 0x02BC, 8),
            Err(ImgMetaError::PayloadLimit(_))
        ));
        assert_eq!(
            extract_tiff_ifd0_tag_bytes(&tiff, 0xBEEF, 1024).unwrap(),
            None
        );

        assert_capture_fields(&tiff);
    }
}

#[test]
fn iso_rei_fallback_and_apex_f_number_and_utf16_user_comment() {
    for (iso_tag, rei_val, expected_iso) in [
        (Some(u16::MAX), Some(102_400_u32), Some(102_400_u32)),
        (Some(u16::MAX), None, Some(u32::from(u16::MAX))),
        (Some(0_u16), Some(3_200_u32), Some(3_200_u32)),
        (None, Some(6_400_u32), Some(6_400_u32)),
        (Some(400_u16), Some(12_800_u32), Some(400_u32)),
    ] {
        let mut w = SyntheticTiffBuilder::new(false, 256);
        let exif_off = 48_u32;
        w.push_u16(1);
        w.write_entry(0x8769, 4, 1, w.u32_bytes(exif_off));
        w.push_u32(0);

        w.pad_to(exif_off);
        let apex_off = w.alloc_srational(30_000, 10_000); // APEX 3.0 -> f = 2^1.5 ≈ 2.83
        let mut unicode_comment = b"UNICODE\0".to_vec();
        unicode_comment.extend_from_slice(&[0xFF, 0xFE]); // UTF-16LE BOM
        for u in "Night\0".encode_utf16() {
            unicode_comment.extend_from_slice(&u.to_le_bytes());
        }
        let comment_len = u32::try_from(unicode_comment.len()).unwrap();
        let comment_off = w.alloc(&unicode_comment);

        let entry_count = 2 + u16::from(iso_tag.is_some()) + u16::from(rei_val.is_some());
        w.push_u16(entry_count);
        if let Some(iso) = iso_tag {
            w.write_entry(0x8827, 3, 1, w.short_inline(iso));
        }
        if let Some(rei) = rei_val {
            w.write_entry(0x8832, 4, 1, w.u32_bytes(rei));
        }
        w.write_entry(0x9202, 10, 1, w.u32_bytes(apex_off));
        w.write_entry(0x9286, 7, comment_len, w.u32_bytes(comment_off));
        w.push_u32(0);

        let tiff = w.finish();
        let fields = parse_tiff_capture_exif_fields(&tiff).expect("valid EXIF");
        assert_eq!(fields.iso, expected_iso);
        assert_eq!(fields.recommended_exposure_index, rei_val);
        assert_eq!(fields.f_number, Some((283, 100)));
        assert_eq!(fields.user_comment.as_deref(), Some("Night"));

        let inspected = img_meta::inspect_exif(&tiff);
        assert_eq!(
            inspected.iso, expected_iso,
            "inspect_exif must not drop ISO 65535 when REI is absent"
        );
    }
}

#[test]
fn parses_extended_camera_exif_tags_digital_zoom_lens_spec_and_pixel_dims() {
    let mut w = SyntheticTiffBuilder::new(false, 512);
    let exif_off = 48_u32;
    w.push_u16(1);
    w.write_entry(0x8769, 4, 1, w.u32_bytes(exif_off));
    w.push_u32(0);

    w.pad_to(exif_off);
    let dz_off = w.alloc_rational(2_000, 1_000);
    let mut spec_bytes = Vec::with_capacity(32);
    for (n, d) in [(24_u32, 1_u32), (70, 1), (28, 10), (28, 10)] {
        spec_bytes.extend_from_slice(&n.to_le_bytes());
        spec_bytes.extend_from_slice(&d.to_le_bytes());
    }
    let spec_off = w.alloc(&spec_bytes);
    let lens_make_off = w.alloc(b"Zeiss\0");

    w.push_u16(9);
    w.write_entry(0x8822, 3, 1, w.short_inline(3)); // AperturePriority
    w.write_entry(0x9207, 3, 1, w.short_inline(5)); // Pattern metering
    w.write_entry(0x9209, 3, 1, w.short_inline(16)); // Flash off
    w.write_entry(0xA002, 4, 1, w.u32_bytes(4032));
    w.write_entry(0xA003, 4, 1, w.u32_bytes(3024));
    w.write_entry(0xA402, 3, 1, w.short_inline(1)); // Manual exposure mode
    w.write_entry(0xA404, 5, 1, w.u32_bytes(dz_off));
    w.write_entry(0xA432, 5, 4, w.u32_bytes(spec_off));
    w.write_entry(0xA433, 2, 6, w.u32_bytes(lens_make_off));
    w.push_u32(0);

    let tiff = w.finish();
    let fields = parse_tiff_capture_exif_fields(&tiff).expect("extended EXIF parse");
    assert_eq!(fields.exposure_program, Some(3));
    assert_eq!(fields.metering_mode, Some(5));
    assert_eq!(fields.flash, Some(16));
    assert_eq!(fields.pixel_x_dimension, Some(4032));
    assert_eq!(fields.pixel_y_dimension, Some(3024));
    assert_eq!(fields.exposure_mode, Some(1));
    assert_eq!(fields.digital_zoom_ratio, Some((2_000, 1_000)));
    assert_eq!(
        fields.lens_specification,
        Some([(24, 1), (70, 1), (28, 10), (28, 10)])
    );
    assert_eq!(fields.lens_make.as_deref(), Some("Zeiss"));
}

#[test]
fn cyclic_ifds_and_deep_chains_terminate_safely() {
    // Direct self-cycle + mutual 2-cycle (IFD0 -> SubIFD A -> SubIFD B -> SubIFD A & IFD0)
    let mut w = SyntheticTiffBuilder::new(false, 256);
    let sub_a = 64_u32;
    let sub_b = 128_u32;
    w.push_u16(2);
    w.write_entry(0x014A, 4, 1, w.u32_bytes(sub_a));
    w.write_entry(0x8769, 4, 1, w.u32_bytes(8)); // self-loop to IFD0
    w.push_u32(0);

    w.pad_to(sub_a);
    w.push_u16(2);
    w.write_entry(0x014A, 4, 1, w.u32_bytes(sub_b));
    w.write_entry(0x0100, 3, 1, w.short_inline(1024));
    w.push_u32(0);

    w.pad_to(sub_b);
    w.push_u16(2);
    w.write_entry(0x014A, 4, 1, w.u32_bytes(sub_a)); // cycle back to A
    w.write_entry(0x0101, 3, 1, w.short_inline(768));
    w.push_u32(0);

    let tiff = w.finish();
    let tags = parse_tiff_ifd_tags(&tiff).expect("cyclic IFDs must terminate cleanly");
    assert_eq!(tags.len(), 6);
    assert_eq!(
        find_tag(&tags, TiffIfdScope::SubIfd, 0x0100).value,
        TiffTagValue::Shorts(vec![1024])
    );
    assert_eq!(
        find_tag(&tags, TiffIfdScope::SubIfd, 0x0101).value,
        TiffTagValue::Shorts(vec![768])
    );

    // Chain longer than MAX_TIFF_IFDS (24 directories): walker stops at MAX_TIFF_IFDS.
    let chain_len = MAX_TIFF_IFDS + 8;
    let stride = 32_u32;
    let mut chain = SyntheticTiffBuilder::new(true, u32::try_from(chain_len + 2).unwrap() * stride);
    for idx in 0..chain_len {
        let off = 8 + u32::try_from(idx).unwrap() * stride;
        chain.pad_to(off);
        let next = off + stride;
        chain.push_u16(1);
        chain.write_entry(0x014A, 4, 1, chain.u32_bytes(next));
        chain.push_u32(0);
    }
    let chain_tiff = chain.finish();
    let chain_tags = parse_tiff_ifd_tags(&chain_tiff).expect("long IFD chain bounded");
    assert_eq!(chain_tags.len(), MAX_TIFF_IFDS);
}

#[test]
fn rejects_truncated_bigtiff_and_adversarial_inputs() {
    assert!(matches!(
        parse_tiff_ifd_tags(&[]),
        Err(ImgMetaError::MalformedContainer(_))
    ));
    assert!(matches!(
        parse_tiff_ifd_tags(b"II*\0"),
        Err(ImgMetaError::MalformedContainer(_))
    ));
    assert!(matches!(
        parse_tiff_ifd_tags(b"NOT_TIFF_HEADER"),
        Err(ImgMetaError::MalformedContainer(_))
    ));
    assert!(matches!(
        parse_tiff_ifd_tags(b"II+\0\x08\0\0\0"),
        Err(ImgMetaError::UnsupportedFeature(_))
    ));
    assert!(matches!(
        parse_tiff_ifd_tags(b"MM\0+\0\x08\0\0"),
        Err(ImgMetaError::UnsupportedFeature(_))
    ));
    // IFD0 offset < 8
    assert!(matches!(
        parse_tiff_ifd_tags(b"II*\0\x04\0\0\0\0\0"),
        Err(ImgMetaError::MalformedContainer(_))
    ));
    // IFD0 offset beyond EOF
    assert!(matches!(
        parse_tiff_ifd_tags(b"II*\0\x40\0\0\0"),
        Err(ImgMetaError::MalformedContainer(_))
    ));
    // Truncated IFD0 entry table (declares 10 entries in 16-byte buffer)
    let mut trunc = b"II*\0\x08\0\0\0".to_vec();
    trunc.extend_from_slice(&10_u16.to_le_bytes());
    trunc.extend_from_slice(&[0_u8; 6]);
    assert!(matches!(
        parse_tiff_ifd_tags(&trunc),
        Err(ImgMetaError::MalformedContainer(_))
    ));
    assert!(matches!(
        parse_tiff_capture_exif_fields(&trunc),
        Err(ImgMetaError::MalformedContainer(_))
    ));

    // Adversarial count = u32::MAX inside a valid IFD0 entry: zero panic, zero OOM.
    let mut adv = SyntheticTiffBuilder::new(false, 64);
    adv.push_u16(2);
    adv.write_entry(0x010F, 2, u32::MAX, adv.u32_bytes(8));
    adv.write_entry(0x02BC, 1, u32::MAX, adv.u32_bytes(8));
    adv.push_u32(0);
    let adv_tiff = adv.finish();
    let adv_tags = parse_tiff_ifd_tags(&adv_tiff).expect("adversarial count must not panic");
    assert_eq!(adv_tags[0].value, TiffTagValue::Ascii(String::new()));
    assert_eq!(adv_tags[1].value, TiffTagValue::Bytes(Vec::new()));
    assert_eq!(adv_tags[1].value.display_repr(u32::MAX), "4294967295 bytes");
}

#[test]
fn value_helper_methods_handle_conversions_and_zero_denominators() {
    let rats = TiffTagValue::Rationals(vec![(350, 10), (1, 0)]);
    assert_eq!(rats.u32_component(0), Some(35));
    assert_eq!(rats.u32_component(1), None);
    assert_eq!(rats.first_f64(), Some(35.0));
    assert_eq!(rats.display_repr(2), "350/10, 1/0");

    let zero_den = TiffTagValue::Rationals(vec![(5, 0)]);
    assert_eq!(zero_den.first_f64(), None);

    let srats = TiffTagValue::SRationals(vec![(-3, 2)]);
    assert_eq!(srats.first_f64(), Some(-1.5));
    assert_eq!(srats.first_uint(), None);

    let short_bytes = TiffTagValue::Bytes(vec![0, 1, 1, 2]);
    assert_eq!(short_bytes.u32_component(3), Some(2));
    assert_eq!(short_bytes.display_repr(4), "[0, 1, 1, 2]");
    assert_eq!(short_bytes.display_repr(1024), "1024 bytes");
}
