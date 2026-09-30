use std::io::Cursor;

use super::*;
use crate::pipeline::dng::{DngExportOptions, export_dng_with_options};

/// Even mosaic size used by the decode tests.
const SIZE: PixelSize = PixelSize {
    width: 8,
    height: 6,
};
/// A different size for mismatch tests.
const OTHER_SIZE: PixelSize = PixelSize {
    width: 6,
    height: 6,
};
/// Sample step so neighbouring samples differ.
const SAMPLE_STEP: u16 = 997;
/// Per-frame offsets of the burst test; their average is [`BURST_MEAN_OFFSET`].
const BURST_OFFSETS: [u16; 3] = [100, 200, 600];
/// Mean of [`BURST_OFFSETS`].
const BURST_MEAN_OFFSET: u16 = 300;
/// Bytes per little-endian 16-bit sample.
const BYTES_PER_SAMPLE: usize = 2;
/// Bytes that are not a RAW file.
const NOT_A_RAW: &[u8] = b"definitely not a raw file";

fn samples(size: PixelSize, offset: u16) -> Vec<u16> {
    (0u16..)
        .take(usize::try_from(size.pixel_count()).expect("fits"))
        .map(|index| index.wrapping_mul(SAMPLE_STEP) % (u16::MAX / 2) + offset)
        .collect()
}

fn dng_bytes(cfa: BayerCfa, size: PixelSize, data: &[u16]) -> Vec<u8> {
    let le: Vec<u8> = data.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut cursor = Cursor::new(Vec::new());
    let options = DngExportOptions {
        cfa,
        ..DngExportOptions::default()
    };
    export_dng_with_options(&mut cursor, &le, size, &options).expect("export DNG");
    cursor.into_inner()
}

fn mosaic(cfa: BayerCfa, size: PixelSize, offset: u16) -> RawMosaic {
    RawMosaic {
        size,
        cfa,
        samples: samples(size, offset),
    }
}

#[test]
fn every_bayer_layout_decodes_with_its_cfa_and_samples() {
    for cfa in BayerCfa::ALL {
        let data = samples(SIZE, 0);
        let decoded = decode_raw_image(&dng_bytes(cfa, SIZE, &data)).expect("decode");
        let negative = normalized_mosaic(decoded).expect("normalize");
        assert_eq!(negative.cfa, cfa);
        assert_eq!(negative.size, SIZE);
        // White level 65535 and black level 0 make normalization the identity.
        assert_eq!(negative.samples, data, "{cfa:?}");
    }
}

#[test]
fn garbage_bytes_fail_to_decode() {
    let err = decode_raw_image(NOT_A_RAW).expect_err("not a RAW");
    assert_eq!(err.kind, CaptureErrorKind::Decode);
}

#[test]
fn burst_merge_averages_matching_frames() {
    let frames = BURST_OFFSETS
        .iter()
        .map(|&offset| mosaic(BayerCfa::Gbrg, SIZE, offset))
        .collect();
    let merged = merge_mosaics(frames).expect("merge");
    assert_eq!(merged.cfa, BayerCfa::Gbrg);
    assert_eq!(merged.samples, samples(SIZE, BURST_MEAN_OFFSET));
}

#[test]
fn burst_merge_rejects_mismatched_or_empty_bursts() {
    let err = merge_mosaics(Vec::new()).expect_err("empty");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
    let err = merge_mosaics(vec![
        mosaic(BayerCfa::Rggb, SIZE, 0),
        mosaic(BayerCfa::Rggb, OTHER_SIZE, 0),
    ])
    .expect_err("size mismatch");
    assert_eq!(err.kind, CaptureErrorKind::DimensionMismatch);
    let err = merge_mosaics(vec![
        mosaic(BayerCfa::Rggb, SIZE, 0),
        mosaic(BayerCfa::Bggr, SIZE, 0),
    ])
    .expect_err("cfa mismatch");
    assert_eq!(err.kind, CaptureErrorKind::CfaMismatch);
}

#[test]
fn alignment_puts_red_samples_on_the_rggb_red_sites() {
    for cfa in BayerCfa::ALL {
        let negative = mosaic(cfa, SIZE, 0);
        let aligned = negative.align_to_rggb().expect("align");
        assert_eq!(aligned.stored_size, SIZE);
        assert_eq!(aligned.aligned_size, aligned.alignment.display_size(SIZE));
        let aligned_samples: Vec<u16> = aligned
            .samples_le
            .as_chunks::<BYTES_PER_SAMPLE>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        for y in 0..aligned.aligned_size.height {
            for x in 0..aligned.aligned_size.width {
                let (sx, sy) = aligned.alignment.stored_pixel(x, y, SIZE);
                let stored_index = (sy * SIZE.width + sx) as usize;
                let aligned_index = (y * aligned.aligned_size.width + x) as usize;
                assert_eq!(
                    aligned_samples[aligned_index],
                    negative.samples[stored_index]
                );
                assert_eq!(
                    cfa.color_at(sy, sx),
                    BayerCfa::Rggb.color_at(y, x),
                    "{cfa:?}"
                );
            }
        }
        assert_eq!(negative.to_le_bytes().len(), aligned.samples_le.len());
    }
}
