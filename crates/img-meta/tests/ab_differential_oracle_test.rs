//! Differential A/B oracle test suite for `img-meta` cross-validating container identification,
//! header dimensions, and Little/Big-Endian EXIF/TIFF/GPS/timestamp parsing against independent
//! reference libraries: `kamadak-exif` (`exif`), `image`, `png`, `tiff`, `jixel`, and `jxl`.

use std::io::Cursor;

use image::{ColorType, ImageEncoder};
use img_meta::{
    ContainerKind, ImgMetaError, MinimalMp4Spec, build_minimal_mp4, extract_jpeg_comments,
    inject_jpeg_comment, inspect_container, inspect_exif, inspect_mp4_boxes,
    try_extract_container_exif_tiff, try_find_jpeg_primary_end, try_inject_jpeg_comment,
    try_inspect_container, try_parse_tiff_exif,
};

struct TiffTestWriter {
    big_endian: bool,
    pool_base: u32,
    buf: Vec<u8>,
    pool: Vec<u8>,
}

impl TiffTestWriter {
    fn new(big_endian: bool, pool_base: u32) -> Self {
        let mut buf = Vec::new();
        buf.extend_from_slice(if big_endian { b"MM\0*" } else { b"II*\0" });
        let mut w = Self {
            big_endian,
            pool_base,
            buf,
            pool: Vec::new(),
        };
        w.push_u32(8);
        w
    }

    fn u32_bytes(&self, v: u32) -> [u8; 4] {
        if self.big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    }

    fn short_inline(&self, v: u16) -> [u8; 4] {
        let s = if self.big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        };
        [s[0], s[1], 0, 0]
    }

    fn push_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&if self.big_endian {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        });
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

    fn alloc_rat(&mut self, num: u32, den: u32) -> u32 {
        let mut tmp = Vec::with_capacity(8);
        tmp.extend_from_slice(&self.u32_bytes(num));
        tmp.extend_from_slice(&self.u32_bytes(den));
        self.alloc(&tmp)
    }

    fn write_entry(&mut self, tag: u16, ft: u16, cnt: u32, val_or_off: [u8; 4]) {
        self.push_u16(tag);
        self.push_u16(ft);
        self.push_u32(cnt);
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

fn build_reference_exif_tiff(
    big_endian: bool,
    use_rei_overflow: bool,
    south_west: bool,
) -> Vec<u8> {
    let mut w = TiffTestWriter::new(big_endian, 400);
    let (exif_ifd_off, gps_ifd_off) = (80_u32, 240_u32);
    let make_off = w.alloc(b"Leica Camera AG\0");
    let model_off = w.alloc(b"M11 Monochrom\0");

    w.push_u16(5);
    w.write_entry(0x010F, 2, 16, w.u32_bytes(make_off));
    w.write_entry(0x0110, 2, 14, w.u32_bytes(model_off));
    w.write_entry(0x0112, 3, 1, w.short_inline(6));
    w.write_entry(0x8769, 4, 1, w.u32_bytes(exif_ifd_off));
    w.write_entry(0x8825, 4, 1, w.u32_bytes(gps_ifd_off));
    w.push_u32(0);

    w.pad_to(exif_ifd_off);
    let exp_off = w.alloc_rat(1, 320);
    let fnum_off = w.alloc_rat(14, 10);
    let fl_off = w.alloc_rat(350, 10);
    let dt_off = w.alloc(b"2026:11:21 18:42:09\0");
    let tz_off = w.alloc(b"+01:00\0");
    let lens_off = w.alloc(b"Summilux-M 35mm f/1.4 ASPH.\0");

    w.push_u16(10);
    w.write_entry(0x829A, 5, 1, w.u32_bytes(exp_off));
    w.write_entry(0x829D, 5, 1, w.u32_bytes(fnum_off));
    w.write_entry(
        0x8827,
        3,
        1,
        w.short_inline(if use_rei_overflow { u16::MAX } else { 400 }),
    );
    w.write_entry(0x8832, 4, 1, w.u32_bytes(12_800));
    w.write_entry(0x9003, 2, 20, w.u32_bytes(dt_off));
    w.write_entry(0x9011, 2, 7, w.u32_bytes(tz_off));
    w.write_entry(0x920A, 5, 1, w.u32_bytes(fl_off));
    w.write_entry(0x9291, 2, 4, *b"375\0");
    w.write_entry(0xA405, 3, 1, w.short_inline(35));
    w.write_entry(0xA434, 2, 28, w.u32_bytes(lens_off));
    w.push_u32(0);

    w.pad_to(gps_ifd_off);
    let mut lat_blob = Vec::new();
    let mut lon_blob = Vec::new();
    for (n, d) in [(47_u32, 1_u32), (22, 1), (3684, 100)] {
        lat_blob.extend_from_slice(&w.u32_bytes(n));
        lat_blob.extend_from_slice(&w.u32_bytes(d));
    }
    for (n, d) in [(8_u32, 1_u32), (32, 1), (2904, 100)] {
        lon_blob.extend_from_slice(&w.u32_bytes(n));
        lon_blob.extend_from_slice(&w.u32_bytes(d));
    }
    let lat_off = w.alloc(&lat_blob);
    let lon_off = w.alloc(&lon_blob);
    let alt_off = w.alloc_rat(40825, 100);

    w.push_u16(6);
    w.write_entry(
        0x0001,
        2,
        2,
        [if south_west { b'S' } else { b'N' }, 0, 0, 0],
    );
    w.write_entry(0x0002, 5, 3, w.u32_bytes(lat_off));
    w.write_entry(
        0x0003,
        2,
        2,
        [if south_west { b'W' } else { b'E' }, 0, 0, 0],
    );
    w.write_entry(0x0004, 5, 3, w.u32_bytes(lon_off));
    w.write_entry(0x0005, 1, 1, [u8::from(south_west), 0, 0, 0]);
    w.write_entry(0x0006, 5, 1, w.u32_bytes(alt_off));
    w.push_u32(0);
    w.finish()
}

fn wrap_jpeg_with_app1_exif(raw_jpg: &[u8], exif_tiff: &[u8]) -> Vec<u8> {
    let seg_len = u16::try_from(2 + 6 + exif_tiff.len()).unwrap_or(0);
    let mut out = Vec::with_capacity(raw_jpg.len() + usize::from(seg_len) + 2);
    out.extend_from_slice(&raw_jpg[..2]);
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&seg_len.to_be_bytes());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(exif_tiff);
    out.extend_from_slice(&raw_jpg[2..]);
    out
}

fn wrap_png_with_exif(raw_png: &[u8], exif_tiff: &[u8]) -> Vec<u8> {
    // Insert `eXIf` chunk right before `IEND` (final 12 bytes of a standard PNG).
    let iend_pos = raw_png.len() - 12;
    let mut out = Vec::with_capacity(raw_png.len() + 12 + exif_tiff.len());
    out.extend_from_slice(&raw_png[..iend_pos]);
    let len = u32::try_from(exif_tiff.len()).unwrap_or(0);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(b"eXIf");
    out.extend_from_slice(exif_tiff);
    out.extend_from_slice(&0_u32.to_be_bytes()); // CRC ignored by metadata readers
    out.extend_from_slice(&raw_png[iend_pos..]);
    out
}

fn wrap_webp_with_exif(raw_webp: &[u8], exif_tiff: &[u8], with_exif_prefix: bool) -> Vec<u8> {
    let mut chunk_payload = Vec::new();
    if with_exif_prefix {
        chunk_payload.extend_from_slice(b"Exif\0\0");
    }
    chunk_payload.extend_from_slice(exif_tiff);
    let pad = chunk_payload.len() & 1;
    let mut out = Vec::with_capacity(raw_webp.len() + 8 + chunk_payload.len() + pad);
    out.extend_from_slice(raw_webp);
    out.extend_from_slice(b"EXIF");
    out.extend_from_slice(
        &u32::try_from(chunk_payload.len())
            .unwrap_or(0)
            .to_le_bytes(),
    );
    out.extend_from_slice(&chunk_payload);
    if pad == 1 {
        out.push(0);
    }
    let riff_size = u32::try_from(out.len() - 8).unwrap_or(0);
    out[4..8].copy_from_slice(&riff_size.to_le_bytes());
    out
}

#[test]
fn ab_exif_against_kamadak_exif_across_le_be_tiff_jpeg_webp_png_and_jxl() {
    let rgb = [120_u8, 140, 160].repeat(16 * 12);
    let mut base_jpg = Vec::new();
    jpeg_encoder::Encoder::new(&mut base_jpg, 90)
        .encode(&rgb, 16, 12, jpeg_encoder::ColorType::Rgb)
        .unwrap();
    let mut base_png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut base_png)
        .write_image(&rgb, 16, 12, ColorType::Rgb8.into())
        .unwrap();
    let mut base_webp = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut base_webp)
        .write_image(&rgb, 16, 12, ColorType::Rgb8.into())
        .unwrap();

    for big_endian in [false, true] {
        for (rei_overflow, south_west) in [(false, false), (true, true)] {
            let tiff_exif = build_reference_exif_tiff(big_endian, rei_overflow, south_west);

            // Differential oracle: kamadak-exif (`exif::Reader`) on raw TIFF/EXIF stream!
            let oracle = exif::Reader::new().read_raw(tiff_exif.clone()).unwrap();
            let oracle_fnum = match &oracle
                .get_field(exif::Tag::FNumber, exif::In::PRIMARY)
                .unwrap()
                .value
            {
                exif::Value::Rational(v) => f64::from(v[0].num) / f64::from(v[0].denom),
                _ => panic!("expected rational FNumber"),
            };
            let oracle_shutter = match &oracle
                .get_field(exif::Tag::ExposureTime, exif::In::PRIMARY)
                .unwrap()
                .value
            {
                exif::Value::Rational(v) => f64::from(v[0].num) / f64::from(v[0].denom),
                _ => panic!("expected rational ExposureTime"),
            };
            let oracle_fl = match &oracle
                .get_field(exif::Tag::FocalLength, exif::In::PRIMARY)
                .unwrap()
                .value
            {
                exif::Value::Rational(v) => f64::from(v[0].num) / f64::from(v[0].denom),
                _ => panic!("expected rational FocalLength"),
            };

            let jpg = wrap_jpeg_with_app1_exif(&base_jpg, &tiff_exif);
            let png = wrap_png_with_exif(&base_png, &tiff_exif);
            let webp_raw = wrap_webp_with_exif(&base_webp, &tiff_exif, false);
            let webp_prefixed = wrap_webp_with_exif(&base_webp, &tiff_exif, true);
            let jxl_cfg = jixel::EncodeConfig::default()
                .with_lossless(true)
                .with_exif(tiff_exif.clone());
            let jxl = jixel::encode_image(&rgb, 16, 12, &jxl_cfg).unwrap();

            for (label, container_bytes) in [
                ("raw_tiff", tiff_exif.as_slice()),
                ("jpeg_app1", jpg.as_slice()),
                ("png_eXIf", png.as_slice()),
                ("webp_raw_exif", webp_raw.as_slice()),
                ("webp_prefixed_exif", webp_prefixed.as_slice()),
                ("jxl_isobmff_exif", jxl.as_slice()),
            ] {
                let got = inspect_exif(container_bytes);
                assert_eq!(got.make.as_deref(), Some("Leica Camera AG"), "{label}");
                assert_eq!(got.model.as_deref(), Some("M11 Monochrom"), "{label}");
                assert_eq!(
                    got.lens_model.as_deref(),
                    Some("Summilux-M 35mm f/1.4 ASPH."),
                    "{label}"
                );
                assert_eq!(got.orientation, Some(6), "{label}");
                assert!(
                    (got.aperture_f_number.unwrap() - oracle_fnum).abs() < 1e-6,
                    "{label}"
                );
                assert!(
                    (got.shutter_speed_s.unwrap() - oracle_shutter).abs() < 1e-8,
                    "{label}"
                );
                assert!(
                    (got.focal_length_mm.unwrap() - oracle_fl).abs() < 1e-6,
                    "{label}"
                );
                assert_eq!(got.focal_length_35mm_equiv, Some(35.0), "{label}");
                assert_eq!(
                    got.iso,
                    Some(if rei_overflow { 12_800 } else { 400 }),
                    "{label}"
                );
                let ts = got.timestamp.unwrap();
                assert_eq!(ts.utc_offset_minutes, 60, "{label}");
                assert_eq!(ts.unix_epoch_ms % 1_000, 375, "{label}");

                let gps = got.gps.unwrap();
                let expected_lat = if south_west { -47.3769 } else { 47.3769 };
                let expected_lon = if south_west { -8.5414 } else { 8.5414 };
                let expected_alt = if south_west { -408.25 } else { 408.25 };
                assert!((gps.latitude_deg - expected_lat).abs() < 1e-4, "{label}");
                assert!((gps.longitude_deg - expected_lon).abs() < 1e-4, "{label}");
                assert!(
                    (gps.altitude_m.unwrap() - expected_alt).abs() < 1e-4,
                    "{label}"
                );
            }
        }
    }
}

#[test]
fn ab_container_dimensions_against_image_tiff_and_jxl_decoders() {
    for (w, h) in [(17_u32, 29_u32), (64, 48), (193, 127)] {
        let rgb = vec![90_u8; (w * h * 3) as usize];

        // 1. JPEG vs `image::ImageReader`
        let mut jpg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpg, 92)
            .encode(
                &rgb,
                u16::try_from(w).unwrap(),
                u16::try_from(h).unwrap(),
                jpeg_encoder::ColorType::Rgb,
            )
            .unwrap();
        let oracle_jpg = image::ImageReader::new(Cursor::new(&jpg))
            .with_guessed_format()
            .unwrap()
            .into_dimensions()
            .unwrap();
        let got_jpg = inspect_container(&jpg);
        assert_eq!(
            (got_jpg.kind, got_jpg.width, got_jpg.height),
            (ContainerKind::Jpeg, oracle_jpg.0, oracle_jpg.1)
        );

        // 2. PNG vs `png::Decoder`
        let mut png_bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png_bytes)
            .write_image(&rgb, w, h, ColorType::Rgb8.into())
            .unwrap();
        let png_info = png::Decoder::new(Cursor::new(&png_bytes))
            .read_info()
            .unwrap();
        let got_png = inspect_container(&png_bytes);
        assert_eq!(
            (got_png.kind, got_png.width, got_png.height),
            (
                ContainerKind::Png,
                png_info.info().width,
                png_info.info().height
            )
        );

        // 3. WebP vs `image::ImageReader`
        let mut webp = Vec::new();
        image::codecs::webp::WebPEncoder::new_lossless(&mut webp)
            .write_image(&rgb, w, h, ColorType::Rgb8.into())
            .unwrap();
        let oracle_webp = image::ImageReader::new(Cursor::new(&webp))
            .with_guessed_format()
            .unwrap()
            .into_dimensions()
            .unwrap();
        let got_webp = inspect_container(&webp);
        assert_eq!(
            (got_webp.kind, got_webp.width, got_webp.height),
            (ContainerKind::Webp, oracle_webp.0, oracle_webp.1)
        );

        // 4. BMP vs `image::ImageReader`
        let mut bmp = Vec::new();
        image::codecs::bmp::BmpEncoder::new(&mut bmp)
            .write_image(&rgb, w, h, ColorType::Rgb8.into())
            .unwrap();
        let oracle_bmp = image::ImageReader::new(Cursor::new(&bmp))
            .with_guessed_format()
            .unwrap()
            .into_dimensions()
            .unwrap();
        let got_bmp = inspect_container(&bmp);
        assert_eq!(
            (got_bmp.kind, got_bmp.width, got_bmp.height),
            (ContainerKind::Bmp, oracle_bmp.0, oracle_bmp.1)
        );

        // 5. TIFF vs `tiff::decoder::Decoder`
        let mut tif = Vec::new();
        tiff::encoder::TiffEncoder::new(Cursor::new(&mut tif))
            .unwrap()
            .write_image::<tiff::encoder::colortype::RGB8>(w, h, &rgb)
            .unwrap();
        let mut tif_dec = tiff::decoder::Decoder::new(Cursor::new(&tif)).unwrap();
        let oracle_tif = tif_dec.dimensions().unwrap();
        let got_tif = inspect_container(&tif);
        assert_eq!(
            (got_tif.kind, got_tif.width, got_tif.height),
            (ContainerKind::Tiff, oracle_tif.0, oracle_tif.1)
        );

        // 6. JPEG XL vs `jxl::api::JxlDecoder`
        verify_jxl_container_dimensions(&rgb, w, h);
    }
}

fn verify_jxl_container_dimensions(rgb: &[u8], w: u32, h: u32) {
    let jxl_bytes = jixel::encode_image(
        rgb,
        w as usize,
        h as usize,
        &jixel::EncodeConfig::default().with_lossless(true),
    )
    .unwrap();
    let got_jxl = inspect_container(&jxl_bytes);
    #[cfg(feature = "jxl")]
    {
        assert_eq!(
            (got_jxl.kind, got_jxl.width, got_jxl.height),
            (ContainerKind::Jxl, w, h)
        );
        let checked = try_inspect_container(&jxl_bytes).expect("valid JXL header");
        assert_eq!(checked, got_jxl);
    }
    #[cfg(not(feature = "jxl"))]
    {
        assert_eq!(
            (got_jxl.kind, got_jxl.width, got_jxl.height),
            (ContainerKind::Jxl, 0, 0)
        );
        assert!(matches!(
            try_inspect_container(&jxl_bytes),
            Err(ImgMetaError::UnsupportedFeature(_))
        ));
    }
}

#[test]
fn ab_jpeg_comments_mp4_boxes_and_adversarial_malformed_inputs() {
    let rgb = [42_u8, 128, 210].repeat(8 * 8);
    let mut jpg = Vec::new();
    jpeg_encoder::Encoder::new(&mut jpg, 100)
        .encode(&rgb, 8, 8, jpeg_encoder::ColorType::Rgb)
        .unwrap();
    let commented = inject_jpeg_comment(&jpg, "FILMIC-BORDER:Golden 200|ROLL #1|04A");
    assert_eq!(
        extract_jpeg_comments(&commented),
        vec!["FILMIC-BORDER:Golden 200|ROLL #1|04A".to_string()]
    );
    let orig_px = image::load_from_memory(&jpg).unwrap().to_rgb8().into_raw();
    let comm_px = image::load_from_memory(&commented)
        .unwrap()
        .to_rgb8()
        .into_raw();
    assert_eq!(orig_px, comm_px);

    let colr = [
        0_u8, 0, 0, 19, b'c', b'o', b'l', b'r', b'n', b'c', b'l', b'x', 0, 9, 0, 18, 0, 9, 0,
    ];
    let mp4 = build_minimal_mp4(&MinimalMp4Spec {
        width: 3840,
        height: 2160,
        fps: 24,
        duration_ms: 4_000,
        orientation_degrees: 90,
        colr_box_bytes: Some(&colr),
        payload_tag: "HLG10_STREAM",
    });
    let boxes = inspect_mp4_boxes(&mp4);
    assert_eq!(boxes.len(), 3);
    assert_eq!(boxes[0].fourcc, *b"ftyp");
    assert_eq!(boxes[1].fourcc, *b"moov");
    assert_eq!(boxes[2].fourcc, *b"mdat");

    // Verify `moov` contains spec-valid ISO/IEC 14496-12 `mvhd` (108 B v0), `trak`/`tkhd`, and `colr`.
    let moov_payload = &mp4[boxes[1].offset + 8..boxes[1].offset + boxes[1].size];
    let moov_children = inspect_mp4_boxes(moov_payload);
    assert_eq!(moov_children.len(), 3);
    assert_eq!(moov_children[0].fourcc, *b"mvhd");
    assert_eq!(moov_children[0].size, 108);
    let mvhd = &moov_payload[moov_children[0].offset..moov_children[0].offset + 108];
    assert_eq!(&mvhd[8..12], &0_u32.to_be_bytes()); // version=0, flags=0
    let timescale = u32::from_be_bytes([mvhd[20], mvhd[21], mvhd[22], mvhd[23]]);
    let duration = u32::from_be_bytes([mvhd[24], mvhd[25], mvhd[26], mvhd[27]]);
    assert_eq!(timescale, 24_000);
    assert_eq!(duration, 96_000); // 4.000 s exact
    assert_eq!(
        u32::from_be_bytes([mvhd[28], mvhd[29], mvhd[30], mvhd[31]]),
        0x0001_0000
    ); // rate 1.0
    assert_eq!(u16::from_be_bytes([mvhd[32], mvhd[33]]), 0x0100); // volume 1.0
    assert_eq!(
        u32::from_be_bytes([mvhd[104], mvhd[105], mvhd[106], mvhd[107]]),
        2
    ); // next_track_id
    assert_eq!(moov_children[1].fourcc, *b"trak");
    let trak_payload =
        &moov_payload[moov_children[1].offset + 8..moov_children[1].offset + moov_children[1].size];
    let trak_children = inspect_mp4_boxes(trak_payload);
    assert_eq!(trak_children.len(), 1);
    assert_eq!(trak_children[0].fourcc, *b"tkhd");
    assert_eq!(trak_children[0].size, 92);
    assert_eq!(moov_children[2].fourcc, *b"colr");
    let covered_bytes: usize = moov_children.iter().map(|b| b.size).sum();
    assert_eq!(covered_bytes, moov_payload.len());

    // Adversarial cyclic IFD0 (`ifd0_offset == 8`, `next_ifd` or `ExifIFD` pointing back to `8`)
    // and zero-denominator rationals must terminate cleanly without panicking.
    let mut cyclic = Vec::new();
    cyclic.extend_from_slice(b"II*\0");
    cyclic.extend_from_slice(&8_u32.to_le_bytes());
    cyclic.extend_from_slice(&2_u16.to_le_bytes());
    // Entry 0: ExifIFD (0x8769) pointing to self (8)
    cyclic.extend_from_slice(&0x8769_u16.to_le_bytes());
    cyclic.extend_from_slice(&4_u16.to_le_bytes());
    cyclic.extend_from_slice(&1_u32.to_le_bytes());
    cyclic.extend_from_slice(&8_u32.to_le_bytes());
    // Entry 1: ExposureTime (0x829A) with 0/0 rational at offset 38
    cyclic.extend_from_slice(&0x829A_u16.to_le_bytes());
    cyclic.extend_from_slice(&5_u16.to_le_bytes());
    cyclic.extend_from_slice(&1_u32.to_le_bytes());
    cyclic.extend_from_slice(&38_u32.to_le_bytes());
    cyclic.extend_from_slice(&8_u32.to_le_bytes()); // next IFD -> 8
    cyclic.extend_from_slice(&0_u64.to_le_bytes()); // 0 / 0 rational
    let parsed_cyclic = inspect_exif(&cyclic);
    assert!(parsed_cyclic.shutter_speed_s.is_none());
    for trunc in 0..cyclic.len() {
        assert!(inspect_exif(&cyclic[..trunc]).shutter_speed_s.is_none());
        assert_ne!(inspect_container(&cyclic[..trunc]).width, u32::MAX);
    }
}

#[test]
fn typed_img_meta_error_variants_across_try_apis() {
    let rgb = [64_u8, 128, 192].repeat(8 * 8);
    let mut jpg = Vec::new();
    jpeg_encoder::Encoder::new(&mut jpg, 95)
        .encode(&rgb, 8, 8, jpeg_encoder::ColorType::Rgb)
        .unwrap();

    // 1. try_inspect_container: Ok on valid JPEG, MalformedContainer on unknown/truncated,
    //    UnsupportedFeature on BigTIFF (and JXL when `jxl` feature is disabled).
    let hdr = try_inspect_container(&jpg).expect("valid JPEG container header");
    assert_eq!(
        (hdr.kind, hdr.width, hdr.height),
        (ContainerKind::Jpeg, 8, 8)
    );
    assert!(matches!(
        try_inspect_container(b"UNKNOWN_MAGIC_BYTES"),
        Err(ImgMetaError::MalformedContainer(_))
    ));
    assert!(matches!(
        try_inspect_container(b"\x89PNG\r\n\x1a\n"),
        Err(ImgMetaError::MalformedContainer(_))
    ));
    let bigtiff_hdr = [b'I', b'I', 0x2B, 0x00, 0x08, 0x00, 0x00, 0x00];
    assert!(matches!(
        try_inspect_container(&bigtiff_hdr),
        Err(ImgMetaError::UnsupportedFeature(_))
    ));

    // 2. try_find_jpeg_primary_end: Ok on valid JPEG, MalformedContainer on non-JPEG / no EOI.
    let primary_end = try_find_jpeg_primary_end(&jpg).expect("JPEG primary EOI");
    assert_eq!(primary_end, jpg.len());
    assert!(matches!(
        try_find_jpeg_primary_end(b"NOT_A_JPEG"),
        Err(ImgMetaError::MalformedContainer(_))
    ));
    assert!(matches!(
        try_find_jpeg_primary_end(&jpg[..jpg.len() - 2]),
        Err(ImgMetaError::MalformedContainer(_))
    ));

    // 3. try_inject_jpeg_comment: Ok on valid payload, MalformedContainer on non-JPEG,
    //    PayloadLimit on comment > 65533 bytes.
    let with_com =
        try_inject_jpeg_comment(&jpg, b"TYPED-COMMENT-CHECK").expect("valid COM injection");
    assert_eq!(
        extract_jpeg_comments(&with_com),
        vec!["TYPED-COMMENT-CHECK".to_owned()]
    );
    assert!(matches!(
        try_inject_jpeg_comment(b"NOT_A_JPEG", b"hello"),
        Err(ImgMetaError::MalformedContainer(_))
    ));
    let oversize_comment = vec![b'A'; 65_534];
    assert!(matches!(
        try_inject_jpeg_comment(&jpg, &oversize_comment),
        Err(ImgMetaError::PayloadLimit(_))
    ));

    // 4. try_extract_container_exif_tiff & try_parse_tiff_exif: Ok parity, MalformedContainer on
    //    missing/truncated TIFF/IFD0, UnsupportedFeature on BigTIFF (and JXL brob w/o `jxl`).
    let tiff_exif = build_reference_exif_tiff(false, false, false);
    let jpg_with_exif = wrap_jpeg_with_app1_exif(&jpg, &tiff_exif);
    let extracted = try_extract_container_exif_tiff(&jpg_with_exif).expect("extract APP1 EXIF");
    assert_eq!(extracted.as_ref(), tiff_exif.as_slice());
    let parsed = try_parse_tiff_exif(extracted.as_ref()).expect("parse TIFF EXIF");
    assert_eq!(parsed, inspect_exif(&jpg_with_exif));

    assert!(matches!(
        try_extract_container_exif_tiff(&jpg),
        Err(ImgMetaError::MalformedContainer(_))
    ));
    assert!(matches!(
        try_extract_container_exif_tiff(&bigtiff_hdr),
        Err(ImgMetaError::UnsupportedFeature(_))
    ));
    assert!(matches!(
        try_parse_tiff_exif(&bigtiff_hdr),
        Err(ImgMetaError::UnsupportedFeature(_))
    ));
    assert!(matches!(
        try_parse_tiff_exif(b"BAD!"),
        Err(ImgMetaError::MalformedContainer(_))
    ));
    // Valid TIFF header with IFD0 pointing past EOF.
    let oob_ifd = [b'I', b'I', 0x2A, 0x00, 0xFF, 0x00, 0x00, 0x00];
    assert!(matches!(
        try_parse_tiff_exif(&oob_ifd),
        Err(ImgMetaError::MalformedContainer(_))
    ));
    // Valid TIFF header declaring 2 IFD0 entries but missing entry bytes.
    let trunc_ifd = [b'I', b'I', 0x2A, 0x00, 8, 0, 0, 0, 2, 0, 0, 0];
    assert!(matches!(
        try_parse_tiff_exif(&trunc_ifd),
        Err(ImgMetaError::MalformedContainer(_))
    ));

    #[cfg(not(feature = "jxl"))]
    {
        // Minimal JXL ISOBMFF container carrying a `brob` (`Exif`) box requires `jxl` feature.
        let mut jxl_brob = vec![
            0x00, 0x00, 0x00, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A,
        ];
        let brob_len = (8 + 4 + 4_u32).to_be_bytes();
        jxl_brob.extend_from_slice(&brob_len);
        jxl_brob.extend_from_slice(b"brob");
        jxl_brob.extend_from_slice(b"Exif");
        jxl_brob.extend_from_slice(&[0_u8; 4]);
        assert!(matches!(
            try_extract_container_exif_tiff(&jxl_brob),
            Err(ImgMetaError::UnsupportedFeature(_))
        ));
    }
}
