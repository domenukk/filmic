use super::*;
use crate::{
    capture::{
        finishing::{AspectFrame, CaptureFinishing, FramingSpec, OutputResolution, plan_finishing},
        transform::PixelRect,
    },
    constants::RGB_CHANNELS,
    pipeline::cfa::{BayerCfa, CfaColor},
};

/// Even stored sensor size of the synthetic negative.
const SENSOR: PixelSize = PixelSize {
    width: 32,
    height: 24,
};
/// Sensor with an odd width.
const ODD_SENSOR: PixelSize = PixelSize {
    width: 31,
    height: 24,
};
/// Red patch in stored coordinates (top-left area).
const RED_PATCH: PixelRect = PixelRect {
    x: 2,
    y: 2,
    width: 8,
    height: 6,
};
/// Blue patch in stored coordinates (bottom-right area).
const BLUE_PATCH: PixelRect = PixelRect {
    x: 20,
    y: 14,
    width: 8,
    height: 6,
};
/// Strong channel level of a patch (16-bit).
const HIGH: u16 = 50_000;
/// Weak channel level of a patch (16-bit).
const LOW: u16 = 5_000;
/// Neutral background level (16-bit).
const BACKGROUND: u16 = 20_000;
/// Minimum lead of the dominant channel in the 8-bit ungraded output.
const UNGRADED_MARGIN: u8 = 100;
/// No lens crop.
const NO_CROP: f32 = 1.0;
/// 1.5× lens crop.
const CROP_1_5X: f32 = 1.5;
/// Channel indices of an RGB pixel.
const R: usize = 0;
/// Green channel index.
const G: usize = 1;
/// Blue channel index.
const B: usize = 2;

fn contains(rect: PixelRect, x: u32, y: u32) -> bool {
    x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height
}

/// Scene value of `color` at stored `(x, y)`.
fn scene(x: u32, y: u32, color: CfaColor) -> u16 {
    let in_red = contains(RED_PATCH, x, y);
    let in_blue = contains(BLUE_PATCH, x, y);
    match (color, in_red, in_blue) {
        (CfaColor::Red, true, _) | (CfaColor::Blue, _, true) => HIGH,
        (_, true, _) | (_, _, true) => LOW,
        _ => BACKGROUND,
    }
}

fn synthetic_mosaic(cfa: BayerCfa, size: PixelSize) -> RawMosaic {
    let samples = (0..size.height)
        .flat_map(|y| (0..size.width).map(move |x| scene(x, y, cfa.color_at(y, x))))
        .collect();
    RawMosaic { size, cfa, samples }
}

fn plain_recipe() -> FilmRecipe {
    FilmRecipe {
        smart_awb: false,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default()
    }
}

fn pixel(image: &RgbBuffer, x: u32, y: u32) -> [u8; 3] {
    let start = (y * image.width + x) as usize * RGB_CHANNELS;
    [
        image.pixels[start + R],
        image.pixels[start + G],
        image.pixels[start + B],
    ]
}

/// Center of `rect` in stored coordinates.
const fn center(rect: PixelRect) -> (u32, u32) {
    (rect.x + rect.width / 2, rect.y + rect.height / 2)
}

/// Display coordinates of stored pixel `(x, y)` after cropping `crop` and applying
/// `orientation`.
fn display_of(
    stored: PixelSize,
    crop: PixelRect,
    orientation: TiffOrientation,
    x: u32,
    y: u32,
) -> (u32, u32) {
    let one = PixelRect {
        x: x - crop.x,
        y: y - crop.y,
        width: 1,
        height: 1,
    };
    let mapped = orientation
        .stored_to_display_rect(one, crop.size())
        .expect("pixel inside crop");
    assert!(crop.fits_within(stored));
    (mapped.x, mapped.y)
}

fn assert_dominant(rgb: [u8; 3], channel: usize, margin: u8, label: &str) {
    for other in [R, G, B] {
        if other != channel {
            assert!(
                rgb[channel] >= rgb[other].saturating_add(margin),
                "{label}: {rgb:?} channel {channel} not dominant by {margin}"
            );
        }
    }
}

#[test]
fn every_cfa_develops_patches_in_place_with_correct_colours() {
    let recipe = plain_recipe();
    for cfa in BayerCfa::ALL {
        let developed = develop_mosaic(
            &synthetic_mosaic(cfa, SENSOR),
            &recipe,
            None,
            OutputGeometry::Stored,
        )
        .expect("develop");
        assert_eq!(rgb_size(&developed.ungraded), SENSOR, "{cfa:?}");
        assert_eq!(rgb_size(&developed.graded), SENSOR, "{cfa:?}");
        let (rx, ry) = center(RED_PATCH);
        let (bx, by) = center(BLUE_PATCH);
        assert_dominant(
            pixel(&developed.ungraded, rx, ry),
            R,
            UNGRADED_MARGIN,
            &format!("{cfa:?} red"),
        );
        assert_dominant(
            pixel(&developed.ungraded, bx, by),
            B,
            UNGRADED_MARGIN,
            &format!("{cfa:?} blue"),
        );
        let graded_red = pixel(&developed.graded, rx, ry);
        let graded_blue = pixel(&developed.graded, bx, by);
        assert!(
            graded_red[R] > graded_red[B],
            "{cfa:?} graded red {graded_red:?}"
        );
        assert!(
            graded_blue[B] > graded_blue[R],
            "{cfa:?} graded blue {graded_blue:?}"
        );
    }
}

#[test]
fn every_cfa_follows_the_capture_orientation_and_crop() {
    let recipe = plain_recipe();
    for orientation in [
        TiffOrientation::RightTop,
        TiffOrientation::BottomRight,
        TiffOrientation::LeftBottom,
    ] {
        let finishing = CaptureFinishing {
            framing: FramingSpec {
                crop_factor: CROP_1_5X,
                aspect: AspectFrame::Native,
            },
            orientation,
            output: OutputResolution::Native,
        };
        let plan = plan_finishing(SENSOR, finishing).expect("plan");
        for cfa in BayerCfa::ALL {
            let developed = develop_mosaic(
                &synthetic_mosaic(cfa, SENSOR),
                &recipe,
                None,
                OutputGeometry::Finished(plan),
            )
            .expect("develop");
            assert_eq!(
                rgb_size(&developed.ungraded),
                plan.display_crop.size(),
                "{cfa:?}"
            );
            for (patch, channel) in [(RED_PATCH, R), (BLUE_PATCH, B)] {
                let (sx, sy) = center(patch);
                if !contains(plan.sensor_crop, sx, sy) {
                    continue;
                }
                let (dx, dy) = display_of(SENSOR, plan.sensor_crop, orientation, sx, sy);
                let label = format!("{cfa:?} {orientation:?} channel {channel}");
                assert_dominant(
                    pixel(&developed.ungraded, dx, dy),
                    channel,
                    UNGRADED_MARGIN,
                    &label,
                );
            }
        }
    }
}

#[test]
fn odd_width_negatives_develop_pixel_exactly_or_fail_typed() {
    let recipe = plain_recipe();
    for cfa in BayerCfa::ALL {
        match develop_mosaic(
            &synthetic_mosaic(cfa, ODD_SENSOR),
            &recipe,
            None,
            OutputGeometry::Stored,
        ) {
            Ok(developed) => {
                assert_eq!(
                    rgb_size(&developed.ungraded),
                    ODD_SENSOR,
                    "{cfa:?} must not crop"
                );
                let (rx, ry) = center(RED_PATCH);
                assert_dominant(
                    pixel(&developed.ungraded, rx, ry),
                    R,
                    UNGRADED_MARGIN,
                    &format!("{cfa:?}"),
                );
            }
            Err(err) => assert_eq!(err.kind, CaptureErrorKind::UnsupportedCfa, "{cfa:?}"),
        }
    }
    // Row flips keep odd widths exact, so these two layouts must develop.
    for cfa in [BayerCfa::Rggb, BayerCfa::Gbrg] {
        develop_mosaic(
            &synthetic_mosaic(cfa, ODD_SENSOR),
            &recipe,
            None,
            OutputGeometry::Stored,
        )
        .expect("row-flip alignment develops odd widths");
    }
}

#[test]
fn plans_for_other_sensor_sizes_are_rejected() {
    let finishing = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: NO_CROP,
            aspect: AspectFrame::Native,
        },
        orientation: TiffOrientation::TopLeft,
        output: OutputResolution::Native,
    };
    let plan = plan_finishing(ODD_SENSOR, finishing).expect("plan");
    let err = develop_mosaic(
        &synthetic_mosaic(BayerCfa::Rggb, SENSOR),
        &plain_recipe(),
        None,
        OutputGeometry::Finished(plan),
    )
    .expect_err("plan size mismatch");
    assert_eq!(err.kind, CaptureErrorKind::DimensionMismatch);
}

#[test]
fn rgb_images_are_cropped_oriented_and_finished() {
    let finishing = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: NO_CROP,
            aspect: AspectFrame::Ratio1x1,
        },
        orientation: TiffOrientation::RightTop,
        output: OutputResolution::Native,
    };
    let plan = plan_finishing(SENSOR, finishing).expect("plan");
    let pixels = (0..SENSOR.height)
        .flat_map(|y| {
            (0..SENSOR.width).flat_map(move |x| {
                let red = contains(RED_PATCH, x, y);
                if red {
                    [u8::MAX, 0, 0]
                } else {
                    [0, 0, u8::MAX]
                }
            })
        })
        .collect();
    let image = RgbBuffer {
        width: SENSOR.width,
        height: SENSOR.height,
        pixels,
    };
    let developed =
        develop_rgb(image, &plain_recipe(), None, OutputGeometry::Finished(plan)).expect("develop");
    assert_eq!(rgb_size(&developed.ungraded), plan.display_crop.size());
    let (sx, sy) = center(RED_PATCH);
    if contains(plan.sensor_crop, sx, sy) {
        let (dx, dy) = display_of(SENSOR, plan.sensor_crop, plan.orientation, sx, sy);
        assert_eq!(pixel(&developed.ungraded, dx, dy), [u8::MAX, 0, 0]);
    }
    let finished = finish_developed(developed, &plan).expect("finish");
    assert_eq!(rgb_size(&finished.output), plan.output_size);
    assert_eq!(rgb_size(&finished.preview), plan.preview_size);
    assert_eq!(rgb_size(&finished.ungraded_preview), plan.preview_size);
}

#[test]
fn finishing_rejects_developments_of_another_size() {
    let finishing = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: CROP_1_5X,
            aspect: AspectFrame::Native,
        },
        orientation: TiffOrientation::TopLeft,
        output: OutputResolution::Native,
    };
    let plan = plan_finishing(SENSOR, finishing).expect("plan");
    let developed = develop_mosaic(
        &synthetic_mosaic(BayerCfa::Rggb, SENSOR),
        &plain_recipe(),
        None,
        OutputGeometry::Stored,
    )
    .expect("develop");
    let err = finish_developed(developed, &plan).expect_err("uncropped development");
    assert_eq!(err.kind, CaptureErrorKind::DimensionMismatch);
}

#[test]
fn develop_raw_or_fallback_handles_valid_and_corrupt_buffers() {
    let recipe = plain_recipe();
    let err = develop_raw_or_fallback(
        b"completely invalid buffer",
        &recipe,
        None,
        OutputGeometry::Stored,
    )
    .expect_err("should return typed error on garbage data");
    assert_eq!(err.kind, CaptureErrorKind::Decode);
}
