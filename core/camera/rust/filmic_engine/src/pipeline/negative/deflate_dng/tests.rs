use std::io::Write;

use flate2::{
    Compression,
    write::{DeflateEncoder, ZlibEncoder},
};

use super::*;
use crate::capture::error::CaptureErrorKind;

const TIFF_LITTLE_ENDIAN: [u8; 2] = *b"II";
const TIFF_MAGIC: u16 = 42;
const TIFF_HEADER_LEN: usize = 8;
const U16_BYTE_LEN: usize = 2;
const U32_BYTE_LEN: usize = 4;
const IFD_ENTRY_BYTES: usize = 12;
const TIFF_TYPE_SHORT: u16 = 3;
const TIFF_TYPE_LONG: u16 = 4;
const TIFF_TYPE_IFD: u16 = 13;
const TAG_IMAGE_WIDTH: u16 = 0x0100;
const TAG_IMAGE_LENGTH: u16 = 0x0101;
const TAG_BITS_PER_SAMPLE: u16 = 0x0102;
const TAG_COMPRESSION: u16 = 0x0103;
const TAG_STRIP_OFFSETS: u16 = 0x0111;
const TAG_STRIP_BYTE_COUNTS: u16 = 0x0117;
const TAG_PLANAR_CONFIGURATION: u16 = 0x011C;
const TAG_PREDICTOR: u16 = 0x013D;
const TAG_SUB_IFDS: u16 = 0x014A;
const COMPRESSION_DEFLATE: u16 = 8;
const PREDICTOR_NONE: u16 = 1;
const PREDICTOR_HORIZONTAL: u16 = 2;
const SAMPLE_BITS_16: u16 = 16;
const MAX_DEFLATE_RAW_BYTES: usize = 512 * 1024 * 1024;

const TEST_DIM_4: u32 = 4;
const TEST_STRIP_32_BYTES: usize = 32;
const BOMB_ZERO_LEN: usize = 512 * 1024;
const UNSUPPORTED_PREDICTOR_3: u16 = 3;
const BITS_PER_SAMPLE_12: u16 = 12;
const PLANAR_SEPARATE: u16 = 2;
const FIRST_IFD_START: u32 = 8;

fn write_ifd_entries_le(buf: &mut Vec<u8>, entries: &[(u16, u16, u32, u32)]) {
    buf.extend_from_slice(
        &u16::try_from(entries.len())
            .expect("count fits u16")
            .to_le_bytes(),
    );
    for &(tag, ty, count, val) in entries {
        buf.extend_from_slice(&tag.to_le_bytes());
        buf.extend_from_slice(&ty.to_le_bytes());
        buf.extend_from_slice(&count.to_le_bytes());
        if ty == TIFF_TYPE_SHORT && count == 1 {
            buf.extend_from_slice(&u16::try_from(val).expect("short fits u16").to_le_bytes());
            buf.extend_from_slice(&0_u16.to_le_bytes());
        } else {
            buf.extend_from_slice(&val.to_le_bytes());
        }
    }
    buf.extend_from_slice(&0_u32.to_le_bytes());
}

fn build_custom_deflate_dng(
    width: u32,
    height: u32,
    bits_per_sample: u16,
    planar_config: Option<u16>,
    predictor: u16,
    compressed_strip: &[u8],
) -> Vec<u8> {
    let mut entries = vec![
        (TAG_IMAGE_WIDTH, TIFF_TYPE_LONG, 1, width),
        (TAG_IMAGE_LENGTH, TIFF_TYPE_LONG, 1, height),
        (
            TAG_BITS_PER_SAMPLE,
            TIFF_TYPE_SHORT,
            1,
            u32::from(bits_per_sample),
        ),
        (
            TAG_COMPRESSION,
            TIFF_TYPE_SHORT,
            1,
            u32::from(COMPRESSION_DEFLATE),
        ),
        (TAG_STRIP_OFFSETS, TIFF_TYPE_LONG, 1, 0),
        (
            TAG_STRIP_BYTE_COUNTS,
            TIFF_TYPE_LONG,
            1,
            u32::try_from(compressed_strip.len()).expect("strip len fits u32"),
        ),
    ];
    if let Some(pc) = planar_config {
        entries.push((TAG_PLANAR_CONFIGURATION, TIFF_TYPE_SHORT, 1, u32::from(pc)));
    }
    entries.push((TAG_PREDICTOR, TIFF_TYPE_SHORT, 1, u32::from(predictor)));
    entries.sort_by_key(|e| e.0);

    let strip_offset = u32::try_from(
        TIFF_HEADER_LEN + U16_BYTE_LEN + entries.len() * IFD_ENTRY_BYTES + U32_BYTE_LEN,
    )
    .expect("offset fits u32");
    for entry in &mut entries {
        if entry.0 == TAG_STRIP_OFFSETS {
            entry.3 = strip_offset;
        }
    }

    let mut buf = Vec::new();
    buf.extend_from_slice(&TIFF_LITTLE_ENDIAN);
    buf.extend_from_slice(&TIFF_MAGIC.to_le_bytes());
    buf.extend_from_slice(&FIRST_IFD_START.to_le_bytes());
    write_ifd_entries_le(&mut buf, &entries);
    buf.extend_from_slice(compressed_strip);
    buf
}

fn build_minimal_deflate_dng(
    width: u32,
    height: u32,
    predictor: u16,
    compressed_strip: &[u8],
) -> Vec<u8> {
    build_custom_deflate_dng(
        width,
        height,
        SAMPLE_BITS_16,
        None,
        predictor,
        compressed_strip,
    )
}

fn compress_zlib(payload: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(payload).expect("write zlib");
    encoder.finish().expect("finish zlib")
}

#[test]
fn deflate_dng_rejects_zip_bomb_without_unbounded_allocation() {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder
        .write_all(&vec![0_u8; BOMB_ZERO_LEN])
        .expect("compress bomb");
    let bomb_strip = encoder.finish().expect("finish bomb");
    let dng = build_minimal_deflate_dng(TEST_DIM_4, TEST_DIM_4, PREDICTOR_NONE, &bomb_strip);

    let err = normalize_deflate_dng_for_rawloader(&dng)
        .expect_err("zip-bomb DNG must fail bounded inflation");
    assert_eq!(err.kind, CaptureErrorKind::Decode);
    assert!(
        err.detail.contains("exceeded") && err.detail.contains("budget"),
        "unexpected error: {}",
        err.detail
    );
}

#[test]
fn deflate_dng_rejects_unsupported_predictor_explicitly() {
    let strip = compress_zlib(&[0_u8; TEST_STRIP_32_BYTES]);
    let dng = build_minimal_deflate_dng(TEST_DIM_4, TEST_DIM_4, UNSUPPORTED_PREDICTOR_3, &strip);

    let err = normalize_deflate_dng_for_rawloader(&dng)
        .expect_err("Predictor=3 must be rejected explicitly");
    assert_eq!(err.kind, CaptureErrorKind::Decode);
    assert!(
        err.detail.contains("Predictor"),
        "unexpected error: {}",
        err.detail
    );
}

#[test]
fn reused_decompress_inflates_zlib_and_raw_deflate_strips_and_scalar_read_first_u32() {
    let payload_a = [0x12_u8; TEST_STRIP_32_BYTES];
    let mut raw_enc = DeflateEncoder::new(Vec::new(), Compression::fast());
    raw_enc.write_all(&payload_a).expect("write raw deflate");
    let raw_strip = raw_enc.finish().expect("finish raw deflate");
    let dng_raw = build_minimal_deflate_dng(TEST_DIM_4, TEST_DIM_4, PREDICTOR_NONE, &raw_strip);
    let normalized = normalize_deflate_dng_for_rawloader(&dng_raw).expect("raw deflate fallback");
    assert!(matches!(normalized, Cow::Owned(_)));
    assert_eq!(
        &normalized[normalized.len() - TEST_STRIP_32_BYTES..],
        &payload_a
    );
}

#[test]
fn sub_ifds_with_tiff_type_ifd_13_are_traversed_and_normalized() {
    let payload = [0x34_u8; TEST_STRIP_32_BYTES];
    let strip = compress_zlib(&payload);

    let mut dng = Vec::new();
    dng.extend_from_slice(&TIFF_LITTLE_ENDIAN);
    dng.extend_from_slice(&TIFF_MAGIC.to_le_bytes());
    dng.extend_from_slice(&FIRST_IFD_START.to_le_bytes());

    // IFD0 has 1 entry: TAG_SUB_IFDS (0x014A) with TIFF_TYPE_IFD (13), count = 1, pointing to SubIFD.
    let sub_ifd_offset =
        u32::try_from(TIFF_HEADER_LEN + U16_BYTE_LEN + IFD_ENTRY_BYTES + U32_BYTE_LEN)
            .expect("fits u32");
    write_ifd_entries_le(
        &mut dng,
        &[(TAG_SUB_IFDS, TIFF_TYPE_IFD, 1, sub_ifd_offset)],
    );
    assert_eq!(dng.len(), usize::try_from(sub_ifd_offset).expect("fits"));

    let sub_entries_len = 7_usize;
    let strip_offset =
        u32::try_from(dng.len() + U16_BYTE_LEN + sub_entries_len * IFD_ENTRY_BYTES + U32_BYTE_LEN)
            .expect("fits u32");
    write_ifd_entries_le(
        &mut dng,
        &[
            (TAG_IMAGE_WIDTH, TIFF_TYPE_LONG, 1, TEST_DIM_4),
            (TAG_IMAGE_LENGTH, TIFF_TYPE_LONG, 1, TEST_DIM_4),
            (
                TAG_BITS_PER_SAMPLE,
                TIFF_TYPE_SHORT,
                1,
                u32::from(SAMPLE_BITS_16),
            ),
            (
                TAG_COMPRESSION,
                TIFF_TYPE_SHORT,
                1,
                u32::from(COMPRESSION_DEFLATE),
            ),
            (TAG_STRIP_OFFSETS, TIFF_TYPE_LONG, 1, strip_offset),
            (
                TAG_STRIP_BYTE_COUNTS,
                TIFF_TYPE_LONG,
                1,
                u32::try_from(strip.len()).expect("fits u32"),
            ),
            (TAG_PREDICTOR, TIFF_TYPE_SHORT, 1, u32::from(PREDICTOR_NONE)),
        ],
    );
    dng.extend_from_slice(&strip);

    let normalized = normalize_deflate_dng_for_rawloader(&dng)
        .expect("SubIFD with TIFF_TYPE_IFD=13 must normalize");
    assert!(
        matches!(normalized, Cow::Owned(_)),
        "SubIFD with TIFF_TYPE_IFD=13 must be discovered and inflated"
    );
    assert_eq!(
        &normalized[normalized.len() - TEST_STRIP_32_BYTES..],
        &payload
    );
}

#[test]
fn deflate_dng_rejects_zero_dimensions_oversized_raw_budget_and_invalid_horizontal_predictor() {
    let tiny_strip = compress_zlib(&[]);
    let zero_w = build_minimal_deflate_dng(0, TEST_DIM_4, PREDICTOR_NONE, &tiny_strip);
    let err_zero_w =
        normalize_deflate_dng_for_rawloader(&zero_w).expect_err("width=0 must fail Decode");
    assert_eq!(err_zero_w.kind, CaptureErrorKind::Decode);

    let zero_h = build_minimal_deflate_dng(TEST_DIM_4, 0, PREDICTOR_NONE, &tiny_strip);
    let err_zero_h =
        normalize_deflate_dng_for_rawloader(&zero_h).expect_err("height=0 must fail Decode");
    assert_eq!(err_zero_h.kind, CaptureErrorKind::Decode);

    // 20_000 x 20_000 x 2 bytes = 800_000_000 > MAX_DEFLATE_RAW_BYTES (512 MiB); must reject
    // BEFORE Vec::with_capacity(capacity).
    let oversized_dim: u32 = 20_000;
    let oversized_dng =
        build_minimal_deflate_dng(oversized_dim, oversized_dim, PREDICTOR_NONE, &tiny_strip);
    const { assert!(MAX_DEFLATE_RAW_BYTES < 800_000_000) };
    let err_oversized = normalize_deflate_dng_for_rawloader(&oversized_dng)
        .expect_err("dimensions exceeding MAX_DEFLATE_RAW_BYTES must fail before allocation");
    assert_eq!(err_oversized.kind, CaptureErrorKind::Decode);

    // Predictor = 2 (Horizontal) with BitsPerSample = 12 must fail explicitly instead of silently skipping undo.
    let strip_12bit = compress_zlib(&[0_u8; TEST_STRIP_32_BYTES]);
    let bad_bps_dng = build_custom_deflate_dng(
        TEST_DIM_4,
        TEST_DIM_4,
        BITS_PER_SAMPLE_12,
        None,
        PREDICTOR_HORIZONTAL,
        &strip_12bit,
    );
    let err_bps = normalize_deflate_dng_for_rawloader(&bad_bps_dng)
        .expect_err("Predictor=2 with 12-bit samples must fail Decode");
    assert_eq!(err_bps.kind, CaptureErrorKind::Decode);

    // Predictor = 2 (Horizontal) with PlanarConfiguration = 2 must fail explicitly.
    let strip_16bit = compress_zlib(&[0_u8; TEST_STRIP_32_BYTES]);
    let bad_planar_dng = build_custom_deflate_dng(
        TEST_DIM_4,
        TEST_DIM_4,
        SAMPLE_BITS_16,
        Some(PLANAR_SEPARATE),
        PREDICTOR_HORIZONTAL,
        &strip_16bit,
    );
    let err_planar = normalize_deflate_dng_for_rawloader(&bad_planar_dng)
        .expect_err("Predictor=2 with PlanarConfiguration=2 must fail Decode");
    assert_eq!(err_planar.kind, CaptureErrorKind::Decode);
}

#[test]
fn multi_strip_parallel_deflate_with_horizontal_predictor_round_trips_exact_samples() {
    use crate::{
        capture::transform::PixelSize,
        pipeline::dng::{DngExportOptions, export_dng_with_options},
    };

    const MULTI_W: u32 = 256;
    const MULTI_H: u32 = 602;
    const MULTI_STEP: u16 = 313;

    let raw_le: Vec<u8> = (0_u32..(MULTI_W * MULTI_H))
        .flat_map(|idx| {
            u16::try_from(idx & u32::from(u16::MAX))
                .unwrap_or(0)
                .wrapping_mul(MULTI_STEP)
                .to_le_bytes()
        })
        .collect();
    let mut cursor = std::io::Cursor::new(Vec::new());
    export_dng_with_options(
        &mut cursor,
        &raw_le,
        PixelSize {
            width: MULTI_W,
            height: MULTI_H,
        },
        &DngExportOptions::default(),
    )
    .expect("export multi-strip Deflate DNG");
    let compressed_dng = cursor.into_inner();
    let normalized = normalize_deflate_dng_for_rawloader(&compressed_dng)
        .expect("multi-strip parallel inflate must succeed");
    assert!(matches!(normalized, Cow::Owned(_)));
    assert_eq!(&normalized[normalized.len() - raw_le.len()..], &raw_le);
}
