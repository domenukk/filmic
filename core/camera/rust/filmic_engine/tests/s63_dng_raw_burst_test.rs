//! End-to-end integration suite for Track S63.1: DNG 1.4–1.7 Bayer CFA & `LinearRaw` decode
//! (`SubIFDs[0]`, tiled `SOF3`/JXL/lossy-JPEG/`f16` `Predictor=3`, `LinearizationTable`,
//! `BlackLevelRepeatDim`, `ProfileGainTableMap`, `WarpFisheye`, `lens_correction` gating),
//! unclipped CPU scene-linear demosaic, embedded `SceneLinearRawPayload` alignment, and streaming
//! HDR burst merge (`u16` `BaselineExposure`, `> 4.0 EV` `f16` auto-upgrade, DNG 1.7 JXL).

use std::{io::Cursor, sync::Arc};

use dng_io::{
    DngFixVignetteRadialOpcode, DngGainMapOpcode, DngProfileGainTableMap, DngSize,
    DngWarpFisheyeOpcode, SampleByteOrder, TAG_PROFILE_GAIN_TABLE_MAP,
    TIFF_COMPRESSION_ADOBE_DEFLATE, TIFF_COMPRESSION_JPEG_XL, TIFF_COMPRESSION_LOSSLESS_JPEG,
    TIFF_COMPRESSION_LOSSY_JPEG, TIFF_PREDICTOR_FLOATING_POINT, TIFF_SAMPLE_FORMAT_IEEEFP,
    compress_float_strips_deflate_pred3, encode_dng_jxl_lossless_gray_u16,
    encode_dng_jxl_lossless_rgb_u16, encode_dng_opcode_list_stream, encode_lossless_jpeg,
    pack_f32_to_f16_le_bytes,
};
use filmic_engine::{
    api::{capture::merge_and_develop_burst_dng_files, merge_and_develop_burst_raw},
    capture::{
        finishing::{AspectFrame, CaptureFinishing, FramingSpec, OutputResolution},
        transform::{PixelRect, PixelSize, TiffOrientation},
    },
    pipeline::{
        cfa::BayerCfa,
        dng::{
            CaptureAcquisition, DngCompressionMode, DngExportOptions, SensorBlackLevels,
            SensorDngMetadata, Srational, Urational, export_dng_with_options,
            export_hdr_float16_dng, write_mosaic_dng,
        },
        dng_opcode::{DngNoiseModel, DngRadiometricExposure, extract_dng_tiff_orientation},
        negative::{
            RawMosaic, SceneLinearRawPayload, burst_hdr::is_dng17_jxl_compressed,
            decode_dng_mosaic, merge_dng_burst_bytes_streaming, merge_mosaics,
            try_decode_linear_raw_dng_with_recipe,
        },
        raw::{
            DemosaicRcdConfig, DemosaicRcdRecipeExt, RawWhiteBalance,
            demosaic_scene_linear_cfa_f32_for_recipe, develop_raw_to_rgb,
        },
    },
    recipe::{FilmRecipe, LensCorrectionMode},
};
use jpeg_encoder::{ColorType as JpegColorType, Encoder as JpegEncoder};
use tempfile::tempdir;

const SRGB_FORWARD_D50_TUPLES: [(i32, i32); 9] = [
    (4_361, 10_000),
    (3_851, 10_000),
    (1_431, 10_000),
    (2_225, 10_000),
    (7_169, 10_000),
    (606, 10_000),
    (139, 10_000),
    (971, 10_000),
    (7_142, 10_000),
];

const SRGB_COLOR_D50_TUPLES: [(i32, i32); 9] = [
    (31_339, 10_000),
    (-16_169, 10_000),
    (-4_906, 10_000),
    (-9_788, 10_000),
    (19_161, 10_000),
    (335, 10_000),
    (719, 10_000),
    (-2_290, 10_000),
    (14_052, 10_000),
];

struct IfdTag(u16, u16, u32, Vec<u8>);

impl IfdTag {
    fn short(tag: u16, v: u16) -> Self {
        Self(tag, 3, 1, v.to_le_bytes().to_vec())
    }
    fn shorts(tag: u16, vs: &[u16]) -> Self {
        let data = vs.iter().flat_map(|v| v.to_le_bytes()).collect();
        Self(tag, 3, u32::try_from(vs.len()).expect("u32"), data)
    }
    fn long(tag: u16, v: u32) -> Self {
        Self(tag, 4, 1, v.to_le_bytes().to_vec())
    }
    fn longs(tag: u16, vs: &[u32]) -> Self {
        let data = vs.iter().flat_map(|v| v.to_le_bytes()).collect();
        Self(tag, 4, u32::try_from(vs.len()).expect("u32"), data)
    }
    fn bytes(tag: u16, ft: u16, b: &[u8]) -> Self {
        Self(tag, ft, u32::try_from(b.len()).expect("u32"), b.to_vec())
    }
    fn srats(tag: u16, vs: &[(i32, i32)]) -> Self {
        let data = vs
            .iter()
            .flat_map(|&(n, d)| [n.to_le_bytes(), d.to_le_bytes()].concat())
            .collect();
        Self(tag, 10, u32::try_from(vs.len()).expect("u32"), data)
    }
}

fn push_ifd(buf: &mut Vec<u8>, mut tags: Vec<IfdTag>) -> u32 {
    if !buf.len().is_multiple_of(2) {
        buf.push(0);
    }
    tags.sort_by_key(|t| t.0);
    let ifd_off = buf.len();
    buf.extend_from_slice(&u16::try_from(tags.len()).expect("u16").to_le_bytes());
    let mut ool = ifd_off + 2 + tags.len() * 12 + 4;
    for t in &tags {
        buf.extend_from_slice(&t.0.to_le_bytes());
        buf.extend_from_slice(&t.1.to_le_bytes());
        buf.extend_from_slice(&t.2.to_le_bytes());
        if t.3.len() <= 4 {
            let mut inl = [0_u8; 4];
            inl[..t.3.len()].copy_from_slice(&t.3);
            buf.extend_from_slice(&inl);
        } else {
            buf.extend_from_slice(&u32::try_from(ool).expect("u32").to_le_bytes());
            ool += t.3.len() + (t.3.len() & 1);
        }
    }
    buf.extend_from_slice(&0_u32.to_le_bytes());
    for t in tags.iter().filter(|t| t.3.len() > 4) {
        buf.extend_from_slice(&t.3);
        if !t.3.len().is_multiple_of(2) {
            buf.push(0);
        }
    }
    u32::try_from(ifd_off).expect("u32 offset")
}

fn push_blocks(buf: &mut Vec<u8>, blocks: &[Vec<u8>]) -> (Vec<u32>, Vec<u32>) {
    let mut offs = Vec::with_capacity(blocks.len());
    let mut lens = Vec::with_capacity(blocks.len());
    for b in blocks {
        if !buf.len().is_multiple_of(2) {
            buf.push(0);
        }
        offs.push(u32::try_from(buf.len()).expect("u32"));
        lens.push(u32::try_from(b.len()).expect("u32"));
        buf.extend_from_slice(b);
    }
    (offs, lens)
}

fn neutral_off_recipe() -> FilmRecipe {
    FilmRecipe {
        lens_correction: LensCorrectionMode::Off,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        sharpening: 0.0,
        ..FilmRecipe::default()
    }
}

fn build_bracket_dng(
    scene_linear: &[f32],
    (w, h): (u32, u32),
    exposure_ns: u64,
    orientation: TiffOrientation,
    cfa: BayerCfa,
) -> Vec<u8> {
    let ref_ns = 16_000_000_f32;
    #[expect(clippy::cast_precision_loss, reason = "ns fits cleanly in f32")]
    let ratio = (exposure_ns as f32) / ref_ns;
    let raw_le: Vec<u8> = scene_linear
        .iter()
        .flat_map(|&s| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped [0.0, 65535.0] fits in u16"
            )]
            let q = ((s * ratio).clamp(0.0, 1.0) * 65_535.0).round() as u16;
            q.to_le_bytes()
        })
        .collect();
    let meta = SensorDngMetadata {
        make: "Reference",
        model: "HDRSensor",
        unique_camera_model: "Reference HDRSensor",
        acquisition: CaptureAcquisition {
            exposure_time_ns: Some(exposure_ns),
            iso: Some(100),
            f_number: Some(2.0),
            max_aperture_f_number: Some(2.0),
            focal_length_mm: Some(28.0),
            focal_length_35mm: Some(28),
            ..CaptureAcquisition::default()
        },
        cfa,
        orientation,
        black_levels: SensorBlackLevels::Scalar(0),
        camera_white_level: Some(65_535),
        color_matrix_1: Some(SRGB_COLOR_D50_TUPLES.map(|(n, d)| Srational(n, d))),
        forward_matrix_1: Some(SRGB_FORWARD_D50_TUPLES.map(|(n, d)| Srational(n, d))),
        calibration_illuminant_1: Some(23),
        as_shot_neutral: Some([Urational(10_000, 10_000); 3]),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let mut out = Vec::new();
    let size = PixelSize {
        width: w,
        height: h,
    };
    write_mosaic_dng(&mut out, &raw_le, size, &meta).expect("encode bracket DNG");
    out
}

fn encode_12bit_rgb_tiles(w: usize, h: usize, tw: usize, th: usize) -> Vec<Vec<u8>> {
    (0..4)
        .map(|idx| {
            let (ty, tx) = (idx / 2, idx % 2);
            let tile: Vec<u16> = (0..th)
                .flat_map(|r| {
                    (0..tw).flat_map(move |c| {
                        if ty * th + r < h && tx * tw + c < w {
                            [810_u16, 620, 430]
                        } else {
                            [4_095_u16; 3]
                        }
                    })
                })
                .collect();
            encode_lossless_jpeg(&tile, (tw, th), 3, 12, 4, 0).expect("SOF3 RGB12")
        })
        .collect()
}

fn build_tiled_subifd_12bit_linear_raw_dng(w: usize, h: usize) -> Vec<u8> {
    let (tw, th) = (16_usize, 16_usize);
    let lut: Vec<u16> = (0_u16..4_096).map(|i| i.saturating_mul(10)).collect();
    let tiles = encode_12bit_rgb_tiles(w, h, tw, th);
    let gtm_blob = DngProfileGainTableMap {
        points_v: 1,
        points_h: 1,
        map_spacing_v: 1.0,
        map_spacing_h: 1.0,
        map_origin_v: 0.0,
        map_origin_h: 0.0,
        points_n: 2,
        input_weights: [0.0, 1.0, 0.0, 0.0, 0.0],
        gains: vec![1.5, 1.5],
    }
    .encode_bytes(SampleByteOrder::Little);
    let op3 = encode_dng_opcode_list_stream(&[
        DngFixVignetteRadialOpcode {
            coeffs: [0.80, 0.0, 0.0, 0.0, 0.0],
            optical_center: (0.5, 0.5),
        }
        .encode_opcode_bytes(0),
        DngWarpFisheyeOpcode::single_plane([1.0, -0.08, 0.02, -0.005], (0.5, 0.5))
            .encode_opcode_bytes(0),
    ]);
    let mut dng = vec![b'I', b'I', 0x2A, 0x00, 0, 0, 0, 0];
    let (thumb_o, thumb_c) = push_blocks(&mut dng, &[vec![0_u8; 4 * 4 * 3]]);
    let (to, tc) = push_blocks(&mut dng, &tiles);
    let ljpeg = u16::try_from(TIFF_COMPRESSION_LOSSLESS_JPEG).unwrap();
    let sub_raw = push_ifd(
        &mut dng,
        vec![
            IfdTag::long(0x00FE, 0),
            IfdTag::long(0x0100, u32::try_from(w).unwrap()),
            IfdTag::long(0x0101, u32::try_from(h).unwrap()),
            IfdTag::shorts(0x0102, &[12, 12, 12]),
            IfdTag::short(0x0103, ljpeg),
            IfdTag::short(0x0106, 34_892),
            IfdTag::short(0x0115, 3),
            IfdTag::long(0x0142, u32::try_from(tw).unwrap()),
            IfdTag::long(0x0143, u32::try_from(th).unwrap()),
            IfdTag::longs(0x0144, &to),
            IfdTag::longs(0x0145, &tc),
            IfdTag::shorts(0xC618, &lut),
            IfdTag::shorts(0xC61A, &[100, 200, 300]),
            IfdTag::longs(0xC61D, &[20_100, 20_200, 20_300]),
            IfdTag::bytes(0xC74E, 7, &op3),
        ],
    );
    let ifd0 = push_ifd(
        &mut dng,
        vec![
            IfdTag::long(0x00FE, 1),
            IfdTag::long(0x0100, 4),
            IfdTag::long(0x0101, 4),
            IfdTag::shorts(0x0102, &[8, 8, 8]),
            IfdTag::short(0x0103, 1),
            IfdTag::short(0x0106, 2),
            IfdTag::long(0x0111, thumb_o[0]),
            IfdTag::short(0x0112, 6),
            IfdTag::short(0x0115, 3),
            IfdTag::long(0x0117, thumb_c[0]),
            IfdTag::longs(0x014A, &[sub_raw]),
            IfdTag::bytes(0xC612, 1, &[1, 6, 0, 0]),
            IfdTag::bytes(TAG_PROFILE_GAIN_TABLE_MAP, 7, &gtm_blob),
        ],
    );
    dng[4..8].copy_from_slice(&ifd0.to_le_bytes());
    dng
}

#[test]
fn linear_raw_supports_tiled_subifd_12bit_lintable_ljpeg_jxl_lossy_jpeg_f16_gtm_and_lens_policy() {
    let (w, h) = (24_usize, 20_usize);
    let dng = build_tiled_subifd_12bit_linear_raw_dng(w, h);
    let off_recipe = neutral_off_recipe();
    let auto_recipe = FilmRecipe {
        lens_correction: LensCorrectionMode::Auto,
        ..off_recipe.clone()
    };
    let dec_off = try_decode_linear_raw_dng_with_recipe(&dng, &off_recipe)
        .expect("detected LinearRaw")
        .expect("decoded LinearRaw with lens Off");
    let dec_auto = try_decode_linear_raw_dng_with_recipe(&dng, &auto_recipe)
        .expect("detected LinearRaw")
        .expect("decoded LinearRaw with lens Auto");
    assert_eq!((dec_off.size.width, dec_off.size.height), (24, 20));
    assert_eq!(dec_off.embedded_orientation, TiffOrientation::RightTop);
    let (corner_off, center_off) = (dec_off.plane_rec2020[0], dec_off.plane_rec2020[10 * w + 12]);
    assert!((corner_off[1] - center_off[1]).abs() < 1.0e-5);
    assert!(
        (0.44..0.49).contains(&center_off[1]),
        "1.5x GTM applied: {}",
        center_off[1]
    );
    let (corner_auto, center_auto) = (
        dec_auto.plane_rec2020[0],
        dec_auto.plane_rec2020[10 * w + 12],
    );
    let ratio = corner_auto[1] / center_auto[1];
    assert!(
        (1.40..1.50).contains(&ratio),
        "expected ~1.428x vignette+WarpFisheye ratio, got {ratio}"
    );
}

fn build_ifd0_dng(
    blocks: &[Vec<u8>],
    make_tags: impl FnOnce(&[u32], &[u32]) -> Vec<IfdTag>,
) -> Vec<u8> {
    let mut dng = vec![b'I', b'I', 0x2A, 0x00, 0, 0, 0, 0];
    let (offs, cnts) = push_blocks(&mut dng, blocks);
    let ifd = push_ifd(&mut dng, make_tags(&offs, &cnts));
    dng[4..8].copy_from_slice(&ifd.to_le_bytes());
    dng
}

fn build_tiled_linear_raw_16x16(
    tile: Vec<u8>,
    bps: u16,
    comp: u32,
    dng_ver: [u8; 4],
    wl: u32,
) -> Vec<u8> {
    build_ifd0_dng(&[tile], |offs, cnts| {
        vec![
            IfdTag::long(0x00FE, 0),
            IfdTag::long(0x0100, 16),
            IfdTag::long(0x0101, 16),
            IfdTag::shorts(0x0102, &[bps, bps, bps]),
            IfdTag::short(0x0103, u16::try_from(comp).unwrap()),
            IfdTag::short(0x0106, 34_892),
            IfdTag::short(0x0115, 3),
            IfdTag::long(0x0142, 16),
            IfdTag::long(0x0143, 16),
            IfdTag::longs(0x0144, offs),
            IfdTag::longs(0x0145, cnts),
            IfdTag::bytes(0xC612, 1, &dng_ver),
            IfdTag::longs(0xC61D, &[wl, wl, wl]),
        ]
    })
}

fn build_f16_pred3_linear_raw_dng(val: f32) -> Vec<u8> {
    let f16_rgb: Vec<f32> = (0..(16 * 16)).flat_map(|_| [val, val, val]).collect();
    let sz = DngSize {
        width: 16,
        height: 16,
    };
    let f16_strips = compress_float_strips_deflate_pred3(
        &pack_f32_to_f16_le_bytes(&f16_rgb),
        sz,
        3,
        16,
        8,
        SampleByteOrder::Little,
    )
    .expect("compress f16 RGB Predictor=3");
    let (deflate, pred3, ieeefp) = (
        u16::try_from(TIFF_COMPRESSION_ADOBE_DEFLATE).unwrap(),
        u16::try_from(TIFF_PREDICTOR_FLOATING_POINT).unwrap(),
        u16::try_from(TIFF_SAMPLE_FORMAT_IEEEFP).unwrap(),
    );
    build_ifd0_dng(&f16_strips, |fo, fc| {
        vec![
            IfdTag::long(0x00FE, 0),
            IfdTag::long(0x0100, 16),
            IfdTag::long(0x0101, 16),
            IfdTag::shorts(0x0102, &[16, 16, 16]),
            IfdTag::short(0x0103, deflate),
            IfdTag::short(0x0106, 34_892),
            IfdTag::longs(0x0111, fo),
            IfdTag::short(0x0115, 3),
            IfdTag::long(0x0116, 8),
            IfdTag::longs(0x0117, fc),
            IfdTag::short(0x013D, pred3),
            IfdTag::short(0x0153, ieeefp),
            IfdTag::bytes(0xC612, 1, &[1, 4, 0, 0]),
        ]
    })
}

#[test]
fn linear_raw_supports_jxl_17_lossy_jpeg_and_float16_predictor3_hdr_highlights() {
    let off_recipe = neutral_off_recipe();
    let jxl_rgb: Vec<u16> = (0..(16 * 16))
        .flat_map(|_| [2_048_u16, 1_024, 512])
        .collect();
    let jxl_tile = encode_dng_jxl_lossless_rgb_u16(&jxl_rgb, 16, 16, 12).expect("JXL RGB12");
    let jxl_lr =
        build_tiled_linear_raw_16x16(jxl_tile, 12, TIFF_COMPRESSION_JPEG_XL, [1, 7, 0, 0], 4_095);
    let dec_jxl = try_decode_linear_raw_dng_with_recipe(&jxl_lr, &off_recipe)
        .expect("JXL LinearRaw")
        .expect("decode JXL LinearRaw");
    assert_eq!(dec_jxl.plane_rec2020.len(), 256);
    assert!(dec_jxl.plane_rec2020[0][0] > dec_jxl.plane_rec2020[0][2] * 2.0);

    let rgb8 = vec![180_u8, 120, 60].repeat(16 * 16);
    let mut jpg = Vec::new();
    JpegEncoder::new(&mut jpg, 98)
        .encode(&rgb8, 16, 16, JpegColorType::Rgb)
        .expect("encode JPEG");
    let lossy_lr =
        build_tiled_linear_raw_16x16(jpg, 8, TIFF_COMPRESSION_LOSSY_JPEG, [1, 4, 0, 0], 255);
    let dec_lossy = try_decode_linear_raw_dng_with_recipe(&lossy_lr, &off_recipe)
        .expect("Lossy JPEG LinearRaw")
        .expect("decode Lossy JPEG LinearRaw");
    assert!((dec_lossy.plane_rec2020[0][1] - (120.0 / 255.0)).abs() < 0.05);

    let f16_lr = build_f16_pred3_linear_raw_dng(3.5);
    let dec_f16 = try_decode_linear_raw_dng_with_recipe(&f16_lr, &off_recipe)
        .expect("f16 LinearRaw")
        .expect("decode f16 LinearRaw");
    assert!((dec_f16.plane_rec2020[0][1] - 3.5).abs() < 2.0e-3);
}

#[test]
fn cpu_scene_linear_demosaic_preserves_superwhite_highlights_signed_shadows_and_skips_double_black()
{
    let (w, h) = (32_u32, 24_u32);
    let (wu, hu) = (w as usize, h as usize);
    let mut cfa = vec![0.0_f32; wu * hu];
    for y in 0..hu {
        for x in 0..wu {
            cfa[y * wu + x] = if x < wu / 2 { -0.018 } else { 3.4 };
        }
    }
    let recipe_with_bl = FilmRecipe {
        iso: 1_600,
        black_level: 0.15,
        denoise_luma: 0.65,
        denoise_chroma: 0.65,
        sharpening: 0.0,
        ..FilmRecipe::default()
    };
    let recipe_zero_bl = FilmRecipe {
        black_level: 0.0,
        ..recipe_with_bl.clone()
    };
    let rcd_cfg =
        DemosaicRcdConfig::from_recipe_and_noise(w, h, BayerCfa::Rggb, &recipe_with_bl, None);
    assert!(rcd_cfg.black_level.abs() < f32::EPSILON);

    let noise = Some(DngNoiseModel::from_iso(1_600));
    let run = |r: &FilmRecipe| {
        demosaic_scene_linear_cfa_f32_for_recipe(&cfa, w, h, BayerCfa::Rggb, r, noise)
            .expect("scene-linear demosaic")
    };
    let (rgb_bl, rgb_zero) = (run(&recipe_with_bl), run(&recipe_zero_bl));
    assert_eq!(rgb_bl, rgb_zero);
    let (highlight_px, shadow_px) = (rgb_bl[12 * wu + 26], rgb_bl[12 * wu + 4]);
    for ch in 0..3 {
        assert!((highlight_px[ch] - 3.4).abs() < 0.02);
        assert!((shadow_px[ch] - (-0.018)).abs() < 0.005);
    }
}

fn build_embedded_bggr_mosaic(
    w: u32,
    h: u32,
    exp: DngRadiometricExposure,
) -> (RawMosaic, dng_io::DngColorCalibration) {
    let op3 = DngGainMapOpcode {
        top: 0,
        left: 0,
        bottom: h as usize,
        right: w as usize,
        plane: 0,
        planes: 3,
        row_pitch: 1,
        col_pitch: 1,
        points_v: 2,
        points_h: 2,
        map_spacing_v: 1.0,
        map_spacing_h: 1.0,
        map_origin_v: 0.0,
        map_origin_h: 0.0,
        map_planes: 1,
        gains: vec![2.0, 1.0, 1.0, 0.5],
    };
    let vig = DngFixVignetteRadialOpcode {
        coeffs: [0.5, 0.0, 0.0, 0.0, 0.0],
        optical_center: (0.2, 0.3),
    };
    let cal = dng_io::solve_dng_color_calibration(&dng_io::DngCalibrationInput::default());
    let sl = Arc::new(SceneLinearRawPayload::with_embedded_metadata(
        vec![0.5_f32; (w * h) as usize],
        cal,
        vec![op3],
        &[vig],
        &[],
        &[],
        Some(exp),
    ));
    let mosaic = RawMosaic {
        size: PixelSize {
            width: w,
            height: h,
        },
        cfa: BayerCfa::Bggr,
        samples: Vec::new(),
        dng_noise: Some(DngNoiseModel::from_iso(320)),
        scene_linear: Some(sl),
    };
    (mosaic, cal)
}

#[test]
fn embedded_payload_aligns_opcode_list3_and_skips_redundant_u16_le_buffer() {
    let (w, h) = (16_u32, 12_u32);
    let exp = DngRadiometricExposure {
        iso: 320.0,
        exposure_time_s: 0.005,
        f_number: 2.8,
    };
    let (bggr, cal) = build_embedded_bggr_mosaic(w, h, exp);
    let sl = bggr.scene_linear.as_ref().expect("scene_linear");
    assert_eq!(sl.radiometric_exposure(), Some(exp));
    assert!(SceneLinearRawPayload::has_post_demosaic_opcodes_arc(sl));

    let aligned = bggr.align_to_rggb().expect("align BGGR -> RGGB");
    assert_eq!(aligned.alignment, TiffOrientation::BottomRight);
    assert_eq!(aligned.samples_le, [0_u8; 0]);
    let al_sl = aligned.scene_linear.expect("aligned scene_linear");
    assert_eq!(al_sl.radiometric_exposure(), Some(exp));
    let mut rgb = vec![[1.0_f32; 3]; (w * h) as usize];
    SceneLinearRawPayload::apply_post_demosaic_opcodes_with_policy(
        &al_sl, w as usize, h as usize, &mut rgb, false,
    );
    let (tl, br) = (rgb[0][0], rgb[(h * w - 1) as usize][0]);
    assert!(br > 1.8 && tl < 0.65, "tl={tl} br={br}");

    let short_exp = DngRadiometricExposure {
        iso: 320.0,
        exposure_time_s: 0.005 / 8.0,
        f_number: 2.8,
    };
    let n_px = (w * h) as usize;
    let mut short_mosaic = bggr.clone();
    short_mosaic.scene_linear = Some(Arc::new(SceneLinearRawPayload::with_embedded_metadata(
        vec![0.45_f32; n_px],
        cal,
        Vec::new(),
        &[],
        &[],
        &[],
        Some(short_exp),
    )));
    let mut clipped_ref = bggr;
    clipped_ref.scene_linear = Some(Arc::new(SceneLinearRawPayload::with_embedded_metadata(
        vec![1.0_f32; n_px],
        cal,
        Vec::new(),
        &[],
        &[],
        &[],
        Some(exp),
    )));
    let fused =
        merge_mosaics(vec![short_mosaic, clipped_ref]).expect("merge via embedded exposure");
    let fused_peak = fused.scene_linear.expect("fused scene_linear").cfa_f32[0];
    assert!((fused_peak - 3.6).abs() < 0.02, "got {fused_peak}");
}

fn build_bracket_frames(
    (w, h): (u32, u32),
    (shadow, mid, high): (f32, f32, f32),
    exposures_ns: &[u64],
) -> Vec<Vec<u8>> {
    let (wu, hu) = (w as usize, h as usize);
    let scene: Vec<f32> = (0..hu)
        .flat_map(|_| {
            (0..wu).map(move |x| {
                if x < wu / 3 {
                    shadow
                } else if x < (2 * wu) / 3 {
                    mid
                } else {
                    high
                }
            })
        })
        .collect();
    exposures_ns
        .iter()
        .map(|&ns| {
            build_bracket_dng(
                &scene,
                (w, h),
                ns,
                TiffOrientation::RightTop,
                BayerCfa::Rggb,
            )
        })
        .collect()
}

fn build_single_tile_bayer_jxl17_dng(
    samples: &[u16],
    (w, h): (u32, u32),
    bps: u16,
    cfa_bytes: [u8; 4],
    extra_tags: Vec<IfdTag>,
) -> Vec<u8> {
    let tile = encode_dng_jxl_lossless_gray_u16(samples, w, h, bps).expect("JXL CFA");
    build_ifd0_dng(&[tile], |bo, bc| {
        let mut tags = vec![
            IfdTag::long(0x00FE, 0),
            IfdTag::long(0x0100, w),
            IfdTag::long(0x0101, h),
            IfdTag::short(0x0102, bps),
            IfdTag::short(0x0103, u16::try_from(TIFF_COMPRESSION_JPEG_XL).unwrap()),
            IfdTag::short(0x0106, 32_803),
            IfdTag::short(0x0115, 1),
            IfdTag::long(0x0142, w),
            IfdTag::long(0x0143, h),
            IfdTag::longs(0x0144, bo),
            IfdTag::longs(0x0145, bc),
            IfdTag::shorts(0x828D, &[2, 2]),
            IfdTag::bytes(0x828E, 1, &cfa_bytes),
            IfdTag::bytes(0xC612, 1, &[1, 7, 0, 0]),
            IfdTag::srats(0xC714, &SRGB_FORWARD_D50_TUPLES),
        ];
        tags.extend(extra_tags);
        tags
    })
}

#[test]
fn hdr_burst_merge_roundtrips_superwhite_highlights_orientation_and_noise_in_u16_and_f16_dngs() {
    let (w, h) = (48_u32, 32_u32);
    let wu = w as usize;
    let frames = build_bracket_frames(
        (w, h),
        (0.015, 0.25, 4.5),
        &[2_000_000, 16_000_000, 64_000_000],
    );

    let (merged, orient) = merge_dng_burst_bytes_streaming(&frames).expect("streaming HDR merge");
    assert_eq!(orient, TiffOrientation::RightTop);
    let m_sl = merged.scene_linear.as_ref().expect("merged scene_linear");
    assert!((m_sl.cfa_f32[16 * wu + 24] - 0.25).abs() < 0.01);
    assert!((m_sl.cfa_f32[16 * wu + 40] - 4.5).abs() < 0.05);
    assert!(m_sl.calibration.hdr_headroom_ev > 2.1 && merged.samples.iter().all(|&s| s < 65_535));

    let opts = DngExportOptions {
        cfa: merged.cfa,
        orientation: orient,
        default_crop: Some(PixelRect::full(merged.size)),
        ..DngExportOptions::default()
    }
    .with_mosaic_calibration(&merged);
    let mut u16_dng = Cursor::new(Vec::new());
    export_dng_with_options(&mut u16_dng, &merged.to_le_bytes(), merged.size, &opts)
        .expect("export HDR u16 DNG");
    let u16_bytes = u16_dng.into_inner();
    assert_eq!(
        extract_dng_tiff_orientation(&u16_bytes),
        TiffOrientation::RightTop
    );
    let int_sl = decode_dng_mosaic(&u16_bytes)
        .expect("reload HDR u16 DNG")
        .scene_linear
        .expect("reloaded u16 scene_linear");
    let gain_u16 = int_sl.calibration.baseline_exposure_gain;
    assert!((int_sl.cfa_f32[16 * wu + 40] * gain_u16 - 4.5).abs() < 0.05);
    assert!((int_sl.cfa_f32[16 * wu + 24] * gain_u16 - 0.25).abs() < 0.01);

    let mut f16_dng = Vec::new();
    export_hdr_float16_dng(&mut f16_dng, &merged, &opts).expect("export HDR f16 DNG");
    assert_eq!(
        extract_dng_tiff_orientation(&f16_dng),
        TiffOrientation::RightTop
    );
    let float_sl = decode_dng_mosaic(&f16_dng)
        .expect("reload HDR f16 DNG")
        .scene_linear
        .expect("reloaded f16 scene_linear");
    assert!((float_sl.calibration.baseline_exposure_gain - 1.0).abs() < 1.0e-5);
    assert!((float_sl.cfa_f32[16 * wu + 40] - 4.5).abs() < 0.05);
    assert!((float_sl.cfa_f32[16 * wu + 8] - 0.015).abs() < 0.001);

    let api_res = merge_and_develop_burst_raw(frames, w, h, FilmRecipe::default(), None, 92)
        .expect("merge_and_develop_burst_raw");
    assert_eq!((api_res.width, api_res.height), (h, w));
    let saved_dng = api_res.dng_bytes.expect("archival DNG attached");
    assert_eq!(
        extract_dng_tiff_orientation(&saved_dng),
        TiffOrientation::RightTop
    );
    let api_sl = decode_dng_mosaic(&saved_dng)
        .expect("reload API HDR DNG")
        .scene_linear
        .expect("API reloaded scene_linear");
    assert!(api_sl.cfa_f32[16 * wu + 40] * api_sl.calibration.baseline_exposure_gain > 4.3);
}

#[test]
fn extreme_hdr_burst_auto_upgrades_to_float16_dng_and_roundtrips_burst_dng_files() {
    let (w, h) = (48_u32, 32_u32);
    let wu = w as usize;
    let frames = build_bracket_frames(
        (w, h),
        (0.004, 0.25, 24.0),
        &[500_000, 16_000_000, 64_000_000],
    );

    let api_res = merge_and_develop_burst_raw(frames, w, h, FilmRecipe::default(), None, 92)
        .expect("extreme HDR merge_and_develop_burst_raw");
    let saved_dng = api_res.dng_bytes.expect("IEEE f16 DNG attached");
    let low_level = dng_io::decode_dng_mosaic(&saved_dng).expect("dng_io decode f16 burst DNG");
    assert_eq!(low_level.sample_format, 3, "> 4.0 EV burst must write f16");
    let sl = decode_dng_mosaic(&saved_dng)
        .expect("engine decode f16 burst DNG")
        .scene_linear
        .expect("f16 burst scene_linear");
    let gain = sl.calibration.baseline_exposure_gain;
    assert!((gain - 1.0).abs() < 1.0e-5, "f16 gain={gain}");
    assert!((sl.cfa_f32[16 * wu + 40] * gain - 24.0).abs() < 0.4);
    assert!((sl.cfa_f32[16 * wu + 8] * gain - 0.004).abs() < 0.001);

    let dir = tempdir().expect("tempdir");
    let (in_a, in_b, out_jpg) = (
        dir.path().join("hdr_a.dng"),
        dir.path().join("hdr_b.dng"),
        dir.path().join("out.jpg"),
    );
    std::fs::write(&in_a, &saved_dng).expect("write f16 frame A");
    std::fs::write(&in_b, &saved_dng).expect("write f16 frame B");
    let finishing = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: 1.0,
            aspect: AspectFrame::Native,
        },
        orientation: TiffOrientation::RightTop,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    };
    let file_res = merge_and_develop_burst_dng_files(
        vec![
            in_a.to_string_lossy().into_owned(),
            in_b.to_string_lossy().into_owned(),
        ],
        out_jpg.to_string_lossy().into_owned(),
        None,
        FilmRecipe::default(),
        None,
        finishing,
        90,
    )
    .expect("merge_and_develop_burst_dng_files on f16 HDR DNGs");
    assert_eq!((file_res.manifest.width, file_res.manifest.height), (h, w));
}

#[test]
fn dng17_jxl_burst_preserves_lossless_jxl17_storage_via_write_mosaic_dng_jxl17() {
    let (w, h) = (32_u32, 24_u32);
    let cfa_samples: Vec<u16> = (0..(w * h))
        .map(|i| u16::try_from(8_000 + (i * 53) % 24_000).unwrap())
        .collect();
    let frame = build_single_tile_bayer_jxl17_dng(
        &cfa_samples,
        (w, h),
        16,
        [0, 1, 1, 2],
        vec![IfdTag::long(0xC61D, 65_535)],
    );
    assert!(is_dng17_jxl_compressed(&frame));

    let res = merge_and_develop_burst_raw(
        vec![frame.clone(), frame],
        w,
        h,
        FilmRecipe::default(),
        None,
        92,
    )
    .expect("merge JXL17 burst");
    let saved = res.dng_bytes.expect("JXL17 merged DNG");
    assert!(
        is_dng17_jxl_compressed(&saved),
        "JXL17 burst must preserve Compression=52546 via write_mosaic_dng_jxl17"
    );
    let dec = decode_dng_mosaic(&saved).expect("reload merged JXL17 DNG");
    assert_eq!((dec.size.width, dec.size.height), (w, h));
}

#[test]
fn develop_raw_to_rgb_applies_stage3_lens_when_auto_and_skips_when_off() {
    let (w, h) = (32_u32, 24_u32);
    let samples = vec![16_000_u16; (w * h) as usize];
    let op3 = encode_dng_opcode_list_stream(&[
        DngFixVignetteRadialOpcode {
            coeffs: [1.4, 0.0, 0.0, 0.0, 0.0],
            optical_center: (0.5, 0.5),
        }
        .encode_opcode_bytes(0),
        DngWarpFisheyeOpcode::single_plane([1.0, -0.06, 0.01, 0.0], (0.5, 0.5))
            .encode_opcode_bytes(0),
    ]);
    let dng = build_single_tile_bayer_jxl17_dng(
        &samples,
        (w, h),
        16,
        [0, 1, 1, 2],
        vec![IfdTag::long(0xC61D, 65_535), IfdTag::bytes(0xC74E, 7, &op3)],
    );
    let off_recipe = neutral_off_recipe();
    let auto_recipe = FilmRecipe {
        lens_correction: LensCorrectionMode::Auto,
        ..off_recipe.clone()
    };
    let rgb_off = develop_raw_to_rgb(
        &dng,
        w,
        h,
        BayerCfa::Rggb,
        RawWhiteBalance::IDENTITY,
        &off_recipe,
    )
    .expect("develop_raw_to_rgb Off");
    let rgb_auto = develop_raw_to_rgb(
        &dng,
        w,
        h,
        BayerCfa::Rggb,
        RawWhiteBalance::IDENTITY,
        &auto_recipe,
    )
    .expect("develop_raw_to_rgb Auto");
    let wu = w as usize;
    let (center_idx, corner_idx) = ((12 * wu + 16) * 3 + 1, (2 * wu + 2) * 3 + 1);
    assert!(rgb_off.pixels[corner_idx].abs_diff(rgb_off.pixels[center_idx]) <= 3);
    assert!(rgb_auto.pixels[corner_idx] > rgb_auto.pixels[center_idx] + 20);
}

#[test]
fn engine_decode_dng_mosaic_supports_tiled_jxl_17_bayer_and_black_level_repeat_dim() {
    let jxl_cfa: Vec<u16> = (0_u16..256)
        .map(|i| if ((i / 16) & 1) == 0 { 1_100 } else { 1_200 })
        .collect();
    let bayer_jxl = build_single_tile_bayer_jxl17_dng(
        &jxl_cfa,
        (16, 16),
        12,
        [1, 2, 0, 1],
        vec![
            IfdTag::shorts(0xC619, &[2, 1]),
            IfdTag::shorts(0xC61A, &[100, 200]),
            IfdTag::long(0xC61D, 4_100),
            IfdTag::srats(0xC62A, &[(0, 1)]),
        ],
    );
    let dec = decode_dng_mosaic(&bayer_jxl).expect("engine decode DNG 1.7 JXL Bayer");
    assert_eq!(dec.cfa, BayerCfa::Gbrg);
    let bj_sl = dec.scene_linear.expect("JXL Bayer scene_linear");
    assert!((bj_sl.cfa_f32[0] - 0.25).abs() < 1.0e-4);
    assert!((bj_sl.cfa_f32[16] - (1_000.0 / 3_900.0)).abs() < 1.0e-4);
}
