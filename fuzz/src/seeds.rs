//! Structured seed corpora synthesized directly from Filmic's real format encoders.

use dng_io::{
    BayerCfa, DngCompressionMode, DngHueSatEntry, DngHueSatMap, DngHueSatMapDims, DngOrientation,
    DngProfileAndCfaSpec, DngProfileTableEncoding, DngProfileTables, DngProfileToneCurve, DngSize,
    LensShadingGrid, PostRawExposureMetadata, RawCfaLayout, SensorBlackLevels, SensorDngMetadata,
    SensorDngOpticalCalibration, XTransCfaPattern, build_gain_map_opcode_list2,
    build_hot_pixel_opcode_list1, encode_lossless_jpeg, pack_raw10_samples, pack_raw12_samples,
    write_float16_mosaic_dng, write_mosaic_dng, write_mosaic_dng_jxl17,
    write_mosaic_dng_with_profile_and_cfa,
};
use gainmap_iso::{
    GainMapGamut, ShoulderHeadroomConfig, embed_iso21496_in_jpeg, synthesize_display_gain_map_simd,
};
use img_codecs::{
    DISPLAY_P3_ICC_PROFILE, PhotoDeliveryFormat, PhotoEncodeRequest, PhotoMetadataPayloads,
    Rgb8Image, SRGB_ICC_PROFILE, encode_rgb8_photo, encode_rgb8_to_bmp,
};
use img_meta::{MinimalMp4Spec, build_minimal_mp4, inject_jpeg_comment};

const SEED_W: u32 = 8;
const SEED_H: u32 = 6;
const SEED_QUALITY: u8 = 88;
const SAMPLE_XMP: &[u8] =
    b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\"/></rdf:RDF></x:xmpmeta>";

fn sample_rgb8(width: u32, height: u32) -> Vec<u8> {
    let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * 3);
    for y in 0..height {
        for x in 0..width {
            let r = u8::try_from((x.wrapping_mul(31) + y.wrapping_mul(17)) & 0xFF).unwrap_or(0);
            let g = u8::try_from((x.wrapping_mul(13) + y.wrapping_mul(41)) & 0xFF).unwrap_or(0);
            let b = u8::try_from((x.wrapping_mul(53) + y.wrapping_mul(7)) & 0xFF).unwrap_or(0);
            rgb.extend_from_slice(&[r, g, b]);
        }
    }
    rgb
}

fn sample_bayer_u16(width: u32, height: u32) -> Vec<u16> {
    let count = (width as usize) * (height as usize);
    (0..count)
        .map(|i| u16::try_from(64 + ((i * 19) % 900)).unwrap_or(64))
        .collect()
}

/// Builds a compact structured seed corpus covering DNG 1.4/1.7, `OpcodeList1/2`,
/// MIPI `RAW10`/`RAW12`, Deflate, `f16`, and ITU-T T.81 `SOF3` lossless JPEG.
#[must_use]
pub fn dng_seed_corpus() -> Vec<Vec<u8>> {
    let mut seeds = Vec::new();
    let size = DngSize {
        width: SEED_W,
        height: SEED_H,
    };
    let samples = sample_bayer_u16(SEED_W, SEED_H);
    let raw_le: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();

    for compression in [
        DngCompressionMode::FastCaptureStaging,
        DngCompressionMode::ArchivalLossless,
    ] {
        let meta = SensorDngMetadata {
            make: "Reference",
            model: "FuzzSensor",
            unique_camera_model: "Reference FuzzSensor",
            cfa: BayerCfa::Rggb,
            orientation: DngOrientation::TopLeft,
            black_levels: SensorBlackLevels::CfaQuad([64.0; 4]),
            camera_white_level: Some(1023),
            compression,
            ..SensorDngMetadata::default()
        };
        let mut out = Vec::new();
        if write_mosaic_dng(&mut out, &raw_le, size, &meta).is_ok() {
            seeds.push(out);
        }
    }

    let float_samples: Vec<f32> = samples.iter().map(|&v| f32::from(v) / 1023.0).collect();
    let mut f16_dng = Vec::new();
    let f16_meta = SensorDngMetadata {
        cfa: BayerCfa::Bggr,
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    if write_float16_mosaic_dng(
        &mut f16_dng,
        &float_samples,
        size,
        &f16_meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
    )
    .is_ok()
    {
        seeds.push(f16_dng);
    }

    if let Ok(ljpeg) =
        encode_lossless_jpeg(&samples, (SEED_W as usize, SEED_H as usize), 1, 10, 1, 0)
    {
        seeds.push(ljpeg);
    }
    if let Some(op1) = build_hot_pixel_opcode_list1(&[1, 1, 4, 2], SEED_W, SEED_H) {
        seeds.push(op1);
    }
    let grid_vals = [1.0_f32; 16];
    let grid = LensShadingGrid {
        rggb_gains: &grid_vals,
        rows: 2,
        cols: 2,
    };
    if let Some(op2) = build_gain_map_opcode_list2(&grid, size, BayerCfa::Rggb) {
        seeds.push(op2);
    }
    seeds.push(pack_raw10_samples(&samples));
    seeds.push(pack_raw12_samples(&samples));
    append_xtrans_profiled_and_jxl_dng_seeds(&mut seeds, &samples, size);
    seeds.push(b"II*\0\x08\0\0\0\0\0".to_vec());
    seeds.push(b"MM\0*\0\0\0\x08\0\0".to_vec());
    seeds.push(b"\0\0\0\x18ftypcrx \0\0\0\x01crx isom".to_vec());
    seeds
}

fn append_xtrans_profiled_and_jxl_dng_seeds(
    seeds: &mut Vec<Vec<u8>>,
    bayer_samples: &[u16],
    size: DngSize,
) {
    let xt_size = DngSize {
        width: 12,
        height: 12,
    };
    let xt_samples = sample_bayer_u16(xt_size.width, xt_size.height);
    let xt_le: Vec<u8> = xt_samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let dims = DngHueSatMapDims {
        hue_divisions: 3,
        sat_divisions: 2,
        val_divisions: 1,
    };
    let hsm = DngHueSatMap {
        dims,
        encoding: DngProfileTableEncoding::Linear,
        entries: vec![
            DngHueSatEntry {
                hue_shift_deg: 2.5,
                sat_scale: 1.05,
                val_scale: 1.0,
            };
            6
        ],
    };
    let tables = DngProfileTables {
        hue_sat_map_1: Some(hsm),
        hue_sat_map_2: None,
        look_table: None,
        tone_curve: DngProfileToneCurve::from_points(vec![[0.0, 0.0], [0.5, 0.58], [1.0, 1.0]]),
        warnings: Vec::new(),
    };
    let xt_meta = SensorDngMetadata {
        make: "Reference",
        model: "XTransSeed",
        unique_camera_model: "Reference XTransSeed",
        black_levels: SensorBlackLevels::CfaQuad([64.0; 4]),
        camera_white_level: Some(1023),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let mut xt_dng = Vec::new();
    if write_mosaic_dng_with_profile_and_cfa(
        &mut xt_dng,
        &xt_le,
        xt_size,
        &xt_meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::XTrans(XTransCfaPattern::FUJIFILM_DEFAULT)),
            profile_tables: Some(&tables),
        },
    )
    .is_ok()
    {
        seeds.push(xt_dng);
    }
    let jxl_meta = SensorDngMetadata {
        make: "Reference",
        model: "Jxl17Seed",
        unique_camera_model: "Reference Jxl17Seed",
        black_levels: SensorBlackLevels::CfaQuad([64.0; 4]),
        camera_white_level: Some(1023),
        ..SensorDngMetadata::default()
    };
    let mut jxl_dng = Vec::new();
    if write_mosaic_dng_jxl17(
        &mut jxl_dng,
        bayer_samples,
        size,
        10,
        &jxl_meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
    )
    .is_ok()
    {
        seeds.push(jxl_dng);
    }
}

/// Builds a compact structured seed corpus covering JPEG, WebP, JXL, BMP, and MP4 headers.
#[must_use]
pub fn img_meta_seed_corpus() -> Vec<Vec<u8>> {
    let mut seeds = codec_and_gainmap_seed_corpus();
    let mp4 = build_minimal_mp4(&MinimalMp4Spec {
        width: 1920,
        height: 1080,
        fps: 30,
        duration_ms: 1000,
        orientation_degrees: 0,
        colr_box_bytes: None,
        payload_tag: "FILMIC_FUZZ",
    });
    seeds.push(mp4);
    let mut bmp = vec![0_u8; 58];
    bmp[0..2].copy_from_slice(b"BM");
    bmp[2..6].copy_from_slice(&58_u32.to_le_bytes());
    bmp[10..14].copy_from_slice(&54_u32.to_le_bytes());
    bmp[14..18].copy_from_slice(&40_u32.to_le_bytes());
    bmp[18..22].copy_from_slice(&2_i32.to_le_bytes());
    bmp[22..26].copy_from_slice(&1_i32.to_le_bytes());
    bmp[26..28].copy_from_slice(&1_u16.to_le_bytes());
    bmp[28..30].copy_from_slice(&24_u16.to_le_bytes());
    seeds.push(bmp);
    seeds
}

/// Builds a compact structured seed corpus covering JPEG, Ultra HDR MPF JPEG, WebP, JXL, and ICC.
#[must_use]
pub fn codec_and_gainmap_seed_corpus() -> Vec<Vec<u8>> {
    let mut seeds = Vec::new();
    let rgb = sample_rgb8(SEED_W, SEED_H);
    let img = Rgb8Image {
        pixels: &rgb,
        width: SEED_W,
        height: SEED_H,
    };
    let meta = PhotoMetadataPayloads {
        exif_tiff: None,
        xmp_packet: Some(SAMPLE_XMP),
        icc_profile: Some(SRGB_ICC_PROFILE),
    };
    for format in [
        PhotoDeliveryFormat::Jpeg,
        PhotoDeliveryFormat::Webp,
        PhotoDeliveryFormat::Jxl,
    ] {
        let req = PhotoEncodeRequest {
            format,
            quality: SEED_QUALITY,
            metadata: meta,
        };
        if let Ok(bytes) = encode_rgb8_photo(img, &req) {
            if format == PhotoDeliveryFormat::Jpeg {
                seeds.push(inject_jpeg_comment(&bytes, "FILMIC_COMMENT"));
                if let Some(gm) = synthesize_display_gain_map_simd(
                    &rgb,
                    SEED_W,
                    SEED_H,
                    GainMapGamut::Srgb,
                    ShoulderHeadroomConfig::with_headroom_stops(1.0),
                ) && let Ok(uhdr) = embed_iso21496_in_jpeg(&bytes, &gm)
                {
                    seeds.push(uhdr);
                }
            }
            seeds.push(bytes);
        }
    }
    if let Ok(bmp) = encode_rgb8_to_bmp(&rgb, SEED_W, SEED_H) {
        seeds.push(bmp);
    }
    seeds.push(SRGB_ICC_PROFILE.to_vec());
    seeds.push(DISPLAY_P3_ICC_PROFILE.to_vec());
    seeds
}
