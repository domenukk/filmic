use super::*;
use crate::capture::transform::{PixelRect, orient_region};

/// Even-sized mosaic (the common case).
const EVEN_SIZE: PixelSize = PixelSize {
    width: 6,
    height: 4,
};
/// Mosaics with at least one odd dimension.
const ODD_SIZES: [PixelSize; 3] = [
    PixelSize {
        width: 5,
        height: 4,
    },
    PixelSize {
        width: 6,
        height: 3,
    },
    PixelSize {
        width: 5,
        height: 3,
    },
];
/// Smaller than one Bayer cell.
const TINY_SIZE: PixelSize = PixelSize {
    width: 1,
    height: 4,
};
/// Single-channel buffers.
const MONO: usize = 1;
/// rawloader pattern strings for each layout.
const RAWLOADER_NAMES: [(&str, BayerCfa); 4] = [
    ("RGGB", BayerCfa::Rggb),
    ("BGGR", BayerCfa::Bggr),
    ("GRBG", BayerCfa::Grbg),
    ("GBRG", BayerCfa::Gbrg),
];
/// Fujifilm X-Trans 6×6 pattern.
const XTRANS_PATTERN: &str = "GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG";
/// 2×2 pattern with two reds.
const NON_BAYER_PATTERN: &str = "RRGB";
/// 2×2 pattern with an emerald filter.
const FOUR_COLOR_PATTERN: &str = "RGEB";

fn color_mosaic(cfa: BayerCfa, size: PixelSize) -> Vec<u8> {
    (0..size.height)
        .flat_map(|row| (0..size.width).map(move |col| cfa.color_at(row, col).dng_code()))
        .collect()
}

/// Applies the alignment to a full mosaic and checks every pixel is in RGGB position.
fn assert_aligns_everywhere(cfa: BayerCfa, size: PixelSize, alignment: TiffOrientation) {
    let (aligned, aligned_size) = orient_region(
        &color_mosaic(cfa, size),
        MONO,
        size,
        PixelRect::full(size),
        alignment,
    )
    .expect("orient mosaic");
    assert_eq!(
        aligned,
        color_mosaic(BayerCfa::Rggb, aligned_size),
        "{cfa:?} {size:?}"
    );
}

#[test]
fn dng_patterns_match_the_layout_names() {
    assert_eq!(BayerCfa::Rggb.dng_pattern(), [0, 1, 1, 2]);
    assert_eq!(BayerCfa::Bggr.dng_pattern(), [2, 1, 1, 0]);
    assert_eq!(BayerCfa::Grbg.dng_pattern(), [1, 0, 2, 1]);
    assert_eq!(BayerCfa::Gbrg.dng_pattern(), [1, 2, 0, 1]);
}

#[test]
fn even_mosaics_align_without_swapping_axes() {
    let expected = [
        (BayerCfa::Rggb, TiffOrientation::TopLeft),
        (BayerCfa::Bggr, TiffOrientation::BottomRight),
        (BayerCfa::Grbg, TiffOrientation::TopRight),
        (BayerCfa::Gbrg, TiffOrientation::BottomLeft),
    ];
    for (cfa, want) in expected {
        let alignment = cfa.rggb_alignment(EVEN_SIZE).expect("even mosaic aligns");
        assert_eq!(alignment, want, "{cfa:?}");
        assert_aligns_everywhere(cfa, EVEN_SIZE, alignment);
    }
}

#[test]
fn odd_mosaics_align_pixel_exactly_or_fail_with_a_typed_error() {
    for cfa in BayerCfa::ALL {
        for size in ODD_SIZES {
            match cfa.rggb_alignment(size) {
                Ok(alignment) => assert_aligns_everywhere(cfa, size, alignment),
                Err(err) => assert_eq!(err.kind, CaptureErrorKind::UnsupportedCfa, "{cfa:?}"),
            }
        }
    }
    // RGGB never needs a transform, whatever the size.
    for size in ODD_SIZES {
        assert_eq!(
            BayerCfa::Rggb.rggb_alignment(size).expect("rggb"),
            TiffOrientation::TopLeft
        );
    }
}

#[test]
fn mosaics_smaller_than_a_cell_are_rejected() {
    let err = BayerCfa::Bggr
        .rggb_alignment(TINY_SIZE)
        .expect_err("too small");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
}

#[test]
fn rawloader_patterns_are_recognized() {
    for (name, want) in RAWLOADER_NAMES {
        let parsed = BayerCfa::from_rawloader(&rawloader::CFA::new(name)).expect("bayer");
        assert_eq!(parsed, want, "{name}");
    }
    for name in [XTRANS_PATTERN, NON_BAYER_PATTERN, FOUR_COLOR_PATTERN] {
        let err = BayerCfa::from_rawloader(&rawloader::CFA::new(name)).expect_err("not bayer");
        assert_eq!(err.kind, CaptureErrorKind::UnsupportedCfa, "{name}");
    }
}
