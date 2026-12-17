use super::*;
use crate::capture::{
    orientation::{CaptureOrientation, LensFacing, dng_tiff_orientation},
    transform::orient_region,
};

/// 12 MP 4:3 sensor.
const SENSOR_4X3: PixelSize = PixelSize {
    width: 4000,
    height: 3000,
};
/// 48 MP 4:3 sensor.
const SENSOR_48MP: PixelSize = PixelSize {
    width: 8000,
    height: 6000,
};
/// Portrait version of [`SENSOR_4X3`].
const PORTRAIT_4X3: PixelSize = PixelSize {
    width: 3000,
    height: 4000,
};
/// 2× digital zoom.
const CROP_2X: f32 = 2.0;
/// 1.5× digital zoom.
const CROP_1_5X: f32 = 1.5;
/// Crop factors that must be rejected.
const INVALID_CROP_FACTORS: [f32; 4] = [0.5, 0.0, f32::NAN, f32::INFINITY];
/// Small stored negative used for pixel-level crop checks.
const SMALL_SENSOR: PixelSize = PixelSize {
    width: 12,
    height: 8,
};
/// Typical back-camera sensor mount.
const BACK_SENSOR_DEG: u32 = 90;
/// Typical front-camera sensor mount.
const FRONT_SENSOR_DEG: u32 = 270;
/// Single-channel test buffers.
const MONO: usize = 1;

const fn framing(crop_factor: f32, aspect: AspectFrame) -> FramingSpec {
    FramingSpec {
        crop_factor,
        aspect,
    }
}

#[test]
fn native_framing_without_crop_keeps_every_pixel() {
    let rect = display_crop_rect(SENSOR_4X3, framing(MIN_CROP_FACTOR, AspectFrame::Native))
        .expect("valid framing");
    assert_eq!(rect, PixelRect::full(SENSOR_4X3));
}

#[test]
fn crop_factor_and_aspect_produce_centered_rects() {
    let zoomed = display_crop_rect(SENSOR_4X3, framing(CROP_2X, AspectFrame::Native)).expect("2x");
    assert_eq!(
        zoomed,
        PixelRect {
            x: 1000,
            y: 750,
            width: 2000,
            height: 1500
        }
    );
    let square = display_crop_rect(SENSOR_4X3, framing(MIN_CROP_FACTOR, AspectFrame::Ratio1x1))
        .expect("square");
    assert_eq!(
        square,
        PixelRect {
            x: 500,
            y: 0,
            width: 3000,
            height: 3000
        }
    );
    let wide = display_crop_rect(SENSOR_4X3, framing(MIN_CROP_FACTOR, AspectFrame::Ratio16x9))
        .expect("16:9");
    assert_eq!(
        wide,
        PixelRect {
            x: 0,
            y: 375,
            width: 4000,
            height: 2250
        }
    );
    // Portrait images get the ratio flipped: 3:2 becomes 2:3.
    let portrait = display_crop_rect(
        PORTRAIT_4X3,
        framing(MIN_CROP_FACTOR, AspectFrame::Ratio3x2),
    )
    .expect("portrait 3:2");
    assert_eq!(
        portrait,
        PixelRect {
            x: 167,
            y: 0,
            width: 2666,
            height: 4000
        }
    );
}

#[test]
fn scope_formats_stay_landscape_bands_in_portrait_like_the_viewfinder() {
    let portrait_scope = display_crop_rect(
        PORTRAIT_4X3,
        framing(MIN_CROP_FACTOR, AspectFrame::Ratio2_39x1),
    )
    .expect("portrait 2.39:1");
    assert_eq!(portrait_scope.width, PORTRAIT_4X3.width);
    let ratio = f64::from(portrait_scope.width) / f64::from(portrait_scope.height);
    assert!((ratio - 2.39).abs() < 0.01, "portrait scope ratio {ratio}");
    assert_eq!(
        portrait_scope.y,
        (PORTRAIT_4X3.height - portrait_scope.height) / 2
    );
    // Non-scope 4:5 still follows the upright long edge.
    let portrait_4x5 = display_crop_rect(
        PORTRAIT_4X3,
        framing(MIN_CROP_FACTOR, AspectFrame::Ratio4x5),
    )
    .expect("portrait 4:5");
    assert!(portrait_4x5.height > portrait_4x5.width);
}

#[test]
fn every_viewfinder_mask_maps_to_its_exact_aspect() {
    use crate::optics::types::FramingAspectRatio;
    let cases = [
        (FramingAspectRatio::Ratio16x9, 16.0 / 9.0),
        (FramingAspectRatio::Ratio1_85x1, 1.85),
        (FramingAspectRatio::Ratio2_35x1, 2.35),
        (FramingAspectRatio::Ratio2_39x1, 2.39),
        (FramingAspectRatio::Ratio2_76x1, 2.76),
        (FramingAspectRatio::Ratio1_66x1, 5.0 / 3.0),
        (FramingAspectRatio::Ratio1_375x1, 1.375),
        (FramingAspectRatio::Ratio1x1, 1.0),
        (FramingAspectRatio::Ratio4x5, 1.25),
    ];
    for (mask, expected) in cases {
        let (long, short) = AspectFrame::from_framing_aspect_ratio(mask)
            .long_short()
            .expect("cropped mask");
        let ratio = f64::from(long) / f64::from(short);
        assert!(
            (ratio - expected).abs() < 1e-3,
            "{mask:?}: {ratio} != {expected}"
        );
    }
}

#[test]
fn invalid_framing_is_rejected() {
    for crop_factor in INVALID_CROP_FACTORS {
        let err = display_crop_rect(SENSOR_4X3, framing(crop_factor, AspectFrame::Native))
            .expect_err("invalid crop factor");
        assert_eq!(err.kind, CaptureErrorKind::InvalidInput, "{crop_factor}");
    }
    let empty = PixelSize {
        width: 0,
        height: SENSOR_4X3.height,
    };
    let err = display_crop_rect(empty, framing(MIN_CROP_FACTOR, AspectFrame::Native))
        .expect_err("empty image");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
}

#[test]
fn output_resolution_never_upscales() {
    assert_eq!(fit_pixel_budget(SENSOR_48MP, MP12_PIXELS), SENSOR_4X3);
    assert_eq!(fit_pixel_budget(SENSOR_4X3, MP24_PIXELS), SENSOR_4X3);
    assert_eq!(fit_pixel_budget(SENSOR_4X3, MP12_PIXELS), SENSOR_4X3);
    let mp16 = fit_pixel_budget(SENSOR_48MP, MP16_PIXELS);
    assert!(mp16.pixel_count() <= MP16_PIXELS, "{mp16:?}");
    assert_eq!(
        fit_long_edge(SENSOR_4X3, PREVIEW_LONG_EDGE_PX),
        PixelSize {
            width: 1080,
            height: 810
        }
    );
    assert_eq!(
        fit_long_edge(SMALL_SENSOR, PREVIEW_LONG_EDGE_PX),
        SMALL_SENSOR
    );
}

#[test]
fn portrait_plan_maps_display_crop_to_sensor_crop() {
    let finishing = CaptureFinishing {
        framing: framing(MIN_CROP_FACTOR, AspectFrame::Ratio3x2),
        orientation: TiffOrientation::RightTop,
        output: OutputResolution::Mp12,
        gps: None,
        preview_exposure_match: None,
    };
    let plan = plan_finishing(SENSOR_4X3, finishing).expect("plan");
    assert_eq!(
        plan.display_crop,
        PixelRect {
            x: 167,
            y: 0,
            width: 2666,
            height: 4000
        }
    );
    assert_eq!(
        plan.sensor_crop,
        PixelRect {
            x: 0,
            y: 167,
            width: 4000,
            height: 2666
        }
    );
    assert_eq!(plan.output_size, plan.display_crop.size());
    assert_eq!(
        plan.preview_size,
        PixelSize {
            width: 719,
            height: 1080
        }
    );
}

#[test]
fn plan_downsizes_to_the_output_budget() {
    let finishing = CaptureFinishing {
        framing: framing(MIN_CROP_FACTOR, AspectFrame::Native),
        orientation: TiffOrientation::TopLeft,
        output: OutputResolution::Mp12,
        gps: None,
        preview_exposure_match: None,
    };
    let plan = plan_finishing(SENSOR_48MP, finishing).expect("plan");
    assert_eq!(plan.sensor_crop, PixelRect::full(SENSOR_48MP));
    assert_eq!(plan.output_size, SENSOR_4X3);
}

/// For every device orientation and both lens facings, cropping the upright image with the
/// display crop selects exactly the pixels of the sensor crop, oriented.
#[test]
fn display_and_sensor_crops_select_the_same_pixels() {
    let pixel_count = usize::try_from(SMALL_SENSOR.pixel_count()).expect("small sensor fits");
    let samples: Vec<u32> = (0u32..).take(pixel_count).collect();
    let cameras = [
        (BACK_SENSOR_DEG, LensFacing::Back),
        (FRONT_SENSOR_DEG, LensFacing::Front),
    ];
    for (sensor_deg, facing) in cameras {
        for device in CaptureOrientation::ALL {
            let orientation = dng_tiff_orientation(sensor_deg, facing, device).expect("mount");
            let finishing = CaptureFinishing {
                framing: framing(CROP_1_5X, AspectFrame::Ratio1x1),
                orientation,
                output: OutputResolution::Native,
                gps: None,
                preview_exposure_match: None,
            };
            let plan = plan_finishing(SMALL_SENSOR, finishing).expect("plan");
            let (upright, upright_size) = orient_region(
                &samples,
                MONO,
                SMALL_SENSOR,
                PixelRect::full(SMALL_SENSOR),
                orientation,
            )
            .expect("orient");
            let from_display = orient_region(
                &upright,
                MONO,
                upright_size,
                plan.display_crop,
                TiffOrientation::TopLeft,
            )
            .expect("display crop");
            let from_sensor =
                orient_region(&samples, MONO, SMALL_SENSOR, plan.sensor_crop, orientation)
                    .expect("sensor crop");
            assert_eq!(from_display, from_sensor, "{facing:?} {device:?}");
            assert_eq!(from_sensor.1, plan.output_size, "{facing:?} {device:?}");
        }
    }
}
