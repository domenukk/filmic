//! DNG 1.4–1.7 codec, tile, `LinearizationTable`, `BlackLevelDeltaH/V`, `MaskedAreas`, IEEE
//! float `Predictor = 3`, DNG 1.7 JPEG XL, `ProfileGainTableMap`, archival, and Stage-1/2 tests.

use std::io::Write;

use dng_io::{
    ArchivalDngOutcome, BayerCfa, DngAreaSpec, DngFixBadPixelsConstantOpcode,
    DngFixBadPixelsListOpcode, DngGainMapOpcode, DngMapTableOpcode, DngOrientation,
    DngProfileGainTableMap, DngRect, DngSize, LensShadingGrid, PostRawExposureMetadata,
    SampleByteOrder, SensorDngMetadata, SensorDngOpticalCalibration, TAG_PROFILE_GAIN_TABLE_MAP,
    TIFF_COMPRESSION_ADOBE_DEFLATE, TIFF_COMPRESSION_JPEG_XL, TIFF_COMPRESSION_LOSSLESS_JPEG,
    TIFF_PREDICTOR_FLOATING_POINT, TIFF_PREDICTOR_HORIZONTAL, TIFF_SAMPLE_FORMAT_IEEEFP,
    apply_stage1_defect_and_table_opcodes_u16, build_gain_map_opcode_list2,
    compress_dng_archival_lossless_bytes, compress_float_strips_deflate_pred3,
    decode_dng_linear_raw, decode_dng_mosaic, decode_lossless_jpeg,
    encode_dng_jxl_lossless_gray_u16, encode_dng_jxl_lossless_rgb_u16, encode_lossless_jpeg,
    orient_region, pack_dng_gain_maps_for_gpu, pack_f32_to_f16_le_bytes,
    parse_dng_opcode_list_gain_maps, write_float16_mosaic_dng, write_mosaic_dng_jxl17,
};
use flate2::{Compression as FlateCompression, write::ZlibEncoder};

struct RawTag {
    tag: u16,
    ft: u16,
    count: u32,
    data: Vec<u8>,
}

impl RawTag {
    fn short(tag: u16, v: u16) -> Self {
        Self {
            tag,
            ft: 3,
            count: 1,
            data: v.to_le_bytes().to_vec(),
        }
    }
    fn shorts(tag: u16, vs: &[u16]) -> Self {
        Self {
            tag,
            ft: 3,
            count: u32::try_from(vs.len()).unwrap(),
            data: vs.iter().flat_map(|v| v.to_le_bytes()).collect(),
        }
    }
    fn long(tag: u16, v: u32) -> Self {
        Self {
            tag,
            ft: 4,
            count: 1,
            data: v.to_le_bytes().to_vec(),
        }
    }
    fn longs(tag: u16, vs: &[u32]) -> Self {
        Self {
            tag,
            ft: 4,
            count: u32::try_from(vs.len()).unwrap(),
            data: vs.iter().flat_map(|v| v.to_le_bytes()).collect(),
        }
    }
    fn bytes(tag: u16, ft: u16, b: &[u8]) -> Self {
        Self {
            tag,
            ft,
            count: u32::try_from(b.len()).unwrap(),
            data: b.to_vec(),
        }
    }
    fn srats(tag: u16, vs: &[(i32, i32)]) -> Self {
        let mut data = Vec::with_capacity(vs.len() * 8);
        for &(n, d) in vs {
            data.extend_from_slice(&n.to_le_bytes());
            data.extend_from_slice(&d.to_le_bytes());
        }
        Self {
            tag,
            ft: 10,
            count: u32::try_from(vs.len()).unwrap(),
            data,
        }
    }
}

fn append_le_ifd(buf: &mut Vec<u8>, mut tags: Vec<RawTag>, next_ifd: u32) -> usize {
    if !buf.len().is_multiple_of(2) {
        buf.push(0);
    }
    tags.sort_by_key(|t| t.tag);
    let ifd_off = buf.len();
    buf.extend_from_slice(&u16::try_from(tags.len()).unwrap().to_le_bytes());
    let mut ool_off = ifd_off + 2 + tags.len() * 12 + 4;
    for t in &tags {
        buf.extend_from_slice(&t.tag.to_le_bytes());
        buf.extend_from_slice(&t.ft.to_le_bytes());
        buf.extend_from_slice(&t.count.to_le_bytes());
        if t.data.len() <= 4 {
            let mut inl = [0_u8; 4];
            inl[..t.data.len()].copy_from_slice(&t.data);
            buf.extend_from_slice(&inl);
        } else {
            buf.extend_from_slice(&u32::try_from(ool_off).unwrap().to_le_bytes());
            ool_off += t.data.len() + (t.data.len() & 1);
        }
    }
    buf.extend_from_slice(&next_ifd.to_le_bytes());
    for t in tags.iter().filter(|t| t.data.len() > 4) {
        buf.extend_from_slice(&t.data);
        if !t.data.len().is_multiple_of(2) {
            buf.push(0);
        }
    }
    ifd_off
}

fn append_blocks(buf: &mut Vec<u8>, blocks: &[Vec<u8>]) -> (Vec<u32>, Vec<u32>) {
    let (mut offs, mut lens) = (
        Vec::with_capacity(blocks.len()),
        Vec::with_capacity(blocks.len()),
    );
    for b in blocks {
        if !buf.len().is_multiple_of(2) {
            buf.push(0);
        }
        offs.push(u32::try_from(buf.len()).unwrap());
        lens.push(u32::try_from(b.len()).unwrap());
        buf.extend_from_slice(b);
    }
    (offs, lens)
}

fn find_ifd0_entry(dng: &[u8], target_tag: u16) -> Option<(u16, u32, usize)> {
    let ifd0 = u32::from_le_bytes(dng[4..8].try_into().ok()?) as usize;
    let cnt = usize::from(u16::from_le_bytes(dng[ifd0..ifd0 + 2].try_into().ok()?));
    for i in 0..cnt {
        let ep = ifd0 + 2 + i * 12;
        let tag = u16::from_le_bytes(dng[ep..ep + 2].try_into().ok()?);
        if tag == target_tag {
            let ft = u16::from_le_bytes(dng[ep + 2..ep + 4].try_into().ok()?);
            let count = u32::from_le_bytes(dng[ep + 4..ep + 8].try_into().ok()?);
            let val_or_off = u32::from_le_bytes(dng[ep + 8..ep + 12].try_into().ok()?) as usize;
            return Some((ft, count, val_or_off));
        }
    }
    None
}

#[test]
fn ljpeg_all_7_predictors_dri_ssss16_and_tiled_lin_table_delta_hv_masked_areas_roundtrip() {
    // 1. ITU-T T.81 SOF3 round-trip across all predictors 1..=7, 8/12/16-bit, 1..=4 components,
    // including SSSS=16 (-32768 delta), 0xFF byte stuffing, and DRI restart intervals.
    for pred in 1_u8..=7 {
        for (bps, comps, ri) in [(8_u8, 1_usize, 0_u16), (12, 3, 7), (16, 2, 5), (16, 4, 0)] {
            let max_v = if bps == 16 {
                u16::MAX
            } else {
                (1_u16 << bps) - 1
            };
            let (w, h) = (12_usize, 10_usize);
            let mut src = Vec::with_capacity(w * h * comps);
            for i in 0..(w * h * comps) {
                let v = if bps == 16 && i % 11 == 3 {
                    0 // pairs with 32768 to exercise exact SSSS=16 (-32768) category!
                } else if bps == 16 && i % 11 == 4 {
                    32_768
                } else {
                    u16::try_from((i * 2_971 + usize::from(pred) * 131) & usize::from(max_v))
                        .unwrap()
                };
                src.push(v);
            }
            let stream =
                encode_lossless_jpeg(&src, (w, h), comps, bps, pred, ri).expect("SOF3 enc");
            let dec = decode_lossless_jpeg(&stream).expect("SOF3 dec");
            assert_eq!(
                dec.samples, src,
                "SOF3 mismatch pred={pred} bps={bps} comps={comps} ri={ri}"
            );
        }
    }

    // 2. Tiled DNG
    verify_tiled_ljpeg_lintable_delta_hv_and_masked_areas();
}

fn verify_tiled_ljpeg_lintable_delta_hv_and_masked_areas() {
    let (full_w, full_h, tw, th) = (26_usize, 20_usize, 16_usize, 16_usize);
    let lut: Vec<u16> = (0_u16..4_096).map(|i| i.saturating_mul(8)).collect();
    let mut full_raw = vec![0_u16; full_w * full_h];
    for y in 0..full_h {
        for x in 0..full_w {
            full_raw[y * full_w + x] = if y < 2 {
                10 // masked optical-black border -> lut[10] = 80.0
            } else {
                100 + u16::try_from((y * 7 + x * 13) % 3_000).unwrap()
            };
        }
    }
    let mut tile_blobs = Vec::new();
    for ty in 0..2 {
        for tx in 0..2 {
            let mut tile = vec![4_095_u16; tw * th]; // sentinel padding to verify right/bottom clip
            for r in 0..th {
                for c in 0..tw {
                    let (gy, gx) = (ty * th + r, tx * tw + c);
                    if gy < full_h && gx < full_w {
                        tile[r * tw + c] = full_raw[gy * full_w + gx];
                    }
                }
            }
            // Encode 16x16 Bayer tile as standard DNG 8x16 2-component SOF3 predictor 1!
            tile_blobs.push(encode_lossless_jpeg(&tile, (tw / 2, th), 2, 12, 1, 0).unwrap());
        }
    }
    let mut dng = vec![b'I', b'I', 0x2A, 0x00, 0, 0, 0, 0];
    let (t_offs, t_cnts) = append_blocks(&mut dng, &tile_blobs);
    let delta_h: Vec<(i32, i32)> = (0..26_i32).map(|x| (x, 1)).collect();
    let delta_v: Vec<(i32, i32)> = (0..18_i32).map(|y| (y * 2, 1)).collect();
    let ifd0 = append_le_ifd(
        &mut dng,
        vec![
            RawTag::long(0x00FE, 0),
            RawTag::long(0x0100, u32::try_from(full_w).unwrap()),
            RawTag::long(0x0101, u32::try_from(full_h).unwrap()),
            RawTag::short(0x0102, 12),
            RawTag::short(
                0x0103,
                u16::try_from(TIFF_COMPRESSION_LOSSLESS_JPEG).unwrap(),
            ),
            RawTag::short(0x0106, 32_803),
            RawTag::short(0x0115, 1),
            RawTag::long(0x0142, u32::try_from(tw).unwrap()),
            RawTag::long(0x0143, u32::try_from(th).unwrap()),
            RawTag::longs(0x0144, &t_offs),
            RawTag::longs(0x0145, &t_cnts),
            RawTag::shorts(0x828D, &[2, 2]),
            RawTag::bytes(0x828E, 1, &[0, 1, 1, 2]),
            RawTag::bytes(0xC612, 1, &[1, 4, 0, 0]),
            RawTag::shorts(0xC618, &lut),
            RawTag::srats(0xC61B, &delta_h),
            RawTag::srats(0xC61C, &delta_v),
            RawTag::long(0xC61D, 32_760),
            RawTag::longs(0xC68D, &[2, 0, 20, 26]),
            RawTag::longs(0xC68E, &[0, 0, 2, 26]),
        ],
        0,
    );
    dng[4..8].copy_from_slice(&u32::try_from(ifd0).unwrap().to_le_bytes());

    let dec =
        decode_dng_mosaic(&dng).expect("decode tiled SOF3 + LinTable + DeltaHV + MaskedAreas");
    assert_eq!((dec.size.width, dec.size.height), (26, 18));
    for (idx, &level) in dec.black_levels.iter().enumerate() {
        assert!(
            (level - 80.0).abs() < 1.0e-5,
            "black_levels[{idx}] mismatch: got {level}"
        );
    }
    let norm = dec
        .float_samples
        .expect("DeltaH/V normalized float samples");
    for ay in 0..18_usize {
        for ax in 0..26_usize {
            let lin_u16 = lut[usize::from(full_raw[(ay + 2) * full_w + ax])];
            let col_delta = f32::from(u16::try_from(ax).unwrap());
            let row_delta = f32::from(u16::try_from(ay).unwrap()) * 2.0;
            let b = 80.0 + col_delta + row_delta;
            let exp = (f32::from(lin_u16) - b) / (32_760.0 - b);
            assert_eq!(dec.samples[ay * 26 + ax], lin_u16);
            assert!((norm[ay * 26 + ax] - exp).abs() < 1.0e-5);
        }
    }
}

#[test]
fn float16_predictor3_dng17_jxl_archival_guard_and_extra_camera_profiles_roundtrip() {
    // 1. SampleFormat=3 f16 + Predictor=3 round-trip with negative shadows & >1.0 HDR highlights.
    let size = DngSize {
        width: 24,
        height: 16,
    };
    let hdr_cfa: Vec<f32> = (0..(24 * 16))
        .map(|i| match i % 5 {
            0 => -0.015_625,
            1 => 0.18,
            2 => 0.95,
            3 => 3.75,
            _ => 7.5,
        })
        .collect();
    let mut f16_dng = Vec::new();
    write_float16_mosaic_dng(
        &mut f16_dng,
        &hdr_cfa,
        size,
        &SensorDngMetadata::default(),
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
    )
    .expect("write f16 Predictor=3 DNG");

    // Archival recompressor MUST NOT corrupt SampleFormat=3 float DNGs (including uncompressed).
    let raw_f16 = pack_f32_to_f16_le_bytes(&hdr_cfa);
    let mut uncomp_f16 = vec![b'I', b'I', 0x2A, 0x00, 0, 0, 0, 0];
    let (fo, fc) = append_blocks(&mut uncomp_f16, &[raw_f16]);
    let ifd_f = append_le_ifd(
        &mut uncomp_f16,
        vec![
            RawTag::long(0x00FE, 0),
            RawTag::long(0x0100, 24),
            RawTag::long(0x0101, 16),
            RawTag::short(0x0102, 16),
            RawTag::short(0x0103, 1),
            RawTag::short(0x0106, 32_803),
            RawTag::long(0x0111, fo[0]),
            RawTag::short(0x0115, 1),
            RawTag::long(0x0116, 16),
            RawTag::long(0x0117, fc[0]),
            RawTag::short(0x0153, u16::try_from(TIFF_SAMPLE_FORMAT_IEEEFP).unwrap()),
            RawTag::shorts(0x828D, &[2, 2]),
            RawTag::bytes(0x828E, 1, &[0, 1, 1, 2]),
            RawTag::bytes(0xC612, 1, &[1, 4, 0, 0]),
        ],
        0,
    );
    uncomp_f16[4..8].copy_from_slice(&u32::try_from(ifd_f).unwrap().to_le_bytes());
    let arch_f = compress_dng_archival_lossless_bytes(&uncomp_f16).expect("archival float guard");
    assert_eq!(arch_f.outcome, ArchivalDngOutcome::NotApplicable);

    let dec_f16 = decode_dng_mosaic(&f16_dng).expect("decode f16 Predictor=3");
    assert_eq!(dec_f16.sample_format, 3);
    let got_f = dec_f16.float_samples.expect("float samples");
    for (a, b) in got_f.iter().zip(&hdr_cfa) {
        assert!((a - b).abs() < 2.0e-3, "f16 mismatch got={a} exp={b}");
    }

    // 2. DNG 1.7 JPEG XL
    verify_dng17_jxl_and_f32_predictor3(size, &hdr_cfa);
}

#[test]
fn dng17_jxl_linear_raw_gtm_f32_pred3_and_extra_camera_profiles_roundtrip() {
    let size = DngSize {
        width: 24,
        height: 16,
    };
    let hdr_cfa: Vec<f32> = (0..(24 * 16))
        .map(|i| if i % 2 == 0 { -0.02 } else { 5.25 })
        .collect();
    verify_dng17_jxl_and_f32_predictor3(size, &hdr_cfa);
    verify_extra_camera_profiles_relocation();
}

fn verify_dng17_jxl_and_f32_predictor3(size: DngSize, hdr_cfa: &[f32]) {
    let jxl_src: Vec<u16> = (0_u16..384).map(|i| (i * 101) & 0x0FFF).collect();
    let mut jxl_dng = Vec::new();
    write_mosaic_dng_jxl17(
        &mut jxl_dng,
        &jxl_src,
        size,
        12,
        &SensorDngMetadata {
            cfa: BayerCfa::Grbg,
            ..SensorDngMetadata::default()
        },
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
    )
    .expect("write DNG 1.7 JXL");
    let dec_jxl = decode_dng_mosaic(&jxl_dng).expect("decode DNG 1.7 JXL");
    assert_eq!(dec_jxl.samples, jxl_src);
    assert_eq!(dec_jxl.cfa, BayerCfa::Grbg);
    assert_eq!(
        compress_dng_archival_lossless_bytes(&jxl_dng)
            .unwrap()
            .outcome,
        ArchivalDngOutcome::AlreadyCompressed
    );
    let _tile_cfa = encode_dng_jxl_lossless_gray_u16(&jxl_src, 24, 16, 12).unwrap();

    // Tiled 12-bit JXL LinearRaw + ProfileGainTableMap + Predictor=3 f32 verification.
    let rgb12: Vec<u16> = (0_u16..(16 * 16 * 3))
        .map(|i| 200 + ((i * 19) % 3_500))
        .collect();
    let jxl_rgb = encode_dng_jxl_lossless_rgb_u16(&rgb12, 16, 16, 12).unwrap();
    let gtm = DngProfileGainTableMap {
        points_v: 2,
        points_h: 2,
        map_spacing_v: 1.0,
        map_spacing_h: 1.0,
        map_origin_v: 0.0,
        map_origin_h: 0.0,
        points_n: 2,
        input_weights: [0.3, 0.6, 0.1, 0.0, 0.0],
        gains: vec![1.2, 1.4, 1.1, 1.3, 1.15, 1.35, 1.25, 1.5],
    };
    let gtm_bytes = gtm.encode_bytes(SampleByteOrder::Little);
    let mut lr_dng = vec![b'I', b'I', 0x2A, 0x00, 0, 0, 0, 0];
    let (lo, lc) = append_blocks(&mut lr_dng, &[jxl_rgb]);
    let lr_ifd = append_le_ifd(
        &mut lr_dng,
        vec![
            RawTag::long(0x00FE, 0),
            RawTag::long(0x0100, 16),
            RawTag::long(0x0101, 16),
            RawTag::shorts(0x0102, &[12, 12, 12]),
            RawTag::short(0x0103, u16::try_from(TIFF_COMPRESSION_JPEG_XL).unwrap()),
            RawTag::short(0x0106, 34_892),
            RawTag::short(0x0115, 3),
            RawTag::long(0x0142, 16),
            RawTag::long(0x0143, 16),
            RawTag::longs(0x0144, &lo),
            RawTag::longs(0x0145, &lc),
            RawTag::bytes(0xC612, 1, &[1, 7, 0, 0]),
            RawTag::shorts(0xC61A, &[200, 200, 200]),
            RawTag::longs(0xC61D, &[4_095, 4_095, 4_095]),
            RawTag::bytes(TAG_PROFILE_GAIN_TABLE_MAP, 7, &gtm_bytes),
        ],
        0,
    );
    lr_dng[4..8].copy_from_slice(&u32::try_from(lr_ifd).unwrap().to_le_bytes());
    let dec_lr = decode_dng_linear_raw(&lr_dng)
        .expect("JXL LinearRaw")
        .expect("is LinearRaw");
    assert_eq!(dec_lr.metadata.profile_gain_table_map, Some(gtm));
    let exp_r0 = (f32::from(rgb12[0]) - 200.0) / (4_095.0 - 200.0);
    assert!((dec_lr.camera_rgb[0][0] - exp_r0).abs() < 1.0e-5);
    verify_f32_predictor3_strip(size, hdr_cfa);
}

fn verify_f32_predictor3_strip(size: DngSize, hdr_cfa: &[f32]) {
    // SampleFormat=3 f32 + Predictor=3 decode verification.
    let f32_bytes: Vec<u8> = hdr_cfa.iter().flat_map(|v| v.to_le_bytes()).collect();
    let f32_strips =
        compress_float_strips_deflate_pred3(&f32_bytes, size, 1, 32, 8, SampleByteOrder::Little)
            .unwrap();
    let mut f32_dng = vec![b'I', b'I', 0x2A, 0x00, 0, 0, 0, 0];
    let (strip_offs, strip_cnts) = append_blocks(&mut f32_dng, &f32_strips);
    let ifd32 = append_le_ifd(
        &mut f32_dng,
        vec![
            RawTag::long(0x00FE, 0),
            RawTag::long(0x0100, 24),
            RawTag::long(0x0101, 16),
            RawTag::short(0x0102, 32),
            RawTag::short(
                0x0103,
                u16::try_from(TIFF_COMPRESSION_ADOBE_DEFLATE).unwrap(),
            ),
            RawTag::short(0x0106, 32_803),
            RawTag::longs(0x0111, &strip_offs),
            RawTag::short(0x0115, 1),
            RawTag::long(0x0116, 8),
            RawTag::longs(0x0117, &strip_cnts),
            RawTag::short(
                0x013D,
                u16::try_from(TIFF_PREDICTOR_FLOATING_POINT).unwrap(),
            ),
            RawTag::short(0x0153, u16::try_from(TIFF_SAMPLE_FORMAT_IEEEFP).unwrap()),
            RawTag::shorts(0x828D, &[2, 2]),
            RawTag::bytes(0x828E, 1, &[0, 1, 1, 2]),
            RawTag::bytes(0xC612, 1, &[1, 4, 0, 0]),
        ],
        0,
    );
    f32_dng[4..8].copy_from_slice(&u32::try_from(ifd32).unwrap().to_le_bytes());
    assert_eq!(
        decode_dng_mosaic(&f32_dng).unwrap().float_samples.unwrap(),
        hdr_cfa
    );
}

fn verify_extra_camera_profiles_relocation() {
    let jxl_src: Vec<u16> = (0_u16..384).map(|i| (i * 101) & 0x0FFF).collect();
    // ExtraCameraProfiles (0xC6F5, 0x4352 header) preserved & relocated across archival compress.
    let mut dcp = vec![b'I', b'I', 0x52, 0x43, 8, 0, 0, 0]; // II + 0x4352 + rel_ifd=8
    let profile_name = b"Reference Studio\0";
    let val_rel = 8_u32 + 2 + 12 + 4;
    dcp.extend_from_slice(&1_u16.to_le_bytes());
    dcp.extend_from_slice(&0xC6F8_u16.to_le_bytes()); // ProfileName
    dcp.extend_from_slice(&2_u16.to_le_bytes());
    dcp.extend_from_slice(&u32::try_from(profile_name.len()).unwrap().to_le_bytes());
    dcp.extend_from_slice(&val_rel.to_le_bytes());
    dcp.extend_from_slice(&0_u32.to_le_bytes());
    dcp.extend_from_slice(profile_name);

    let int_raw: Vec<u8> = jxl_src.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut prof_dng = vec![b'I', b'I', 0x2A, 0x00, 0, 0, 0, 0];
    let (io, ic) = append_blocks(&mut prof_dng, &[int_raw]);
    if !prof_dng.len().is_multiple_of(2) {
        prof_dng.push(0);
    }
    let dcp_off = u32::try_from(prof_dng.len()).unwrap();
    prof_dng.extend_from_slice(&dcp);
    let ifd_p = append_le_ifd(
        &mut prof_dng,
        vec![
            RawTag::long(0x00FE, 0),
            RawTag::long(0x0100, 24),
            RawTag::long(0x0101, 16),
            RawTag::short(0x0102, 16),
            RawTag::short(0x0103, 1),
            RawTag::short(0x0106, 32_803),
            RawTag::long(0x0111, io[0]),
            RawTag::short(0x0115, 1),
            RawTag::long(0x0116, 16),
            RawTag::long(0x0117, ic[0]),
            RawTag::shorts(0x828D, &[2, 2]),
            RawTag::bytes(0x828E, 1, &[0, 1, 1, 2]),
            RawTag::bytes(0xC612, 1, &[1, 4, 0, 0]),
            RawTag::long(0xC6F5, dcp_off),
        ],
        0,
    );
    prof_dng[4..8].copy_from_slice(&u32::try_from(ifd_p).unwrap().to_le_bytes());
    let arch_p = compress_dng_archival_lossless_bytes(&prof_dng).expect("archive with 0xC6F5");
    assert_eq!(arch_p.outcome, ArchivalDngOutcome::Compressed);
    let (p_ft, p_cnt, new_dcp_off) =
        find_ifd0_entry(&arch_p.bytes, 0xC6F5).expect("relocated 0xC6F5");
    assert_eq!((p_ft, p_cnt), (4, 1));
    assert_eq!(
        &arch_p.bytes[new_dcp_off..new_dcp_off + dcp.len()],
        dcp.as_slice()
    );
    assert_eq!(decode_dng_mosaic(&arch_p.bytes).unwrap().samples, jxl_src);
}

#[test]
fn stage1_bad_pixel_rejects_codefects_and_gain_map_active_area_and_orientation_are_exact() {
    // RGGB (BayerPhase = 1): Green sits on (r + c) odd = 2000; R/B sits on (r + c) even = 500.
    let (w, h) = (10_usize, 10_usize);
    let mut raw: Vec<u16> = (0..h)
        .flat_map(|r| (0..w).map(move |c| if ((r ^ c) & 1) == 1 { 2_000 } else { 500 }))
        .collect();
    // Inject adjacent co-defective Green hot pixels at (4,5) and (5,4) and (5,6) and (3,4), plus R/B pair (4,4) & (4,6).
    let defects = vec![(4_u32, 5_u32), (5, 4), (5, 6), (3, 4), (4, 4), (4, 6)];
    for &(r, c) in &defects {
        raw[r as usize * w + c as usize] = 65_000;
    }
    let list_op = DngFixBadPixelsListOpcode {
        bayer_phase: 1,
        points: defects,
        rects: vec![[6, 6, 8, 8]],
    };
    raw[6 * w + 6] = 65_000;
    raw[6 * w + 7] = 0;
    raw[7 * w + 6] = 0;
    raw[7 * w + 7] = 65_000;
    raw[2 * w + 3] = 0; // constant sentinel on Green
    let const_op = DngFixBadPixelsConstantOpcode {
        constant_value: 0,
        bayer_phase: 1,
    };
    let identity_lut = DngMapTableOpcode {
        area: DngAreaSpec {
            top: 0,
            left: 0,
            bottom: h,
            right: w,
            plane: 0,
            planes: 1,
            row_pitch: 1,
            col_pitch: 1,
        },
        table: (0_u16..=u16::MAX).collect(),
    };
    apply_stage1_defect_and_table_opcodes_u16(
        &mut raw,
        w,
        h,
        &[const_op],
        &[list_op],
        &[identity_lut],
    );
    for r in 0..h {
        for c in 0..w {
            let exp = if ((r ^ c) & 1) == 1 { 2_000 } else { 500 };
            assert_eq!(
                raw[r * w + c],
                exp,
                "unrepaired/contaminated pixel at ({r},{c})"
            );
        }
    }

    verify_gain_map_active_area_and_orientations();
}

fn verify_gain_map_active_area_and_orientations() {
    // `cropped_to_active_area` with odd crop_top=3, crop_left=5: phase (0,1) hits even sensor rows
    // (4,6,...) -> cropped odd rows (1,3,...) and odd sensor cols (5,7,...) -> cropped even cols (0,2,...).
    let gm_phase01 = DngGainMapOpcode {
        top: 0,
        left: 1,
        bottom: 20,
        right: 24,
        plane: 0,
        planes: 1,
        row_pitch: 2,
        col_pitch: 2,
        points_v: 2,
        points_h: 2,
        map_spacing_v: 1.0,
        map_spacing_h: 1.0,
        map_origin_v: 0.0,
        map_origin_h: 0.0,
        map_planes: 1,
        gains: vec![1.0, 2.0, 3.0, 4.0],
    };
    let cropped = gm_phase01
        .cropped_to_active_area(3, 5, 14, 16)
        .expect("cropped phase map");
    assert_eq!(
        (cropped.top, cropped.left, cropped.bottom, cropped.right),
        (1, 0, 14, 16)
    );
    // Exact physical-pixel gain agreement before and after odd ActiveArea crop!
    let g_before = gm_phase01.sample_gain_for_plane(10, 13, 20, 24, 0);
    let g_after = cropped.sample_gain_for_plane(7, 8, 14, 16, 0);
    assert!(
        (g_before - g_after).abs() < 1.0e-5,
        "before={g_before} after={g_after}"
    );

    // Sub-area inside active_area must also translate cleanly.
    let sub_gm = DngGainMapOpcode {
        top: 6,
        left: 8,
        bottom: 12,
        right: 14,
        ..gm_phase01.clone()
    };
    let sub_c = sub_gm
        .cropped_to_active_area(3, 5, 14, 16)
        .expect("sub-area");
    assert_eq!(
        (sub_c.top, sub_c.left, sub_c.bottom, sub_c.right),
        (3, 3, 9, 9)
    );
    verify_all_eight_gain_map_orientations();
}

fn verify_all_eight_gain_map_orientations() {
    // `transformed_for_orientation` exact pixel agreement across all 8 dihedral orientations!
    let gm_rgb = DngGainMapOpcode {
        top: 0,
        left: 0,
        bottom: 8,
        right: 12,
        plane: 0,
        planes: 3,
        row_pitch: 1,
        col_pitch: 1,
        points_v: 3,
        points_h: 4,
        map_spacing_v: 0.5,
        map_spacing_h: 1.0 / 3.0,
        map_origin_v: 0.0,
        map_origin_h: 0.0,
        map_planes: 1,
        gains: (0_u8..12).map(|i| 1.0 + f32::from(i) * 0.1).collect(),
    };
    let base_gains: Vec<f32> = (0..8)
        .flat_map(|r| {
            (0..12)
                .map(|c| gm_rgb.sample_gain_for_plane(r, c, 8, 12, 0))
                .collect::<Vec<_>>()
        })
        .collect();
    let stored = DngSize {
        width: 12,
        height: 8,
    };
    let full = DngRect {
        x: 0,
        y: 0,
        width: 12,
        height: 8,
    };
    for orient in [
        DngOrientation::TopLeft,
        DngOrientation::TopRight,
        DngOrientation::BottomRight,
        DngOrientation::BottomLeft,
        DngOrientation::LeftTop,
        DngOrientation::RightTop,
        DngOrientation::RightBottom,
        DngOrientation::LeftBottom,
    ] {
        let (expected, disp) = orient_region(&base_gains, 1, stored, full, orient).unwrap();
        let tr = gm_rgb.transformed_for_orientation(orient, 8, 12);
        let (dw, dh) = (disp.width as usize, disp.height as usize);
        for r in 0..dh {
            for c in 0..dw {
                let got = tr.sample_gain_for_plane(r, c, dh, dw, 0);
                let exp = expected[r * dw + c];
                assert!(
                    (got - exp).abs() < 1.0e-5,
                    "orient={orient:?} ({r},{c}) got={got} exp={exp}"
                );
            }
        }
    }
}

fn encode_packed_uint_predictor2_deflate(
    samples: &[u16],
    (bw, bh, spp): (usize, usize, usize),
    bps: u16,
) -> Vec<u8> {
    let bps_u = usize::from(bps);
    let mask = (1_u16 << bps) - 1;
    let row_samples = bw * spp;
    let mut packed = Vec::with_capacity(bh * (row_samples * bps_u).div_ceil(8));
    for r in 0..bh {
        let row = &samples[r * row_samples..(r + 1) * row_samples];
        let mut acc = 0_u64;
        let mut bits = 0_usize;
        for i in 0..row_samples {
            let delta = if i < spp {
                row[i] & mask
            } else {
                row[i].wrapping_sub(row[i - spp]) & mask
            };
            acc = (acc << bps_u) | u64::from(delta);
            bits += bps_u;
            while bits >= 8 {
                bits -= 8;
                packed.push(((acc >> bits) & 0xFF) as u8);
            }
        }
        if bits > 0 {
            packed.push(((acc << (8 - bits)) & 0xFF) as u8);
        }
    }
    let mut enc = ZlibEncoder::new(Vec::new(), FlateCompression::fast());
    enc.write_all(&packed).expect("zlib write");
    enc.finish().expect("zlib finish")
}

fn build_sub16_deflate_pred2_cfa_dng(
    samples: &[u16],
    (w, h): (usize, usize),
    bps: u16,
    use_tiles: bool,
) -> Vec<u8> {
    let deflate = u16::try_from(TIFF_COMPRESSION_ADOBE_DEFLATE).unwrap();
    let pred2 = u16::try_from(TIFF_PREDICTOR_HORIZONTAL).unwrap();
    let mut dng = vec![b'I', b'I', 0x2A, 0x00, 0, 0, 0, 0];
    let mut tags = vec![
        RawTag::long(0x00FE, 0),
        RawTag::long(0x0100, u32::try_from(w).unwrap()),
        RawTag::long(0x0101, u32::try_from(h).unwrap()),
        RawTag::short(0x0102, bps),
        RawTag::short(0x0103, deflate),
        RawTag::short(0x0106, 32_803),
        RawTag::short(0x0115, 1),
        RawTag::short(0x013D, pred2),
        RawTag::shorts(0x828D, &[2, 2]),
        RawTag::bytes(0x828E, 1, &[0, 1, 1, 2]),
        RawTag::bytes(0xC612, 1, &[1, 4, 0, 0]),
    ];
    if use_tiles {
        let (tw, th) = (8_usize, 8_usize);
        let mut tiles = Vec::new();
        for ty in 0..h.div_ceil(th) {
            for tx in 0..w.div_ceil(tw) {
                let mut tile = vec![0_u16; tw * th];
                for r in 0..th {
                    for c in 0..tw {
                        let (gy, gx) = (ty * th + r, tx * tw + c);
                        if gy < h && gx < w {
                            tile[r * tw + c] = samples[gy * w + gx];
                        }
                    }
                }
                tiles.push(encode_packed_uint_predictor2_deflate(
                    &tile,
                    (tw, th, 1),
                    bps,
                ));
            }
        }
        let (to, tc) = append_blocks(&mut dng, &tiles);
        tags.push(RawTag::long(0x0142, u32::try_from(tw).unwrap()));
        tags.push(RawTag::long(0x0143, u32::try_from(th).unwrap()));
        tags.push(RawTag::longs(0x0144, &to));
        tags.push(RawTag::longs(0x0145, &tc));
    } else {
        let rps = 4_usize;
        let strips: Vec<Vec<u8>> = (0..h.div_ceil(rps))
            .map(|si| {
                let y0 = si * rps;
                let bh = rps.min(h - y0);
                encode_packed_uint_predictor2_deflate(
                    &samples[y0 * w..(y0 + bh) * w],
                    (w, bh, 1),
                    bps,
                )
            })
            .collect();
        let (so, sc) = append_blocks(&mut dng, &strips);
        tags.push(RawTag::longs(0x0111, &so));
        tags.push(RawTag::long(0x0116, u32::try_from(rps).unwrap()));
        tags.push(RawTag::longs(0x0117, &sc));
    }
    let ifd0 = append_le_ifd(&mut dng, tags, 0);
    dng[4..8].copy_from_slice(&u32::try_from(ifd0).unwrap().to_le_bytes());
    dng
}

fn build_four_phase_gain_map_bytes(full_w: usize, full_h: usize) -> Vec<u8> {
    let rggb_gains: Vec<f32> = (0..(3 * 4))
        .flat_map(|pt| {
            let b = 1.0 + f32::from(u8::try_from(pt).unwrap()) * 0.08;
            [b, b + 0.05, b + 0.11, b + 0.17]
        })
        .collect();
    let grid = LensShadingGrid {
        cols: 4,
        rows: 3,
        rggb_gains: &rggb_gains,
    };
    build_gain_map_opcode_list2(
        &grid,
        DngSize {
            width: u32::try_from(full_w).unwrap(),
            height: u32::try_from(full_h).unwrap(),
        },
        BayerCfa::Rggb,
    )
    .expect("build 4-phase GainMap")
}

#[test]
fn gain_map_odd_1px_active_area_crop_preserves_exact_gains_and_gpu_pack() {
    let (full_w, full_h) = (24_usize, 20_usize);
    let op2_bytes = build_four_phase_gain_map_bytes(full_w, full_h);
    let orig_ops = parse_dng_opcode_list_gain_maps(&op2_bytes);
    assert_eq!(orig_ops.len(), 4);

    // 1-px odd ActiveArea crop (both with and without bottom/right trim) across all 4 phases.
    for (ct, cl, ah, aw) in [(1_usize, 1_usize, 18_usize, 22_usize), (1, 1, 19, 23)] {
        let cropped: Vec<DngGainMapOpcode> = orig_ops
            .iter()
            .filter_map(|gm| gm.cropped_to_active_area(ct, cl, ah, aw))
            .collect();
        assert_eq!(cropped.len(), 4);
        assert!(
            pack_dng_gain_maps_for_gpu(&cropped, aw, ah).is_some(),
            "4-phase GainMap must stay GPU-packable after 1-px odd crop ({ct},{cl},{ah},{aw})"
        );
        for (orig, cr) in orig_ops.iter().zip(&cropped) {
            for r in ct..(ct + ah) {
                if (r.wrapping_sub(orig.top)) % orig.row_pitch != 0 {
                    continue;
                }
                for c in cl..(cl + aw) {
                    if (c.wrapping_sub(orig.left)) % orig.col_pitch != 0 {
                        continue;
                    }
                    let (rn, cn) = (r - ct, c - cl);
                    assert_eq!((rn - cr.top) % cr.row_pitch, 0);
                    assert_eq!((cn - cr.left) % cr.col_pitch, 0);
                    let g_before = orig.sample_gain_for_plane(r, c, full_h, full_w, 0);
                    let g_after = cr.sample_gain_for_plane(rn, cn, ah, aw, 0);
                    assert!(
                        (g_before - g_after).abs() < 1.0e-5,
                        "odd 1px crop mismatch at ({r},{c}): before={g_before} after={g_after}"
                    );
                }
            }
        }
    }
}

#[test]
fn gain_map_bottom_right_only_active_area_crop_preserves_exact_gains_and_gpu_pack() {
    let (full_w, full_h, aw, ah) = (24_usize, 20_usize, 20_usize, 16_usize);
    let op2_bytes = build_four_phase_gain_map_bytes(full_w, full_h);
    let orig_ops = parse_dng_opcode_list_gain_maps(&op2_bytes);
    let raw_le: Vec<u8> = (0_u16..u16::try_from(full_w * full_h).unwrap())
        .flat_map(|i| (500 + i).to_le_bytes())
        .collect();
    let mut dng = vec![b'I', b'I', 0x2A, 0x00, 0, 0, 0, 0];
    let (so, sc) = append_blocks(&mut dng, &[raw_le]);
    let ifd0 = append_le_ifd(
        &mut dng,
        vec![
            RawTag::long(0x00FE, 0),
            RawTag::long(0x0100, u32::try_from(full_w).unwrap()),
            RawTag::long(0x0101, u32::try_from(full_h).unwrap()),
            RawTag::short(0x0102, 16),
            RawTag::short(0x0103, 1),
            RawTag::short(0x0106, 32_803),
            RawTag::long(0x0111, so[0]),
            RawTag::short(0x0115, 1),
            RawTag::long(0x0116, u32::try_from(full_h).unwrap()),
            RawTag::long(0x0117, sc[0]),
            RawTag::shorts(0x828D, &[2, 2]),
            RawTag::bytes(0x828E, 1, &[0, 1, 1, 2]),
            RawTag::bytes(0xC612, 1, &[1, 4, 0, 0]),
            RawTag::longs(
                0xC68D,
                &[0, 0, u32::try_from(ah).unwrap(), u32::try_from(aw).unwrap()],
            ),
            RawTag::bytes(0xC741, 7, &op2_bytes),
        ],
        0,
    );
    dng[4..8].copy_from_slice(&u32::try_from(ifd0).unwrap().to_le_bytes());
    let dec = decode_dng_mosaic(&dng).expect("decode bottom/right ActiveArea DNG");
    assert_eq!(
        (dec.size.width as usize, dec.size.height as usize),
        (aw, ah)
    );
    let dec_ops = &dec.metadata.opcodes.opcode_list_2;
    assert_eq!(dec_ops.len(), 4);
    assert!(pack_dng_gain_maps_for_gpu(dec_ops, aw, ah).is_some());
    for (orig, cr) in orig_ops.iter().zip(dec_ops) {
        for r in 0..ah {
            for c in 0..aw {
                let g_before = orig.sample_gain_for_plane(r, c, full_h, full_w, 0);
                let g_after = cr.sample_gain_for_plane(r, c, ah, aw, 0);
                assert!(
                    (g_before - g_after).abs() < 1.0e-5,
                    "bottom/right crop mismatch at ({r},{c}): before={g_before} after={g_after}"
                );
            }
        }
    }
}

#[test]
fn sub16_deflate_predictor2_decodes_bit_exact_for_10_12_14bit_strips_tiles_and_linear_raw() {
    let (w, h) = (14_usize, 10_usize);
    // Test 10-bit, 12-bit, and 14-bit Bayer CFA with wrapping negative deltas across strips & tiles.
    for (bps, tiled) in [(12_u16, false), (12, true), (10, false), (14, true)] {
        let mask = (1_u16 << bps) - 1;
        let samples: Vec<u16> = (0..(w * h))
            .map(|i| match i % 5 {
                0 => mask,
                1 => 0,
                2 => (mask / 2).wrapping_add(u16::try_from((i * 37) & 0xFF).unwrap()) & mask,
                3 => 17,
                _ => mask.saturating_sub(u16::try_from((i * 53) & 0xFF).unwrap()),
            })
            .collect();
        let dng = build_sub16_deflate_pred2_cfa_dng(&samples, (w, h), bps, tiled);
        let dec = decode_dng_mosaic(&dng).expect("decode sub-16 Deflate Predictor=2 CFA");
        assert_eq!(dec.bits_per_sample, bps);
        assert_eq!(
            dec.samples, samples,
            "mismatch for {bps}-bit tiled={tiled} Deflate+Predictor2"
        );
    }

    // 12-bit single-strip 3-channel LinearRaw (spp=3) exercising channel-strided delta prediction.
    let (rw, rh) = (10_usize, 6_usize);
    let rgb12: Vec<u16> = (0..(rw * rh * 3))
        .map(|i| u16::try_from((4_095 - (i * 197) % 4_096) & 0x0FFF).unwrap())
        .collect();
    let strip = encode_packed_uint_predictor2_deflate(&rgb12, (rw, rh, 3), 12);
    let mut lr_dng = vec![b'I', b'I', 0x2A, 0x00, 0, 0, 0, 0];
    let (so, sc) = append_blocks(&mut lr_dng, &[strip]);
    let ifd0 = append_le_ifd(
        &mut lr_dng,
        vec![
            RawTag::long(0x00FE, 0),
            RawTag::long(0x0100, u32::try_from(rw).unwrap()),
            RawTag::long(0x0101, u32::try_from(rh).unwrap()),
            RawTag::shorts(0x0102, &[12, 12, 12]),
            RawTag::short(
                0x0103,
                u16::try_from(TIFF_COMPRESSION_ADOBE_DEFLATE).unwrap(),
            ),
            RawTag::short(0x0106, 34_892),
            RawTag::long(0x0111, so[0]),
            RawTag::short(0x0115, 3),
            RawTag::long(0x0116, u32::try_from(rh).unwrap()),
            RawTag::long(0x0117, sc[0]),
            RawTag::short(0x013D, u16::try_from(TIFF_PREDICTOR_HORIZONTAL).unwrap()),
            RawTag::bytes(0xC612, 1, &[1, 4, 0, 0]),
            RawTag::longs(0xC61D, &[4_095, 4_095, 4_095]),
        ],
        0,
    );
    lr_dng[4..8].copy_from_slice(&u32::try_from(ifd0).unwrap().to_le_bytes());
    let dec_lr = decode_dng_linear_raw(&lr_dng)
        .expect("decode 12-bit LinearRaw Deflate Predictor=2")
        .expect("is LinearRaw");
    for px in 0..(rw * rh) {
        for ch in 0..3 {
            let exp = f32::from(rgb12[px * 3 + ch]) / 4_095.0;
            assert!(
                (dec_lr.camera_rgb[px][ch] - exp).abs() < 1.0e-5,
                "LinearRaw 12-bit pred2 mismatch at px={px} ch={ch}"
            );
        }
    }
}
