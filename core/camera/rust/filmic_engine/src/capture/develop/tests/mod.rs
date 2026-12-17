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
    RawMosaic {
        size,
        cfa,
        samples,
        dng_noise: None,
        scene_linear: None,
    }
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
            gps: None,
            preview_exposure_match: None,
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
        gps: None,
        preview_exposure_match: None,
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
        gps: None,
        preview_exposure_match: None,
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
        gps: None,
        preview_exposure_match: None,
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

#[test]
fn tiny_and_odd_dimension_mosaics_develop_across_all_bayer_cfas() {
    let recipe = FilmRecipe {
        black_level: 0.05,
        dpc_threshold: 0.15,
        gic_threshold: 0.08,
        ..plain_recipe()
    };
    let sizes = [
        PixelSize {
            width: 1,
            height: 1,
        },
        PixelSize {
            width: 2,
            height: 2,
        },
        PixelSize {
            width: 3,
            height: 3,
        },
        PixelSize {
            width: 3,
            height: 5,
        },
        PixelSize {
            width: 5,
            height: 3,
        },
    ];
    for size in sizes {
        for cfa in BayerCfa::ALL {
            let mosaic = synthetic_mosaic(cfa, size);
            let developed =
                develop_mosaic(&mosaic, &recipe, None, OutputGeometry::Stored).expect("develop");
            assert_eq!(rgb_size(&developed.ungraded), size, "{cfa:?} {size:?}");
            assert_eq!(rgb_size(&developed.graded), size, "{cfa:?} {size:?}");
            assert_eq!(
                developed.graded.pixels.len(),
                (size.width * size.height) as usize * RGB_CHANNELS
            );
        }
    }
}

#[test]
fn develop_raw_or_fallback_respects_embedded_dng_tiff_orientation() {
    use std::io::Cursor;

    use crate::pipeline::dng::{DngExportOptions, export_dng_with_options};

    let recipe = plain_recipe();
    for orientation in [
        TiffOrientation::RightTop,
        TiffOrientation::LeftBottom,
        TiffOrientation::BottomRight,
    ] {
        let mosaic = synthetic_mosaic(BayerCfa::Rggb, SENSOR);
        let mut dng_bytes = Vec::new();
        let options = DngExportOptions {
            cfa: BayerCfa::Rggb,
            orientation,
            default_crop: None,
            ..DngExportOptions::default()
        };
        export_dng_with_options(
            Cursor::new(&mut dng_bytes),
            &mosaic.to_le_bytes(),
            SENSOR,
            &options,
        )
        .expect("export DNG with embedded orientation");

        let developed = develop_raw_or_fallback(&dng_bytes, &recipe, None, OutputGeometry::Stored)
            .expect("develop DNG with embedded orientation");
        let expected_size = orientation.display_size(SENSOR);
        assert_eq!(
            rgb_size(&developed.graded),
            expected_size,
            "graded size for {orientation:?}"
        );
        assert_eq!(
            rgb_size(&developed.ungraded),
            expected_size,
            "ungraded size for {orientation:?}"
        );
        let (rx, ry) = center(RED_PATCH);
        let (dx, dy) = display_of(SENSOR, PixelRect::full(SENSOR), orientation, rx, ry);
        assert_dominant(
            pixel(&developed.ungraded, dx, dy),
            R,
            UNGRADED_MARGIN,
            &format!("embedded DNG orientation {orientation:?} red patch"),
        );
    }
}

#[test]
fn develop_mosaic_preserves_16bit_sub_u8_tonal_separation_under_exposure_and_color_grading() {
    // 420 / 65535 * 255 = 1.634 -> rounds to 2 in 8-bit u8.
    // 580 / 65535 * 255 = 2.257 -> rounds to 2 in 8-bit u8.
    // An 8-bit intermediate buffer collapses both 16-bit shadow patches to [2, 2, 2],
    // whereas direct 16-bit -> f32 grading preserves their 38% relative difference
    // when pushed by +4 EV and shadow lift.
    const SHADOW_LOW_U16: u16 = 420;
    const SHADOW_HIGH_U16: u16 = 580;

    let samples = (0..SENSOR.height)
        .flat_map(|_| {
            (0..SENSOR.width).map(|x| {
                if x < SENSOR.width / 2 {
                    SHADOW_LOW_U16
                } else {
                    SHADOW_HIGH_U16
                }
            })
        })
        .collect();
    let mosaic = RawMosaic {
        size: SENSOR,
        cfa: BayerCfa::Rggb,
        samples,
        dng_noise: None,
        scene_linear: None,
    };
    let pushed_recipe = FilmRecipe {
        exposure_compensation: 4.0,
        shadow_lift: 0.5,
        temperature: 6500.0,
        saturation: 1.2,
        ..plain_recipe()
    };

    let developed = develop_mosaic(&mosaic, &pushed_recipe, None, OutputGeometry::Stored)
        .expect("develop 16-bit shadow mosaic");
    let ungraded_low = pixel(&developed.ungraded, 6, 12);
    let ungraded_high = pixel(&developed.ungraded, 24, 12);
    assert_eq!(
        ungraded_low, ungraded_high,
        "both 16-bit shadow patches quantize to the same 8-bit ungraded value"
    );

    let graded_low = pixel(&developed.graded, 6, 12);
    let graded_high = pixel(&developed.graded, 24, 12);
    assert!(
        graded_high[R] >= graded_low[R].saturating_add(4)
            && graded_high[G] >= graded_low[G].saturating_add(4)
            && graded_high[B] >= graded_low[B].saturating_add(4),
        "direct 16-bit RAW grading must preserve sub-u8 shadow separation: low={graded_low:?}, high={graded_high:?}"
    );

    // Contrast with 8-bit RGB grading of `developed.ungraded`, where both patches collapsed to [2, 2, 2]
    // (differing by at most 1 LSB from spatial output dithering):
    let rgb8_developed = develop_rgb(
        developed.ungraded,
        &pushed_recipe,
        None,
        OutputGeometry::Stored,
    )
    .expect("develop 8-bit quantized buffer");
    let rgb8_low = pixel(&rgb8_developed.graded, 6, 12);
    let rgb8_high = pixel(&rgb8_developed.graded, 24, 12);
    for ch in 0..RGB_CHANNELS {
        assert!(
            rgb8_low[ch].abs_diff(rgb8_high[ch]) <= 1,
            "8-bit quantized intermediate loses sub-LSB separation (within 1 LSB spatial dither): low={rgb8_low:?}, high={rgb8_high:?}"
        );
    }
}

#[test]
fn phone_oriented_cropped_mosaic_uses_hardware_gpu_and_regrades_preview() {
    let recipe = FilmRecipe {
        saturation: 1.15,
        contrast: 1.08,
        ..plain_recipe()
    };
    let large_preview_sensor = PixelSize {
        width: 1200,
        height: 900,
    };
    let mosaic = synthetic_mosaic(BayerCfa::Rggb, large_preview_sensor);
    for orientation in [TiffOrientation::RightTop, TiffOrientation::LeftBottom] {
        let finishing = CaptureFinishing {
            framing: FramingSpec {
                crop_factor: CROP_1_5X,
                aspect: AspectFrame::Ratio4x3,
            },
            orientation,
            output: OutputResolution::Native,
            gps: None,
            preview_exposure_match: None,
        };
        let plan = plan_finishing(large_preview_sensor, finishing).expect("plan");
        let developed = develop_mosaic(
            &mosaic,
            &recipe,
            Some(FilmStockId::NostalgicSun),
            OutputGeometry::Finished(plan),
        )
        .expect("develop oriented cropped mosaic");
        if let Some((pipeline, expected_backend)) =
            crate::pipeline::grading::try_get_compute_pipeline()
            && crate::pipeline::grading::is_hardware_gpu_device(pipeline.device())
        {
            assert_eq!(
                developed.execution_backend, *expected_backend,
                "oriented phone capture should execute on hardware GPU ({orientation:?})"
            );
        }
        let finished = finish_developed_regrading_preview(
            developed,
            &plan,
            &recipe,
            Some(FilmStockId::NostalgicSun),
        )
        .expect("finish_developed_regrading_preview");
        assert_eq!(rgb_size(&finished.output), plan.output_size);
        assert_eq!(rgb_size(&finished.preview), plan.preview_size);
        assert_eq!(rgb_size(&finished.ungraded_preview), plan.preview_size);
    }
}

#[test]
fn downscale_float_plane_to_fit_preserves_brightness_beyond_64k_box_area() {
    const LARGE_BOX_SRC_DIM: u32 = 1_024;
    const LARGE_BOX_MAX_EDGE: u32 = 2;
    const UNIFORM_TEST_PIXEL: [f32; RGB_CHANNELS] = [0.42, 0.25, 0.75];
    // Pure-`f32` row-wise accumulation (`512` cols per row, then `512` row sums) stays within
    // `~1.8e-6` on `262,144` pixels, whereas naive flat `f32` summation drifts by `~1.2e-3`.
    const BOX_AREA_FLOAT_TOLERANCE: f32 = 1e-5;

    let src_size = PixelSize {
        width: LARGE_BOX_SRC_DIM,
        height: LARGE_BOX_SRC_DIM,
    };
    let plane_len = usize::try_from(LARGE_BOX_SRC_DIM).expect("dim fits usize")
        * usize::try_from(LARGE_BOX_SRC_DIM).expect("dim fits usize");
    let plane = vec![UNIFORM_TEST_PIXEL; plane_len];

    // Each output pixel averages a `512 × 512 = 262,144` pixel box (`> u16::MAX`).
    let (downscaled, dst_size) = downscale_float_plane_to_fit(plane, src_size, LARGE_BOX_MAX_EDGE);
    assert_eq!(
        dst_size,
        PixelSize {
            width: LARGE_BOX_MAX_EDGE,
            height: LARGE_BOX_MAX_EDGE,
        }
    );
    assert_eq!(
        downscaled.len(),
        usize::try_from(LARGE_BOX_MAX_EDGE * LARGE_BOX_MAX_EDGE).expect("dst area fits usize")
    );
    for (idx, px) in downscaled.iter().enumerate() {
        for ch in 0..RGB_CHANNELS {
            assert!(
                (px[ch] - UNIFORM_TEST_PIXEL[ch]).abs() <= BOX_AREA_FLOAT_TOLERANCE,
                "pixel {idx} channel {ch} diverged on 262k-pixel box filter: got {}, expected {}",
                px[ch],
                UNIFORM_TEST_PIXEL[ch]
            );
        }
    }
}

#[test]
fn downscale_float_plane_to_fit_averages_spatial_quadrants_without_cross_bleed() {
    const QUAD_SRC_WIDTH: u32 = 64;
    const QUAD_SRC_HEIGHT: u32 = 32;
    const QUAD_MAX_LONG_EDGE: u32 = 4;
    const EXPECTED_DST_WIDTH: u32 = 4;
    const EXPECTED_DST_HEIGHT: u32 = 2;
    const HALF_HEIGHT: u32 = 16;
    const COL_STRIP_WIDTH: u32 = 16;
    const QUAD_TOLERANCE: f32 = 1e-6;
    const EVEN_OFFSET: f32 = 0.125;
    const TOP_ROW_BASE: [f32; RGB_CHANNELS] = [0.20, 0.40, 0.60];
    const BOTTOM_ROW_BASE: [f32; RGB_CHANNELS] = [0.50, 0.10, 0.30];
    const STRIP_STEP: f32 = 0.05;

    let src_size = PixelSize {
        width: QUAD_SRC_WIDTH,
        height: QUAD_SRC_HEIGHT,
    };
    let mut plane = Vec::with_capacity((QUAD_SRC_WIDTH * QUAD_SRC_HEIGHT) as usize);
    for y in 0..QUAD_SRC_HEIGHT {
        let base = if y < HALF_HEIGHT {
            TOP_ROW_BASE
        } else {
            BOTTOM_ROW_BASE
        };
        let parity_delta = if y % 2 == 0 {
            EVEN_OFFSET
        } else {
            -EVEN_OFFSET
        };
        for x in 0..QUAD_SRC_WIDTH {
            let strip = f32::from(u8::try_from(x / COL_STRIP_WIDTH).expect("strip fits u8"));
            let strip_delta = strip * STRIP_STEP;
            plane.push([
                base[R] + strip_delta + parity_delta,
                base[G] + strip_delta - parity_delta,
                base[B] + strip_delta,
            ]);
        }
    }

    let (downscaled, dst_size) = downscale_float_plane_to_fit(plane, src_size, QUAD_MAX_LONG_EDGE);
    assert_eq!(
        dst_size,
        PixelSize {
            width: EXPECTED_DST_WIDTH,
            height: EXPECTED_DST_HEIGHT,
        }
    );
    for dst_y in 0..EXPECTED_DST_HEIGHT {
        let base = if dst_y == 0 {
            TOP_ROW_BASE
        } else {
            BOTTOM_ROW_BASE
        };
        for dst_x in 0..EXPECTED_DST_WIDTH {
            let strip_delta = f32::from(u8::try_from(dst_x).expect("dst_x fits u8")) * STRIP_STEP;
            let expected = [
                base[R] + strip_delta,
                base[G] + strip_delta,
                base[B] + strip_delta,
            ];
            let got = downscaled[(dst_y * EXPECTED_DST_WIDTH + dst_x) as usize];
            for ch in 0..RGB_CHANNELS {
                assert!(
                    (got[ch] - expected[ch]).abs() <= QUAD_TOLERANCE,
                    "box ({dst_x}, {dst_y}) channel {ch}: got {}, expected {}",
                    got[ch],
                    expected[ch]
                );
            }
        }
    }
}

#[test]
fn noisy_low_light_preview_thumbnail_matches_full_res_mean_rgb() {
    const FULL_SIZE: PixelSize = PixelSize {
        width: 1640,
        height: 1232,
    };
    const EXPECTED_PREVIEW_SIZE: PixelSize = PixelSize {
        width: 1080,
        height: 811,
    };
    const MAX_CHANNEL_MEAN_DELTA_LSB: f64 = 4.0;
    const TARGET_BIAS: [f64; RGB_CHANNELS] = [38.0, 25.0, 39.0];
    const NOISE_AMPLITUDE: [f64; RGB_CHANNELS] = [56.0, 29.0, 52.0];
    const SPLITMIX_INCREMENT: u64 = 0x9E37_79B9_7F4A_7C15;
    const SPLITMIX_MUL_1: u64 = 0xBF58_476D_1CE4_E5B9;
    const SPLITMIX_MUL_2: u64 = 0x94D0_49BB_1331_11EB;
    const INV_UNIT_MASK: f64 = 1.0 / 65_535.0;
    const UNIT_MASK: u64 = 0xFFFF;

    let pixel_count = usize::try_from(FULL_SIZE.pixel_count()).expect("fits usize");
    let mut pixels = vec![0_u8; pixel_count * RGB_CHANNELS];
    let mut state = 0x517C_C1B7_2722_0A95_u64;
    let mut next_tri_signed = || -> f64 {
        state = state.wrapping_add(SPLITMIX_INCREMENT);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(SPLITMIX_MUL_1);
        z = (z ^ (z >> 27)).wrapping_mul(SPLITMIX_MUL_2);
        z ^= z >> 31;
        let u1 = f64::from(u32::try_from(z & UNIT_MASK).expect("u16")) * INV_UNIT_MASK;
        let u2 = f64::from(u32::try_from((z >> 16) & UNIT_MASK).expect("u16")) * INV_UNIT_MASK;
        u1 - u2
    };

    for px in pixels.as_chunks_mut::<RGB_CHANNELS>().0 {
        for ch in 0..RGB_CHANNELS {
            let sample = (TARGET_BIAS[ch] + NOISE_AMPLITUDE[ch] * next_tri_signed())
                .round()
                .clamp(0.0, f64::from(u8::MAX));
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "sample is explicitly clamped to [0.0, 255.0]"
            )]
            {
                px[ch] = sample as u8;
            }
        }
    }

    let finishing = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: 1.0,
            aspect: AspectFrame::Native,
        },
        orientation: TiffOrientation::TopLeft,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    };
    let plan = plan_finishing(FULL_SIZE, finishing).expect("plan");
    assert_eq!(plan.output_size, FULL_SIZE);
    assert_eq!(plan.preview_size, EXPECTED_PREVIEW_SIZE);

    let developed = DevelopedImage::from_full(
        RgbBuffer {
            width: FULL_SIZE.width,
            height: FULL_SIZE.height,
            pixels,
        },
        RgbBuffer {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        },
        "CPU Reference Pipeline".to_owned(),
    );
    let finished = finish_developed(developed, &plan).expect("finish_developed");
    assert_eq!(rgb_size(&finished.output), FULL_SIZE);
    assert_eq!(rgb_size(&finished.preview), EXPECTED_PREVIEW_SIZE);

    let channel_means = |buf: &RgbBuffer| -> [f64; RGB_CHANNELS] {
        let mut sums = [0_u64; RGB_CHANNELS];
        for px in buf.pixels.as_chunks::<RGB_CHANNELS>().0 {
            sums[0] += u64::from(px[0]);
            sums[1] += u64::from(px[1]);
            sums[2] += u64::from(px[2]);
        }
        let n = f64::from(buf.width) * f64::from(buf.height);
        #[expect(
            clippy::cast_precision_loss,
            reason = "exact integer sum over <= 2.1M u8 values fits losslessly in f64"
        )]
        [sums[0] as f64 / n, sums[1] as f64 / n, sums[2] as f64 / n]
    };

    let full_means = channel_means(&finished.output);
    let prev_means = channel_means(&finished.preview);
    for (ch, label) in [(0, "R"), (1, "G"), (2, "B")] {
        let delta = (full_means[ch] - prev_means[ch]).abs();
        assert!(
            delta < MAX_CHANNEL_MEAN_DELTA_LSB,
            "preview thumbnail {label} mean {:.2} diverged from full-res {:.2} by {delta:.2} LSB (>= {MAX_CHANNEL_MEAN_DELTA_LSB})",
            prev_means[ch],
            full_means[ch],
        );
    }
}

mod concurrency;
