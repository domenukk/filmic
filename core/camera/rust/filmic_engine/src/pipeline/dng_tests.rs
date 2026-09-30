use std::io::Cursor;

use super::*;

/// Stored mosaic size of the round-trip tests.
const SIZE: PixelSize = PixelSize {
    width: 6,
    height: 4,
};
/// A framing crop inside [`SIZE`].
const CROP: PixelRect = PixelRect {
    x: 1,
    y: 1,
    width: 4,
    height: 2,
};
/// A crop that reaches past the right edge of [`SIZE`].
const CROP_OUTSIDE: PixelRect = PixelRect {
    x: 3,
    y: 0,
    width: 4,
    height: 2,
};
/// Sample step so neighbouring samples differ.
const SAMPLE_STEP: u16 = 1000;

fn mosaic_16bit_le(size: PixelSize) -> Vec<u8> {
    (0u16..)
        .take(usize::try_from(size.pixel_count()).expect("fits"))
        .flat_map(|index| index.wrapping_mul(SAMPLE_STEP).to_le_bytes())
        .collect()
}

fn write(options: &DngExportOptions) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    export_dng_with_options(&mut cursor, &mosaic_16bit_le(SIZE), SIZE, options).expect("export");
    cursor.into_inner()
}

fn tag(dng: &[u8], tag: Tag) -> Option<Vec<u32>> {
    test_support::ifd0_uints(dng, tag.to_u16())
}

fn cfa_pattern(pattern: [u8; 4]) -> Vec<u32> {
    pattern.into_iter().map(u32::from).collect()
}

#[test]
fn orientation_crop_and_cfa_tags_round_trip() {
    let options = DngExportOptions {
        cfa: BayerCfa::Bggr,
        orientation: TiffOrientation::RightTop,
        default_crop: Some(CROP),
    };
    let dng = write(&options);
    assert_eq!(
        tag(&dng, Tag::Orientation),
        Some(vec![u32::from(TiffOrientation::RightTop.tag_value())])
    );
    assert_eq!(
        tag(&dng, Tag::Unknown(DEFAULT_CROP_ORIGIN_TAG)),
        Some(vec![CROP.x, CROP.y])
    );
    assert_eq!(
        tag(&dng, Tag::Unknown(DEFAULT_CROP_SIZE_TAG)),
        Some(vec![CROP.width, CROP.height])
    );
    assert_eq!(
        tag(&dng, Tag::Unknown(CFA_PATTERN_TAG)),
        Some(cfa_pattern(BayerCfa::Bggr.dng_pattern()))
    );

    let raw = rawloader::decode(&mut Cursor::new(&dng)).expect("rawloader reads the DNG");
    assert_eq!(
        (raw.width, raw.height),
        (
            usize::try_from(SIZE.width).expect("fits"),
            usize::try_from(SIZE.height).expect("fits")
        )
    );
    assert_eq!(raw.cfa.name, "BGGR");
    assert_eq!(raw.make, DNG_CAMERA_MAKE);
}

#[test]
fn default_export_is_upright_rggb_without_crop() {
    let dng = write(&DngExportOptions::default());
    assert_eq!(
        tag(&dng, Tag::Orientation),
        Some(vec![u32::from(TiffOrientation::TopLeft.tag_value())])
    );
    assert_eq!(tag(&dng, Tag::Unknown(DEFAULT_CROP_ORIGIN_TAG)), None);
    assert_eq!(tag(&dng, Tag::Unknown(DEFAULT_CROP_SIZE_TAG)), None);
    assert_eq!(
        tag(&dng, Tag::Unknown(CFA_PATTERN_TAG)),
        Some(cfa_pattern(BayerCfa::Rggb.dng_pattern()))
    );
}

#[test]
fn invalid_crop_and_length_are_rejected() {
    let options = DngExportOptions {
        default_crop: Some(CROP_OUTSIDE),
        ..DngExportOptions::default()
    };
    let err = export_dng_with_options(
        Cursor::new(Vec::new()),
        &mosaic_16bit_le(SIZE),
        SIZE,
        &options,
    )
    .expect_err("crop outside");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
    let short = &mosaic_16bit_le(SIZE)[1..];
    let err = export_dng_with_options(
        Cursor::new(Vec::new()),
        short,
        SIZE,
        &DngExportOptions::default(),
    )
    .expect_err("odd length");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
}
