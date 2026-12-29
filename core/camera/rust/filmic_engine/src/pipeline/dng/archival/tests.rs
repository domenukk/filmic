use std::{fs, io::Cursor};

use tiff::decoder::{Decoder, DecodingResult};

use super::*;
use crate::{
    capture::{
        error::CaptureErrorKind,
        exif_xmp::{CaptureTimestamp, extract_capture_timestamp_from_photo},
        transform::{PixelRect, PixelSize},
    },
    pipeline::{
        cfa::BayerCfa,
        dng::{
            BLACK_LEVEL_TAG, CFA_PATTERN_TAG, CaptureAcquisition, DEFAULT_CROP_ORIGIN_TAG,
            DEFAULT_CROP_SIZE_TAG, DngCompressionMode, LensShadingGrid, SensorBlackLevels,
            SensorDngMetadata, Srational, Urational, WHITE_LEVEL_TAG, optimal_cfa_rows_per_strip,
            write_mosaic_dng,
        },
        negative::deflate_dng::normalize_deflate_dng_for_rawloader,
    },
    presets::FilmStockId,
    recipe::FilmRecipe,
};

const TAG_COMPRESSION: u16 = 0x0103;
const TAG_STRIP_OFFSETS: u16 = 0x0111;
const TAG_ROWS_PER_STRIP: u16 = 0x0116;
const TAG_PREDICTOR: u16 = 0x013D;
const COMPRESSION_DEFLATE: u16 = 8;
const PREDICTOR_HORIZONTAL: u16 = 2;

/// Synthetic sensor width (even, CFA aligned).
const WIDTH: u32 = 640;
/// Synthetic sensor height (even, CFA aligned).
const HEIGHT: u32 = 480;
/// 10-bit sensor white level stored in 16-bit containers.
const WHITE_LEVEL_10BIT: u32 = 1_023;
/// Scene gradient span in 10-bit code values.
const SCENE_SPAN: u32 = 860;
/// Scene floor above black (code values).
const SCENE_FLOOR: u32 = 70;
/// Deterministic LCG multiplier (Numerical Recipes).
const LCG_MULTIPLIER: u32 = 1_664_525;
/// Deterministic LCG increment (Numerical Recipes).
const LCG_INCREMENT: u32 = 1_013_904_223;
/// Fixed RNG seed.
const RNG_SEED: u32 = 0xD16A_C0DE;
/// Bits shifted off the LCG state to obtain base-ISO photon + read noise (`0..=15` DN).
const NOISE_SHIFT: u32 = 28;
/// Green channel response relative to red/blue (percent).
const GREEN_RESPONSE_PERCENT: u32 = 140;
/// Percentage denominator.
const PERCENT: u32 = 100;
/// Upper bound of the archival size relative to `width * height * 2` (percent).
const MAX_ARCHIVAL_PERCENT: usize = 55;
/// Capture instant (`2023-11-14T22:13:20.123Z`).
const CAPTURE_UNIX_MS: i64 = 1_700_000_000_123;
/// `UTC+01:00`.
const CET_OFFSET_MINUTES: i16 = 60;
/// Exposure time (1/125 s) in nanoseconds.
const EXPOSURE_NS: u64 = 8_000_000;
/// Sensor ISO.
const ISO: u16 = 640;
/// Physical focal length.
const FOCAL_MM: f32 = 6.9;
/// 35 mm equivalent focal length.
const FOCAL_35MM: u16 = 24;
/// `D65` / `StdA` calibration illuminants.
const ILLUMINANT_D65: u16 = 21;
const ILLUMINANT_STD_A: u16 = 17;
/// Lens shading grid points per axis.
const SHADING_GRID_POINTS: u32 = 3;
/// Corner lens-shading gain.
const SHADING_CORNER_GAIN: f32 = 1.8;
/// Default crop rectangle.
const CROP: PixelRect = PixelRect {
    x: 8,
    y: 6,
    width: 624,
    height: 468,
};
/// `PhotometricInterpretation` tag.
const TAG_PHOTOMETRIC: u16 = 0x0106;
/// `BlackIsZero` photometric value understood by every baseline TIFF decoder.
const PHOTOMETRIC_BLACK_IS_ZERO: u16 = 1;
/// IFD entry geometry.
const IFD_ENTRY_LEN: usize = 12;
const IFD_VALUE_OFFSET: usize = 8;

fn synthetic_10bit_mosaic() -> Vec<u16> {
    let mut state = RNG_SEED;
    (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
        .map(|(x, y)| {
            state = state
                .wrapping_mul(LCG_MULTIPLIER)
                .wrapping_add(LCG_INCREMENT);
            let noise = state >> NOISE_SHIFT;
            let gradient = SCENE_FLOOR + (x + y) * SCENE_SPAN / (WIDTH + HEIGHT);
            let is_green = (x + y) % 2 == 1;
            let response = if is_green {
                gradient * GREEN_RESPONSE_PERCENT / PERCENT
            } else {
                gradient
            };
            u16::try_from((response + noise).min(WHITE_LEVEL_10BIT)).unwrap()
        })
        .collect()
}

fn le_bytes(samples: &[u16]) -> Vec<u8> {
    samples.iter().flat_map(|s| s.to_le_bytes()).collect()
}

fn calibration_matrix() -> [Srational; 9] {
    [0.69, -0.12, -0.05, -0.33, 1.21, 0.13, -0.05, 0.18, 0.61].map(Srational::from_f32)
}

fn staging_dng(samples: &[u16], xmp: &[u8], shading: &[f32]) -> Vec<u8> {
    let metadata = SensorDngMetadata {
        make: "Google",
        model: "Pixel 9 Pro",
        unique_camera_model: "Google Pixel 9 Pro",
        capture_time: Some(CaptureTimestamp::new(CAPTURE_UNIX_MS, CET_OFFSET_MINUTES)),
        acquisition: CaptureAcquisition {
            utc_offset_minutes: Some(CET_OFFSET_MINUTES),
            exposure_time_ns: Some(EXPOSURE_NS),
            iso: Some(ISO),
            f_number: None,
            max_aperture_f_number: None,
            focal_length_mm: Some(FOCAL_MM),
            focal_length_35mm: Some(FOCAL_35MM),
        },
        cfa: BayerCfa::Bggr,
        black_levels: SensorBlackLevels::RggbChannels([64.0, 64.0, 63.0, 65.0]),
        camera_white_level: Some(WHITE_LEVEL_10BIT),
        default_crop: Some(CROP),
        color_matrix_1: Some(calibration_matrix()),
        color_matrix_2: Some(calibration_matrix()),
        forward_matrix_1: Some(calibration_matrix()),
        forward_matrix_2: Some(calibration_matrix()),
        calibration_illuminant_1: Some(ILLUMINANT_STD_A),
        calibration_illuminant_2: Some(ILLUMINANT_D65),
        as_shot_neutral: Some([0.52, 1.0, 0.61].map(Urational::from_f32)),
        lens_shading: Some(LensShadingGrid {
            cols: SHADING_GRID_POINTS,
            rows: SHADING_GRID_POINTS,
            rggb_gains: shading,
        }),
        xmp_packet: Some(xmp),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };
    let mut cursor = Cursor::new(Vec::new());
    write_mosaic_dng(
        &mut cursor,
        &le_bytes(samples),
        PixelSize {
            width: WIDTH,
            height: HEIGHT,
        },
        &metadata,
    )
    .unwrap();
    cursor.into_inner()
}

struct Fixture {
    samples: Vec<u16>,
    staging: Vec<u8>,
}

fn fixture() -> Fixture {
    let samples = synthetic_10bit_mosaic();
    let xmp = crate::capture::exif_xmp::build_recipe_xmp_packet(
        &FilmRecipe::default(),
        Some(FilmStockId::Standard),
    )
    .unwrap();
    let points = usize::try_from(SHADING_GRID_POINTS * SHADING_GRID_POINTS).unwrap();
    let shading: Vec<f32> = (0..points * crate::constants::CFA_CHANNELS)
        .map(|idx| {
            if idx / crate::constants::CFA_CHANNELS == points / 2 {
                1.0
            } else {
                SHADING_CORNER_GAIN
            }
        })
        .collect();
    let staging = staging_dng(&samples, xmp.as_bytes(), &shading);
    Fixture { samples, staging }
}

fn decode_samples_with_flashraw(dng: &[u8]) -> Vec<u16> {
    let normalized = normalize_deflate_dng_for_rawloader(dng).unwrap();
    let raw = flashraw::FlashRaw::open(normalized.as_ref()).unwrap();
    let mut opts = flashraw::DecodeOptions::new(flashraw::OutputFormat::RawU16);
    opts.apply_opcodes = false;
    opts.corruption_policy = flashraw::CorruptionPolicy::Strict;
    match raw.decode(opts).unwrap().data {
        flashraw::RawPixelData::U16(samples) => samples,
        other => panic!("expected integer CFA samples, got {other:?}"),
    }
}

fn patch_photometric_to_black_is_zero(dng: &mut [u8]) {
    let ifd0 = usize::try_from(u32::from_le_bytes(dng[4..8].try_into().unwrap())).unwrap();
    let count = usize::from(u16::from_le_bytes(dng[ifd0..ifd0 + 2].try_into().unwrap()));
    let entry = (0..count)
        .map(|i| ifd0 + 2 + i * IFD_ENTRY_LEN)
        .find(|&pos| u16::from_le_bytes(dng[pos..pos + 2].try_into().unwrap()) == TAG_PHOTOMETRIC)
        .unwrap();
    dng[entry + IFD_VALUE_OFFSET..entry + IFD_VALUE_OFFSET + 2]
        .copy_from_slice(&PHOTOMETRIC_BLACK_IS_ZERO.to_le_bytes());
}

#[test]
fn archival_compression_is_bit_exact_for_flashraw_and_third_party_tiff_decoders() {
    let Fixture { samples, staging } = fixture();
    let archived = compress_dng_archival_lossless_bytes(&staging).unwrap();
    assert_eq!(archived.outcome, ArchivalDngOutcome::Compressed);
    assert_eq!(decode_samples_with_flashraw(&archived.bytes), samples);
    assert_eq!(decode_samples_with_flashraw(&staging), samples);

    let mut tiff_view = archived.bytes.to_vec();
    patch_photometric_to_black_is_zero(&mut tiff_view);
    let mut decoder = Decoder::new(Cursor::new(tiff_view)).unwrap();
    assert_eq!(decoder.dimensions().unwrap(), (WIDTH, HEIGHT));
    match decoder.read_image().unwrap() {
        DecodingResult::U16(decoded_samples) => assert_eq!(decoded_samples, samples),
        other => panic!("unexpected tiff decoding result {other:?}"),
    }
}

#[test]
fn archival_compression_uses_deflate_predictor_and_even_cfa_strips() {
    let staging = fixture().staging;
    let archived = compress_dng_archival_lossless_bytes(&staging).unwrap();
    let ifd0 = |tag: u16| crate::pipeline::dng::test_support::ifd0_uints(&archived.bytes, tag);
    assert_eq!(
        ifd0(TAG_COMPRESSION),
        Some(vec![u32::from(COMPRESSION_DEFLATE)])
    );
    assert_eq!(
        ifd0(TAG_PREDICTOR),
        Some(vec![u32::from(PREDICTOR_HORIZONTAL)])
    );
    let rows = ifd0(TAG_ROWS_PER_STRIP).unwrap()[0];
    assert_eq!(rows % 2, 0);
    assert_eq!(rows, optimal_cfa_rows_per_strip(WIDTH, HEIGHT, 2));
    let strips = ifd0(TAG_STRIP_OFFSETS).unwrap();
    assert_eq!(
        strips.len(),
        usize::try_from(HEIGHT.div_ceil(rows)).unwrap()
    );
}

#[test]
fn archival_compression_preserves_every_metadata_tag() {
    let staging = fixture().staging;
    let archived = compress_dng_archival_lossless_bytes(&staging).unwrap();
    for preserved_tag in [
        CFA_PATTERN_TAG,
        BLACK_LEVEL_TAG,
        WHITE_LEVEL_TAG,
        DEFAULT_CROP_ORIGIN_TAG,
        DEFAULT_CROP_SIZE_TAG,
        0xC65A_u16,
        0xC65B_u16,
    ] {
        assert_eq!(
            crate::pipeline::dng::test_support::ifd0_uints(&staging, preserved_tag),
            crate::pipeline::dng::test_support::ifd0_uints(&archived.bytes, preserved_tag),
            "IFD0 tag 0x{preserved_tag:04X} changed across archival compression"
        );
    }
    let meta_before = dng_io::extract_dng_tiff_metadata(&staging);
    let meta_after = dng_io::extract_dng_tiff_metadata(&archived.bytes);
    assert_eq!(meta_before.opcodes, meta_after.opcodes);
    assert_eq!(
        meta_before.calibration_input.color_matrix_1,
        meta_after.calibration_input.color_matrix_1
    );
    assert_eq!(
        meta_before.calibration_input.forward_matrix_1,
        meta_after.calibration_input.forward_matrix_1
    );

    let parsed = exif::Reader::new()
        .read_raw(archived.bytes.to_vec())
        .unwrap();
    let ascii = |tag: exif::Tag| {
        parsed
            .get_field(tag, exif::In::PRIMARY)
            .unwrap()
            .display_value()
            .to_string()
    };
    assert_eq!(ascii(exif::Tag::DateTimeOriginal), "2023-11-14 23:13:20");
    assert_eq!(ascii(exif::Tag::OffsetTimeOriginal), "\"+01:00\"");
    assert_eq!(ascii(exif::Tag::SubSecTimeOriginal), "\"123\"");
    assert_eq!(ascii(exif::Tag::Make), "\"Google\"");
    let uint = |tag: exif::Tag| {
        parsed
            .get_field(tag, exif::In::PRIMARY)
            .unwrap()
            .value
            .get_uint(0)
    };
    assert_eq!(
        uint(exif::Tag::PhotographicSensitivity),
        Some(u32::from(ISO))
    );
    assert_eq!(
        uint(exif::Tag::FocalLengthIn35mmFilm),
        Some(u32::from(FOCAL_35MM))
    );
    let recipe = crate::capture::exif_xmp::extract_recipe_from_photo_xmp(&archived.bytes).unwrap();
    assert_eq!(recipe, FilmRecipe::default());
    assert_eq!(
        extract_capture_timestamp_from_photo(&archived.bytes),
        Some(CaptureTimestamp::new(CAPTURE_UNIX_MS, CET_OFFSET_MINUTES))
    );
}

#[test]
fn archival_compression_shrinks_10bit_mosaic_and_is_idempotent() {
    let staging = fixture().staging;
    let raw_len = usize::try_from(WIDTH * HEIGHT * 2).unwrap();
    let archived = compress_dng_archival_lossless_bytes(&staging).unwrap();
    assert!(
        archived.bytes.len() * PERCENT as usize <= raw_len * MAX_ARCHIVAL_PERCENT,
        "archival {} bytes vs uncompressed {raw_len} bytes",
        archived.bytes.len()
    );
    let again = compress_dng_archival_lossless_bytes(&archived.bytes).unwrap();
    assert_eq!(again.outcome, ArchivalDngOutcome::AlreadyCompressed);
    assert!(matches!(again.bytes, Cow::Borrowed(_)));
}

#[test]
fn archival_file_helper_replaces_atomically_and_reports_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("FMC_20231114_231320.dng");
    let staging = fixture().staging;
    fs::write(&path, &staging).unwrap();
    let report = compress_dng_archival_lossless_file(&path).unwrap();
    assert_eq!(report.outcome, ArchivalDngOutcome::Compressed);
    assert_eq!(report.original_bytes, u64::try_from(staging.len()).unwrap());
    let on_disk = fs::read(&path).unwrap();
    assert_eq!(report.archived_bytes, u64::try_from(on_disk.len()).unwrap());
    assert!(report.archived_bytes < report.original_bytes);
    let second = compress_dng_archival_lossless_file(&path).unwrap();
    assert_eq!(second.outcome, ArchivalDngOutcome::AlreadyCompressed);
    assert_eq!(second.archived_bytes, second.original_bytes);
    assert_eq!(
        fs::read_dir(dir.path()).unwrap().count(),
        1,
        "no temp files left"
    );
}

#[test]
fn non_cfa_inputs_are_left_untouched() {
    let err = compress_dng_archival_lossless_bytes(b"not a tiff").unwrap_err();
    assert_eq!(err.kind, CaptureErrorKind::Decode);
}

#[test]
fn finalize_stamps_capture_time_into_negatives_without_exif_and_is_idempotent() {
    let mut cursor = Cursor::new(Vec::new());
    crate::pipeline::dng::export_dng(
        &mut cursor,
        &le_bytes(&synthetic_10bit_mosaic()),
        WIDTH,
        HEIGHT,
    )
    .unwrap();
    let archival_without_exif = cursor.into_inner();
    assert_eq!(
        extract_capture_timestamp_from_photo(&archival_without_exif),
        None
    );
    let time = CaptureTimestamp::new(CAPTURE_UNIX_MS, CET_OFFSET_MINUTES);
    let stamped = finalize_archival_dng_bytes(&archival_without_exif, Some(time)).unwrap();
    assert_eq!(stamped.outcome, ArchivalDngOutcome::AlreadyCompressed);
    assert!(stamped.capture_time_stamped);
    assert_eq!(
        extract_capture_timestamp_from_photo(&stamped.bytes),
        Some(time)
    );
    assert_eq!(
        decode_samples_with_flashraw(&stamped.bytes),
        synthetic_10bit_mosaic()
    );
    let again = finalize_archival_dng_bytes(&stamped.bytes, Some(time)).unwrap();
    assert!(!again.capture_time_stamped);
    assert!(matches!(again.bytes, Cow::Borrowed(_)));
}
