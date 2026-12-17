use super::*;

/// Width of the asymmetric test image (non-square so axis swaps are visible).
const TEST_WIDTH: u32 = 5;
/// Height of the asymmetric test image.
const TEST_HEIGHT: u32 = 3;
/// Single-channel test buffers.
const MONO: usize = 1;
/// Interleaved RGB test buffers.
const RGB: usize = 3;
/// Tag values outside the valid 1..=8 range.
const INVALID_TAG_VALUES: [u16; 3] = [0, 9, u16::MAX];

fn test_size() -> PixelSize {
    PixelSize {
        width: TEST_WIDTH,
        height: TEST_HEIGHT,
    }
}

/// Every pixel holds its own row-major index, so any misplacement changes the buffer.
fn indexed_image(size: PixelSize) -> Vec<u32> {
    (0u32..)
        .take(size.width as usize * size.height as usize)
        .collect()
}

fn orient_all(
    samples: &[u32],
    size: PixelSize,
    orientation: TiffOrientation,
) -> (Vec<u32>, PixelSize) {
    orient_region(samples, MONO, size, PixelRect::full(size), orientation)
        .expect("full-image orientation succeeds")
}

/// Every rectangle with a non-empty size inside `size`.
fn all_rects(size: PixelSize) -> Vec<PixelRect> {
    let mut rects = Vec::new();
    for y in 0..size.height {
        for x in 0..size.width {
            for height in 1..=size.height - y {
                for width in 1..=size.width - x {
                    rects.push(PixelRect {
                        x,
                        y,
                        width,
                        height,
                    });
                }
            }
        }
    }
    rects
}

#[test]
fn tag_values_round_trip_and_reject_out_of_range() {
    for orientation in TiffOrientation::ALL {
        let parsed = TiffOrientation::from_tag_value(orientation.tag_value()).expect("valid tag");
        assert_eq!(parsed, orientation);
    }
    for value in INVALID_TAG_VALUES {
        let err = TiffOrientation::from_tag_value(value).expect_err("out-of-range tag");
        assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
    }
}

#[test]
fn rotate_clockwise_moves_left_column_to_top_row() {
    // 3×2 image  0 1 2      rotated 90° clockwise:  3 0
    //            3 4 5                              4 1
    //                                               5 2
    let size = PixelSize {
        width: 3,
        height: 2,
    };
    let (rotated, rotated_size) = orient_all(&indexed_image(size), size, TiffOrientation::RightTop);
    assert_eq!(
        rotated_size,
        PixelSize {
            width: 2,
            height: 3
        }
    );
    assert_eq!(rotated, vec![3, 0, 4, 1, 5, 2]);
    let (mirrored, _) = orient_all(&indexed_image(size), size, TiffOrientation::TopRight);
    assert_eq!(mirrored, vec![2, 1, 0, 5, 4, 3]);
    let (transposed, _) = orient_all(&indexed_image(size), size, TiffOrientation::LeftTop);
    assert_eq!(transposed, vec![0, 3, 1, 4, 2, 5]);
}

#[test]
fn composition_matches_applying_transforms_in_sequence() {
    let size = test_size();
    let image = indexed_image(size);
    for first in TiffOrientation::ALL {
        let (after_first, first_size) = orient_all(&image, size, first);
        for second in TiffOrientation::ALL {
            let sequential = orient_all(&after_first, first_size, second);
            let composed = orient_all(&image, size, first.then(second));
            assert_eq!(sequential, composed, "{first:?} then {second:?}");
        }
    }
}

#[test]
fn inverse_restores_stored_pixels() {
    let size = test_size();
    let image = indexed_image(size);
    for orientation in TiffOrientation::ALL {
        let (oriented, oriented_size) = orient_all(&image, size, orientation);
        assert_eq!(oriented_size, orientation.display_size(size));
        let (restored, restored_size) = orient_all(&oriented, oriented_size, orientation.inverse());
        assert_eq!(
            (restored, restored_size),
            (image.clone(), size),
            "{orientation:?}"
        );
        assert_eq!(
            orientation.then(orientation.inverse()),
            TiffOrientation::TopLeft
        );
    }
}

#[test]
fn rect_mapping_selects_the_same_pixels_for_every_orientation() {
    let size = test_size();
    let image = indexed_image(size);
    for orientation in TiffOrientation::ALL {
        let (upright, upright_size) = orient_all(&image, size, orientation);
        for stored_rect in all_rects(size) {
            let display_rect = orientation
                .stored_to_display_rect(stored_rect, size)
                .expect("rect fits");
            let crop_then_orient =
                orient_region(&image, MONO, size, stored_rect, orientation).expect("crop");
            let orient_then_crop = orient_region(
                &upright,
                MONO,
                upright_size,
                display_rect,
                TiffOrientation::TopLeft,
            )
            .expect("crop");
            assert_eq!(
                crop_then_orient, orient_then_crop,
                "{orientation:?} {stored_rect:?}"
            );
            let back = orientation
                .display_to_stored_rect(display_rect, size)
                .expect("rect fits");
            assert_eq!(back, stored_rect, "{orientation:?}");
        }
    }
}

#[test]
fn interleaved_channels_move_together() {
    let size = PixelSize {
        width: 2,
        height: 1,
    };
    let rgb: Vec<u8> = vec![10, 11, 12, 20, 21, 22];
    let (mirrored, _) = orient_region(
        &rgb,
        RGB,
        size,
        PixelRect::full(size),
        TiffOrientation::TopRight,
    )
    .expect("mirror");
    assert_eq!(mirrored, vec![20, 21, 22, 10, 11, 12]);
}

#[test]
fn inconsistent_buffers_and_rects_are_rejected() {
    let size = test_size();
    let image = indexed_image(size);
    let short = &image[1..];
    let err = orient_region(
        short,
        MONO,
        size,
        PixelRect::full(size),
        TiffOrientation::TopLeft,
    )
    .expect_err("short buffer");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
    let outside = PixelRect {
        x: 1,
        y: 0,
        width: TEST_WIDTH,
        height: 1,
    };
    let err = orient_region(&image, MONO, size, outside, TiffOrientation::TopLeft)
        .expect_err("rect outside");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
    let err = TiffOrientation::RightTop
        .stored_to_display_rect(outside, size)
        .expect_err("rect outside");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
    let empty = PixelRect {
        x: 0,
        y: 0,
        width: 0,
        height: 1,
    };
    assert!(!empty.fits_within(size));
}
